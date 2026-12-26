//! Card detail's session markers: one herdr probe when detail opens, `live` or `dead` per note.

mod common;

use brain_swap::adapters::herdr::{BUDGET, CALL_TIMEOUT};
use brain_swap::adapters::runner::{Answer, FakeRunner, RunResult, Runner};
use brain_swap::core::config::load;
use brain_swap::core::env::Env;
use brain_swap::core::model::CardId;
use brain_swap::tui::Prepared;
use brain_swap::tui::app::{Input, Selection};
use brain_swap::tui::runtime::Runtime;
use common::tui::{
    Desk, FakeGuard, NoLauncher, TuiFixture, fake_runtime_desk, key, no_runner, rows,
};
use ratatui::backend::TestBackend;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use std::time::Duration;

const LIVE: &str = "55583127-a22a-49bc-a803-e777c377a595";
const DEAD: &str = "11111111-1111-4111-8111-111111111111";
const WS_LIST: &str = include_str!("fixtures/herdr/workspace_list.json");
const PANES_W4V: &str = include_str!("fixtures/herdr/pane_list_w4V.json");
const PANES_W7Q: &str = include_str!("fixtures/herdr/pane_list_w7Q.json");
const PROBE: [&str; 3] = [
    "workspace list",
    "pane list --workspace w4V",
    "pane list --workspace w7Q",
];
const W15: CardId = CardId {
    letter: 'W',
    number: 15,
};

/// `work_example` plus W-15 in Doing: a note of the dead session, a note without a session,
/// then a note of the live one (`w7Q:p2` runs it).
fn fixture() -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    let note = |at: &str, place: &str| {
        format!("\n### 2026-10-08T{at}+03:00\n- Doing: d\n- Next: n\n- Watch out: w\n{place}\n")
    };
    let place = |s: &str| format!("<!-- where: cwd=/w pane=w4V:p8 session={s} -->");
    let text = format!(
        "---\ncolumn: Doing\n---\n# two sessions\n\n## Timeline\n{}{}{}",
        note("09:00:00", &place(DEAD)),
        note("09:30:00", "<!-- where: cwd=/w -->"),
        note("10:00:00", &place(LIVE)),
    );
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
    fx
}

fn in_herdr(fx: &TuiFixture) -> Env {
    let mut env = fx.env.clone();
    env.herdr_env = Some("1".into());
    env
}

fn probe() -> FakeRunner {
    FakeRunner::new()
        .on("workspace list", Answer::ok(WS_LIST))
        .on("pane list --workspace w4V", Answer::ok(PANES_W4V))
        .on("pane list --workspace w7Q", Answer::ok(PANES_W7Q))
}

/// Logs each call into a shared list, then answers as `fake`.
struct Shared {
    fake: FakeRunner,
    calls: Rc<RefCell<Vec<(String, Duration)>>>,
}

impl Runner for Shared {
    fn run(&self, args: &[&str], timeout: Duration) -> RunResult {
        self.calls.borrow_mut().push((args.join(" "), timeout));
        self.fake.run(args, timeout)
    }
}

type Calls = Rc<RefCell<Vec<(String, Duration)>>>;

/// A runtime with W-15 selected, `env` and `runner`, at 80x40 so the whole card shows.
fn runtime(fx: &TuiFixture, env: &Env, runner: Box<dyn Runner>) -> Runtime<TestBackend> {
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(W15),
    };
    let prepared = Prepared {
        app,
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    let desk = Desk {
        opener: Default::default(),
        clipboard: Default::default(),
    };
    let (launcher, guard) = (Box::new(NoLauncher), FakeGuard::default());
    fake_runtime_desk(env, prepared, 80, 40, launcher, guard, runner, desk).0
}

fn shared(fake: FakeRunner) -> (Box<dyn Runner>, Calls) {
    let calls = Calls::default();
    let runner = Shared {
        fake,
        calls: calls.clone(),
    };
    (Box::new(runner), calls)
}

fn keys(rt: &mut Runtime<TestBackend>, keys: &[&str]) {
    for k in keys {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
}

/// The drawn frame's rows.
fn frame(rt: &mut Runtime<TestBackend>) -> Vec<String> {
    rt.draw().unwrap();
    rows(rt.terminal.backend().buffer())
}

/// The `note n/N` rows of the drawn frame, from the box border on.
fn note_rows(rt: &mut Runtime<TestBackend>) -> Vec<String> {
    frame(rt)
        .into_iter()
        .filter_map(|r| {
            let at = r.find("note ")?;
            r[at..]
                .contains("/3, ")
                .then(|| r[at..].trim_end_matches(['│', ' ']).to_string())
        })
        .collect()
}

#[test]
fn each_note_with_a_session_shows_live_or_dead() {
    let fx = fixture();
    let (runner, calls) = shared(probe());
    let mut rt = runtime(&fx, &in_herdr(&fx), runner);
    keys(&mut rt, &["o"]);
    let top = frame(&mut rt)[1].clone();
    assert!(
        top.contains("╭ Latest note  3/3 · 1 h ago · live "),
        "{top}"
    );
    keys(&mut rt, &["tab", "tab"]);
    assert_eq!(
        note_rows(&mut rt),
        [
            "note 2/3, 2026-10-08T09:30:00+03:00, 2 h ago",
            "note 1/3, 2026-10-08T09:00:00+03:00, 2 h ago, dead",
        ]
    );
    let calls: Vec<String> = calls.borrow().iter().map(|c| c.0.clone()).collect();
    assert_eq!(calls, PROBE);
}

#[test]
fn one_probe_per_opening_of_detail() {
    let fx = fixture();
    let (runner, calls) = shared(probe());
    let mut rt = runtime(&fx, &in_herdr(&fx), runner);
    keys(&mut rt, &["o", "tab", "j", "?", "x", "ctrl+d"]);
    assert_eq!(calls.borrow().len(), 3);
    keys(&mut rt, &["q", "enter"]);
    assert_eq!(calls.borrow().len(), 6);
}

#[test]
fn the_probe_shares_one_budget() {
    let fx = fixture();
    let slow = probe()
        .on(
            "workspace list",
            Answer::ok(WS_LIST).taking(Duration::from_millis(1500)),
        )
        .on(
            "pane list --workspace w4V",
            Answer::ok(PANES_W4V).taking(Duration::from_millis(1000)),
        );
    let (runner, calls) = shared(slow);
    let mut rt = runtime(&fx, &in_herdr(&fx), runner);
    keys(&mut rt, &["o"]);
    let timeouts: Vec<Duration> = calls.borrow().iter().map(|c| c.1).collect();
    assert_eq!(
        timeouts,
        [
            CALL_TIMEOUT,
            CALL_TIMEOUT.min(BUDGET - Duration::from_millis(1500)),
            BUDGET - Duration::from_millis(2500),
        ]
    );
}

#[test]
fn no_marker_and_no_herdr_call_outside_herdr() {
    let fx = fixture();
    let mut rt = runtime(&fx, &fx.env, no_runner());
    keys(&mut rt, &["o"]);
    let rows = note_rows(&mut rt);
    assert!(
        rows.iter()
            .all(|r| !r.ends_with(", live") && !r.ends_with(", dead")),
        "{rows:#?}"
    );
}

#[test]
fn no_marker_when_herdr_does_not_answer() {
    let fx = fixture();
    for answer in [
        Answer::Hang,
        Answer::fail(1, "x"),
        Answer::SpawnFailed("gone".into()),
    ] {
        let fake = probe().on("workspace list", answer);
        let mut rt = runtime(&fx, &in_herdr(&fx), Box::new(fake));
        keys(&mut rt, &["o"]);
        let rows = note_rows(&mut rt);
        assert!(
            rows.iter()
                .all(|r| !r.ends_with(", live") && !r.ends_with(", dead")),
            "{rows:#?}"
        );
    }
}
