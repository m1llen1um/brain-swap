//! The resume key in Board and Detail: a jump to a live session, else a resume in herdr.

mod common;

use brain_swap::adapters::herdr::{BUDGET, PaneStatus, Target};
use brain_swap::adapters::runner::{Answer, FakeRunner, RunResult, Runner};
use brain_swap::core::config::load;
use brain_swap::core::env::Env;
use brain_swap::core::keys::KeyMap;
use brain_swap::core::model::{CardId, HerdrPlace, Place, SessionRef};
use brain_swap::core::session::write_reference;
use brain_swap::core::time::parse_stamp;
use brain_swap::tui::app::{App, Effect, Input, Mode, Outcome, Pick, Section, Selection, update};
use brain_swap::tui::runtime::{Runtime, resume_place, run_resume};
use brain_swap::tui::{Prepared, TuiStart, prepare};
use common::tui::{
    Ev, FakeEvents, FakeGuard, NoLauncher, TuiFixture, assert_no_colour, detail, fake_runtime_with,
    key, modal, press, render, rows,
};
use jiff::tz::TimeZone;
use ratatui::backend::TestBackend;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn id(number: u32) -> CardId {
    CardId {
        letter: 'W',
        number,
    }
}

/// The `work_example` app with `card` selected in `column`.
fn board_on(fx: &TuiFixture, column: usize, card: u32) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column,
        card: Some(id(card)),
    };
    app
}

fn work() -> TuiFixture {
    TuiFixture::new(Some("work_example"))
}

const BILLING: &str = "/home/smilen/Work/ati.billing";
const CONFIG: &str = "/h/.config/brain-swap/config.toml";
const SESSION: &str = "55583127-a22a-49bc-a803-e777c377a595";
const OLDER: &str = "11111111-1111-4111-8111-111111111111";

fn not_jumped(status: PaneStatus, cwd: Option<&str>) -> Input {
    Input::Done(Outcome::NotJumped(status, cwd.map(Into::into)))
}

fn message(text: &str, back: Mode) -> Mode {
    Mode::Message {
        text: text.into(),
        back: Box::new(back),
    }
}

fn no_note_yet(back: Mode) -> Mode {
    Mode::Message {
        text: "no note yet".into(),
        back: Box::new(back),
    }
}

/// Note `note` of card `card` on `fx`'s board: the place `r` resumes.
fn place(fx: &TuiFixture, card: u32, note: usize) -> Place {
    fx.board().card(id(card)).unwrap().notes[note].place.clone()
}

/// The resume menu of note `note` of `work_example`'s card `card`.
fn menu(card: u32, note: usize, sel: Option<usize>, back: Mode) -> Mode {
    Mode::ResumeMenu {
        card: id(card),
        place: place(&work(), card, note),
        sel,
        back: Box::new(back),
    }
}

#[test]
fn r_on_board_resumes_the_latest_placed_note() {
    let mut app = board_on(&work(), 1, 12);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
    assert_eq!(app.status.as_deref(), Some("jumping..."));
    let buf = render(&app, 80, 24);
    assert_no_colour(&buf);
    insta::assert_snapshot!(rows(&buf).join("\n"));
}

#[test]
fn r_skips_a_newer_unplaced_note() {
    let fx = work();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/jump/W-14.md");
    fs::copy(from, fx.board_dir.join("W-14.md")).unwrap();
    let mut app = board_on(&fx, 1, 14);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(14), Pick::Latest(Some(1)))]
    );
}

#[test]
fn board_r_without_a_placed_note_still_asks_for_the_card_session() {
    let mut app = board_on(&work(), 0, 11);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(11), Pick::Latest(None))]
    );
    assert!(update(&mut app, Input::Done(Outcome::NoNote)).is_empty());
    assert_eq!(app.mode, no_note_yet(Mode::Board));
    assert_eq!(app.status, None);
}

#[test]
fn detail_r_targets_the_selected_timeline_note_when_the_timeline_has_focus() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["o", "tab", "tab"]);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Note(0))]
    );
    press(&mut app, &["z"]);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
    press(&mut app, &["z", "tab"]);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
}

#[test]
fn detail_opens_on_the_newest_note_as_target() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["o"]);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
}

#[test]
fn detail_r_without_notes_shows_no_note_yet_when_nothing_is_linked() {
    let mut app = board_on(&work(), 0, 11);
    press(&mut app, &["o"]);
    let detail = app.mode.clone();
    assert!(matches!(detail, Mode::Detail { .. }));
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(11), Pick::Latest(None))]
    );
    update(&mut app, Input::Done(Outcome::NoNote));
    assert_eq!(app.mode, no_note_yet(detail));
}

#[test]
fn resume_follows_the_configured_key() {
    let mut app = board_on(&work(), 1, 12);
    app.keys = KeyMap::build(&[("resume".into(), vec!["g".into()])]).0;
    assert_eq!(
        press(&mut app, &["g"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
    let effects = press(&mut app, &["r"]);
    assert!(!effects.iter().any(|e| matches!(e, Effect::Resume(..))));
}

#[test]
fn board_r_without_a_selected_card_does_nothing() {
    let mut app = TuiFixture::new(None).app();
    assert_eq!(app.sel.card, None);
    let status = app.status.clone();
    assert!(press(&mut app, &["r"]).is_empty());
    assert_eq!(app.mode, Mode::Board);
    assert_eq!(app.status, status);
}

#[test]
fn enter_on_board_opens_the_card() {
    let fx = work();
    let mut app = board_on(&fx, 1, 12);
    assert_eq!(press(&mut app, &["enter"]), [Effect::LoadLive]);
    assert_eq!(app.mode, detail(&fx, "W-12"));
}

#[test]
fn enter_in_detail_does_nothing() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["o"]);
    let detail = app.mode.clone();
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, detail);
}

#[test]
fn jumped_outcome_quits() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["r"]);
    assert_eq!(
        update(&mut app, Input::Done(Outcome::Jumped)),
        [Effect::Quit]
    );
}

#[test]
fn dead_session_with_resume_off_hints_how_to_turn_it_on() {
    let mut app = board_on(&work(), 1, 12);
    let outcome = Outcome::ResumeOff(CONFIG.into(), Some(BILLING.into()));
    assert!(update(&mut app, Input::Done(outcome)).is_empty());
    let text = format!(
        "session not running\n{BILLING}\nto resume it, set claude_resume = true at the top of\n{CONFIG}"
    );
    assert_eq!(app.mode, message(&text, Mode::Board));
    let buf = render(&app, 80, 24);
    assert_no_colour(&buf);
    insta::assert_snapshot!(rows(&buf).join("\n"));
}

#[test]
fn outside_outcome_shows_not_in_herdr_and_cwd() {
    let mut app = board_on(&work(), 1, 12);
    update(
        &mut app,
        not_jumped(PaneStatus::OutsideHerdr, Some(BILLING)),
    );
    let text = format!("not in herdr\n{BILLING}");
    assert_eq!(app.mode, message(&text, Mode::Board));
}

#[test]
fn no_session_outcome_says_there_is_none_to_resume_and_the_folder() {
    let mut app = board_on(&work(), 2, 9);
    let cwd = "/home/smilen/Work/private/brain-swap";
    update(&mut app, Input::Done(Outcome::NoSession(Some(cwd.into()))));
    let text = format!("no session to resume\n{cwd}");
    assert_eq!(app.mode, message(&text, Mode::Board));
}

#[test]
fn folder_gone_outcome_names_the_folder() {
    let mut app = board_on(&work(), 1, 12);
    update(&mut app, Input::Done(Outcome::FolderGone(BILLING.into())));
    let text = format!("folder {BILLING} is gone");
    assert_eq!(app.mode, message(&text, Mode::Board));
}

#[test]
fn not_responding_outcome_shows_message_and_cwd() {
    let mut app = board_on(&work(), 1, 12);
    update(
        &mut app,
        not_jumped(PaneStatus::NotResponding, Some(BILLING)),
    );
    let text = format!("herdr not responding\n{BILLING}");
    assert_eq!(app.mode, message(&text, Mode::Board));
    let buf = render(&app, 80, 24);
    assert_no_colour(&buf);
    insta::assert_snapshot!(rows(&buf).join("\n"));
}

#[test]
fn ts7_7_herdr_error_outcome_shows_the_message() {
    let mut app = board_on(&work(), 1, 12);
    let status = PaneStatus::HerdrError("socket closed".into());
    update(&mut app, not_jumped(status, Some(BILLING)));
    let Mode::Message { text, .. } = &app.mode else {
        panic!("{:?}", app.mode);
    };
    assert_eq!(text.lines().next(), Some("herdr: socket closed"));
}

#[test]
fn ts7_7_failed_focus_outcome_shows_pane_and_cwd() {
    let mut app = board_on(&work(), 1, 12);
    let outcome = Outcome::FocusFailed("w4V:p9".into(), Some(BILLING.into()));
    assert!(update(&mut app, Input::Done(outcome)).is_empty());
    let text = format!("focus failed: w4V:p9\n{BILLING}");
    assert_eq!(app.mode, message(&text, Mode::Board));
}

#[test]
fn ts7_7_message_without_cwd_has_one_line() {
    let mut app = board_on(&work(), 1, 12);
    update(&mut app, Input::Done(Outcome::NoSession(None)));
    assert_eq!(app.mode, message("no session to resume", Mode::Board));
}

#[test]
fn ts7_7_outcome_in_detail_returns_to_detail() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["o", "tab", "tab"]);
    let detail = app.mode.clone();
    assert!(matches!(&detail, Mode::Detail(d) if d.focus == Section::Timeline));
    update(
        &mut app,
        not_jumped(PaneStatus::NotResponding, Some(BILLING)),
    );
    assert!(matches!(&app.mode, Mode::Message { back, .. } if **back == detail));
    press(&mut app, &["x"]);
    assert_eq!(app.mode, detail);
}

#[test]
fn tui_stays_usable_after_the_message() {
    let mut app = board_on(&work(), 1, 12);
    update(
        &mut app,
        not_jumped(PaneStatus::NotResponding, Some(BILLING)),
    );
    assert!(matches!(app.mode, Mode::Message { .. }));
    press(&mut app, &["x"]);
    assert_eq!(app.mode, Mode::Board);
    press(&mut app, &["l"]);
    assert_eq!(app.sel.card, Some(id(9)));
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(9), Pick::Latest(Some(0)))]
    );
}

#[test]
fn ts7_7_jumping_status_is_cleared() {
    let mut app = board_on(&work(), 1, 12);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
    update(
        &mut app,
        not_jumped(PaneStatus::NotResponding, Some(BILLING)),
    );
    assert_eq!(app.status, None);
}

#[test]
fn dead_session_with_resume_on_shows_the_menu_with_nothing_selected() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["r"]);
    let dead = Outcome::Dead(id(12), place(&work(), 12, 1));
    assert!(update(&mut app, Input::Done(dead)).is_empty());
    assert_eq!(app.mode, menu(12, 1, None, Mode::Board));
    assert_eq!(app.status, None);
    let buf = render(&app, 80, 24);
    assert_no_colour(&buf);
    insta::assert_snapshot!(rows(&buf).join("\n"));
}

#[test]
fn menu_marks_a_row_only_once_it_is_selected() {
    let mut app = board_on(&work(), 1, 12);
    app.mode = menu(12, 1, None, Mode::Board);
    let none = modal(&render(&app, 80, 24));
    assert!(none[1..4].iter().all(|r| !r.starts_with('>')), "{none:?}");
    for (keys, sel) in [
        (&["j"][..], 0),
        (&["j", "j"], 1),
        (&["k"], 0),
        (&["j"; 5], 2),
    ] {
        app.mode = menu(12, 1, None, Mode::Board);
        assert!(press(&mut app, keys).is_empty());
        assert_eq!(app.mode, menu(12, 1, Some(sel), Mode::Board), "{keys:?}");
    }
    let picked = modal(&render(&app, 80, 24));
    assert_eq!(
        picked[..4],
        [
            " resume W-12 migrate invoices to v13 in:",
            " 1. new pane",
            " 2. new tab",
            ">3. new workspace"
        ]
    );
}

#[test]
fn enter_in_the_menu_with_nothing_selected_does_nothing() {
    let mut app = board_on(&work(), 1, 12);
    app.mode = menu(12, 1, None, Mode::Board);
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, menu(12, 1, None, Mode::Board));
}

#[test]
fn menu_pick_resumes_in_a_new_pane_tab_or_workspace() {
    for (keys, target) in [
        (&["j", "enter"][..], Target::Pane),
        (&["j", "j", "enter"], Target::Tab),
        (&["j", "j", "j", "enter"], Target::Workspace),
    ] {
        let mut app = board_on(&work(), 1, 12);
        app.mode = menu(12, 1, None, Mode::Board);
        let effect = Effect::ResumeIn(id(12), place(&work(), 12, 1), target);
        assert_eq!(press(&mut app, keys), [effect]);
        assert_eq!(app.mode, Mode::Board);
        assert_eq!(app.status.as_deref(), Some("resuming..."));
    }
}

#[test]
fn cancel_in_the_menu_creates_nothing() {
    let mut app = board_on(&work(), 1, 12);
    press(&mut app, &["o"]);
    let detail = app.mode.clone();
    app.mode = menu(12, 1, Some(0), detail.clone());
    assert!(press(&mut app, &["esc"]).is_empty());
    assert_eq!(app.mode, detail);
}

#[test]
fn menu_leaves_when_its_card_is_gone() {
    let fx = work();
    let mut app = board_on(&fx, 1, 12);
    let detail = detail(&fx, "W-12");
    fs::remove_file(fx.board_dir.join("W-12.md")).unwrap();
    for back in [Mode::Board, detail] {
        app.mode = menu(12, 1, None, back);
        update(&mut app, Input::Reloaded(fx.board()));
        assert_eq!(app.mode, Mode::Board);
    }
}

const AGENT: &str = include_str!("fixtures/herdr/pane_agent.json");
const NOT_FOUND: &str = include_str!("fixtures/herdr/pane_not_found.stderr");
const WS_LIST: &str = include_str!("fixtures/herdr/workspace_list.json");
const PANES_W4V: &str = include_str!("fixtures/herdr/pane_list_w4V.json");
const PANES_W7Q: &str = include_str!("fixtures/herdr/pane_list_w7Q.json");
const WS_FOCUSED: &str = include_str!("fixtures/herdr/workspace_list_focused.json");
const PANES_FOCUSED: &str = include_str!("fixtures/herdr/pane_list_focused.json");
const SPLIT: &str = include_str!("fixtures/herdr/pane_split.json");
const TAB_CREATED: &str = include_str!("fixtures/herdr/tab_created.json");
const WS_CREATED: &str = include_str!("fixtures/herdr/workspace_created.json");
const NO_PANES: &str = r#"{"result":{"panes":[]}}"#;

/// The fixture's env with `HERDR_ENV=1`.
fn in_herdr(fx: &TuiFixture) -> Env {
    let mut env = fx.env.clone();
    env.herdr_env = Some("1".into());
    env
}

/// `run_resume` on `work_example`'s card `card`, note `note`, inside herdr when `herdr`.
fn resume_on(
    fx: &TuiFixture,
    card: u32,
    note: usize,
    herdr: bool,
    resume: bool,
    fake: &FakeRunner,
) -> Outcome {
    let env = if herdr { in_herdr(fx) } else { fx.env.clone() };
    run_resume(&env, id(card), &place(fx, card, note), resume, fake)
}

/// Rewrites every `cwd=` of W-12 to `to`.
fn w12_in(fx: &TuiFixture, to: &Path) {
    let path = fx.board_dir.join("W-12.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace(BILLING, &to.display().to_string())).unwrap();
}

/// W-15 in Doing: an older note of session `OLDER` in pane `w4V:p8`, then a note of `SESSION`
/// in `w4V:p9`, both in `cwd`.
fn w15_in(fx: &TuiFixture, cwd: &Path) {
    let note = |at: &str, pane: &str, session: &str| {
        format!(
            "\n### 2026-10-08T{at}+03:00\n- Doing: d\n- Next: n\n- Watch out: w\n\
             <!-- where: cwd={} pane={pane} tab=w4V:t1 workspace=w4V session={session} -->\n",
            cwd.display()
        )
    };
    let text = format!(
        "---\ncolumn: Doing\ntemplate: Feature\ncreated: 2026-10-08T08:00:00+03:00\n---\n\
         # two sessions\n\n## Timeline\n{}{}",
        note("09:00:00", "w4V:p8", OLDER),
        note("10:00:00", "w4V:p9", SESSION)
    );
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
}

/// `pane get w4V:p9` answering `pane_agent.json`.
fn agent_pane() -> FakeRunner {
    FakeRunner::new().on("pane get w4V:p9", Answer::ok(AGENT))
}

fn billing() -> Option<PathBuf> {
    Some(BILLING.into())
}

/// herdr where no pane runs W-12's session: `w4V:p9` is gone and the focused workspace `w7E`,
/// focused pane `w7E:p2`, runs another; each create in `cwd` answers as herdr 0.9.1 did.
fn dead(cwd: &Path) -> FakeRunner {
    let c = cwd.display();
    let run = |pane: &str, session: &str| format!("pane run {pane} claude --resume {session}");
    let mut fake = FakeRunner::new()
        .on("pane get w4V:p9", Answer::fail(1, NOT_FOUND))
        .on("pane get w4V:p8", Answer::fail(1, NOT_FOUND))
        .on("workspace list", Answer::ok(WS_FOCUSED))
        .on("pane list --workspace w7E", Answer::ok(PANES_FOCUSED))
        .on("pane list --workspace w7H", Answer::ok(NO_PANES))
        .on("pane list --workspace w7M", Answer::ok(NO_PANES))
        .on(
            &format!("pane split w7E:p2 --direction right --cwd {c} --focus"),
            Answer::ok(SPLIT),
        )
        .on(
            &format!("tab create --workspace w7E --cwd {c} --focus"),
            Answer::ok(TAB_CREATED),
        )
        .on(
            &format!("workspace create --label W-12 --cwd {c} --focus"),
            Answer::ok(WS_CREATED),
        );
    for pane in ["w7P:p1", "w7P:p2", "w7P:p3"] {
        for session in [SESSION, OLDER] {
            fake = fake.on(&run(pane, session), Answer::ok(""));
        }
    }
    fake
}

#[test]
fn live_session_is_jumped_with_resume_on_or_off() {
    for resume in [false, true] {
        let fake = agent_pane().on("agent focus w4V:p9", Answer::ok(""));
        assert_eq!(
            resume_on(&work(), 12, 1, true, resume, &fake),
            Outcome::Jumped
        );
        assert_eq!(fake.calls(), ["pane get w4V:p9", "agent focus w4V:p9"]);
    }
}

#[test]
fn pane_running_another_session_gives_way_to_the_pane_running_the_note_session() {
    let other = AGENT.replace(SESSION, "9b1e04d2-5c1f-4b0e-8a57-0d3c2f6e1a90");
    let fake = FakeRunner::new()
        .on("pane get w4V:p9", Answer::ok(&other))
        .on("workspace list", Answer::ok(WS_LIST))
        .on("pane list --workspace w4V", Answer::ok(PANES_W4V))
        .on("pane list --workspace w7Q", Answer::ok(PANES_W7Q))
        .on("agent focus w7Q:p2", Answer::ok(""));
    assert_eq!(
        resume_on(&work(), 12, 1, true, true, &fake),
        Outcome::Jumped
    );
    assert_eq!(
        fake.calls(),
        [
            "pane get w4V:p9",
            "workspace list",
            "pane list --workspace w4V",
            "pane list --workspace w7Q",
            "agent focus w7Q:p2"
        ]
    );
}

#[test]
fn pane_running_another_session_and_no_pane_running_the_note_session_gives_the_menu() {
    let fx = work();
    w12_in(&fx, &fx.home);
    let other = AGENT.replace(SESSION, "9b1e04d2-5c1f-4b0e-8a57-0d3c2f6e1a90");
    let fake = dead(&fx.home).on("pane get w4V:p9", Answer::ok(&other));
    assert_eq!(
        resume_on(&fx, 12, 1, true, true, &fake),
        Outcome::Dead(id(12), place(&fx, 12, 1))
    );
}

#[test]
fn moved_pane_is_jumped() {
    let fake = FakeRunner::new()
        .on("pane get w4V:p9", Answer::fail(1, NOT_FOUND))
        .on("workspace list", Answer::ok(WS_LIST))
        .on("pane list --workspace w4V", Answer::ok(PANES_W4V))
        .on("pane list --workspace w7Q", Answer::ok(PANES_W7Q))
        .on("agent focus w7Q:p2", Answer::ok(""));
    assert_eq!(
        resume_on(&work(), 12, 1, true, false, &fake),
        Outcome::Jumped
    );
    assert_eq!(fake.calls().last().unwrap(), "agent focus w7Q:p2");
}

#[test]
fn ts7_7_failed_focus_is_focus_failed_with_cwd() {
    let fake = agent_pane()
        .on("agent focus w4V:p9", Answer::fail(1, ""))
        .on("workspace focus w4V", Answer::fail(1, ""));
    assert_eq!(
        resume_on(&work(), 12, 1, true, false, &fake),
        Outcome::FocusFailed("w4V:p9".into(), billing())
    );
}

#[test]
fn ts7_7_timed_out_focus_is_not_responding() {
    let fake = agent_pane().on("agent focus w4V:p9", Answer::Hang);
    assert_eq!(
        resume_on(&work(), 12, 1, true, false, &fake),
        Outcome::NotJumped(PaneStatus::NotResponding, billing())
    );
}

#[test]
fn dead_session_with_resume_off_gives_the_hint_and_creates_nothing() {
    let fx = work();
    let fake = dead(&fx.home);
    let config = fx.env.config_file();
    assert_eq!(
        resume_on(&fx, 12, 1, true, false, &fake),
        Outcome::ResumeOff(config, billing())
    );
    let calls = fake.calls();
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("create") || c.contains("split"))
    );
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("focus") || c.contains("run"))
    );
}

#[test]
fn dead_session_with_resume_on_gives_the_menu_and_creates_nothing() {
    let fx = work();
    w12_in(&fx, &fx.home);
    let fake = dead(&fx.home);
    assert_eq!(
        resume_on(&fx, 12, 1, true, true, &fake),
        Outcome::Dead(id(12), place(&fx, 12, 1))
    );
    let calls = fake.calls();
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("create") || c.contains("split"))
    );
}

#[test]
fn dead_session_whose_folder_is_gone_names_it_and_creates_nothing() {
    let fx = work();
    let gone = fx.home.join("gone");
    w12_in(&fx, &gone);
    let fake = dead(&gone);
    assert_eq!(
        resume_on(&fx, 12, 1, true, true, &fake),
        Outcome::FolderGone(gone)
    );
    let calls = fake.calls();
    assert!(
        !calls
            .iter()
            .any(|c| c.contains("create") || c.contains("split"))
    );
}

#[test]
fn note_without_a_session_or_a_pane_has_no_session_to_resume() {
    let fx = work();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/jump/W-14.md");
    fs::copy(from, fx.board_dir.join("W-14.md")).unwrap();
    let brain_swap = Some(PathBuf::from("/home/smilen/Work/private/brain-swap"));
    for resume in [false, true] {
        let fake = FakeRunner::new();
        assert_eq!(
            resume_on(&fx, 9, 0, true, resume, &fake),
            Outcome::NoSession(brain_swap.clone())
        );
        assert_eq!(
            resume_on(&fx, 14, 0, true, resume, &fake),
            Outcome::NoSession(Some("/work/a".into()))
        );
        assert!(fake.calls().is_empty());
    }
}

#[test]
fn invalid_session_id_counts_as_no_session() {
    let fx = work();
    let path = fx.board_dir.join("W-12.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace(SESSION, "\"$(touch x)\"")).unwrap();
    let fake = FakeRunner::new();
    assert_eq!(
        resume_on(&fx, 12, 1, true, true, &fake),
        Outcome::NoSession(billing())
    );
    assert!(fake.calls().is_empty());
}

#[test]
fn outside_herdr_says_not_in_herdr_without_a_call() {
    let fake = FakeRunner::new();
    for (card, cwd) in [(12, BILLING), (9, "/home/smilen/Work/private/brain-swap")] {
        assert_eq!(
            resume_on(&work(), card, 0, false, true, &fake),
            Outcome::NotJumped(PaneStatus::OutsideHerdr, Some(cwd.into()))
        );
    }
    assert!(fake.calls().is_empty());
}

#[test]
fn hang_is_not_jumped_within_3_seconds() {
    let slow = Answer::fail(1, NOT_FOUND).taking(Duration::from_millis(1500));
    let fake = FakeRunner::new()
        .on("pane get w4V:p9", slow)
        .on("workspace list", Answer::Hang);
    assert_eq!(
        resume_on(&work(), 12, 1, true, true, &fake),
        Outcome::NotJumped(PaneStatus::NotResponding, billing())
    );
    // A hang takes its whole timeout; `pane get` took 1.5 s.
    let took = Duration::from_millis(1500) + fake.timeouts()[1];
    assert!(took <= BUDGET, "{took:?}");
}

#[test]
fn ts9_3_locate_and_focus_share_one_budget() {
    let slow = Answer::ok(AGENT).taking(Duration::from_millis(1500));
    let fake = FakeRunner::new()
        .on("pane get w4V:p9", slow)
        .on("agent focus w4V:p9", Answer::ok(""));
    assert_eq!(
        resume_on(&work(), 12, 1, true, false, &fake),
        Outcome::Jumped
    );
    assert_eq!(fake.timeouts()[1], Duration::from_millis(1500));
}

#[test]
fn run_resume_uses_the_given_note() {
    let fx = work();
    w15_in(&fx, &fx.home);
    let fake = dead(&fx.home);
    assert_eq!(
        resume_on(&fx, 15, 0, true, true, &fake),
        Outcome::Dead(id(15), place(&fx, 15, 0))
    );
    assert_eq!(fake.calls()[0], "pane get w4V:p8");
}

/// A runtime on `fx` inside herdr with card `card` of Doing selected, `claude_resume = true`
/// written to the config when `resume`, `guard` and `runner`.
fn runtime_with(
    fx: &TuiFixture,
    card: u32,
    resume: bool,
    guard: FakeGuard,
    runner: Box<dyn Runner>,
) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
    if resume {
        let path = fx.env.config_file();
        let text = fs::read_to_string(&path).unwrap();
        let on = text.replace("claude_resume = false", "claude_resume = true");
        fs::write(&path, on).unwrap();
    }
    let prepared = Prepared {
        app: board_on(fx, 1, card),
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    let env = in_herdr(fx);
    fake_runtime_with(&env, prepared, 80, 24, Box::new(NoLauncher), guard, runner)
}

/// `runtime_with` on W-12, resume off.
fn jump_runtime(
    fx: &TuiFixture,
    fake: FakeRunner,
) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
    runtime_with(fx, 12, false, FakeGuard::default(), Box::new(fake))
}

#[test]
fn jumped_outcome_ends_the_runtime_with_exit_0() {
    let fake = agent_pane().on("agent focus w4V:p9", Answer::ok(""));
    let (mut rt, guard, events) = jump_runtime(&work(), fake);
    events.push([Ev::Key("r")]);
    assert_eq!(rt.run(), 0);
    let restores = guard.0.borrow().iter().filter(|e| **e == "leave").count();
    assert_eq!(restores, 1);
}

#[test]
fn tui_stays_open_after_not_responding() {
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::Hang);
    let (mut rt, _guard, _events) = jump_runtime(&work(), fake);
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    rt.draw().unwrap();
    let frame = rows(rt.terminal.backend().buffer()).join("\n");
    assert!(frame.contains("herdr not responding"), "{frame}");
    assert!(frame.contains(BILLING), "{frame}");
    assert_eq!(rt.dispatch(Input::Key(key("x"))), None);
    assert_eq!(rt.dispatch(Input::Key(key("q"))), Some(0));
}

/// Delegates to `fake` and logs each call into `log`, interleaved with the guard's events.
struct Recording {
    fake: FakeRunner,
    log: FakeGuard,
}

impl Runner for Recording {
    fn run(&self, args: &[&str], timeout: Duration) -> RunResult {
        let call: &'static str = Box::leak(args.join(" ").into_boxed_str());
        self.log.0.borrow_mut().push(call);
        self.fake.run(args, timeout)
    }
}

/// `runtime_with` whose guard log also records every herdr call.
fn recording(
    fx: &TuiFixture,
    card: u32,
    resume: bool,
    fake: FakeRunner,
) -> (Runtime<TestBackend>, FakeGuard, FakeEvents) {
    let guard = FakeGuard::default();
    let runner = Box::new(Recording {
        fake,
        log: guard.clone(),
    });
    runtime_with(fx, card, resume, guard, runner)
}

fn frame(rt: &mut Runtime<TestBackend>) -> String {
    rt.draw().unwrap();
    rows(rt.terminal.backend().buffer()).join("\n")
}

#[test]
fn ts7_7_focus_precedes_restore() {
    let fake = agent_pane().on("agent focus w4V:p9", Answer::ok(""));
    let (mut rt, guard, events) = recording(&work(), 12, false, fake);
    events.push([Ev::Key("r")]);
    assert_eq!(rt.run(), 0);
    assert_eq!(
        *guard.0.borrow(),
        ["enter", "pane get w4V:p9", "agent focus w4V:p9", "leave"]
    );
}

#[test]
fn ts7_7_failed_focus_never_restores() {
    let fake = agent_pane()
        .on("agent focus w4V:p9", Answer::fail(1, ""))
        .on("workspace focus w4V", Answer::fail(1, ""));
    let (mut rt, guard, _events) = recording(&work(), 12, false, fake);
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    assert!(
        !guard.0.borrow().contains(&"leave"),
        "{:?}",
        guard.0.borrow()
    );
    let frame = frame(&mut rt);
    assert!(frame.contains("focus failed: w4V:p9"), "{frame}");
}

#[test]
fn ts7_7_status_without_a_live_pane_never_restores() {
    let fx = work();
    let (mut rt, guard, _events) = recording(&fx, 12, false, dead(&fx.home));
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    assert!(
        !guard.0.borrow().contains(&"leave"),
        "{:?}",
        guard.0.borrow()
    );
    let frame = frame(&mut rt);
    assert!(frame.contains("session not running"), "{frame}");
    assert!(frame.contains("claude_resume = true"), "{frame}");
}

#[test]
fn resume_from_the_menu_starts_claude_in_the_picked_place_focused_then_quits() {
    for (keys, create, pane) in [
        (&["j"][..], "pane split w7E:p2 --direction right", "w7P:p3"),
        (&["j", "j"], "tab create --workspace w7E", "w7P:p2"),
        (&["j", "j", "j"], "workspace create", "w7P:p1"),
    ] {
        let fx = work();
        w12_in(&fx, &fx.home);
        let (mut rt, guard, events) = recording(&fx, 12, true, dead(&fx.home));
        let keys = ["r"].iter().chain(keys).chain(&["enter"]);
        events.push(keys.map(|k| Ev::Key(k)));
        assert_eq!(rt.run(), 0);
        let log = guard.0.borrow();
        let at = log.iter().position(|c| c.starts_with(create)).unwrap();
        assert!(log[at].ends_with(" --focus"), "{}", log[at]);
        // The pane the create answer names, never the board's own (the focused `w7E:p2`).
        let run = format!("pane run {pane} claude --resume {SESSION}");
        assert_eq!(log[at + 1..], [run.as_str(), "leave"]);
    }
}

#[test]
fn detail_resume_of_an_older_note_resumes_that_note_session() {
    let fx = work();
    w15_in(&fx, &fx.home);
    let (mut rt, guard, events) = recording(&fx, 15, true, dead(&fx.home));
    events.push(["o", "tab", "tab", "r", "j", "enter"].map(Ev::Key));
    assert_eq!(rt.run(), 0);
    let log = guard.0.borrow();
    // Opening detail probes herdr once for the markers, then `r` locates the older note.
    let probe = [
        "workspace list",
        "pane list --workspace w7E",
        "pane list --workspace w7H",
        "pane list --workspace w7M",
    ];
    assert_eq!(log[1..5], probe);
    assert_eq!(log[5], "pane get w4V:p8");
    let run = format!("pane run w7P:p3 claude --resume {OLDER}");
    assert!(log.contains(&run.as_str()), "{log:?}");
}

#[test]
fn resumed_session_is_jumped_to_on_the_next_r() {
    let fx = work();
    w12_in(&fx, &fx.home);
    let (mut rt, _guard, events) = recording(&fx, 12, true, dead(&fx.home));
    events.push([Ev::Key("r"), Ev::Key("j"), Ev::Key("enter")]);
    assert_eq!(rt.run(), 0);
    // herdr now reports the session in the pane the split created.
    let mut v: serde_json::Value = serde_json::from_str(SPLIT).unwrap();
    let new = v["result"]["pane"].as_object_mut().unwrap();
    new.insert("agent".into(), "claude".into());
    new.insert(
        "agent_session".into(),
        serde_json::json!({ "value": SESSION }),
    );
    let panes = serde_json::json!({ "result": { "panes": [new] } }).to_string();
    let fake = dead(&fx.home)
        .on("pane list --workspace w7E", Answer::ok(&panes))
        .on("agent focus w7P:p3", Answer::ok(""));
    assert_eq!(resume_on(&fx, 12, 1, true, true, &fake), Outcome::Jumped);
    assert_eq!(fake.calls().last().unwrap(), "agent focus w7P:p3");
}

#[test]
fn failed_resume_keeps_the_tui_open_with_the_reason() {
    let fx = work();
    w12_in(&fx, &fx.home);
    let split = format!(
        "pane split w7E:p2 --direction right --cwd {} --focus",
        fx.home.display()
    );
    let fake = dead(&fx.home).on(&split, Answer::Hang);
    let (mut rt, guard, _events) = recording(&fx, 12, true, fake);
    for k in ["r", "j"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None);
    }
    assert_eq!(rt.dispatch(Input::Key(key("enter"))), None);
    assert!(!guard.0.borrow().contains(&"leave"));
    assert!(!guard.0.borrow().iter().any(|c| c.starts_with("pane run")));
    assert_eq!(rt.app().mode, Mode::Board);
    assert_eq!(
        rt.app().status.as_deref(),
        Some("resume failed: pane split: not responding")
    );
}

#[test]
fn config_from_1_0_0_warns_about_jump_while_r_resumes_and_enter_does_nothing() {
    let fx = work();
    let v1 = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/config/v1.0.0.toml");
    fs::copy(v1, fx.env.config_file()).unwrap();
    let mut env = fx.env.clone();
    let start = TuiStart {
        config: load(&env),
        board: None,
    };
    let mut app = prepare(&mut env, start).unwrap().app;
    assert_eq!(app.warnings, ["key config: jump: unknown action"]);
    app.sel = Selection {
        column: 1,
        card: Some(id(12)),
    };
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, Mode::Board);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(id(12), Pick::Latest(Some(1)))]
    );
}

const LINKED: &str = "33333333-3333-4333-8333-333333333333";

/// Links `session` to `work`'s card `card` at `at` from pane `pane` in `BILLING`, as `/bs-card`,
/// `/bs-link` and `/bs-park` do.
fn link(fx: &TuiFixture, session: &str, card: u32, pane: &str, at: &str) {
    let r = SessionRef {
        card: id(card),
        board: "work".into(),
        pane: Some(pane.into()),
        cwd: Some(BILLING.into()),
        set_at: parse_stamp(at, &TimeZone::UTC).unwrap(),
        name: None,
    };
    write_reference(&fx.env, session, &r).unwrap();
}

/// W-15 in Doing without a note, as `/bs-card` creates it.
fn w15_bare(fx: &TuiFixture) {
    let text = "---\ncolumn: Doing\ntemplate: Feature\ncreated: 2026-10-08T08:00:00+03:00\n---\n\
                # just created\n";
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
}

#[test]
fn r_on_a_card_without_notes_jumps_to_the_session_linked_to_it() {
    let fx = work();
    w15_bare(&fx);
    link(&fx, SESSION, 15, "w4V:p9", "2026-10-08T11:00:00+03:00");
    let fake = agent_pane().on("agent focus w4V:p9", Answer::ok(""));
    let (mut rt, guard, events) = recording(&fx, 15, false, fake);
    events.push([Ev::Key("r")]);
    assert_eq!(rt.run(), 0);
    assert_eq!(
        *guard.0.borrow(),
        ["enter", "pane get w4V:p9", "agent focus w4V:p9", "leave"]
    );
}

#[test]
fn r_without_a_note_or_a_link_says_no_note_yet_without_asking_herdr() {
    let fx = work();
    w15_bare(&fx);
    link(&fx, SESSION, 12, "w4V:p9", "2026-10-08T11:00:00+03:00");
    let (mut rt, guard, _events) = recording(&fx, 15, false, FakeRunner::new());
    assert_eq!(rt.dispatch(Input::Key(key("r"))), None);
    assert!(guard.0.borrow().is_empty(), "{:?}", guard.0.borrow());
    assert_eq!(rt.app().mode, no_note_yet(Mode::Board));
}

#[test]
fn a_link_newer_than_the_latest_note_is_resumed_instead_of_it() {
    let fx = work();
    w15_in(&fx, &fx.home);
    let card = fx.board().card(id(15)).unwrap().clone();
    let latest = |fx: &TuiFixture| resume_place(&fx.env, "work", &card, Pick::Latest(Some(1)));
    let linked = Place {
        cwd: Some(BILLING.into()),
        herdr: Some(HerdrPlace {
            pane: "w4V:p7".into(),
            tab: None,
            workspace: None,
        }),
        session: Some(LINKED.into()),
    };
    link(&fx, LINKED, 15, "w4V:p7", "2026-10-08T11:00:00+03:00");
    assert_eq!(latest(&fx), Some(linked));
    // A link as old as the note, or older, leaves the note.
    for at in ["2026-10-08T10:00:00+03:00", "2026-10-08T09:30:00+03:00"] {
        link(&fx, LINKED, 15, "w4V:p7", at);
        assert_eq!(latest(&fx), Some(place(&fx, 15, 1)), "{at}");
    }
}

#[test]
fn the_selected_timeline_note_is_resumed_even_with_a_newer_link() {
    let fx = work();
    w15_in(&fx, &fx.home);
    link(&fx, LINKED, 15, "w4V:p7", "2026-10-08T11:00:00+03:00");
    let card = fx.board().card(id(15)).unwrap().clone();
    assert_eq!(
        resume_place(&fx.env, "work", &card, Pick::Note(0)),
        Some(place(&fx, 15, 0))
    );
    assert_eq!(
        resume_place(&fx.env, "work", &card, Pick::Latest(Some(1)))
            .unwrap()
            .session
            .as_deref(),
        Some(LINKED)
    );
}
