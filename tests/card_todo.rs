//! Todo items of a card body: the scan, the toggle splice and the insert.

use std::path::Path;

use brain_swap::core::card_file::{add_todo, parse, todos, toggle_todo};
use brain_swap::core::error::Error;
use brain_swap::core::model::CardId;
use jiff::tz::TimeZone;

const CARD: &str = "---\ncolumn: Doing\n---\n# spec work\n\n## Plan\n- [ ] write spec\n  - [x] read the old one\n- [x] ask the owner\n* [ ] not a dash item\n- [X] not lower case\n-[ ] no space\n\n```\n- [ ] in a fence\n```\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n## Timeline\n\n### 2026-10-08T10:00:00+03:00\n- Doing: - [ ] in a note\n- Next: n\n- Watch out: w\n";

fn items(text: &str) -> Vec<(bool, String)> {
    let card = parse(
        CardId::parse("W-1").unwrap(),
        Path::new("W-1.md"),
        text.as_bytes(),
        "Todo",
        &TimeZone::UTC,
    )
    .card;
    todos(&card.body)
        .into_iter()
        .map(|t| (t.done, t.text))
        .collect()
}

#[test]
fn todo_items_are_the_dash_box_lines_of_the_body_in_file_order() {
    assert_eq!(
        items(CARD),
        [
            (false, "write spec".to_string()),
            (true, "read the old one".to_string()),
            (true, "ask the owner".to_string()),
        ]
    );
}

#[test]
fn todo_item_range_covers_its_line_without_the_line_end() {
    let body = "intro\n  - [ ] nested item\r\nlast\n";
    let t = &todos(body)[0];
    assert_eq!(&body[t.line.clone()], "  - [ ] nested item");
    assert!(!t.done);
}

#[test]
fn an_empty_box_is_an_item_with_empty_text() {
    assert_eq!(todos("- [ ]\n")[0].text, "");
    assert!(todos("- [ ]x\n").is_empty());
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

#[test]
fn toggle_flips_one_box_and_nothing_else() {
    let on = text(toggle_todo("W-1.md", CARD.as_bytes(), 0, "write spec").unwrap());
    assert_eq!(on, CARD.replacen("- [ ] write spec", "- [x] write spec", 1));
    let off = text(toggle_todo("W-1.md", on.as_bytes(), 0, "write spec").unwrap());
    assert_eq!(off, CARD);
    let nested = text(toggle_todo("W-1.md", CARD.as_bytes(), 1, "read the old one").unwrap());
    assert_eq!(nested, CARD.replacen("  - [x] read", "  - [ ] read", 1));
}

#[test]
fn toggle_keeps_crlf_line_ends() {
    let crlf = CARD.replace('\n', "\r\n");
    let on = text(toggle_todo("W-1.md", crlf.as_bytes(), 2, "ask the owner").unwrap());
    assert_eq!(
        on,
        crlf.replacen("- [x] ask the owner", "- [ ] ask the owner", 1)
    );
}

#[test]
fn toggle_refuses_an_item_that_changed() {
    for (index, expected) in [(0, "write the spec"), (3, "write spec")] {
        assert_eq!(
            toggle_todo("W-1.md", CARD.as_bytes(), index, expected),
            Err(Error::InvalidInput(
                "W-1.md: todo item changed, try again".into()
            )),
            "{index} {expected}"
        );
    }
}

#[test]
fn toggle_and_add_refuse_a_read_only_card() {
    let bad = CARD.replace("# spec work", "<<<<<<< ours\n# spec work");
    assert!(matches!(
        toggle_todo("W-1.md", bad.as_bytes(), 0, "write spec"),
        Err(Error::Unreadable(_))
    ));
    assert!(matches!(
        add_todo("W-1.md", bad.as_bytes(), "x"),
        Err(Error::Unreadable(_))
    ));
}

#[test]
fn added_item_follows_the_last_item_unindented() {
    let a = add_todo("W-1.md", CARD.as_bytes(), "run gate").unwrap();
    let want = CARD.replacen(
        "- [x] ask the owner\n",
        "- [x] ask the owner\n- [ ] run gate\n",
        1,
    );
    assert_eq!(text(a.bytes.clone()), want);
    assert_eq!(&a.bytes[a.inserted], b"- [ ] run gate\n");
}

#[test]
fn added_item_after_a_last_line_without_line_end() {
    let a = add_todo("W-1.md", b"# t\n- [ ] one", "two").unwrap();
    assert_eq!(text(a.bytes), "# t\n- [ ] one\n- [ ] two\n");
}

#[test]
fn first_item_goes_under_a_new_todo_heading_at_the_end_of_the_body() {
    let card = "---\ncolumn: Todo\n---\n# tidy\n\n## Goal\nship it\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n## Timeline\n";
    let a = add_todo("W-1.md", card.as_bytes(), "run gate").unwrap();
    assert_eq!(
        text(a.bytes),
        card.replacen("ship it\n", "ship it\n\n## Todo\n\n- [ ] run gate\n", 1)
    );
    let bare = "# tidy\n\n## Timeline\n";
    let a = add_todo("W-1.md", bare.as_bytes(), "run gate").unwrap();
    assert_eq!(
        text(a.bytes),
        "# tidy\n\n## Todo\n\n- [ ] run gate\n\n## Timeline\n"
    );
    let crlf = card.replace('\n', "\r\n");
    let a = add_todo("W-1.md", crlf.as_bytes(), "run gate").unwrap();
    assert_eq!(
        text(a.bytes),
        crlf.replacen(
            "ship it\r\n",
            "ship it\r\n\r\n## Todo\r\n\r\n- [ ] run gate\r\n",
            1
        )
    );
}

#[test]
fn a_fenced_box_does_not_count_as_the_last_item() {
    let card = "# t\n\n```\n- [ ] in a fence\n```\n";
    let a = add_todo("W-1.md", card.as_bytes(), "real").unwrap();
    assert_eq!(text(a.bytes), format!("{card}\n## Todo\n\n- [ ] real\n"));
}

#[test]
fn todos_of_a_section_after_the_history_count_and_toggle() {
    let card = "---\ncolumn: Doing\n---\n# x\n\n- [ ] first\n\n## History\n\n- 2026-10-27T10:00:00+03:00 created in Todo\n\n## Findings\n- [ ] escape quotes\n\n## Timeline\n";
    assert_eq!(
        items(card),
        [
            (false, "first".to_string()),
            (false, "escape quotes".to_string())
        ]
    );
    let toggled = text(toggle_todo("W-1.md", card.as_bytes(), 1, "escape quotes").unwrap());
    assert_eq!(
        toggled,
        card.replace("- [ ] escape quotes", "- [x] escape quotes")
    );
}

#[test]
fn added_item_follows_the_last_item_with_its_sub_bullets_and_continuation_lines() {
    let card = "---\ncolumn: Doing\n---\n# x\n\n- [ ] retry failed calls\n  - only for 5xx\n    and only twice\n  - at most 3 attempts\nnext paragraph\n\n## Timeline\n";
    let a = add_todo("W-1.md", card.as_bytes(), "write").unwrap();
    assert_eq!(
        text(a.bytes),
        card.replace(
            "  - at most 3 attempts\n",
            "  - at most 3 attempts\n- [ ] write\n"
        )
    );
}

#[test]
fn boxes_in_a_fence_indented_under_a_list_item_are_not_items() {
    let card = "---\ncolumn: Doing\n---\n# x\n\n- [ ] real\n1. Put this in the PR template:\n   ```markdown\n   - [ ] tests pass\n   ```\n\n## Timeline\n";
    assert_eq!(items(card), [(false, "real".to_string())]);
    let a = add_todo("W-1.md", card.as_bytes(), "ask review").unwrap();
    assert_eq!(
        text(a.bytes),
        card.replace("- [ ] real\n", "- [ ] real\n- [ ] ask review\n")
    );
}
