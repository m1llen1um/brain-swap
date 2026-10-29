//! Toggling and adding todo items through the store.

mod common;

use brain_swap::core::board::load;
use brain_swap::core::error::Error;
use brain_swap::core::model::{Board, CardId};
use brain_swap::core::store::{add_todo, toggle_todo};
use common::env::core_env;
use std::fs;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-08T11:52:00+03:00";
const EDITED: &str = "- 2026-10-08T11:52:00+03:00 edited";
const W4: &str = "---\ncolumn: Todo\ntemplate: Feature\ncreated: 2026-10-08T09:00:00+03:00\n---\n# write the spec\n\n## Plan\n- [ ] write spec\n- [x] ask the owner\n\n## History\n\n- 2026-10-08T09:00:00+03:00 created in Todo\n\n## Timeline\n";

/// A temp home with a board `work` at `<home>/work` holding W-4 as `text`.
fn board_with(text: &str) -> (tempfile::TempDir, Board, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("board.md"), "---\nletter: W\nnext: 5\n---\n").unwrap();
    fs::write(dir.join("W-4.md"), text).unwrap();
    let board = load("work", &dir, &core_env(tmp.path(), NOW)).unwrap();
    (tmp, board, dir.join("W-4.md"))
}

fn w4() -> CardId {
    CardId::parse("W-4").unwrap()
}

fn env(home: &Path) -> brain_swap::core::env::Env {
    core_env(home, NOW)
}

/// `W4` with the `edited` line after its `created` line.
fn edited(text: &str) -> String {
    text.replacen(
        "created in Todo\n",
        &format!("created in Todo\n{EDITED}\n"),
        1,
    )
}

#[test]
fn toggle_ticks_the_item_and_records_edited() {
    let (tmp, board, path) = board_with(W4);
    let card = toggle_todo(&env(tmp.path()), &board, w4(), 0, "write spec").unwrap();
    let want = edited(&W4.replacen("- [ ] write spec", "- [x] write spec", 1));
    assert_eq!(fs::read_to_string(&path).unwrap(), want);
    assert!(card.body.contains("- [x] write spec"));
}

#[test]
fn toggle_on_a_ticked_item_unticks_it() {
    let (tmp, board, path) = board_with(W4);
    toggle_todo(&env(tmp.path()), &board, w4(), 1, "ask the owner").unwrap();
    let want = edited(&W4.replacen("- [x] ask the owner", "- [ ] ask the owner", 1));
    assert_eq!(fs::read_to_string(&path).unwrap(), want);
}

#[test]
fn toggle_of_an_item_changed_on_disk_writes_nothing() {
    let (tmp, board, path) = board_with(W4);
    let changed = W4.replacen("write spec", "write the spec", 1);
    fs::write(&path, &changed).unwrap();
    let r = toggle_todo(&env(tmp.path()), &board, w4(), 0, "write spec");
    assert_eq!(
        r.map(|_| ()),
        Err(Error::InvalidInput(
            "W-4.md: todo item changed, try again".into()
        ))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
}

#[test]
fn add_puts_the_item_after_the_last_one_and_records_edited() {
    let (tmp, board, path) = board_with(W4);
    let card = add_todo(&env(tmp.path()), &board, w4(), "run gate").unwrap();
    let want = edited(&W4.replacen(
        "- [x] ask the owner\n",
        "- [x] ask the owner\n- [ ] run gate\n",
        1,
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), want);
    assert!(card.body.contains("- [ ] run gate"));
}

#[test]
fn first_item_ends_the_body_under_a_todo_heading_before_history_and_timeline() {
    let plain = W4.replace("- [ ] write spec\n- [x] ask the owner\n", "ship it\n");
    let (tmp, board, path) = board_with(&plain);
    let card = add_todo(&env(tmp.path()), &board, w4(), "run gate").unwrap();
    assert!(
        card.body
            .trim_end()
            .ends_with("ship it\n\n## Todo\n\n- [ ] run gate"),
        "{:?}",
        card.body
    );
    let text = fs::read_to_string(&path).unwrap();
    let (todo, history, timeline) = (
        text.find("## Todo").unwrap(),
        text.find("## History").unwrap(),
        text.find("## Timeline").unwrap(),
    );
    assert!(todo < history && history < timeline, "{text}");
    assert!(
        text.contains(&format!("created in Todo\n{EDITED}\n")),
        "{text}"
    );
}

#[test]
fn todo_writes_refuse_a_read_only_card() {
    let bad = W4.replace("# write the spec", "<<<<<<< ours\n# write the spec");
    let (tmp, board, path) = board_with(&bad);
    let e = env(tmp.path());
    assert!(matches!(
        toggle_todo(&e, &board, w4(), 0, "write spec"),
        Err(Error::Unreadable(_))
    ));
    assert!(matches!(
        add_todo(&e, &board, w4(), "x"),
        Err(Error::Unreadable(_))
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), bad);
}

#[test]
fn todo_writes_on_a_missing_card_are_not_found() {
    let (tmp, board, path) = board_with(W4);
    fs::remove_file(path).unwrap();
    let e = env(tmp.path());
    let missing = Err(Error::NotFound("W-4 not found".into()));
    assert_eq!(
        toggle_todo(&e, &board, w4(), 0, "write spec").map(|_| ()),
        missing
    );
    assert_eq!(add_todo(&e, &board, w4(), "x").map(|_| ()), missing);
}
