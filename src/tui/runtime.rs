//! The TUI loop: draws, polls keys, runs effects; terminal, input and
//! clock are injected so tests need no tty.

use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::Path;
use std::time::{Duration, SystemTime};

use jiff::SignedDuration;
use jiff::tz::TimeZone;
use ratatui::Terminal;
use ratatui::backend::Backend;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};

use super::Prepared;
use super::app::{App, Effect, Input, Mode, Outcome, Pick, update};
use super::editor::{Launcher, edit_card};
use super::view_frame;
use crate::adapters::claude::resume_command;
use crate::adapters::herdr::{
    BUDGET, Budget, FocusError, PaneStatus, focus, live_sessions, locate, start,
};
use crate::adapters::runner::{Clipboard, Opener, Runner};
use crate::core::board;
use crate::core::env::Env;
use crate::core::error::Result;
use crate::core::log;
use crate::core::model::{Card, CardId, NewNote, Place};
use crate::core::session::{card_sessions, newest_reference, reference_place};
use crate::core::store::{
    CreateRequest, add_todo, create, edit_columns, move_card, park, restore_card, toggle_todo,
    trash_card,
};
use crate::core::template::{Template, find};
use crate::core::time::{Stamp, whole_second};

pub trait TerminalGuard {
    fn enter(&mut self) -> io::Result<()>;
    fn leave(&mut self) -> io::Result<()>;
}

pub trait Events {
    /// A key press or a paste, as an `Input`.
    fn poll(&mut self, timeout: Duration) -> io::Result<Option<Input>>;
}

pub trait Clock {
    fn now(&self) -> Stamp;
}

/// Raw mode, the alternate screen and bracketed paste; the only code that enters them.
pub struct CrosstermGuard;

impl TerminalGuard for CrosstermGuard {
    fn enter(&mut self) -> io::Result<()> {
        terminal::enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)
    }
    fn leave(&mut self) -> io::Result<()> {
        let screen = execute!(io::stdout(), DisableBracketedPaste, LeaveAlternateScreen);
        terminal::disable_raw_mode().and(screen)
    }
}

/// Key presses and pastes; resize and other events give `None`, so the next loop redraws.
pub struct CrosstermEvents;

impl Events for CrosstermEvents {
    fn poll(&mut self, timeout: Duration) -> io::Result<Option<Input>> {
        if !event::poll(timeout)? {
            return Ok(None);
        }
        Ok(match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => Some(Input::Key(k)),
            Event::Paste(text) => Some(Input::Paste(text)),
            _ => None,
        })
    }
}

/// The system time in `tz` (`env.tz`).
pub struct SystemClock {
    pub tz: TimeZone,
}

impl Clock for SystemClock {
    fn now(&self) -> Stamp {
        jiff::Zoned::now().with_time_zone(self.tz.clone())
    }
}

pub struct Parts {
    pub guard: Box<dyn TerminalGuard>,
    pub events: Box<dyn Events>,
    pub clock: Box<dyn Clock>,
    pub launcher: Box<dyn Launcher>,
    pub runner: Box<dyn Runner>,
    pub opener: Box<dyn Opener>,
    pub clipboard: Box<dyn Clipboard>,
}

/// The place `pick` of `card` on `board` resumes. `Latest` takes the session last linked to the
/// card (by a create, link or park) when it is newer than the note, the note on a tie. `None`
/// when there is neither.
pub fn resume_place(env: &Env, board: &str, card: &Card, pick: Pick) -> Option<Place> {
    let (note, linked) = match pick {
        Pick::Note(i) => return card.notes.get(i).map(|n| n.place.clone()),
        Pick::Latest(i) => (
            i.and_then(|i| card.notes.get(i)),
            newest_reference(env, board, card.id),
        ),
    };
    let Some((session, r)) = linked else {
        return note.map(|n| n.place.clone());
    };
    let since = r.set_at.timestamp();
    if let Some(n) = note.filter(|n| n.at.as_ref().is_some_and(|at| at.timestamp() >= since)) {
        return Some(n.place.clone());
    }
    Some(reference_place(&session, &r))
}

/// The resume key on `place` of card `id`: outside herdr, or for a place without a pane or a
/// valid session, says so with no herdr call; else locates the session and focuses it within
/// one budget. A dead session gives the hint when `resume` is off, else the menu once its
/// folder is known to exist.
pub fn run_resume(
    env: &Env,
    id: CardId,
    place: &Place,
    resume: bool,
    runner: &dyn Runner,
) -> Outcome {
    let cwd = place.cwd.clone();
    if !env.herdr_active() {
        return Outcome::NotJumped(PaneStatus::OutsideHerdr, cwd);
    }
    let valid = place.session.as_deref().and_then(resume_command).is_some();
    if place.herdr.is_none() || !valid {
        return Outcome::NoSession(cwd);
    }
    let budget = Budget::new(runner, BUDGET);
    match locate(place, env, &budget) {
        PaneStatus::Live(p) | PaneStatus::Moved(p) => match focus(&p, &budget) {
            Ok(_) => Outcome::Jumped,
            Err(FocusError::Failed) => Outcome::FocusFailed(p.pane, cwd),
            Err(FocusError::NotResponding) => Outcome::NotJumped(PaneStatus::NotResponding, cwd),
        },
        PaneStatus::Closed if !resume => Outcome::ResumeOff(env.config_file(), cwd),
        PaneStatus::Closed => match cwd {
            Some(dir) if dir.is_dir() => Outcome::Dead(id, place.clone()),
            Some(dir) => Outcome::FolderGone(dir),
            None => Outcome::NoSession(None),
        },
        status => Outcome::NotJumped(status, cwd),
    }
}

/// The sorted `(name, mtime, length)` of `board.md` and the card files of one letter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint(Vec<(String, Option<SystemTime>, u64)>);

/// Lists `dir` and reads metadata only; an unlistable or missing folder gives an empty one.
pub fn fingerprint(dir: &Path, letter: char) -> Fingerprint {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let card = CardId::from_file_name(&name).is_some_and(|id| id.letter == letter);
            let m = fs::metadata(e.path()).ok()?;
            (card || name == "board.md").then(|| (name, m.modified().ok(), m.len()))
        })
        .collect();
    v.sort();
    Fingerprint(v)
}

pub struct Runtime<B: Backend> {
    pub terminal: Terminal<B>,
    app: App,
    parts: Parts,
    env: Env,
    editor: String,
    /// `claude_resume` of the config.
    resume: bool,
    templates: Vec<Template>,
    print: Fingerprint,
    scans: u64,
    last_scan: Stamp,
}

impl<B: Backend> Runtime<B> {
    pub fn new(env: Env, prepared: Prepared, terminal: Terminal<B>, parts: Parts) -> Runtime<B> {
        let board = &prepared.app.board;
        Runtime {
            terminal,
            print: fingerprint(&board.path, board.meta.letter),
            last_scan: parts.clock.now(),
            scans: 0,
            app: prepared.app,
            parts,
            env,
            templates: prepared.templates,
            resume: prepared.config.as_ref().is_some_and(|c| c.claude_resume),
            editor: prepared.config.map(|c| c.editor).unwrap_or_default(),
        }
    }

    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn draw(&mut self) -> io::Result<()> {
        if let Ok(size) = self.terminal.size() {
            self.app.size = (size.width, size.height);
        }
        self.sync_preview();
        let app = &self.app;
        self.terminal
            .draw(|f| view_frame::draw(f, app))
            .map(|_| ())
            .map_err(|e| io::Error::other(e.to_string()))
    }

    /// With the preview on, loads the sessions of the selected card when the selection moved
    /// to another card.
    fn sync_preview(&mut self) {
        let Some(card) = self.app.sel.card.filter(|_| self.app.preview) else {
            return;
        };
        if self
            .app
            .board_sessions
            .as_ref()
            .is_some_and(|(id, _)| *id == card)
        {
            return;
        }
        if let Some(c) = self.app.board.card(card) {
            let sessions = card_sessions(&self.env, &self.app.board.name, c);
            self.app.board_sessions = Some((card, sessions));
        }
    }

    /// Asks herdr once which sessions are live, inside herdr only.
    fn load_live(&mut self) {
        if self.env.herdr_active() {
            let live = live_sessions(&Budget::new(&*self.parts.runner, BUDGET));
            self.dispatch(Input::Live(live));
        }
    }

    /// What the TUI does once before its first frame: with the preview on, the live probe.
    pub fn start(&mut self) {
        if self.app.preview {
            self.load_live();
        }
    }

    /// Runs `update`, then its effects in order; the exit code once quitting.
    pub fn dispatch(&mut self, input: Input) -> Option<i32> {
        // The store stamps from `env.now`, so it follows the clock, not the launch time.
        self.env.now = whole_second(self.parts.clock.now());
        for effect in update(&mut self.app, input) {
            match effect {
                Effect::Quit => return Some(matches!(self.app.mode, Mode::ConfigError(_)) as i32),
                Effect::Move(id, column) => {
                    let b = &self.app.board;
                    let outcome = match move_card(&self.env, b, id, &column) {
                        Ok(_) => {
                            // Reload before `Done`; a failed load keeps the board.
                            if let Ok(new) = board::load(&b.name, &b.path, &self.env) {
                                self.dispatch(Input::Reloaded(new));
                            }
                            Outcome::Moved(id)
                        }
                        Err(e) => Outcome::Failed(e.to_string()),
                    };
                    self.dispatch(Input::Done(outcome));
                }
                Effect::Edit(id) => {
                    let b = &self.app.board;
                    let outcome = edit_card(
                        &self.env,
                        b,
                        id,
                        &self.editor,
                        &mut *self.parts.launcher,
                        &mut *self.parts.guard,
                        &*self.parts.clock,
                    );
                    // After `guard.enter()`: the editor drew over the screen, repaint it fully.
                    let _ = self.terminal.clear();
                    // Reload before `Done`; a failed load keeps the board.
                    if matches!(outcome, Outcome::Edited(_))
                        && let Ok(b) = board::load(&b.name, &b.path, &self.env)
                    {
                        self.dispatch(Input::Reloaded(b));
                    }
                    self.dispatch(Input::Done(outcome));
                }
                Effect::Create {
                    template,
                    title,
                    column,
                } => {
                    let b = &self.app.board;
                    let created = find(&self.templates, &template).and_then(|t| {
                        let req = CreateRequest {
                            title: &title,
                            template: t,
                            column: Some(&column),
                            body: None,
                        };
                        create(&self.env, b, &req)
                    });
                    let outcome = match created {
                        Ok(c) => {
                            // Reload before `Done`; a failed load keeps the board.
                            if let Ok(new) = board::load(&b.name, &b.path, &self.env) {
                                self.dispatch(Input::Reloaded(new));
                            }
                            Outcome::Created(c.card.id)
                        }
                        Err(e) => Outcome::Failed(e.to_string()),
                    };
                    self.dispatch(Input::Done(outcome));
                }
                Effect::Trash(id) => {
                    let b = &self.app.board;
                    match trash_card(&self.env, b, id) {
                        // Reload; a failed load keeps the board.
                        Ok(()) => {
                            if let Ok(new) = board::load(&b.name, &b.path, &self.env) {
                                self.dispatch(Input::Reloaded(new));
                            }
                        }
                        Err(e) => {
                            self.dispatch(Input::Done(Outcome::Failed(e.to_string())));
                        }
                    }
                }
                Effect::LoadTrash => self.load_trash(),
                Effect::Restore(id, column) => {
                    let b = &self.app.board;
                    let outcome = match restore_card(&self.env, b, id, &column) {
                        Ok(_) => {
                            // Reload before `Done`; a failed load keeps the board.
                            if let Ok(new) = board::load(&b.name, &b.path, &self.env) {
                                self.dispatch(Input::Reloaded(new));
                            }
                            Outcome::Restored(id)
                        }
                        Err(e) => Outcome::Failed(e.to_string()),
                    };
                    // Success or not, the trash may have changed.
                    self.load_trash();
                    self.dispatch(Input::Done(outcome));
                }
                Effect::Columns(op) => {
                    let b = &self.app.board;
                    let outcome = match edit_columns(&self.env, b, &op) {
                        Ok(()) => {
                            // Reload before `Done`; a failed load keeps the board.
                            if let Ok(new) = board::load(&b.name, &b.path, &self.env) {
                                self.dispatch(Input::Reloaded(new));
                            }
                            Outcome::Columns(op)
                        }
                        Err(e) => Outcome::Failed(e.to_string()),
                    };
                    self.dispatch(Input::Done(outcome));
                }
                // A failed load keeps the current board; the new folder is the baseline.
                Effect::LoadBoard(name) => {
                    let Some((_, dir)) = self.app.boards.iter().find(|b| b.0 == name) else {
                        continue;
                    };
                    let input = match board::load(&name, dir, &self.env) {
                        Ok(b) => {
                            self.print = fingerprint(&b.path, b.meta.letter);
                            Input::Reloaded(b)
                        }
                        Err(e) => Input::Done(Outcome::Failed(e.to_string())),
                    };
                    self.dispatch(input);
                }
                Effect::Resume(id, pick) => {
                    // One frame first, so `jumping...` shows while herdr answers.
                    let _ = self.draw();
                    let Some(card) = self.app.board.card(id) else {
                        continue;
                    };
                    let board = &self.app.board.name;
                    // Inside herdr, two or more sessions open the session menu, live state first.
                    let sessions = match pick {
                        Pick::Latest(_) => card_sessions(&self.env, board, card),
                        Pick::Note(_) => Vec::new(),
                    };
                    if sessions.len() > 1 && self.env.herdr_active() {
                        let live = live_sessions(&Budget::new(&*self.parts.runner, BUDGET));
                        self.dispatch(Input::Live(live));
                        self.dispatch(Input::Done(Outcome::Sessions(id, sessions)));
                        continue;
                    }
                    let place = match sessions.as_slice() {
                        [one] => Some(one.place.clone()),
                        _ => resume_place(&self.env, board, card, pick),
                    };
                    let outcome = match place {
                        Some(place) => {
                            run_resume(&self.env, id, &place, self.resume, &*self.parts.runner)
                        }
                        None => Outcome::NoNote,
                    };
                    // Focus first, then exit: `Jumped` quits through the quit path,
                    // and `run` restores once on the way to exit 0; any other outcome never restores.
                    if let Some(code) = self.dispatch(Input::Done(outcome)) {
                        return Some(code);
                    }
                }
                Effect::ResumePlace(id, place) => {
                    let _ = self.draw();
                    let outcome =
                        run_resume(&self.env, id, &place, self.resume, &*self.parts.runner);
                    if let Some(code) = self.dispatch(Input::Done(outcome)) {
                        return Some(code);
                    }
                }
                // The card's sessions, then one frame, so detail shows while herdr answers; no
                // herdr call outside it.
                Effect::LoadLive => {
                    if let Mode::Detail(d) = &self.app.mode
                        && let Some(card) = self.app.board.card(d.card)
                    {
                        let sessions = card_sessions(&self.env, &self.app.board.name, card);
                        self.dispatch(Input::Sessions(card.id, sessions));
                    }
                    let _ = self.draw();
                    self.load_live();
                }
                // A failed write only loses the choices for the next start.
                Effect::SaveState => {
                    let state = TuiState {
                        preview: self.app.preview,
                        folded: self.app.folds.clone(),
                    };
                    let _ = write_state(&self.env, &state);
                }
                Effect::Toggle(id, index, text) => {
                    let b = &self.app.board;
                    let done = toggle_todo(&self.env, b, id, index, &text);
                    self.after_write(done, Outcome::Edited(id));
                }
                Effect::AddTodo(id, text) => {
                    let done = add_todo(&self.env, &self.app.board, id, &text);
                    self.after_write(done, Outcome::Edited(id));
                }
                // Stamped now, with the draft's place, never the TUI's own.
                Effect::Park(id, draft) => {
                    let [doing, next, watch_out] = draft.parts;
                    let note = NewNote {
                        at: self.env.now.clone(),
                        auto: draft.auto,
                        doing,
                        next,
                        watch_out,
                        cwd: draft.place.cwd,
                        herdr: draft.place.herdr,
                        session: draft.place.session,
                    };
                    let done = park(&self.env, &self.app.board, id, &note);
                    self.after_write(done, Outcome::Parked(id));
                }
                Effect::OpenUrl(url) => {
                    if let Err(e) = self.parts.opener.open(&url) {
                        let outcome = Outcome::Failed(format!("open {url}: {e}"));
                        self.dispatch(Input::Done(outcome));
                    }
                }
                Effect::Copy(text) => {
                    let outcome = match self.parts.clipboard.copy(&text) {
                        true => Outcome::Copied,
                        false => Outcome::NoClipboard,
                    };
                    self.dispatch(Input::Done(outcome));
                }
                // Runs in the pane the create answer names, never the board's own.
                Effect::ResumeIn(id, place, target) => {
                    let _ = self.draw();
                    let Some((cwd, command)) = place
                        .cwd
                        .as_ref()
                        .zip(place.session.as_deref().and_then(resume_command))
                    else {
                        continue;
                    };
                    let label = id.to_string();
                    let outcome = match start(target, cwd, &label, &command, &*self.parts.runner) {
                        Ok(()) => Outcome::Jumped,
                        Err(e) => Outcome::Failed(format!("resume failed: {e}")),
                    };
                    // As after a jump: every herdr call comes before the restore.
                    if let Some(code) = self.dispatch(Input::Done(outcome)) {
                        return Some(code);
                    }
                }
            }
        }
        None
    }

    /// After a card write: reloads the board, then `Done(ok)`; a failed load keeps the board, a
    /// failed write is the status line.
    fn after_write<T>(&mut self, done: Result<T>, ok: Outcome) {
        let outcome = match done {
            Ok(_) => {
                let b = &self.app.board;
                if let Ok(new) = board::load(&b.name, &b.path, &self.env) {
                    self.dispatch(Input::Reloaded(new));
                }
                ok
            }
            Err(e) => Outcome::Failed(e.to_string()),
        };
        self.dispatch(Input::Done(outcome));
    }

    /// Reads the board's trash into `App::trash`; a failure is a status line.
    fn load_trash(&mut self) {
        let input = match board::load_trash(&self.app.board, &self.env) {
            Ok(cards) => Input::TrashLoaded(cards),
            Err(e) => Input::Done(Outcome::Failed(e.to_string())),
        };
        self.dispatch(input);
    }

    /// One scan of the board folder; a change reloads the board. Then `Tick`.
    pub fn tick(&mut self) -> Option<i32> {
        self.scans += 1;
        self.last_scan = self.parts.clock.now();
        let b = &self.app.board;
        let print = fingerprint(&b.path, b.meta.letter);
        if print != self.print {
            self.print = print;
            let input = match board::load(&b.name, &b.path, &self.env) {
                Ok(board) => {
                    log::event(&self.env, "reload", &board.name);
                    Input::Reloaded(board)
                }
                Err(e) => Input::Done(Outcome::Failed(e.to_string())),
            };
            if let Some(code) = self.dispatch(input) {
                return Some(code);
            }
        }
        self.dispatch(Input::Tick(self.last_scan.clone()))
    }

    /// Scans made by `tick`, the baseline of `new` not counted.
    pub fn scan_count(&self) -> u64 {
        self.scans
    }

    /// Enters the terminal, loops until an exit code and leaves it on every way out,
    /// a panic included; a terminal I/O error exits 1.
    pub fn run(&mut self) -> i32 {
        let result = catch_unwind(AssertUnwindSafe(|| self.lp()));
        let _ = self.parts.guard.leave();
        match result {
            Ok(Ok(code)) => code,
            Ok(Err(e)) => {
                eprintln!("brain-swap: terminal: {e}");
                1
            }
            Err(panic) => resume_unwind(panic),
        }
    }

    fn lp(&mut self) -> io::Result<i32> {
        self.parts.guard.enter()?;
        self.start();
        loop {
            self.draw()?;
            if let Some(input) = self.parts.events.poll(Duration::from_millis(250))?
                && let Some(code) = self.dispatch(input)
            {
                return Ok(code);
            }
            let due = self.parts.clock.now().duration_since(&self.last_scan);
            if due >= SignedDuration::from_secs(1)
                && let Some(code) = self.tick()
            {
                return Ok(code);
            }
        }
    }
}

/// `tui.toml` in the state folder: what the TUI remembers between starts.
fn tui_state(env: &Env) -> std::path::PathBuf {
    env.state_dir().join("tui.toml")
}

/// What the TUI remembers between starts: the preview choice and each board's folded columns.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TuiState {
    #[serde(default)]
    pub preview: bool,
    /// Board name to its folded column names.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub folded: std::collections::BTreeMap<String, Vec<String>>,
}

/// The remembered state; the defaults (preview off, nothing folded) for a missing or unreadable
/// file.
pub fn read_state(env: &Env) -> TuiState {
    fs::read_to_string(tui_state(env))
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_default()
}

/// Saves the state for the next start.
pub fn write_state(env: &Env, state: &TuiState) -> io::Result<()> {
    let path = tui_state(env);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = toml::to_string(state).map_err(|e| io::Error::other(e.to_string()))?;
    fs::write(path, text)
}

/// Whether the board showed the preview when last left; false for a missing or unreadable file.
pub fn read_preview(env: &Env) -> bool {
    read_state(env).preview
}
