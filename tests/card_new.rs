//! Rendering a new card file.

use std::path::Path;

use brain_swap::core::card_file::{parse, render_new};
use brain_swap::core::model::{CardId, NewCard};
use brain_swap::core::time::{format_stamp, parse_stamp};
use jiff::tz::TimeZone;

fn input(body: &str) -> NewCard {
    NewCard {
        title: "migrate invoices to v13".into(),
        template: "Feature".into(),
        column: "Todo".into(),
        created: parse_stamp("2026-10-08T10:02:11+03:00", &TimeZone::UTC).unwrap(),
        body: body.into(),
    }
}

fn text(card: &NewCard) -> (String, Vec<String>) {
    let (bytes, warnings) = render_new(card);
    (String::from_utf8(bytes).unwrap(), warnings)
}

const BODY: &str = "## Goal\n\n## Acceptance\n\n## Context\n";

/// The history and timeline every rendered `input` card ends with.
const TAIL: &str = "## History\n\n- 2026-10-08T10:02:11+03:00 created in Todo\n\n## Timeline\n";

#[test]
fn new_card_parses_back_to_rendered_values() {
    let new = input(BODY);
    let (bytes, _) = render_new(&new);
    let id = CardId::parse("W-12").unwrap();
    let c = parse(id, Path::new("W-12.md"), &bytes, "Done", &TimeZone::UTC).card;
    assert_eq!(c.title, new.title);
    assert_eq!(c.column, new.column);
    assert_eq!(c.template.as_deref(), Some("Feature"));
    assert_eq!(
        c.created.as_ref().map(format_stamp),
        Some(format_stamp(&new.created))
    );
    assert_eq!(c.body.trim(), new.body.trim());
    assert!(c.notes.is_empty());
}

#[test]
fn new_card_bytes_snapshot() {
    insta::assert_snapshot!("new_card", text(&input(BODY)).0);
}

#[test]
fn ts6_3_timeline_heading_in_body_dropped_with_warning() {
    let (t, warnings) = text(&input("## Goal\n## Timeline\nx\n"));
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines.iter().filter(|l| **l == "## Timeline").count(), 1);
    assert_eq!(lines.last(), Some(&"## Timeline"));
    assert!(lines.contains(&"x"));
    assert_eq!(warnings, vec!["## Timeline in body dropped".to_string()]);
}

#[test]
fn empty_body_renders_title_then_history_then_timeline() {
    let (t, _) = text(&input(""));
    let after = t.splitn(3, "---\n").nth(2).unwrap();
    assert_eq!(after, format!("# migrate invoices to v13\n\n{TAIL}"));
}

#[test]
fn new_card_history_holds_one_created_line_naming_its_column() {
    let mut new = input(BODY);
    new.column = "Doing".into();
    let (t, _) = text(&new);
    let history = t.split("## History\n").nth(1).unwrap();
    assert_eq!(
        history,
        "\n- 2026-10-08T10:02:11+03:00 created in Doing\n\n## Timeline\n"
    );
}

#[test]
fn new_card_is_utf8_markdown_with_one_title() {
    let (bytes, _) = render_new(&input(BODY));
    let t = String::from_utf8(bytes).unwrap();
    assert_eq!(t.lines().filter(|l| l.starts_with("# ")).count(), 1);
    assert!(!t.contains("W-12"));
}

#[test]
fn unclosed_fence_in_body_is_closed_before_timeline() {
    let (bytes, _) = render_new(&input("## Repro\n\n```sh\ncargo test billing\n"));
    let id = CardId::parse("W-12").unwrap();
    let parsed = parse(id, Path::new("W-12.md"), &bytes, "Todo", &TimeZone::UTC);
    let text = String::from_utf8(bytes).unwrap();
    assert!(!parsed.card.body.contains("## History"), "{text}");
    assert!(text.ends_with(&format!("```\n\n{TAIL}")), "{text}");
}

#[test]
fn ts6_3_fenced_timeline_line_in_body_is_kept() {
    let body = "## Repro\n\n```md\n# card\n\n## Timeline\n```\n";
    let (bytes, warnings) = render_new(&input(body));
    let id = CardId::parse("W-12").unwrap();
    let c = parse(id, Path::new("W-12.md"), &bytes, "Todo", &TimeZone::UTC).card;
    let text = String::from_utf8(bytes).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(c.body.trim(), body.trim(), "{text}");
    assert!(text.ends_with(&format!("```\n\n{TAIL}")), "{text}");
}
