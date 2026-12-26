//! `TuiFixture` and card writers for the TUI tests.

use super::env::core_env;
use super::spawn::Scenario;
use brain_swap::adapters::runner::{Clipboard, FakeRunner, Opener, Runner};
use brain_swap::core::board::load;
use brain_swap::core::env::Env;
use brain_swap::core::keys::{Key, KeyMap, parse_binding};
use brain_swap::core::model::Board;
use brain_swap::core::model::CardId;
use brain_swap::core::time::Stamp;
use brain_swap::tui::app::{App, Detail, Effect, Input, Mode, update};
use brain_swap::tui::editor::{Launcher, ProcessLauncher};
use brain_swap::tui::runtime::{Clock, Events, Parts, Runtime, TerminalGuard};
use brain_swap::tui::view_frame::draw;
use brain_swap::tui::{Prepared, TuiStart, prepare};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::rc::Rc;
use std::time::Duration;

pub const NOW: &str = "2026-10-08T11:52:00+03:00";

pub struct TuiFixture {
    _tmp: tempfile::TempDir,
    pub home: PathBuf,
    pub board_dir: PathBuf,
    pub env: Env,
}

impl TuiFixture {
    /// A temp home, `tests/fixtures/boards/<fixture>/` as board `work`, the default config written.
    pub fn new(fixture: Option<&str>) -> TuiFixture {
        let fx = TuiFixture::without_config(fixture);
        brain_swap::core::config::load(&fx.env).unwrap();
        fx
    }

    /// Like `new`, but no config file exists (first run).
    pub fn without_config(fixture: Option<&str>) -> TuiFixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let board_dir = home.join(".local/share/brain-swap/work");
        fs::create_dir_all(&home).unwrap();
        if let Some(f) = fixture {
            fs::create_dir_all(&board_dir).unwrap();
            let from = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/boards")
                .join(f);
            for e in fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                fs::copy(e.path(), board_dir.join(e.file_name())).unwrap();
            }
        }
        let env = core_env(&home, NOW);
        TuiFixture {
            _tmp: tmp,
            home,
            board_dir,
            env,
        }
    }

    pub fn board(&self) -> Board {
        load("work", &self.board_dir, &self.env).unwrap()
    }

    pub fn app(&self) -> App {
        App::new(
            self.board(),
            KeyMap::defaults(),
            self.env.now.clone(),
            self.home.clone(),
        )
    }

    /// The app `tui::prepare` starts from the config file, on the default board.
    pub fn prepared_app(&self) -> App {
        let mut env = self.env.clone();
        let start = TuiStart {
            config: brain_swap::core::config::load(&env),
            board: None,
        };
        prepare(&mut env, start).unwrap().app
    }

    /// A runtime over `tui::prepare` of the default board on a `TestBackend`, with fakes and a
    /// launcher that fails the test when called.
    pub fn runtime(
        &self,
        width: u16,
        height: u16,
    ) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
        let mut env = self.env.clone();
        let start = TuiStart {
            config: brain_swap::core::config::load(&env),
            board: None,
        };
        let prepared = prepare(&mut env, start).unwrap();
        fake_runtime(&env, prepared, width, height)
    }

    /// Writes `editor` as the config's `editor` value and re-prepares: an 80x24 runtime with
    /// `ProcessLauncher` and a `FakeGuard`.
    pub fn set_editor(&self, editor: &str) -> Runtime<TestBackend> {
        let path = self.env.config_file();
        let text = fs::read_to_string(&path).unwrap();
        let line = text.lines().find(|l| l.starts_with("editor =")).unwrap();
        fs::write(&path, text.replace(line, &format!("editor = {editor:?}"))).unwrap();
        let mut env = self.env.clone();
        let start = TuiStart {
            config: brain_swap::core::config::load(&env),
            board: None,
        };
        let prepared = prepare(&mut env, start).unwrap();
        let guard = FakeGuard::default();
        let launcher = Box::new(ProcessLauncher);
        fake_runtime_with(&env, prepared, 80, 24, launcher, guard, no_runner()).0
    }
}

/// Card detail of card `id` of the fixture's board, as it opens.
pub fn detail(fx: &TuiFixture, id: &str) -> Mode {
    let board = fx.board();
    Mode::Detail(Detail::open(
        board.card(CardId::parse(id).unwrap()).unwrap(),
    ))
}

/// Replaces `from` with `to` in the fixture's config file.
pub fn edit_config(fx: &TuiFixture, from: &str, to: &str) {
    let path = fx.env.config_file();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(&path, text.replacen(from, to, 1)).unwrap();
}

/// Writes `<dir>/scripted_editor.sh`: each step a shell line (`@BS@` the brain-swap binary),
/// then `cat <edited> > "$1"` and `exit <code>`; returns the config `editor` value running it
/// under `env -i` with exactly the scenario's variables.
pub fn scripted_editor(
    scenario: &Scenario,
    dir: &Path,
    steps: &[&str],
    edited: &Path,
    code: i32,
) -> String {
    let script = dir.join("scripted_editor.sh");
    let mut text = steps
        .join("\n")
        .replace("@BS@", env!("CARGO_BIN_EXE_brain-swap"));
    text += &format!("\ncat {} > \"$1\"\nexit {code}\n", edited.display());
    fs::write(&script, text).unwrap();
    let vars: Vec<String> = scenario
        .vars()
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    format!(
        "/usr/bin/env -i {} /bin/sh {}",
        vars.join(" "),
        script.display()
    )
}

/// A `FakeRunner` without answers: any herdr call fails the test.
pub fn no_runner() -> Box<dyn Runner> {
    Box::new(FakeRunner::new())
}

/// A runtime over `prepared` with a `FakeGuard`, an empty `FakeEvents` and a `FakeClock` at `env.now`.
pub fn fake_runtime(
    env: &Env,
    prepared: Prepared,
    width: u16,
    height: u16,
) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
    let guard = FakeGuard::default();
    let launcher = Box::new(NoLauncher);
    fake_runtime_with(env, prepared, width, height, launcher, guard, no_runner())
}

/// Like `fake_runtime`, with `launcher` as the editor launcher, `guard` as the guard and
/// `runner` as the herdr runner.
pub fn fake_runtime_with(
    env: &Env,
    prepared: Prepared,
    width: u16,
    height: u16,
    launcher: Box<dyn Launcher>,
    guard: FakeGuard,
    runner: Box<dyn Runner>,
) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
    let desk = Desk {
        opener: FakeOpener::default(),
        clipboard: FakeClipboard::default(),
    };
    fake_runtime_desk(env, prepared, width, height, launcher, guard, runner, desk)
}

/// The URL opener and the clipboard a fake runtime gets.
pub struct Desk {
    pub opener: FakeOpener,
    pub clipboard: FakeClipboard,
}

/// Like `fake_runtime_with`, with `desk` as the URL opener and the clipboard.
#[allow(clippy::too_many_arguments)]
pub fn fake_runtime_desk(
    env: &Env,
    prepared: Prepared,
    width: u16,
    height: u16,
    launcher: Box<dyn Launcher>,
    guard: FakeGuard,
    runner: Box<dyn Runner>,
    desk: Desk,
) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
    let clock = FakeClock(Rc::new(RefCell::new(env.now.clone())));
    let events = FakeEvents {
        queue: Rc::default(),
        timeouts: Rc::default(),
        clock: clock.clone(),
    };
    let parts = Parts {
        guard: Box::new(guard.clone()),
        events: Box::new(events.clone()),
        clock: Box::new(clock),
        launcher,
        runner,
        opener: Box::new(desk.opener),
        clipboard: Box::new(desk.clipboard),
    };
    let terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    (
        Runtime::new(env.clone(), prepared, terminal, parts),
        guard,
        events,
    )
}

/// A shared log of `enter` and `leave`.
#[derive(Clone, Default)]
pub struct FakeGuard(pub Rc<RefCell<Vec<&'static str>>>);

impl TerminalGuard for FakeGuard {
    fn enter(&mut self) -> io::Result<()> {
        self.0.borrow_mut().push("enter");
        Ok(())
    }
    fn leave(&mut self) -> io::Result<()> {
        self.0.borrow_mut().push("leave");
        Ok(())
    }
}

/// Fails the test when an editor is launched.
pub struct NoLauncher;

impl Launcher for NoLauncher {
    fn launch(&mut self, argv: &[String]) -> io::Result<ExitStatus> {
        panic!("unexpected editor launch: {argv:?}")
    }
}

/// One launch: the argv and the copy's bytes at that moment.
pub type Launch = (Vec<String>, Vec<u8>);

/// Records each argv with the copy's bytes at launch, runs `on_launch` on the copy (the last
/// argument), then exits with `code`, or fails to launch when `code` is `None`.
#[derive(Clone)]
pub struct FakeLauncher {
    pub calls: Rc<RefCell<Vec<Launch>>>,
    pub on_launch: Rc<dyn Fn(&Path)>,
    pub code: Option<i32>,
}

impl FakeLauncher {
    pub fn new(code: Option<i32>, on_launch: impl Fn(&Path) + 'static) -> FakeLauncher {
        FakeLauncher {
            calls: Rc::default(),
            on_launch: Rc::new(on_launch),
            code,
        }
    }
}

impl Launcher for FakeLauncher {
    fn launch(&mut self, argv: &[String]) -> io::Result<ExitStatus> {
        let copy = Path::new(argv.last().expect("argv without a copy path"));
        let bytes = fs::read(copy).unwrap();
        self.calls.borrow_mut().push((argv.to_vec(), bytes));
        (self.on_launch)(copy);
        match self.code {
            Some(c) => Ok(ExitStatus::from_raw(c << 8)),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

/// Records each URL opened.
#[derive(Clone, Default)]
pub struct FakeOpener(pub Rc<RefCell<Vec<String>>>);

impl Opener for FakeOpener {
    fn open(&self, url: &str) -> io::Result<()> {
        self.0.borrow_mut().push(url.to_string());
        Ok(())
    }
}

/// Records each text copied; `missing` stands for no clipboard tool installed.
#[derive(Clone, Default)]
pub struct FakeClipboard {
    pub copied: Rc<RefCell<Vec<String>>>,
    pub missing: bool,
}

impl Clipboard for FakeClipboard {
    fn copy(&self, text: &str) -> bool {
        if !self.missing {
            self.copied.borrow_mut().push(text.to_string());
        }
        !self.missing
    }
}

#[derive(Clone)]
pub struct FakeClock(pub Rc<RefCell<Stamp>>);

impl Clock for FakeClock {
    fn now(&self) -> Stamp {
        self.0.borrow().clone()
    }
}

/// One scripted answer of `FakeEvents::poll`.
pub enum Ev {
    Key(&'static str),
    Paste(&'static str),
    Timeout,
    Error,
    Panic,
}

/// Answers `poll` from `queue`, records each timeout; a `Timeout` advances the clock by it.
#[derive(Clone)]
pub struct FakeEvents {
    pub queue: Rc<RefCell<VecDeque<Ev>>>,
    pub timeouts: Rc<RefCell<Vec<Duration>>>,
    pub clock: FakeClock,
}

impl FakeEvents {
    pub fn push(&self, events: impl IntoIterator<Item = Ev>) {
        self.queue.borrow_mut().extend(events);
    }
}

impl Events for FakeEvents {
    fn poll(&mut self, timeout: Duration) -> io::Result<Option<Input>> {
        self.timeouts.borrow_mut().push(timeout);
        match self
            .queue
            .borrow_mut()
            .pop_front()
            .expect("FakeEvents exhausted")
        {
            Ev::Key(k) => Ok(Some(Input::Key(key(k)))),
            Ev::Paste(text) => Ok(Some(Input::Paste(text.into()))),
            Ev::Timeout => {
                let mut now = self.clock.0.borrow_mut();
                *now = now.checked_add(timeout).unwrap();
                Ok(None)
            }
            Ev::Error => Err(io::Error::other("fake event error")),
            Ev::Panic => panic!("fake event panic"),
        }
    }
}

/// A canonical card `card <id>` with one note per `(stamp, next)`.
pub fn write_card(dir: &Path, id: &str, column: &str, created: &str, notes: &[(&str, &str)]) {
    let mut text = format!(
        "---\ncolumn: {column}\ntemplate: Feature\ncreated: {created}\n---\n# card {id}\n\n## Timeline\n"
    );
    for (at, next) in notes {
        text += &format!(
            "\n### {at}\n- Doing: doing {id}\n- Next: {next}\n- Watch out: nothing\n<!-- where: cwd=/w -->\n"
        );
    }
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(format!("{id}.md")), text).unwrap();
}

/// The press event crossterm reports for a key binding; an upper-case `Char` carries SHIFT.
pub fn key(spec: &str) -> KeyEvent {
    let b = parse_binding(spec).unwrap();
    let code = match b.key {
        Key::Char(c) => KeyCode::Char(c),
        Key::Space => KeyCode::Char(' '),
        Key::Enter => KeyCode::Enter,
        Key::Esc => KeyCode::Esc,
        Key::Tab => KeyCode::Tab,
        Key::BackTab => KeyCode::BackTab,
        Key::Backspace => KeyCode::Backspace,
        Key::Delete => KeyCode::Delete,
        Key::Up => KeyCode::Up,
        Key::Down => KeyCode::Down,
        Key::Left => KeyCode::Left,
        Key::Right => KeyCode::Right,
        Key::Home => KeyCode::Home,
        Key::End => KeyCode::End,
        Key::PageUp => KeyCode::PageUp,
        Key::PageDown => KeyCode::PageDown,
        Key::F(n) => KeyCode::F(n),
    };
    let mut m = KeyModifiers::NONE;
    for (on, flag) in [
        (b.ctrl, KeyModifiers::CONTROL),
        (b.alt, KeyModifiers::ALT),
        (
            b.shift || matches!(b.key, Key::Char(c) if c.is_uppercase()),
            KeyModifiers::SHIFT,
        ),
    ] {
        if on {
            m |= flag;
        }
    }
    KeyEvent::new(code, m)
}

/// All effects of the presses, in order.
pub fn press(app: &mut App, keys: &[&str]) -> Vec<Effect> {
    keys.iter()
        .flat_map(|k| update(app, Input::Key(key(k))))
        .collect()
}

/// One `TestBackend` frame of `view_frame::draw`.
pub fn render(app: &App, width: u16, height: u16) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    t.draw(|f| draw(f, app)).unwrap();
    t.backend().buffer().clone()
}

/// The buffer's rows, trailing blanks trimmed.
pub fn rows(buf: &Buffer) -> Vec<String> {
    let w = buf.area.width as usize;
    let cells: Vec<&str> = buf.content.iter().map(|c| c.symbol()).collect();
    cells
        .chunks(w)
        .map(|r| r.concat().trim_end().to_string())
        .collect()
}

/// The inside of the bordered box a menu, prompt, message or help opens in; `None` without one.
pub fn modal_area(buf: &Buffer) -> Option<Rect> {
    let at = |x: u16, y: u16| buf[(x, y)].symbol();
    let (w, h) = (buf.area.width, buf.area.height);
    let (x0, y0) = (0..h).find_map(|y| (0..w).find(|&x| at(x, y) == "┌").map(|x| (x, y)))?;
    let x1 = (x0 + 1..w).find(|&x| at(x, y0) == "┐")?;
    let y1 = (y0 + 1..h).find(|&y| at(x0, y) == "└")?;
    Some(Rect::new(x0 + 1, y0 + 1, x1 - x0 - 1, y1 - y0 - 1))
}

/// The rows inside the box, trailing blanks trimmed; empty without one.
pub fn modal(buf: &Buffer) -> Vec<String> {
    let Some(r) = modal_area(buf) else {
        return Vec::new();
    };
    (r.top()..r.bottom())
        .map(|y| {
            let row: String = (r.left()..r.right())
                .map(|x| buf[(x, y)].symbol())
                .collect();
            row.trim_end().to_string()
        })
        .collect()
}

/// Every cell of the box has fg and bg `Color::Reset`, whatever the view behind it shows.
pub fn assert_modal_no_colour(buf: &Buffer) {
    let a = modal_area(buf).expect("a box");
    for y in a.y..a.y + a.height {
        for x in a.x..a.x + a.width {
            let c = &buf[(x, y)];
            assert_eq!((c.fg, c.bg), (Color::Reset, Color::Reset), "cell {x},{y}");
        }
    }
}

/// The box, when the screen has one, has no colour; the board behind it may.
pub fn assert_box_no_colour(buf: &Buffer) {
    if modal_area(buf).is_some() {
        assert_modal_no_colour(buf);
    }
}

/// Every cell of row `y` has fg and bg `Color::Reset`.
pub fn assert_row_no_colour(buf: &Buffer, y: u16) {
    for x in 0..buf.area.width {
        let c = &buf[(x, y)];
        assert_eq!((c.fg, c.bg), (Color::Reset, Color::Reset), "cell {x},{y}");
    }
}

/// Every cell has fg and bg `Color::Reset`; every TUI snapshot test calls it.
pub fn assert_no_colour(buf: &Buffer) {
    for (i, c) in buf.content.iter().enumerate() {
        assert_eq!((c.fg, c.bg), (Color::Reset, Color::Reset), "cell {i}");
    }
}
