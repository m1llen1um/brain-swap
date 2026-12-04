//! The `## History` section: its event lines, where they land, and what reads it.

use std::fs;
use std::path::Path;

use brain_swap::core::card_file::{append_history, history_line, parse};
use brain_swap::core::error::Error;
use brain_swap::core::model::{CardId, Event};
use brain_swap::core::time::parse_stamp;
use jiff::tz::TimeZone;

const CARDS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cards");
const LINE: &str = "- 2026-10-27T12:00:00+03:00 edited";

/// `text` after `append_history` of `LINE`.
fn append(text: &str) -> String {
    let a = append_history("W-1.md", text.as_bytes(), LINE).unwrap();
    String::from_utf8(a.bytes).unwrap()
}

#[test]
fn history_line_names_each_event_with_its_stamp() {
    let at = parse_stamp("2026-10-27T11:30:00+03:00", &TimeZone::UTC).unwrap();
    let line = |e| history_line(&at, &e);
    assert_eq!(
        line(Event::Created("Todo".into())),
        "- 2026-10-27T11:30:00+03:00 created in Todo"
    );
    assert_eq!(
        line(Event::Moved("Todo".into(), "Doing".into())),
        "- 2026-10-27T11:30:00+03:00 moved Todo -> Doing"
    );
    assert_eq!(line(Event::Edited), "- 2026-10-27T11:30:00+03:00 edited");
    assert_eq!(line(Event::Trashed), "- 2026-10-27T11:30:00+03:00 trashed");
    assert_eq!(
        line(Event::Restored),
        "- 2026-10-27T11:30:00+03:00 restored"
    );
}

#[test]
fn missing_section_is_created_before_timeline() {
    let card = "---\ncolumn: Todo\n---\n# x\n\nbody\n\n## Timeline\n\n### 2026-10-27T10:00:00+03:00\n- Doing: d\n";
    assert_eq!(
        append(card),
        format!(
            "---\ncolumn: Todo\n---\n# x\n\nbody\n\n## History\n\n{LINE}\n\n## Timeline\n\n### 2026-10-27T10:00:00+03:00\n- Doing: d\n"
        )
    );
}

#[test]
fn missing_section_is_created_at_end_without_timeline() {
    assert_eq!(
        append("# x\n\nbody\n"),
        format!("# x\n\nbody\n\n## History\n\n{LINE}\n")
    );
}

#[test]
fn line_is_added_after_last_history_line() {
    let card = "# x\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n## Timeline\n";
    assert_eq!(
        append(card),
        format!(
            "# x\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n{LINE}\n\n## Timeline\n"
        )
    );
}

#[test]
fn crlf_card_keeps_crlf() {
    let card = "# x\r\n\r\nbody\r\n\r\n## Timeline\r\n";
    assert_eq!(
        append(card),
        format!("# x\r\n\r\nbody\r\n\r\n## History\r\n\r\n{LINE}\r\n\r\n## Timeline\r\n")
    );
    let card = "# x\r\n\r\n## History\r\n\r\n- a\r\n\r\n## Timeline\r\n";
    assert_eq!(
        append(card),
        format!("# x\r\n\r\n## History\r\n\r\n- a\r\n{LINE}\r\n\r\n## Timeline\r\n")
    );
}

#[test]
fn fenced_headings_are_not_sections() {
    let text = fs::read_to_string(Path::new(CARDS).join("fenced_headings.md")).unwrap();
    let real = "\n## Timeline\n\n### 2026-10-08T10:31:05";
    let want = text.replace(real, &format!("\n## History\n\n{LINE}\n{real}"));
    assert_ne!(want, text);
    assert_eq!(append(&text), want);
    let card = "# x\n\n```md\n## History\n```\n\n## Timeline\n";
    assert_eq!(
        append(card),
        format!("# x\n\n```md\n## History\n```\n\n## History\n\n{LINE}\n\n## Timeline\n")
    );
}

#[test]
fn missing_final_newline_is_added_before_the_line() {
    assert_eq!(
        append("# x\n\nbody"),
        format!("# x\n\nbody\n\n## History\n\n{LINE}\n")
    );
    assert_eq!(
        append("# x\n\n## History\n\n- a"),
        format!("# x\n\n## History\n\n- a\n{LINE}\n")
    );
}

#[test]
fn last_history_heading_before_timeline_is_the_section() {
    let card = "# x\n\n## History\nmy own notes\n\n## History\n\n- a\n\n## Timeline\n";
    assert_eq!(
        append(card),
        format!("# x\n\n## History\nmy own notes\n\n## History\n\n- a\n{LINE}\n\n## Timeline\n")
    );
}

#[test]
fn read_only_card_is_refused() {
    let card = "# x\n<<<<<<< HEAD\n\n## Timeline\n";
    let err = append_history("W-1.md", card.as_bytes(), LINE).unwrap_err();
    assert!(matches!(err, Error::Unreadable(_)), "{err:?}");
}

#[test]
fn body_ends_at_history_and_notes_ignore_it() {
    let with = "---\ncolumn: Doing\n---\n# x\n\nbody\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n## Timeline\n\n### 2026-10-27T11:00:00+03:00\n- Doing: d\n- Next: n\n";
    let without = with.replace(
        "## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n",
        "",
    );
    let id = CardId::parse("W-1").unwrap();
    let card = |t: &str| {
        parse(
            id,
            Path::new("W-1.md"),
            t.as_bytes(),
            "Todo",
            &TimeZone::UTC,
        )
        .card
    };
    let (a, b) = (card(with), card(&without));
    assert_eq!(a.body, "\nbody\n\n");
    assert_eq!(a.history, "- 2026-10-27T10:00:00+03:00 created in Todo");
    assert_eq!(b.history, "");
    assert_eq!((a.body, a.notes), (b.body, b.notes));
}

#[test]
fn heading_after_history_is_not_the_title() {
    let id = CardId::parse("W-1").unwrap();
    let text = "## History\n\n- a\n# late title\n";
    let c = parse(
        id,
        Path::new("W-1.md"),
        text.as_bytes(),
        "Todo",
        &TimeZone::UTC,
    )
    .card;
    // It ends the history and is body text again, not the title.
    assert_eq!(
        (c.title.as_str(), c.body.as_str()),
        ("(untitled)", "# late title\n")
    );
}

/// A card whose history is followed by a section added by hand above the timeline.
const SECTION_AFTER: &str = "---\ncolumn: Todo\n---\n# x\n\n## Goal\ngoal text\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n## Findings\nThe writer drops quotes.\n- [ ] escape quotes\n\n## Timeline\n\n### 2026-10-27T10:00:00+03:00\n- Doing: d\n";

#[test]
fn a_section_after_the_history_is_body_text_again() {
    let card = parse(
        CardId::parse("W-1").unwrap(),
        Path::new("W-1.md"),
        SECTION_AFTER.as_bytes(),
        "Todo",
        &TimeZone::UTC,
    )
    .card;
    assert!(card.body.contains("goal text"), "{:?}", card.body);
    assert!(
        card.body
            .contains("## Findings\nThe writer drops quotes.\n- [ ] escape quotes"),
        "{:?}",
        card.body
    );
    assert!(!card.body.contains("created in Todo"), "{:?}", card.body);
    assert_eq!(card.notes.len(), 1);
}

#[test]
fn an_event_after_a_section_that_follows_the_history_lands_in_the_history() {
    let want = SECTION_AFTER.replace(
        "created in Todo\n\n## Findings",
        &format!("created in Todo\n{LINE}\n\n## Findings"),
    );
    assert_eq!(append(SECTION_AFTER), want);
}
