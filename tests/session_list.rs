//! The sessions of a card: every session that parked a note on it or whose reference names it.

mod common;

use brain_swap::core::model::{CardId, SessionRef};
use brain_swap::core::session::{CardSession, card_sessions, write_reference};
use brain_swap::core::time::parse_stamp;
use common::tui::TuiFixture;
use jiff::tz::TimeZone;
use std::fs;
use std::path::PathBuf;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const C: &str = "cccccccc-3333-4333-8333-333333333333";

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

fn at(time: &str) -> String {
    format!("2026-10-08T{time}+03:00")
}

/// `work_example` plus W-15 in Doing with one note per `(time, session, next)`, in order.
fn with_notes(notes: &[(&str, &str, &str)]) -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    let mut text = "---\ncolumn: Doing\n---\n# sessions\n\n## Timeline\n".to_string();
    for (time, session, next) in notes {
        text += &format!(
            "\n### {}\n- Doing: d\n- Next: {next}\n- Watch out: w\n<!-- where: cwd=/w pane=w4V:p8 session={session} -->\n",
            at(time)
        );
    }
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
    fx
}

/// Writes `session`'s reference to `card` on the work board, set at `time`, with `name`.
fn reference(fx: &TuiFixture, session: &str, card: &str, time: &str, name: Option<&str>) {
    let r = SessionRef {
        card: id(card),
        board: "work".into(),
        pane: Some("w9Z:p1".into()),
        cwd: Some(PathBuf::from("/linked")),
        set_at: parse_stamp(&at(time), &TimeZone::UTC).unwrap(),
        name: name.map(String::from),
    };
    write_reference(&fx.env, session, &r).unwrap();
}

fn sessions(fx: &TuiFixture) -> Vec<CardSession> {
    let board = fx.board();
    card_sessions(&fx.env, "work", board.card(id("W-15")).unwrap())
}

fn order(list: &[CardSession]) -> Vec<&str> {
    list.iter().map(|s| s.session.as_str()).collect()
}

#[test]
fn lists_parked_and_linked_sessions_newest_first() {
    let fx = with_notes(&[("09:00:00", A, "a"), ("10:00:00", B, "b")]);
    reference(&fx, C, "W-15", "11:00:00", None);
    assert_eq!(order(&sessions(&fx)), [C, B, A]);
}

#[test]
fn a_session_that_parked_twice_has_one_row_with_its_newer_next() {
    let fx = with_notes(&[
        ("09:00:00", A, "first"),
        ("09:30:00", B, "b"),
        ("10:30:00", A, "second"),
    ]);
    let list = sessions(&fx);
    assert_eq!(order(&list), [A, B]);
    assert_eq!(list[0].next.as_deref(), Some("second"));
    assert!(list[0].parked);
}

#[test]
fn a_linked_only_session_is_linked_with_no_next_and_its_reference_place() {
    let fx = with_notes(&[]);
    reference(&fx, C, "W-15", "11:00:00", None);
    let list = sessions(&fx);
    assert_eq!(order(&list), [C]);
    assert!(!list[0].parked);
    assert_eq!(list[0].next, None);
    assert_eq!(list[0].place.cwd, Some(PathBuf::from("/linked")));
    assert_eq!(list[0].place.herdr.as_ref().unwrap().pane, "w9Z:p1");
    assert_eq!(list[0].place.session.as_deref(), Some(C));
}

#[test]
fn a_linked_only_session_leaves_once_its_reference_names_another_card() {
    let fx = with_notes(&[("09:00:00", A, "a")]);
    reference(&fx, C, "W-7", "11:00:00", None);
    assert_eq!(order(&sessions(&fx)), [A]);
}

#[test]
fn a_parked_session_keeps_its_saved_name_after_moving_to_another_card() {
    let fx = with_notes(&[("09:00:00", A, "a")]);
    reference(&fx, A, "W-7", "11:00:00", Some("invoice v13"));
    let list = sessions(&fx);
    assert_eq!(order(&list), [A]);
    assert_eq!(list[0].name.as_deref(), Some("invoice v13"));
    assert!(
        list[0].parked,
        "the reference names W-7, so the note stays the activity"
    );
}

#[test]
fn a_newer_link_of_a_parked_session_becomes_its_last_activity() {
    let fx = with_notes(&[("09:00:00", A, "a")]);
    reference(&fx, A, "W-15", "11:00:00", None);
    let list = sessions(&fx);
    assert!(!list[0].parked);
    assert_eq!(list[0].next.as_deref(), Some("a"));
    assert_eq!(list[0].place.cwd, Some(PathBuf::from("/linked")));
}

#[test]
fn a_note_wins_a_tie_with_the_reference() {
    let fx = with_notes(&[("11:00:00", A, "a")]);
    reference(&fx, A, "W-15", "11:00:00", None);
    let list = sessions(&fx);
    assert!(list[0].parked);
    assert_eq!(list[0].place.cwd, Some(PathBuf::from("/w")));
}

#[test]
fn notes_without_a_valid_session_are_left_out() {
    let fx = with_notes(&[("09:00:00", "${CLAUDE_SESSION_ID}", "a")]);
    assert!(sessions(&fx).is_empty());
}
