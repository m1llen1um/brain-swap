//! TUI state machine: pure, no I/O.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::adapters::herdr::{LiveSession, PaneStatus, Target};
use crate::core::board_file::ColumnOp;
use crate::core::card_file::{body_parts, todos};
use crate::core::keys::{Action, Key, KeyContext, KeyMap, KeyPress};
use crate::core::model::{Board, BoardMeta, Card, CardId, Note, Place};
use crate::core::session::CardSession;
use crate::core::time::Stamp;

/// Rows `scroll_down` and `scroll_up` move the whole card detail view.
pub const SCROLL_STEP: u16 = 10;

/// The rows of the resume menu, in order.
pub const RESUME_MENU: [(Target, &str); 3] = [
    (Target::Pane, "new pane"),
    (Target::Tab, "new tab"),
    (Target::Workspace, "new workspace"),
];

#[derive(Debug, Clone)]
pub struct App {
    pub mode: Mode,
    pub board: Board,
    pub sel: Selection,
    pub keys: KeyMap,
    pub status: Option<String>,
    pub now: Stamp,
    pub warnings: Vec<String>,
    /// Shown as `~` in the board header.
    pub home: PathBuf,
    /// Name and final hotkey, in load order; `App::new` starts with the built-ins.
    pub templates: Vec<(String, Option<char>)>,
    /// Name and folder of each configured board, in config order.
    pub boards: Vec<(String, PathBuf)>,
    /// The board's trashed cards, newest trashed first, as last loaded for the Trash view.
    pub trash: Vec<Card>,
    /// Each view shows its key hint row.
    pub hint_line: bool,
    /// The sessions herdr reported live when card detail last opened; `None` when herdr was not
    /// asked or did not answer.
    pub live: Option<Vec<LiveSession>>,
    /// The terminal's columns and rows at the last draw.
    pub size: (u16, u16),
    /// The board shows the preview pane (when the screen is wide enough).
    pub preview: bool,
    /// The sessions of the card the preview pane shows, newest first.
    pub board_sessions: Option<(CardId, Vec<CardSession>)>,
    /// The folded columns of each board, by board and column name.
    pub folds: BTreeMap<String, Vec<String>>,
}

/// `column` indexes the board's columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub column: usize,
    pub card: Option<CardId>,
}

/// A row of card detail's sidebar: the three lists, then the parts of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Todo,
    Sessions,
    Timeline,
    /// The part at this index of `body_parts`.
    Part(usize),
}

/// The sidebar rows of `card`, in order.
pub fn sections(card: &Card) -> Vec<Section> {
    let parts = body_parts(&card.body, &card.history).len();
    [Section::Todo, Section::Sessions, Section::Timeline]
        .into_iter()
        .chain((0..parts).map(Section::Part))
        .collect()
}

/// Card detail of one card: the selected sidebar row and where each section's cursor is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub card: CardId,
    pub focus: Section,
    /// Rows a part's text is scrolled by.
    pub scroll: u16,
    /// The todo cursor, an index into the card's todo items.
    pub todo: usize,
    /// The timeline cursor, an index into the card's notes below the latest one.
    pub note: usize,
    /// The sessions cursor, an index into `sessions`.
    pub session: usize,
    /// The card's sessions, newest first, as loaded when detail opened.
    pub sessions: Vec<CardSession>,
}

impl Detail {
    /// Detail as it opens: Todo selected, the timeline on its newest note, no sessions yet.
    pub fn open(card: &Card) -> Detail {
        Detail {
            card: card.id,
            focus: Section::Todo,
            scroll: 0,
            todo: 0,
            note: card.notes.len().saturating_sub(2),
            session: 0,
            sessions: Vec::new(),
        }
    }

    /// The note `resume`, `copy_note` and `promote` act on: the timeline's selected one when
    /// Timeline is selected, else the latest one.
    pub fn shown(&self, card: &Card) -> Option<usize> {
        let n = card.notes.len();
        match self.focus {
            Section::Timeline if n >= 2 => Some(self.note.min(n - 2)),
            _ => n.checked_sub(1),
        }
    }

    /// The session `resume` acts on: the timeline's selected note, else the latest note's
    /// against the card's linked one.
    pub fn pick(&self, card: &Card) -> Pick {
        match self.shown(card) {
            Some(i) if i + 1 < card.notes.len() => Pick::Note(i),
            latest => Pick::Latest(latest),
        }
    }

    /// Keeps each cursor within `card`; a part that is gone selects Todo.
    fn clamp(&mut self, card: &Card) {
        let last = |n: usize| n.saturating_sub(1);
        self.todo = self.todo.min(last(todos(&card.body).len()));
        self.note = self.note.min(card.notes.len().saturating_sub(2));
        self.session = self.session.min(last(self.sessions.len()));
        if !sections(card).contains(&self.focus) {
            self.focus = Section::Todo;
            self.scroll = 0;
        }
    }
}

/// The park form over card detail: Doing, Next and Watch out, filled from the latest note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParkForm {
    pub card: CardId,
    pub parts: [String; 3],
    /// The index of the focused part.
    pub field: usize,
    /// The latest note, empty without one.
    pub from: Draft,
}

impl ParkForm {
    pub fn open(card: &Card) -> ParkForm {
        let from = card.latest_note().map(Draft::of).unwrap_or_default();
        ParkForm {
            card: card.id,
            parts: from.parts.clone(),
            field: 0,
            from,
        }
    }

    /// The note to append, in the latest note's place: `auto` while the latest note was and one
    /// filled-in part is unchanged.
    pub fn draft(&self) -> Draft {
        let kept = self.parts.iter().zip(&self.from.parts).any(|(p, f)| p == f);
        Draft {
            parts: self.parts.clone(),
            auto: self.from.auto && kept,
            place: self.from.place.clone(),
        }
    }
}

/// A note to append: Doing, Next and Watch out, its flag and its place; the runtime stamps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub parts: [String; 3],
    pub auto: bool,
    pub place: Place,
}

impl Draft {
    /// A copy of `note` with its flag and place.
    pub fn of(note: &Note) -> Draft {
        Draft {
            parts: [
                note.doing.clone(),
                note.next.clone(),
                note.watch_out.clone(),
            ],
            auto: note.auto,
            place: note.place.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Board,
    Detail(Detail),
    TemplatePick {
        sel: usize,
    },
    TitleInput {
        template: String,
        buf: String,
    },
    BoardPick {
        sel: usize,
    },
    Message {
        text: String,
        back: Box<Mode>,
    },
    Help {
        back: Box<Mode>,
    },
    DeleteConfirm {
        card: CardId,
        back: Box<Mode>,
    },
    /// `sel` indexes `App::trash`.
    Trash {
        sel: usize,
    },
    /// `sel` indexes the board's columns.
    ColumnMenu {
        purpose: MenuPurpose,
        sel: usize,
        back: Box<Mode>,
    },
    /// Where to resume the dead session at `place`; `sel` indexes `RESUME_MENU`, none at first.
    ResumeMenu {
        card: CardId,
        place: Place,
        sel: Option<usize>,
        back: Box<Mode>,
    },
    /// The column editor; `sel` indexes the board's columns.
    Columns {
        sel: usize,
    },
    /// The name of a new column after the editor's `sel`, or with `rename`, its new name.
    ColumnName {
        sel: usize,
        rename: bool,
        buf: String,
    },
    /// The text of a new todo item of the card.
    TodoInput {
        card: CardId,
        buf: String,
        back: Box<Mode>,
    },
    ParkForm {
        form: Box<ParkForm>,
        back: Box<Mode>,
    },
    /// The card's sessions to jump to or resume one of, newest first; `sel` indexes `sessions`.
    SessionMenu {
        card: CardId,
        sessions: Vec<CardSession>,
        sel: usize,
        back: Box<Mode>,
    },
    /// The card's URLs to open one of; `sel` indexes `urls`.
    UrlPick {
        card: CardId,
        urls: Vec<String>,
        sel: usize,
        back: Box<Mode>,
    },
    ConfigError(String),
}

/// What picking a column in the column menu does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuPurpose {
    /// Restores the trashed card into the column.
    Restore(CardId),
    /// Moves the card, whose column is not on the board, into the column.
    Stray(CardId),
    /// Moves the card from card detail; its own column does nothing.
    Move(CardId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Key(KeyEvent),
    Tick(Stamp),
    Reloaded(Board),
    TrashLoaded(Vec<Card>),
    /// The sessions herdr reports live, `None` when it did not answer.
    Live(Option<Vec<LiveSession>>),
    /// The sessions of the card whose detail is open, newest first.
    Sessions(CardId, Vec<CardSession>),
    /// Pasted text, as the terminal hands it over in one piece.
    Paste(String),
    Done(Outcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Moved(CardId),
    Created(CardId),
    Edited(CardId),
    Restored(CardId),
    Parked(CardId),
    Copied,
    NoClipboard,
    Failed(String),
    /// Focused a live session or resumed one; the TUI quits.
    Jumped,
    NotJumped(PaneStatus, Option<PathBuf>),
    FocusFailed(String, Option<PathBuf>),
    /// The note has no valid session or no herdr pane; its folder.
    NoSession(Option<PathBuf>),
    /// The session is dead and resume is off: the config file to turn it on in, the folder.
    ResumeOff(PathBuf, Option<PathBuf>),
    /// The session at the place is dead, resume is on and its folder exists.
    Dead(CardId, Place),
    /// The card has no note with a place and no session linked to it.
    NoNote,
    /// The dead session's folder no longer exists.
    FolderGone(PathBuf),
    /// The card has two or more sessions to pick from, newest first.
    Sessions(CardId, Vec<CardSession>),
    /// The column editor's change is written.
    Columns(ColumnOp),
}

/// The session `resume` acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The newer of this note, if any, and the session last linked to the card.
    Latest(Option<usize>),
    /// This note: the timeline's selected one.
    Note(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Move(CardId, String),
    Create {
        template: String,
        title: String,
        column: String,
    },
    Edit(CardId),
    LoadBoard(String),
    /// The card and which of its sessions to jump to or resume.
    Resume(CardId, Pick),
    /// Resumes the dead session at the place in the target.
    ResumeIn(CardId, Place, Target),
    /// Jumps to or resumes the session at the place, as `Resume` does once it has a place.
    ResumePlace(CardId, Place),
    Trash(CardId),
    LoadTrash,
    Restore(CardId, String),
    Columns(ColumnOp),
    /// Asks herdr once which sessions are live, for card detail's and the preview's markers.
    LoadLive,
    /// Saves the preview choice and the folded columns, for the next start.
    SaveState,
    /// Flips todo item `.1` of the card, which must still read `.2`.
    Toggle(CardId, usize, String),
    AddTodo(CardId, String),
    Park(CardId, Draft),
    OpenUrl(String),
    Copy(String),
    Quit,
}

impl App {
    pub fn new(board: Board, keys: KeyMap, now: Stamp, home: PathBuf) -> App {
        App {
            mode: Mode::Board,
            sel: initial_selection(&board),
            board,
            keys,
            status: None,
            now,
            warnings: Vec::new(),
            home,
            templates: crate::core::template::builtins()
                .into_iter()
                .map(|t| (t.name, t.key))
                .collect(),
            boards: Vec::new(),
            trash: Vec::new(),
            hint_line: true,
            live: None,
            size: (80, 24),
            preview: false,
            board_sessions: None,
            folds: BTreeMap::new(),
        }
    }

    pub fn config_error(text: String, now: Stamp) -> App {
        let defaults = crate::core::board_file::parse("", None);
        let board = Board {
            name: String::new(),
            path: Default::default(),
            meta: BoardMeta {
                letter: defaults.letter,
                columns: defaults.columns,
                next: 1,
            },
            cards: Vec::new(),
            warnings: Vec::new(),
        };
        App {
            mode: Mode::ConfigError(text),
            ..App::new(board, KeyMap::defaults(), now, PathBuf::new())
        }
    }

    /// Whether herdr last reported `session` live; `None` when herdr was not asked.
    pub fn is_live(&self, session: &str) -> Option<bool> {
        let live = self.live.as_ref()?;
        Some(live.iter().any(|l| l.session == session))
    }

    /// The title of the pane herdr last reported running `session`.
    pub fn live_title(&self, session: &str) -> Option<&str> {
        let live = self.live.as_ref()?;
        live.iter()
            .find(|l| l.session == session)
            .and_then(|l| l.title.as_deref())
    }

    /// Whether column `i` of the board is folded.
    pub fn is_folded(&self, i: usize) -> bool {
        let Some(name) = self.board.meta.columns.get(i) else {
            return false;
        };
        self.folds
            .get(&self.board.name)
            .is_some_and(|f| f.contains(name))
    }

    /// For each column of the board, whether it is folded.
    pub fn folded(&self) -> Vec<bool> {
        (0..self.board.meta.columns.len())
            .map(|i| self.is_folded(i))
            .collect()
    }

    pub fn selected_card(&self) -> Option<&Card> {
        self.board
            .cards
            .iter()
            .find(|c| Some(c.id) == self.sel.card)
    }

    /// The card the column menu is for.
    pub fn menu_card(&self, purpose: &MenuPurpose) -> Option<&Card> {
        match purpose {
            MenuPurpose::Restore(id) => self.trash.iter().find(|c| c.id == *id),
            MenuPurpose::Stray(id) | MenuPurpose::Move(id) => self.board.card(*id),
        }
    }
}

/// One column menu per stray card of `board`, in card number order, each over the next one,
/// the last over the board; the board itself when there is none.
pub fn stray_menus(board: &Board) -> Mode {
    board
        .strays()
        .iter()
        .rev()
        .fold(Mode::Board, |back, card| Mode::ColumnMenu {
            purpose: MenuPurpose::Stray(card.id),
            sel: 0,
            back: Box::new(back),
        })
}

/// The open card of newest activity and its column, else column 0.
pub fn initial_selection(board: &Board) -> Selection {
    initial_selection_folded(board, &[])
}

/// As `initial_selection`, among the columns `folded` leaves unfolded: the open card of newest
/// activity, else the first unfolded column, else the first column with no card.
pub fn initial_selection_folded(board: &Board, folded: &[bool]) -> Selection {
    let shut = |i: usize| folded.get(i).copied().unwrap_or(false);
    let column_of = |id: CardId| {
        (0..board.meta.columns.len()).find(|&i| board.cards_in(i).iter().any(|c| c.id == id))
    };
    let newest = board
        .open_cards()
        .into_iter()
        .filter(|c| column_of(c.id).is_some_and(|i| !shut(i)))
        .max_by_key(|c| (c.activity().map(|s| s.timestamp()), c.id.number));
    if let Some(card) = newest {
        return Selection {
            column: column_of(card.id).unwrap_or(0),
            card: Some(card.id),
        };
    }
    match (0..board.meta.columns.len()).find(|&i| !shut(i)) {
        Some(column) => Selection {
            column,
            card: board.cards_in(column).first().map(|c| c.id),
        },
        None => Selection {
            column: 0,
            card: None,
        },
    }
}

/// The neighbouring column of the card's.
pub fn move_target(board: &Board, card: &Card, right: bool) -> Option<String> {
    let cols = &board.meta.columns;
    let i = cols.iter().position(|c| *c == card.column)?;
    let j = if right { i + 1 } else { i.checked_sub(1)? };
    cols.get(j).cloned()
}

/// The index among the board's columns of the card's column, matched as `move` matches it.
pub fn column_index(board: &Board, card: &Card) -> Option<usize> {
    let name = board.column(&card.column).ok()?;
    board.meta.columns.iter().position(|c| c == name)
}

/// The column at `column`, or the first one.
pub fn create_column(board: &Board, column: usize) -> String {
    let cols = &board.meta.columns;
    cols.get(column)
        .or(cols.first())
        .cloned()
        .unwrap_or_default()
}

/// Replaces the board, keeping the selected card wherever it now is; a vanished card gives
/// the card at its old row in the same column, clamped.
fn reload(app: &mut App, board: Board) {
    let sel = &app.sel;
    let row = app
        .board
        .cards_in(sel.column)
        .iter()
        .position(|c| Some(c.id) == sel.card)
        .unwrap_or(0);
    let columns = board.meta.columns.len();
    let kept = sel
        .card
        .and_then(|id| (0..columns).find(|&i| board.cards_in(i).iter().any(|c| c.id == id)));
    app.sel = match kept {
        Some(column) => Selection {
            column,
            card: sel.card,
        },
        None => {
            let column = sel.column.min(columns.saturating_sub(1));
            let cards = board.cards_in(column);
            Selection {
                column,
                card: cards
                    .get(row.min(cards.len().saturating_sub(1)))
                    .map(|c| c.id),
            }
        }
    };
    app.board = board;
}

pub fn update(app: &mut App, input: Input) -> Vec<Effect> {
    // Nothing but Quit leaves ConfigError, so no effect can name a folder.
    if let Mode::ConfigError(_) = app.mode {
        return match input {
            Input::Key(e) if e.kind != KeyEventKind::Release => vec![Effect::Quit],
            _ => Vec::new(),
        };
    }
    let event = match input {
        Input::Key(event) => event,
        Input::Done(Outcome::Failed(text)) => {
            app.status = Some(text);
            return Vec::new();
        }
        Input::Tick(now) => {
            app.now = now;
            return Vec::new();
        }
        Input::Reloaded(board) if board.name == app.board.name => {
            reload(app, board);
            // A Detail, shown or behind Help, a menu or a prompt over it, keeps its cursors
            // clamped, or leaves when its card is gone; so do those over the board.
            let detail = match &mut app.mode {
                Mode::Help { back }
                | Mode::DeleteConfirm { back, .. }
                | Mode::ResumeMenu { back, .. }
                | Mode::ColumnMenu { back, .. }
                | Mode::TodoInput { back, .. }
                | Mode::ParkForm { back, .. }
                | Mode::SessionMenu { back, .. }
                | Mode::UrlPick { back, .. } => &mut **back,
                m => m,
            };
            if let Mode::Detail(d) = detail {
                match app.board.card(d.card) {
                    Some(c) => d.clamp(c),
                    None => app.mode = Mode::Board,
                }
            }
            if let Mode::DeleteConfirm { card, .. }
            | Mode::ResumeMenu { card, .. }
            | Mode::SessionMenu { card, .. } = app.mode
                && app.board.card(card).is_none()
            {
                app.mode = Mode::Board;
            }
            // The editor, shown or behind Help, keeps its row clamped.
            let last = app.board.meta.columns.len() - 1;
            let editor = match &mut app.mode {
                Mode::Help { back } => &mut **back,
                m => m,
            };
            if let Mode::Columns { sel } | Mode::ColumnName { sel, .. } = editor {
                *sel = (*sel).min(last);
            }
            return Vec::new();
        }
        Input::Live(live) => {
            app.live = live;
            return Vec::new();
        }
        Input::Sessions(card, sessions) => {
            match &mut app.mode {
                Mode::Detail(d) if d.card == card => {
                    d.sessions = sessions;
                    d.session = d.session.min(d.sessions.len().saturating_sub(1));
                }
                Mode::Detail(_) => {}
                _ => app.board_sessions = Some((card, sessions)),
            }
            return Vec::new();
        }
        // Typed into a text field as one line, so a line break never confirms; elsewhere nothing.
        Input::Paste(text) => {
            let lines = text.split(['\r', '\n']).filter(|l| !l.is_empty());
            let line = lines.collect::<Vec<_>>().join(" ").replace('\t', " ");
            match &mut app.mode {
                Mode::TitleInput { buf, .. }
                | Mode::ColumnName { buf, .. }
                | Mode::TodoInput { buf, .. } => buf.push_str(&line),
                Mode::ParkForm { form, .. } => form.parts[form.field].push_str(&line),
                _ => {}
            }
            return Vec::new();
        }
        Input::TrashLoaded(cards) => {
            app.trash = cards;
            if let Mode::Trash { sel } = &mut app.mode {
                *sel = (*sel).min(app.trash.len().saturating_sub(1));
            }
            return Vec::new();
        }
        // Another board, after `LoadBoard`: the start selection.
        Input::Reloaded(board) => {
            app.board = board;
            app.sel = initial_selection_folded(&app.board, &app.folded());
            app.mode = Mode::Board;
            return Vec::new();
        }
        // Selects the card and focuses its column; the mode stays.
        Input::Done(
            Outcome::Moved(id)
            | Outcome::Created(id)
            | Outcome::Edited(id)
            | Outcome::Restored(id)
            | Outcome::Parked(id),
        ) => {
            if let Some(column) = (0..app.board.meta.columns.len())
                .find(|&i| app.board.cards_in(i).iter().any(|c| c.id == id))
            {
                // A folded column takes the focus with no card selected.
                app.sel = Selection {
                    column,
                    card: (!app.is_folded(column)).then_some(id),
                };
            }
            return Vec::new();
        }
        // The editor selects the column the change named; a removal keeps the row.
        Input::Done(Outcome::Columns(op)) => {
            let name = match &op {
                ColumnOp::Add { name, .. } | ColumnOp::Move { name, .. } => Some(name),
                ColumnOp::Rename { to, .. } => Some(to),
                ColumnOp::Remove { .. } => None,
            };
            let cols = &app.board.meta.columns;
            let found = name
                .and_then(|n| app.board.column(n.trim()).ok())
                .and_then(|n| cols.iter().position(|c| c == n));
            if let (Mode::Columns { sel }, Some(i)) = (&mut app.mode, found) {
                *sel = i;
            }
            return Vec::new();
        }
        Input::Done(Outcome::Jumped) => return vec![Effect::Quit],
        Input::Done(Outcome::Copied) => {
            app.status = Some("copied".into());
            return Vec::new();
        }
        Input::Done(Outcome::NoClipboard) => {
            app.mode = Mode::Message {
                text: "no clipboard tool found (wl-copy, xclip or pbcopy)".into(),
                back: Box::new(app.mode.clone()),
            };
            return Vec::new();
        }
        // Over the mode the resume started from.
        Input::Done(Outcome::Sessions(card, sessions)) => {
            app.status = None;
            app.mode = Mode::SessionMenu {
                card,
                sessions,
                sel: 0,
                back: Box::new(app.mode.clone()),
            };
            return Vec::new();
        }
        Input::Done(Outcome::Dead(card, place)) => {
            app.status = None;
            app.mode = Mode::ResumeMenu {
                card,
                place,
                sel: None,
                back: Box::new(app.mode.clone()),
            };
            return Vec::new();
        }
        Input::Done(
            outcome @ (Outcome::NotJumped(..)
            | Outcome::FocusFailed(..)
            | Outcome::NoSession(_)
            | Outcome::ResumeOff(..)
            | Outcome::FolderGone(_)
            | Outcome::NoNote),
        ) => {
            app.status = None;
            if let Some(text) = resume_message(&outcome) {
                app.mode = Mode::Message {
                    text,
                    back: Box::new(app.mode.clone()),
                };
            }
            return Vec::new();
        }
    };
    app.status = None;
    if let Mode::Help { back } | Mode::Message { back, .. } = &mut app.mode {
        if event.kind != KeyEventKind::Release {
            app.mode = std::mem::replace(&mut **back, Mode::Board);
        }
        return Vec::new();
    }
    let press = key_press(&event);
    let mut action = press
        .zip(context(&app.mode))
        .and_then(|(p, ctx)| app.keys.action(ctx, &p));
    // An unbound row number in a numbered menu selects that row and confirms it.
    if action.is_none() && pick_number(app, press) {
        action = Some(Action::Confirm);
    }
    match (&app.mode, action) {
        (Mode::Board, Some(Action::Quit)) => vec![Effect::Quit],
        // Saved for the next start; herdr is asked once when the pane appears.
        (Mode::Board, Some(Action::Preview)) => {
            app.preview = !app.preview;
            match app.preview {
                true => vec![Effect::SaveState, Effect::LoadLive],
                false => vec![Effect::SaveState],
            }
        }
        (Mode::Board, Some(Action::New)) => {
            app.mode = Mode::TemplatePick { sel: 0 };
            Vec::new()
        }
        // Action keys first, then a template hotkey.
        (&Mode::TemplatePick { sel }, a) => {
            let hotkey = match press {
                Some(KeyPress {
                    key: Key::Char(c),
                    ctrl: false,
                    alt: false,
                    ..
                }) if a.is_none() => app.templates.iter().position(|t| t.1 == Some(c)),
                _ => None,
            };
            let chosen = if a == Some(Action::Confirm) {
                Some(sel)
            } else {
                hotkey
            };
            let last = app.templates.len().saturating_sub(1);
            app.mode = match (a, chosen.and_then(|i| app.templates.get(i))) {
                (_, Some((name, _))) => Mode::TitleInput {
                    template: name.clone(),
                    buf: String::new(),
                },
                (Some(Action::Up), _) => Mode::TemplatePick {
                    sel: sel.saturating_sub(1),
                },
                (Some(Action::Down), _) => Mode::TemplatePick {
                    sel: (sel + 1).min(last),
                },
                (Some(Action::Cancel), _) => Mode::Board,
                _ => Mode::TemplatePick { sel },
            };
            Vec::new()
        }
        (Mode::Board, Some(Action::SwitchBoard)) => {
            let sel = app.boards.iter().position(|b| b.0 == app.board.name);
            app.mode = Mode::BoardPick {
                sel: sel.unwrap_or(0),
            };
            Vec::new()
        }
        (&Mode::BoardPick { sel }, a) => {
            let last = app.boards.len().saturating_sub(1);
            let mut effects = Vec::new();
            app.mode = match a {
                Some(Action::Up) => Mode::BoardPick {
                    sel: sel.saturating_sub(1),
                },
                Some(Action::Down) => Mode::BoardPick {
                    sel: (sel + 1).min(last),
                },
                Some(Action::Confirm) => {
                    effects.extend(app.boards.get(sel).map(|b| Effect::LoadBoard(b.0.clone())));
                    Mode::Board
                }
                Some(Action::Cancel) => Mode::Board,
                _ => Mode::BoardPick { sel },
            };
            effects
        }
        // A text field: only `confirm` and `cancel` are actions there.
        (Mode::TitleInput { template, buf }, a) => match a {
            Some(Action::Confirm) if !buf.trim().is_empty() => {
                let effect = Effect::Create {
                    template: template.clone(),
                    title: buf.trim().to_string(),
                    column: create_column(&app.board, app.sel.column),
                };
                app.mode = Mode::Board;
                vec![effect]
            }
            Some(Action::Cancel) => {
                app.mode = Mode::Board;
                Vec::new()
            }
            _ => {
                if let (None, Mode::TitleInput { buf, .. }) = (a, &mut app.mode) {
                    type_into(buf, press);
                }
                Vec::new()
            }
        },
        (Mode::Board, Some(Action::Columns)) => {
            let last = app.board.meta.columns.len() - 1;
            app.mode = Mode::Columns {
                sel: app.sel.column.min(last),
            };
            Vec::new()
        }
        (Mode::Columns { .. }, Some(a @ (Action::Up | Action::Down))) => {
            let last = app.board.meta.columns.len() - 1;
            if let Mode::Columns { sel } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        // The store checks every change and refuses with the status line.
        (
            &Mode::Columns { sel },
            Some(a @ (Action::ColumnUp | Action::ColumnDown | Action::Delete)),
        ) => {
            let name = app.board.meta.columns[sel].clone();
            let op = match a {
                Action::Delete => ColumnOp::Remove { name },
                _ => ColumnOp::Move {
                    name,
                    up: a == Action::ColumnUp,
                },
            };
            vec![Effect::Columns(op)]
        }
        (&Mode::Columns { sel }, Some(a @ (Action::Add | Action::Edit))) => {
            app.mode = Mode::ColumnName {
                sel,
                rename: a == Action::Edit,
                buf: String::new(),
            };
            Vec::new()
        }
        (Mode::Columns { .. }, Some(Action::Quit)) => {
            app.mode = Mode::Board;
            Vec::new()
        }
        // A text field, as the title; the store checks the name.
        (
            &Mode::ColumnName {
                sel,
                rename,
                ref buf,
            },
            a,
        ) => {
            let effects = match a {
                Some(Action::Confirm) => {
                    let (name, new) = (app.board.meta.columns[sel].clone(), buf.clone());
                    vec![Effect::Columns(match rename {
                        true => ColumnOp::Rename {
                            from: name,
                            to: new,
                        },
                        false => ColumnOp::Add {
                            after: name,
                            name: new,
                        },
                    })]
                }
                Some(_) => Vec::new(),
                None => {
                    if let Mode::ColumnName { buf, .. } = &mut app.mode {
                        type_into(buf, press);
                    }
                    return Vec::new();
                }
            };
            app.mode = Mode::Columns { sel };
            effects
        }
        // The markers wait for one herdr probe.
        (Mode::Board, Some(Action::Open)) => match app.selected_card() {
            Some(card) => {
                app.mode = Mode::Detail(Detail::open(card));
                app.live = None;
                vec![Effect::LoadLive]
            }
            None => Vec::new(),
        },
        // Same row in the target column, clamped to its last card; nothing wraps.
        // A folded column has no cards to move between.
        (Mode::Board, Some(Action::Up | Action::Down)) if app.is_folded(app.sel.column) => {
            Vec::new()
        }
        (Mode::Board, Some(a @ (Action::Up | Action::Down | Action::Left | Action::Right))) => {
            let (b, col) = (&app.board, app.sel.column);
            let row = b
                .cards_in(col)
                .iter()
                .position(|c| Some(c.id) == app.sel.card)
                .unwrap_or(0);
            let (column, row) = match a {
                Action::Up => (col, row.saturating_sub(1)),
                Action::Down => (col, row + 1),
                Action::Left => (col.saturating_sub(1), row),
                _ => ((col + 1).min(b.meta.columns.len() - 1), row),
            };
            let cards = b.cards_in(column);
            let card = cards.get(row.min(cards.len().saturating_sub(1)));
            let card = card.map(|c| c.id).filter(|_| !app.is_folded(column));
            app.sel = Selection { column, card };
            Vec::new()
        }
        // Folding keeps the focus with no card; unfolding selects the column's first card.
        (Mode::Board, Some(Action::Fold)) => {
            let column = app.sel.column;
            let Some(name) = app.board.meta.columns.get(column).cloned() else {
                return Vec::new();
            };
            let folded = app.folds.entry(app.board.name.clone()).or_default();
            match folded.iter().position(|c| *c == name) {
                Some(at) => {
                    folded.remove(at);
                    app.sel.card = app.board.cards_in(column).first().map(|c| c.id);
                }
                None => {
                    folded.push(name);
                    app.sel.card = None;
                }
            }
            app.folds.retain(|_, f| !f.is_empty());
            vec![Effect::SaveState]
        }
        (Mode::Board, Some(a @ (Action::MoveLeft | Action::MoveRight))) => app
            .selected_card()
            .and_then(|c| {
                Some(Effect::Move(
                    c.id,
                    move_target(&app.board, c, a == Action::MoveRight)?,
                ))
            })
            .into_iter()
            .collect(),
        // Inside the selected section's box: one row, or `SCROLL_STEP` rows for a page.
        (
            Mode::Detail(_),
            Some(a @ (Action::Up | Action::Down | Action::ScrollUp | Action::ScrollDown)),
        ) => {
            if let Mode::Detail(d) = &mut app.mode
                && let Some(card) = app.board.card(d.card)
            {
                let down = matches!(a, Action::Down | Action::ScrollDown);
                let by = match a {
                    Action::Up | Action::Down => 1,
                    _ => usize::from(SCROLL_STEP),
                };
                let step = |at: usize, last: usize| match down {
                    true => (at + by).min(last),
                    false => at.saturating_sub(by),
                };
                match d.focus {
                    Section::Todo => {
                        d.todo = step(d.todo, todos(&card.body).len().saturating_sub(1))
                    }
                    Section::Sessions => {
                        d.session = step(d.session, d.sessions.len().saturating_sub(1))
                    }
                    // Newest first: down is the older note.
                    Section::Timeline => {
                        let last = card.notes.len().saturating_sub(2);
                        d.note = match down {
                            true => d.note.saturating_sub(by),
                            false => (d.note + by).min(last),
                        };
                    }
                    Section::Part(i) => {
                        let parts = body_parts(&card.body, &card.history);
                        let rows = parts.get(i).map_or(0, |p| p.text.lines().count());
                        let at = step(usize::from(d.scroll), rows.saturating_sub(1));
                        d.scroll = u16::try_from(at).unwrap_or(u16::MAX);
                    }
                }
            }
            Vec::new()
        }
        // The next or previous sidebar row, wrapping.
        (Mode::Detail(_), Some(a @ (Action::NextSection | Action::PrevSection))) => {
            if let Mode::Detail(d) = &mut app.mode
                && let Some(card) = app.board.card(d.card)
            {
                let rows = sections(card);
                let at = rows.iter().position(|&s| s == d.focus).unwrap_or(0);
                let to = match a {
                    Action::NextSection => (at + 1) % rows.len(),
                    _ => (at + rows.len() - 1) % rows.len(),
                };
                d.focus = rows[to];
                d.scroll = 0;
            }
            Vec::new()
        }
        // Only on the cursor's item of the selected todo list.
        (Mode::Detail(d), Some(Action::Toggle)) => {
            let card = app.board.card(d.card);
            let item = card.and_then(|c| todos(&c.body).into_iter().nth(d.todo));
            match item {
                Some(t) if d.focus == Section::Todo => {
                    vec![Effect::Toggle(d.card, d.todo, t.text)]
                }
                _ => Vec::new(),
            }
        }
        // Only on the selected session.
        (Mode::Detail(d), Some(Action::Open)) => match d.sessions.get(d.session) {
            Some(s) if d.focus == Section::Sessions => {
                app.status = Some("jumping...".into());
                vec![Effect::ResumePlace(d.card, s.place.clone())]
            }
            _ => Vec::new(),
        },
        (Mode::Detail(d), Some(Action::Add)) => {
            app.mode = Mode::TodoInput {
                card: d.card,
                buf: String::new(),
                back: Box::new(app.mode.clone()),
            };
            Vec::new()
        }
        // The menu starts on the card's column when the board has it, else on the first.
        (Mode::Detail(d), Some(Action::Move)) => {
            if let Some(card) = app.board.card(d.card) {
                app.mode = Mode::ColumnMenu {
                    purpose: MenuPurpose::Move(card.id),
                    sel: column_index(&app.board, card).unwrap_or(0),
                    back: Box::new(app.mode.clone()),
                };
            }
            Vec::new()
        }
        (Mode::Detail(d), Some(Action::Park)) => {
            if let Some(card) = app.board.card(d.card) {
                app.mode = Mode::ParkForm {
                    form: Box::new(ParkForm::open(card)),
                    back: Box::new(app.mode.clone()),
                };
            }
            Vec::new()
        }
        // One URL opens at once, several give a pick list.
        (Mode::Detail(d), Some(Action::OpenUrl)) => {
            let Some(card) = app.board.card(d.card) else {
                return Vec::new();
            };
            let mut urls = card_urls(card);
            match urls.len() {
                0 => {
                    app.mode = Mode::Message {
                        text: "no URL in this card".into(),
                        back: Box::new(app.mode.clone()),
                    };
                    Vec::new()
                }
                1 => vec![Effect::OpenUrl(urls.remove(0))],
                _ => {
                    app.mode = Mode::UrlPick {
                        card: card.id,
                        urls,
                        sel: 0,
                        back: Box::new(app.mode.clone()),
                    };
                    Vec::new()
                }
            }
        }
        (Mode::Detail(d), Some(Action::CopyId)) => vec![Effect::Copy(d.card.to_string())],
        // On the note shown; no note, nothing to act on.
        (Mode::Detail(d), Some(a @ (Action::CopyNote | Action::Promote))) => {
            let Some(card) = app.board.card(d.card) else {
                return Vec::new();
            };
            match d.shown(card).map(|i| &card.notes[i]) {
                Some(n) if a == Action::CopyNote => vec![Effect::Copy(note_text(n))],
                Some(n) => vec![Effect::Park(card.id, Draft::of(n))],
                None => {
                    app.mode = Mode::Message {
                        text: "no note yet".into(),
                        back: Box::new(app.mode.clone()),
                    };
                    Vec::new()
                }
            }
        }
        (Mode::Detail(_), Some(Action::Quit)) => {
            app.mode = Mode::Board;
            Vec::new()
        }
        // Board targets the jump note, Detail the note shown, each against the card's linked
        // session; no card, no resume.
        // The selected session in the Sessions box.
        (Mode::Detail(d), Some(Action::Resume))
            if d.focus == Section::Sessions && !d.sessions.is_empty() =>
        {
            let s = &d.sessions[d.session.min(d.sessions.len() - 1)];
            let effect = Effect::ResumePlace(d.card, s.place.clone());
            app.status = Some("jumping...".into());
            vec![effect]
        }
        (Mode::Board | Mode::Detail(_), Some(Action::Resume)) => {
            let target = match &app.mode {
                Mode::Detail(d) => app.board.card(d.card).map(|c| (c.id, d.pick(c))),
                _ => app
                    .selected_card()
                    .map(|c| (c.id, Pick::Latest(c.jump_note()))),
            };
            let Some((card, pick)) = target else {
                return Vec::new();
            };
            app.status = Some("jumping...".into());
            vec![Effect::Resume(card, pick)]
        }
        // A text field, as the title.
        (Mode::TodoInput { card, buf, back }, a) => match a {
            Some(Action::Confirm) if !buf.trim().is_empty() => {
                let effect = Effect::AddTodo(*card, buf.trim().to_string());
                app.mode = (**back).clone();
                vec![effect]
            }
            Some(Action::Cancel) => {
                app.mode = (**back).clone();
                Vec::new()
            }
            _ => {
                if let (None, Mode::TodoInput { buf, .. }) = (a, &mut app.mode) {
                    type_into(buf, press);
                }
                Vec::new()
            }
        },
        // Three text fields; enter with all of them blank does nothing.
        (Mode::ParkForm { form, back }, a) => match a {
            Some(Action::Confirm) if form.parts.iter().any(|p| !p.trim().is_empty()) => {
                let effect = Effect::Park(form.card, form.draft());
                app.mode = (**back).clone();
                vec![effect]
            }
            Some(Action::Cancel) => {
                app.mode = (**back).clone();
                Vec::new()
            }
            _ => {
                if let Mode::ParkForm { form, .. } = &mut app.mode {
                    match a {
                        Some(Action::NextSection) => form.field = (form.field + 1) % 3,
                        None => type_into(&mut form.parts[form.field], press),
                        _ => {}
                    }
                }
                Vec::new()
            }
        },
        (Mode::UrlPick { .. }, Some(a @ (Action::Up | Action::Down))) => {
            if let Mode::UrlPick { urls, sel, .. } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(urls.len().saturating_sub(1)),
                };
            }
            Vec::new()
        }
        (
            Mode::UrlPick {
                urls, sel, back, ..
            },
            Some(a @ (Action::Confirm | Action::Cancel)),
        ) => {
            let effects = match a {
                Action::Confirm => urls
                    .get(*sel)
                    .cloned()
                    .map(Effect::OpenUrl)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        (Mode::Board, Some(Action::Edit)) => app.sel.card.map(Effect::Edit).into_iter().collect(),
        (Mode::Detail(d), Some(Action::Edit)) => vec![Effect::Edit(d.card)],
        (Mode::Board | Mode::Detail(_), Some(Action::Delete)) => {
            let card = match &app.mode {
                Mode::Detail(d) => Some(d.card),
                _ => app.sel.card,
            };
            if let Some(card) = card {
                app.mode = Mode::DeleteConfirm {
                    card,
                    back: Box::new(app.mode.clone()),
                };
            }
            Vec::new()
        }
        // Only `confirm` and `cancel` act here.
        (Mode::DeleteConfirm { card, back }, Some(a @ (Action::Confirm | Action::Cancel))) => {
            let effects = match a {
                Action::Confirm => vec![Effect::Trash(*card)],
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        (Mode::Board, Some(Action::Trash)) => {
            app.mode = Mode::Trash { sel: 0 };
            vec![Effect::LoadTrash]
        }
        (Mode::Trash { .. }, Some(a @ (Action::Up | Action::Down))) => {
            let last = app.trash.len().saturating_sub(1);
            if let Mode::Trash { sel } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        // The menu starts on the card's column when the board has it, else on the first.
        (&Mode::Trash { sel }, Some(Action::Confirm)) => {
            if let Some(card) = app.trash.get(sel) {
                app.mode = Mode::ColumnMenu {
                    purpose: MenuPurpose::Restore(card.id),
                    sel: column_index(&app.board, card).unwrap_or(0),
                    back: Box::new(app.mode.clone()),
                };
            }
            Vec::new()
        }
        (Mode::Trash { .. }, Some(Action::Quit)) => {
            app.mode = Mode::Board;
            Vec::new()
        }
        (Mode::ColumnMenu { .. }, Some(a @ (Action::Up | Action::Down))) => {
            let last = app.board.meta.columns.len().saturating_sub(1);
            if let Mode::ColumnMenu { sel, .. } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        (Mode::ColumnMenu { purpose, sel, back }, Some(a @ (Action::Confirm | Action::Cancel))) => {
            let column = app.board.meta.columns.get(*sel).cloned();
            let current = app
                .menu_card(purpose)
                .and_then(|c| column_index(&app.board, c));
            let effects = match (a, purpose, column) {
                (Action::Confirm, MenuPurpose::Restore(id), Some(c)) => {
                    vec![Effect::Restore(*id, c)]
                }
                (Action::Confirm, MenuPurpose::Stray(id), Some(c)) => vec![Effect::Move(*id, c)],
                (Action::Confirm, MenuPurpose::Move(id), Some(c)) if current != Some(*sel) => {
                    vec![Effect::Move(*id, c)]
                }
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        // The first up or down selects a row; confirm acts only on a selected one.
        (Mode::ResumeMenu { .. }, Some(a @ (Action::Up | Action::Down))) => {
            if let Mode::ResumeMenu { sel, .. } = &mut app.mode {
                *sel = Some(match (a, *sel) {
                    (_, None) => 0,
                    (Action::Up, Some(i)) => i.saturating_sub(1),
                    (_, Some(i)) => (i + 1).min(RESUME_MENU.len() - 1),
                });
            }
            Vec::new()
        }
        (
            Mode::ResumeMenu {
                card,
                place,
                sel,
                back,
            },
            Some(a @ (Action::Confirm | Action::Cancel)),
        ) => {
            let effects = match (a, sel) {
                (Action::Confirm, None) => return Vec::new(),
                (Action::Confirm, Some(i)) => {
                    app.status = Some("resuming...".into());
                    vec![Effect::ResumeIn(*card, place.clone(), RESUME_MENU[*i].0)]
                }
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        (Mode::SessionMenu { .. }, Some(a @ (Action::Up | Action::Down))) => {
            if let Mode::SessionMenu { sessions, sel, .. } = &mut app.mode {
                let last = sessions.len().saturating_sub(1);
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        (
            Mode::SessionMenu {
                card,
                sessions,
                sel,
                back,
            },
            Some(a @ (Action::Confirm | Action::Cancel)),
        ) => {
            let effects = match (a, sessions.get(*sel)) {
                (Action::Confirm, Some(s)) => {
                    app.status = Some("jumping...".into());
                    vec![Effect::ResumePlace(*card, s.place.clone())]
                }
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        // Only a view's keys include help.
        (_, Some(Action::Help)) => {
            app.mode = Mode::Help {
                back: Box::new(app.mode.clone()),
            };
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// The Message of a resume that neither jumped nor reached the menu, one item per line;
/// `None` for any other outcome.
pub fn resume_message(outcome: &Outcome) -> Option<String> {
    let (first, cwd) = match outcome {
        Outcome::NotJumped(status, cwd) => {
            let first = match status {
                PaneStatus::Closed => "pane closed".to_string(),
                PaneStatus::OutsideHerdr => "not in herdr".into(),
                PaneStatus::NoPane => "no pane recorded".into(),
                PaneStatus::NotResponding => "herdr not responding".into(),
                PaneStatus::HerdrError(m) => format!("herdr: {m}"),
                PaneStatus::Live(_) | PaneStatus::Moved(_) => return None,
            };
            (first, cwd)
        }
        Outcome::FocusFailed(pane, cwd) => (format!("focus failed: {pane}"), cwd),
        Outcome::NoSession(cwd) => ("no session to resume".into(), cwd),
        Outcome::ResumeOff(_, cwd) => ("session not running".into(), cwd),
        Outcome::FolderGone(cwd) => return Some(format!("folder {} is gone", cwd.display())),
        Outcome::NoNote => return Some("no note yet".into()),
        _ => return None,
    };
    let mut lines = vec![first];
    lines.extend(cwd.iter().map(|p| p.display().to_string()));
    if let Outcome::ResumeOff(config, _) = outcome {
        lines.push("to resume it, set claude_resume = true at the top of".into());
        lines.push(config.display().to_string());
    }
    Some(lines.join("\n"))
}

/// The `http://` and `https://` URLs of the card's title, body and notes, in file order, each
/// once; a URL ends at white space, a quote or a bracket, without trailing punctuation.
pub fn card_urls(card: &Card) -> Vec<String> {
    let notes = card.notes.iter().flat_map(|n| {
        [&n.doing, &n.next, &n.watch_out]
            .into_iter()
            .map(String::as_str)
            .chain(n.extra.iter().map(String::as_str))
    });
    let mut urls: Vec<String> = Vec::new();
    for text in [card.title.as_str(), &card.body].into_iter().chain(notes) {
        let mut rest = text;
        while let Some(at) = ["http://", "https://"]
            .iter()
            .filter_map(|p| rest.find(p))
            .min()
        {
            let run = &rest[at..];
            let end = run
                .find(|c: char| c.is_whitespace() || "<>\"'`()[]{}".contains(c))
                .unwrap_or(run.len());
            let url = run[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            let host = url.split_once("://").map_or("", |(_, h)| h);
            if !host.is_empty() && !urls.iter().any(|u| u == url) {
                urls.push(url.to_string());
            }
            rest = &run[end.max(1)..];
        }
    }
    urls
}

/// A note as `Doing: ..`, `Next: ..` and `Watch out: ..` lines; empty parts are left out and a
/// part keeps its lines.
pub fn note_text(note: &Note) -> String {
    let parts = [
        ("Doing", &note.doing),
        ("Next", &note.next),
        ("Watch out", &note.watch_out),
    ];
    let kept = parts.iter().filter(|(_, p)| !p.trim().is_empty());
    kept.map(|(label, p)| format!("{label}: {p}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A text field's typing: a character or space without ctrl or alt, or backspace.
fn type_into(buf: &mut String, press: Option<KeyPress>) {
    match press.map(|p| (p.key, p.ctrl || p.alt)) {
        Some((Key::Backspace, _)) => {
            buf.pop();
        }
        Some((Key::Char(c), false)) => buf.push(c),
        Some((Key::Space, false)) => buf.push(' '),
        _ => {}
    }
}

/// The one crossterm conversion point; release events give `None`.
pub fn key_press(event: &KeyEvent) -> Option<KeyPress> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    let key = match event.code {
        KeyCode::Char(' ') => Key::Space,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::F(n @ 1..=12) => Key::F(n),
        _ => return None,
    };
    let m = event.modifiers;
    Some(KeyPress {
        key,
        ctrl: m.contains(KeyModifiers::CONTROL),
        alt: m.contains(KeyModifiers::ALT),
        // crossterm reports Shift+Tab as BackTab with SHIFT set; the SHIFT is part of the key.
        shift: m.contains(KeyModifiers::SHIFT) && key != Key::BackTab,
    })
}

/// The number of rows of a menu whose rows 1 to 9 are numbered; `None` for any other mode.
pub fn numbered_rows(app: &App) -> Option<usize> {
    match &app.mode {
        Mode::BoardPick { .. } => Some(app.boards.len()),
        Mode::ColumnMenu { .. } => Some(app.board.meta.columns.len()),
        Mode::ResumeMenu { .. } => Some(RESUME_MENU.len()),
        Mode::UrlPick { urls, .. } => Some(urls.len()),
        Mode::SessionMenu { sessions, .. } => Some(sessions.len()),
        _ => None,
    }
}

/// `1` to `9` in a numbered menu selects that row when it exists; true when it did.
fn pick_number(app: &mut App, press: Option<KeyPress>) -> bool {
    let Some(KeyPress {
        key: Key::Char(c @ '1'..='9'),
        ctrl: false,
        alt: false,
        ..
    }) = press
    else {
        return false;
    };
    let row = c as usize - '1' as usize;
    if numbered_rows(app).is_none_or(|n| row >= n) {
        return false;
    }
    match &mut app.mode {
        Mode::BoardPick { sel }
        | Mode::ColumnMenu { sel, .. }
        | Mode::UrlPick { sel, .. }
        | Mode::SessionMenu { sel, .. } => {
            *sel = row;
        }
        Mode::ResumeMenu { sel, .. } => *sel = Some(row),
        _ => return false,
    }
    true
}

/// The `1. ` before menu row `i` (0-based); three spaces from row 10 on.
pub fn row_number(i: usize) -> String {
    match i {
        0..=8 => format!("{}. ", i + 1),
        _ => "   ".to_string(),
    }
}

/// Help, Message and ConfigError take any key, so they have no context. The delete
/// confirmation, the resume menu and the URL pick list use the picker's keys.
pub fn context(mode: &Mode) -> Option<KeyContext> {
    match mode {
        Mode::Board => Some(KeyContext::Board),
        Mode::Detail(_) => Some(KeyContext::Detail),
        Mode::TemplatePick { .. }
        | Mode::BoardPick { .. }
        | Mode::DeleteConfirm { .. }
        | Mode::ColumnMenu { .. }
        | Mode::ResumeMenu { .. }
        | Mode::SessionMenu { .. }
        | Mode::UrlPick { .. } => Some(KeyContext::Picker),
        Mode::TitleInput { .. } | Mode::ColumnName { .. } | Mode::TodoInput { .. } => {
            Some(KeyContext::TitleInput)
        }
        Mode::ParkForm { .. } => Some(KeyContext::ParkForm),
        Mode::Trash { .. } => Some(KeyContext::Trash),
        Mode::Columns { .. } => Some(KeyContext::Columns),
        Mode::Message { .. } | Mode::Help { .. } | Mode::ConfigError(_) => None,
    }
}
