//! End to end: TUI and CLI only, no Claude, no terminal, no real herdr.

mod common;

use brain_swap::adapters::runner::FakeRunner;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{Effect, Input, Mode, Outcome, Pick, update};
use brain_swap::tui::runtime::{resume_place, run_resume};
use common::spawn::{Scenario, brain_swap};
use common::tui::{TuiFixture, key};
use std::fs;

#[test]
fn tui_card_parked_from_a_shell_has_no_session_to_resume_but_jumps_from_the_cli() {
    let fx = TuiFixture::new(Some("no_claude"));
    let w12 = CardId {
        letter: 'W',
        number: 12,
    };
    let (mut rt, _, _) = fx.runtime(80, 24);
    let title = "migrate invoices to v13";
    let mut keys = vec!["n".to_string(), "f".to_string()];
    keys.extend(title.chars().map(|c| match c {
        ' ' => "space".to_string(),
        c => c.to_string(),
    }));
    keys.push("enter".into());
    for k in &keys {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None);
    }
    let card = fx.board().card(w12).cloned().expect("W-12.md");
    assert_eq!((card.column.as_str(), card.title.as_str()), ("Todo", title));
    assert_eq!(rt.app().sel.card, Some(w12));

    assert_eq!(rt.dispatch(Input::Key(key("L"))), None);
    assert_eq!(fx.board().card(w12).unwrap().column, "Doing");
    assert_eq!(rt.app().sel.card, Some(w12));

    let s = Scenario::new(fx.home.parent().unwrap())
        .herdr("w4V:p3", "w4V:t2", "w4V")
        .fake_scenario("plain-shell");
    let out = brain_swap(&s)
        .args(["park", "--card", "W-12"])
        .current_dir(&fx.home)
        .write_stdin("Doing: a\nNext: b\nWatch out: c\n")
        .assert()
        .code(0)
        .get_output()
        .clone();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("parked to W-12: {title}\n")
    );
    let text = fs::read_to_string(fx.board_dir.join("W-12.md")).unwrap();
    let heading = text.lines().rfind(|l| l.starts_with("### ")).unwrap();
    assert!(!heading.contains("auto"), "{heading}");
    let place = text
        .lines()
        .rfind(|l| l.starts_with("<!-- where:"))
        .unwrap();
    assert!(
        place.contains("pane=w4V:p3 tab=w4V:t2 workspace=w4V"),
        "{place}"
    );
    assert!(!place.contains("session="), "{place}");

    let mut app = rt.app().clone();
    update(&mut app, Input::Reloaded(fx.board()));
    assert_eq!(
        update(&mut app, Input::Key(key("r"))),
        [Effect::Resume(w12, Pick::Latest(Some(0)))]
    );
    let fake = FakeRunner::new();
    let mut env = fx.env.clone();
    env.herdr_env = Some("1".into());
    let board = fx.board();
    let place = resume_place(
        &env,
        "work",
        board.card(w12).unwrap(),
        Pick::Latest(Some(0)),
    );
    let outcome = run_resume(&env, w12, &place.unwrap(), true, &fake);
    assert!(
        matches!(outcome, Outcome::NoSession(Some(_))),
        "{outcome:?}"
    );
    assert!(fake.calls().is_empty());
    assert!(update(&mut app, Input::Done(outcome)).is_empty());
    let Mode::Message { text, .. } = &app.mode else {
        panic!("{:?}", app.mode);
    };
    assert_eq!(text.lines().next(), Some("no session to resume"));

    let out = brain_swap(&s)
        .args(["jump", "W-12"])
        .current_dir(&fx.home)
        .assert()
        .code(0)
        .get_output()
        .clone();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "jumped to W-12 (tab w4V:t2; pane not focusable)\n"
    );
}
