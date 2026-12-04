//! The board's preview pane: `v` shows and hides it, the choice is remembered, and herdr is
//! asked once when it appears.

mod common;

use brain_swap::adapters::runner::{Answer, FakeRunner, RunResult, Runner};
use brain_swap::core::config::load;
use brain_swap::core::env::Env;
use brain_swap::core::keys::KeyMap;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Effect, Input, Selection};
use brain_swap::tui::runtime::{Runtime, TuiState, read_preview, write_state};
use brain_swap::tui::{Prepared, TuiStart, prepare};
use common::tui::{
    Desk, FakeGuard, NoLauncher, TuiFixture, fake_runtime_desk, key, press, render, rows,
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

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// `work_example` with W-12 (Doing, a Feature with two notes) selected.
fn w12(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    app
}

fn screen(app: &App, w: u16, h: u16) -> Vec<String> {
    rows(&render(app, w, h))
}

/// The pane's text: each row after the pane's left line, which follows the last column box.
fn pane(rows: &[String]) -> Vec<String> {
    let top: Vec<char> = rows[1].chars().collect();
    let last_box = top.iter().rposition(|&c| c == '╮').expect("column boxes");
    let line = last_box
        + 1
        + top[last_box + 1..]
            .iter()
            .position(|&c| c == '│')
            .expect("pane line");
    rows.iter()
        .map(|r| {
            r.chars()
                .skip(line + 1)
                .collect::<String>()
                .trim()
                .to_string()
        })
        .collect()
}

#[test]
fn v_shows_the_preview_and_asks_to_save_it_and_probe_herdr() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = w12(&fx);
    assert_eq!(
        press(&mut app, &["v"]),
        [Effect::SaveState, Effect::LoadLive]
    );
    assert!(app.preview);
    let rows = screen(&app, 120, 40);
    let text = pane(&rows).join("\n");
    assert!(text.contains("migrate invoices to v13"), "{rows:#?}");
    assert!(text.contains("W-12 · Doing · Feature"), "{rows:#?}");
    assert!(text.contains("Latest note  W-12 · 39 min ago"), "{rows:#?}");
    assert!(
        text.contains("Next       open the MR, ask the DBA"),
        "{rows:#?}"
    );
    assert!(text.contains("Todo  0/0"), "{rows:#?}");
    assert!(text.contains("Sessions  0"), "{rows:#?}");
    let bottom = rows
        .iter()
        .filter(|r| r.starts_with("╭ Latest note"))
        .count();
    assert_eq!(bottom, 0, "the bottom note box is gone: {rows:#?}");
}

#[test]
fn v_again_hides_the_preview() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = w12(&fx);
    press(&mut app, &["v"]);
    assert_eq!(press(&mut app, &["v"]), [Effect::SaveState]);
    assert!(!app.preview);
    let rows = screen(&app, 120, 40);
    assert!(
        rows.iter().any(|r| r.starts_with("╭ Latest note  W-12")),
        "{rows:#?}"
    );
}

#[test]
fn the_pane_follows_the_selection() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = w12(&fx);
    press(&mut app, &["v", "l"]);
    let text = pane(&screen(&app, 120, 40)).join("\n");
    assert!(text.contains("bump rust-version to 1.89"), "{text}");
    assert!(text.contains("W-9 · Done"), "{text}");
}

#[test]
fn under_100_columns_the_board_keeps_the_bottom_note_box() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = w12(&fx);
    press(&mut app, &["v"]);
    let rows = screen(&app, 90, 30);
    assert!(
        rows.iter().any(|r| r.starts_with("╭ Latest note  W-12")),
        "{rows:#?}"
    );
    assert!(
        !rows.iter().any(|r| r.contains("W-12 · Doing")),
        "{rows:#?}"
    );
}

#[test]
fn a_card_without_a_note_says_no_note_yet_in_the_pane() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(id("W-11")),
    };
    press(&mut app, &["v"]);
    let text = pane(&screen(&app, 120, 40)).join("\n");
    assert!(text.contains("no note yet"), "{text}");
}

fn on() -> TuiState {
    TuiState {
        preview: true,
        ..TuiState::default()
    }
}

#[test]
fn the_choice_is_saved_and_read_back() {
    let fx = TuiFixture::new(Some("work_example"));
    assert!(!read_preview(&fx.env), "no file means off");
    write_state(&fx.env, &on()).unwrap();
    assert!(read_preview(&fx.env));
    let mut env = fx.env.clone();
    let start = TuiStart {
        config: load(&env),
        board: None,
    };
    assert!(prepare(&mut env, start).unwrap().app.preview);
    write_state(&fx.env, &TuiState::default()).unwrap();
    assert!(!read_preview(&fx.env));
}

#[test]
fn an_unreadable_choice_means_off() {
    let fx = TuiFixture::new(Some("work_example"));
    fs::create_dir_all(fx.env.state_dir()).unwrap();
    fs::write(fx.env.state_dir().join("tui.toml"), "preview = maybe\n").unwrap();
    assert!(!read_preview(&fx.env));
}

#[test]
fn a_rebound_preview_key_toggles_it() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = w12(&fx);
    let (keys, warnings) = KeyMap::build(&[("preview".to_string(), vec!["x".to_string()])]);
    assert!(warnings.is_empty(), "{warnings:?}");
    app.keys = keys;
    press(&mut app, &["x"]);
    assert!(app.preview);
    press(&mut app, &["v"]);
    assert!(app.preview, "v is no longer bound");
}

// The runtime: saving, the sessions of the shown card and the herdr probe.

/// Logs each call, then answers as `fake`.
struct Shared {
    fake: FakeRunner,
    calls: Rc<RefCell<Vec<String>>>,
}

impl Runner for Shared {
    fn run(&self, args: &[&str], timeout: Duration) -> RunResult {
        self.calls.borrow_mut().push(args.join(" "));
        self.fake.run(args, timeout)
    }
}

/// `work_example` plus W-15 in Doing with notes of DEAD then LIVE.
fn w15() -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    let note = |at: &str, s: &str| {
        format!(
            "\n### 2026-10-08T{at}+03:00\n- Doing: d\n- Next: n\n- Watch out: w\n<!-- where: cwd=/w pane=w4V:p8 session={s} -->\n"
        )
    };
    let text = format!(
        "---\ncolumn: Doing\n---\n# two sessions\n\n## Timeline\n{}{}",
        note("09:00:00", DEAD),
        note("11:00:00", LIVE)
    );
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
    fx
}

/// A runtime inside herdr with W-15 selected, at 120x40, and the herdr calls it makes.
fn runtime(
    fx: &TuiFixture,
    preview: bool,
) -> (Runtime<TestBackend>, Rc<RefCell<Vec<String>>>, Env) {
    let mut env = fx.env.clone();
    env.herdr_env = Some("1".into());
    let mut app = fx.app();
    app.preview = preview;
    app.sel = Selection {
        column: 1,
        card: Some(id("W-15")),
    };
    let prepared = Prepared {
        app,
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    let fake = FakeRunner::new()
        .on("workspace list", Answer::ok(WS_LIST))
        .on("pane list --workspace w4V", Answer::ok(PANES_W4V))
        .on("pane list --workspace w7Q", Answer::ok(PANES_W7Q));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let runner = Shared {
        fake,
        calls: calls.clone(),
    };
    let desk = Desk {
        opener: Default::default(),
        clipboard: Default::default(),
    };
    let (launcher, guard) = (Box::new(NoLauncher), FakeGuard::default());
    let rt = fake_runtime_desk(
        &env,
        prepared,
        120,
        40,
        launcher,
        guard,
        Box::new(runner),
        desk,
    )
    .0;
    (rt, calls, env)
}

fn frame(rt: &mut Runtime<TestBackend>) -> Vec<String> {
    rt.draw().unwrap();
    rows(rt.terminal.backend().buffer())
}

#[test]
fn v_inside_herdr_probes_once_and_marks_the_sessions() {
    let fx = w15();
    let (mut rt, calls, env) = runtime(&fx, false);
    frame(&mut rt);
    assert!(calls.borrow().is_empty(), "no probe with the preview off");
    assert_eq!(rt.dispatch(Input::Key(key("v"))), None);
    assert_eq!(calls.borrow().len(), 3, "{:?}", calls.borrow());
    let text = pane(&frame(&mut rt)).join("\n");
    assert!(text.contains("Sessions  2"), "{text}");
    assert!(text.contains("● 55583127  live"), "{text}");
    assert!(text.contains("○ 11111111  dead"), "{text}");
    assert!(read_preview(&env), "saved for the next start");
    for k in ["k", "j"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None);
        frame(&mut rt);
    }
    assert_eq!(calls.borrow().len(), 3, "moving asks nothing");
}

#[test]
fn starting_with_the_preview_on_probes_once() {
    let fx = w15();
    let (mut rt, calls, _) = runtime(&fx, true);
    rt.start();
    assert_eq!(calls.borrow().len(), 3, "{:?}", calls.borrow());
    let text = pane(&frame(&mut rt)).join("\n");
    assert!(text.contains("live"), "{text}");
}

#[test]
fn starting_with_the_preview_off_asks_nothing() {
    let fx = w15();
    let (mut rt, calls, _) = runtime(&fx, false);
    rt.start();
    assert!(calls.borrow().is_empty());
}

#[test]
fn preview_snapshot() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = w12(&fx);
    press(&mut app, &["v"]);
    insta::assert_snapshot!("board_preview_120x40", screen(&app, 120, 40).join("\n"));
}
