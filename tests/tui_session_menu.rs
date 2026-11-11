//! The session menu of `r` on a card with two or more sessions, and the session rows.

mod common;

use brain_swap::adapters::herdr::LiveSession;
use brain_swap::adapters::runner::{Answer, FakeRunner};
use brain_swap::core::config::load;
use brain_swap::core::env::Env;
use brain_swap::core::model::{CardId, HerdrPlace, Place};
use brain_swap::core::session::CardSession;
use brain_swap::core::time::parse_stamp;
use brain_swap::tui::Prepared;
use brain_swap::tui::app::{App, Effect, Input, Mode, Outcome, Selection, update};
use brain_swap::tui::runtime::Runtime;
use common::tui::{
    Desk, FakeGuard, NoLauncher, TuiFixture, fake_runtime_desk, key, modal, press, render,
};
use jiff::tz::TimeZone;
use ratatui::backend::TestBackend;
use ratatui::style::Modifier;
use std::fs;
use std::path::PathBuf;

const LIVE: &str = "55583127-a22a-49bc-a803-e777c377a595";
const DEAD: &str = "11111111-1111-4111-8111-111111111111";
const LINKED: &str = "c0ffee12-3333-4333-8333-333333333333";

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

fn place(session: &str, pane: &str, cwd: &str) -> Place {
    Place {
        cwd: Some(PathBuf::from(cwd)),
        herdr: Some(HerdrPlace {
            pane: pane.into(),
            tab: None,
            workspace: None,
        }),
        session: Some(session.into()),
    }
}

/// A session of W-12 whose last activity was at `time` on 2026-10-08.
fn session(
    s: &str,
    time: &str,
    parked: bool,
    next: Option<&str>,
    name: Option<&str>,
) -> CardSession {
    CardSession {
        session: s.into(),
        at: parse_stamp(&format!("2026-10-08T{time}+03:00"), &TimeZone::UTC),
        parked,
        place: place(s, "w4V:p9", "/w"),
        next: next.map(String::from),
        name: name.map(String::from),
    }
}

fn three() -> Vec<CardSession> {
    vec![
        session(LIVE, "11:13:00", true, Some("open the MR"), None),
        session(
            DEAD,
            "09:00:00",
            true,
            Some("rerun the test"),
            Some("invoice v13"),
        ),
        session(LINKED, "08:00:00", false, None, None),
    ]
}

/// `work_example` on the board with `sessions` handed to the menu, herdr reporting LIVE live
/// in a pane titled `billing work`.
fn menu_app(sessions: Vec<CardSession>) -> App {
    let mut app = TuiFixture::new(Some("work_example")).app();
    let live = vec![LiveSession {
        session: LIVE.into(),
        title: Some("billing work".into()),
    }];
    update(&mut app, Input::Live(Some(live)));
    update(
        &mut app,
        Input::Done(Outcome::Sessions(id("W-12"), sessions)),
    );
    app
}

fn boxed(app: &App) -> Vec<String> {
    modal(&render(app, 120, 40))
}

#[test]
fn two_or_more_sessions_open_a_numbered_menu_on_the_newest() {
    let app = menu_app(three());
    assert!(matches!(app.mode, Mode::SessionMenu { sel: 0, .. }));
    let rows = boxed(&app);
    assert_eq!(rows[0], " resume W-12 migrate invoices to v13 in session:");
    assert!(rows[1].starts_with(">1. ● billing work  live"), "{rows:?}");
    assert!(rows[3].starts_with(" 2. ○ invoice v13  dead"), "{rows:?}");
    assert!(rows[5].starts_with(" 3. ○ c0ffee12  dead"), "{rows:?}");
}

#[test]
fn a_row_shows_pane_last_activity_folder_and_next() {
    let app = menu_app(three());
    let rows = boxed(&app);
    assert_eq!(
        rows[1].trim_end(),
        ">1. ● billing work  live  pane w4V:p9  parked 39 min ago  /w"
    );
    assert_eq!(rows[2].trim_end(), "      Next: open the MR");
    assert!(rows[5].contains("linked 3 h ago"), "{rows:?}");
    assert!(
        !rows
            .iter()
            .any(|r| r.contains("Next:") && r.contains("c0ffee12"))
    );
    assert_eq!(
        rows.len(),
        6,
        "the linked-only session has no Next line: {rows:?}"
    );
}

#[test]
fn the_selected_row_is_reversed_on_both_lines() {
    let app = menu_app(three());
    let buf = render(&app, 120, 40);
    let rows = modal(&buf);
    let area = common::tui::modal_area(&buf).unwrap();
    let col = area.x + 4;
    assert!(rows[1].starts_with('>'));
    assert!(buf[(col, area.y + 1)].modifier.contains(Modifier::REVERSED));
    assert!(buf[(col, area.y + 2)].modifier.contains(Modifier::REVERSED));
    assert!(!buf[(col, area.y + 3)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn a_number_resumes_that_session() {
    let mut app = menu_app(three());
    let second = three()[1].place.clone();
    assert_eq!(
        press(&mut app, &["2"]),
        [Effect::ResumePlace(id("W-12"), second)]
    );
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn enter_resumes_the_selected_session() {
    let mut app = menu_app(three());
    let third = three()[2].place.clone();
    assert_eq!(
        press(&mut app, &["j", "j", "enter"]),
        [Effect::ResumePlace(id("W-12"), third)]
    );
}

#[test]
fn cancel_closes_the_menu_and_does_nothing_else() {
    let mut app = menu_app(three());
    assert!(press(&mut app, &["esc"]).is_empty());
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn a_live_session_without_a_title_falls_back_to_its_saved_name_then_its_short_id() {
    let mut sessions = three();
    sessions[0].name = Some("saved".into());
    let mut app = TuiFixture::new(Some("work_example")).app();
    let live = vec![LiveSession {
        session: LIVE.into(),
        title: None,
    }];
    update(&mut app, Input::Live(Some(live)));
    update(
        &mut app,
        Input::Done(Outcome::Sessions(id("W-12"), sessions)),
    );
    let rows = boxed(&app);
    assert!(rows[1].starts_with(">1. ● saved  live"), "{rows:?}");
    assert!(rows[5].starts_with(" 3. ○ c0ffee12  dead"), "{rows:?}");
}

// The runtime: `r` on the board.

const WS_LIST: &str = include_str!("fixtures/herdr/workspace_list.json");
const PANES_W4V: &str = include_str!("fixtures/herdr/pane_list_w4V.json");
const PANES_W7Q: &str = include_str!("fixtures/herdr/pane_list_w7Q.json");
const GONE: &str = r#"{"error":{"code":"pane_not_found","message":"no pane"}}"#;

/// `work_example` plus W-15 in Doing with one note per session in `sessions`, in order.
fn w15(sessions: &[&str]) -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    let mut text = "---\ncolumn: Doing\n---\n# two sessions\n\n## Timeline\n".to_string();
    for (i, s) in sessions.iter().enumerate() {
        text += &format!(
            "\n### 2026-10-08T0{}:00:00+03:00\n- Doing: d\n- Next: n{i}\n- Watch out: w\n<!-- where: cwd=/w pane=w4V:p8 session={s} -->\n",
            i + 8
        );
    }
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
    fx
}

fn in_herdr(fx: &TuiFixture) -> Env {
    let mut env = fx.env.clone();
    env.herdr_env = Some("1".into());
    env
}

fn runtime(fx: &TuiFixture, env: &Env) -> Runtime<TestBackend> {
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-15")),
    };
    let prepared = Prepared {
        app,
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    let runner = FakeRunner::new()
        .on("workspace list", Answer::ok(WS_LIST))
        .on("pane list --workspace w4V", Answer::ok(PANES_W4V))
        .on("pane list --workspace w7Q", Answer::ok(PANES_W7Q))
        .on("pane get w4V:p8", Answer::fail(1, GONE));
    let desk = Desk {
        opener: Default::default(),
        clipboard: Default::default(),
    };
    let (launcher, guard) = (Box::new(NoLauncher), FakeGuard::default());
    fake_runtime_desk(
        env,
        prepared,
        120,
        40,
        launcher,
        guard,
        Box::new(runner),
        desk,
    )
    .0
}

#[test]
fn board_r_with_two_sessions_opens_the_menu_with_live_marks() {
    let fx = w15(&[DEAD, LIVE]);
    let mut rt = runtime(&fx, &in_herdr(&fx));
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    let Mode::SessionMenu { sessions, sel, .. } = &rt.app().mode else {
        panic!("{:?}", rt.app().mode);
    };
    assert_eq!(*sel, 0);
    let ids: Vec<&str> = sessions.iter().map(|s| s.session.as_str()).collect();
    assert_eq!(ids, [LIVE, DEAD]);
    rt.draw().unwrap();
    let rows = modal(rt.terminal.backend().buffer());
    assert!(rows[1].starts_with(">1. ● 55583127  live"), "{rows:?}");
    assert!(rows[3].starts_with(" 2. ○ 11111111  dead"), "{rows:?}");
}

#[test]
fn board_r_with_one_session_acts_on_it_without_a_menu() {
    let fx = w15(&[DEAD]);
    let mut rt = runtime(&fx, &in_herdr(&fx));
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    // The dead session with resume off: the hint, no menu.
    let Mode::Message { text, .. } = &rt.app().mode else {
        panic!("{:?}", rt.app().mode);
    };
    assert!(text.starts_with("session not running"), "{text}");
}

// Card detail's Sessions box.

/// `work_example` in card detail of W-12 with `sessions` loaded and LIVE reported live.
fn detail_with(sessions: Vec<CardSession>) -> App {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    app.mode = Mode::Detail(brain_swap::tui::app::Detail::open(
        fx.board().card(id("W-12")).unwrap(),
    ));
    let live = vec![LiveSession {
        session: LIVE.into(),
        title: Some("billing work".into()),
    }];
    update(&mut app, Input::Live(Some(live)));
    update(&mut app, Input::Sessions(id("W-12"), sessions));
    app
}

#[test]
fn the_sessions_box_lists_the_rows_without_numbers() {
    let mut app = detail_with(three());
    press(&mut app, &["tab"]);
    let rows = brain_swap::tui::app::Section::Sessions;
    assert!(matches!(&app.mode, Mode::Detail(d) if d.focus == rows));
    let screen = common::tui::rows(&render(&app, 120, 40));
    assert!(
        screen.iter().any(|r| r.contains("╭ Sessions 3")),
        "{screen:#?}"
    );
    assert!(
        screen
            .iter()
            .any(|r| r.contains("│ >● billing work  live  pane w4V:p9  parked 39 min ago")),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|r| r.contains("│    Next: open the MR")),
        "{screen:#?}"
    );
    assert!(
        screen.iter().any(|r| r.contains("│  ○ invoice v13  dead")),
        "{screen:#?}"
    );
}

#[test]
fn enter_or_r_on_a_selected_session_goes_to_it() {
    let mut app = detail_with(three());
    press(&mut app, &["tab", "j"]);
    let dead = three()[1].place.clone();
    assert_eq!(
        press(&mut app, &["enter"]),
        [Effect::ResumePlace(id("W-12"), dead.clone())]
    );
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::ResumePlace(id("W-12"), dead)]
    );
    press(&mut app, &["k"]);
    let live = three()[0].place.clone();
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::ResumePlace(id("W-12"), live)]
    );
}

#[test]
fn an_empty_sessions_box_leaves_r_to_the_card_and_enter_to_nothing() {
    let mut app = detail_with(Vec::new());
    press(&mut app, &["tab"]);
    assert!(press(&mut app, &["enter"]).is_empty());
    assert!(matches!(
        press(&mut app, &["r"])[..],
        [Effect::Resume(_, brain_swap::tui::app::Pick::Latest(_))]
    ));
}

#[test]
fn opening_detail_loads_the_card_sessions() {
    let fx = w15(&[DEAD, LIVE]);
    let mut rt = runtime(&fx, &in_herdr(&fx));
    assert_eq!(rt.dispatch(Input::Key(key("o"))), None);
    let Mode::Detail(d) = &rt.app().mode else {
        panic!("{:?}", rt.app().mode);
    };
    let ids: Vec<&str> = d.sessions.iter().map(|s| s.session.as_str()).collect();
    assert_eq!(ids, [LIVE, DEAD]);
}

#[test]
fn detail_r_with_todo_selected_and_two_sessions_opens_the_menu() {
    let fx = w15(&[DEAD, LIVE]);
    let mut rt = runtime(&fx, &in_herdr(&fx));
    assert_eq!(rt.dispatch(Input::Key(key("o"))), None);
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    assert!(
        matches!(rt.app().mode, Mode::SessionMenu { .. }),
        "{:?}",
        rt.app().mode
    );
}

#[test]
fn detail_r_on_an_older_note_acts_on_it_without_a_menu() {
    let fx = w15(&[DEAD, LIVE]);
    let mut rt = runtime(&fx, &in_herdr(&fx));
    for k in ["o", "tab", "tab", "r"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None);
    }
    assert!(
        !matches!(rt.app().mode, Mode::SessionMenu { .. }),
        "{:?}",
        rt.app().mode
    );
}
