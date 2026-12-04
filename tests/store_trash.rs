//! Trashing a card and restoring it.

mod common;

use brain_swap::core::board::{TRASH_DIR, load, load_trash};
use brain_swap::core::error::Error;
use brain_swap::core::model::{Board, CardId};
use brain_swap::core::store::{CreateRequest, create, move_card, restore_card, trash_card};
use brain_swap::core::template::{builtins, find};
use common::bytes::with_history;
use common::env::core_env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const NOW: &str = "2026-10-08T11:52:00+03:00";
const WORK_4_9: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/boards/work_example"
);

/// A temp home holding a copy of `work_example` at `<home>/work`.
fn copy() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    fs::create_dir(&dir).unwrap();
    for e in fs::read_dir(WORK_4_9).unwrap() {
        let e = e.unwrap();
        fs::copy(e.path(), dir.join(e.file_name())).unwrap();
    }
    (tmp, dir)
}

fn board(home: &Path, dir: &Path) -> Board {
    load("work", dir, &core_env(home, NOW)).unwrap()
}

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// Every file under `dir`, the trash folder included, with its bytes, sorted by path.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut v = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                let b = fs::read(&p).unwrap();
                v.push((p, b));
            }
        }
    }
    v.sort();
    v
}

fn trashed(at: &str) -> String {
    format!("- {at} trashed")
}

fn restored(at: &str) -> String {
    format!("- {at} restored")
}

/// Creates a Feature card titled `title` and returns its ID.
fn new_card(home: &Path, dir: &Path, title: &str) -> CardId {
    let template = find(&builtins(), "Feature").unwrap().clone();
    let req = CreateRequest {
        title,
        template: &template,
        column: None,
        body: None,
    };
    let env = core_env(home, NOW);
    create(&env, &board(home, dir), &req).unwrap().card.id
}

#[test]
fn trash_moves_the_card_file_into_trash_and_records_trashed() {
    let (tmp, dir) = copy();
    let before = fs::read_to_string(dir.join("W-12.md")).unwrap();
    let b = board(tmp.path(), &dir);
    trash_card(&core_env(tmp.path(), NOW), &b, id("W-12")).unwrap();
    assert!(!dir.join("W-12.md").exists());
    assert_eq!(
        fs::read_to_string(dir.join(TRASH_DIR).join("W-12.md")).unwrap(),
        with_history(&before, &[&trashed(NOW)])
    );
    assert!(board(tmp.path(), &dir).card(id("W-12")).is_none());
}

#[test]
fn trashed_card_number_is_not_reused() {
    let (tmp, dir) = copy();
    let b = board(tmp.path(), &dir);
    trash_card(&core_env(tmp.path(), NOW), &b, id("W-12")).unwrap();
    assert_eq!(new_card(tmp.path(), &dir, "next task"), id("W-13"));
}

#[test]
fn trashed_card_number_is_not_reused_on_a_board_without_next() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    fs::create_dir(&dir).unwrap();
    for n in [1, 2] {
        let text = format!("---\ncolumn: Todo\n---\n# card {n}\n");
        fs::write(dir.join(format!("W-{n}.md")), text).unwrap();
    }
    let b = board(tmp.path(), &dir);
    trash_card(&core_env(tmp.path(), NOW), &b, id("W-2")).unwrap();
    assert_eq!(new_card(tmp.path(), &dir, "next task"), id("W-3"));
}

#[test]
fn trash_of_a_missing_card_is_not_found() {
    let (tmp, dir) = copy();
    let before = files(&dir);
    let b = board(tmp.path(), &dir);
    let e = trash_card(&core_env(tmp.path(), NOW), &b, id("W-99")).unwrap_err();
    assert_eq!(e, Error::NotFound("W-99 not found".into()));
    assert_eq!(files(&dir), before);
}

#[test]
fn trash_refuses_a_read_only_card_and_changes_nothing() {
    let (tmp, dir) = copy();
    let path = dir.join("W-12.md");
    let text = fs::read_to_string(&path).unwrap() + "<<<<<<< ours\n";
    fs::write(&path, &text).unwrap();
    let before = files(&dir);
    let b = board(tmp.path(), &dir);
    let e = trash_card(&core_env(tmp.path(), NOW), &b, id("W-12")).unwrap_err();
    let line = text.lines().count();
    let want = format!("W-12.md:{line}: conflict marker, read only");
    assert_eq!(e, Error::Unreadable(want));
    assert_eq!(files(&dir), before);
}

#[test]
fn trash_never_replaces_a_card_already_in_the_trash() {
    let (tmp, dir) = copy();
    fs::create_dir(dir.join(TRASH_DIR)).unwrap();
    fs::write(dir.join(TRASH_DIR).join("W-12.md"), "older copy\n").unwrap();
    let before = files(&dir);
    let b = board(tmp.path(), &dir);
    assert!(trash_card(&core_env(tmp.path(), NOW), &b, id("W-12")).is_err());
    assert_eq!(files(&dir), before);
}

#[test]
fn restore_moves_the_card_back_into_the_column_and_records_restored() {
    let (tmp, dir) = copy();
    let before = fs::read_to_string(dir.join("W-12.md")).unwrap();
    let env = core_env(tmp.path(), NOW);
    let b = board(tmp.path(), &dir);
    trash_card(&env, &b, id("W-12")).unwrap();
    let card = restore_card(&env, &b, id("W-12"), "Todo").unwrap();
    assert_eq!((card.id, card.column.as_str()), (id("W-12"), "Todo"));
    assert!(!dir.join(TRASH_DIR).join("W-12.md").exists());
    let moved = before.replacen("column: Doing\n", "column: Todo\n", 1);
    assert_eq!(
        fs::read_to_string(dir.join("W-12.md")).unwrap(),
        with_history(&moved, &[&trashed(NOW), &restored(NOW)])
    );
    let after = board(tmp.path(), &dir);
    assert_eq!(after.card(id("W-12")).unwrap().column, "Todo");
}

#[test]
fn restore_matches_the_column_ignoring_case() {
    let (tmp, dir) = copy();
    let env = core_env(tmp.path(), NOW);
    let b = board(tmp.path(), &dir);
    trash_card(&env, &b, id("W-11")).unwrap();
    let card = restore_card(&env, &b, id("W-11"), "doing").unwrap();
    assert_eq!(card.column, "Doing");
    let text = fs::read_to_string(dir.join("W-11.md")).unwrap();
    assert!(text.contains("\ncolumn: Doing\n"), "{text}");
}

#[test]
fn restore_into_the_stored_column_still_records_restored() {
    let (tmp, dir) = copy();
    let before = fs::read_to_string(dir.join("W-12.md")).unwrap();
    let env = core_env(tmp.path(), NOW);
    let b = board(tmp.path(), &dir);
    trash_card(&env, &b, id("W-12")).unwrap();
    restore_card(&env, &b, id("W-12"), "Doing").unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("W-12.md")).unwrap(),
        with_history(&before, &[&trashed(NOW), &restored(NOW)])
    );
}

#[test]
fn restore_to_an_unknown_column_fails_as_move_does_and_keeps_the_card_in_trash() {
    let (tmp, dir) = copy();
    let env = core_env(tmp.path(), NOW);
    let b = board(tmp.path(), &dir);
    let moved = move_card(&env, &b, id("W-11"), "Nope").unwrap_err();
    trash_card(&env, &b, id("W-12")).unwrap();
    let before = files(&dir);
    let e = restore_card(&env, &b, id("W-12"), "Nope").unwrap_err();
    assert_eq!(e, moved);
    assert_eq!(files(&dir), before);
}

#[test]
fn restore_of_a_card_not_in_the_trash_is_not_found() {
    let (tmp, dir) = copy();
    let before = files(&dir);
    let b = board(tmp.path(), &dir);
    let e = restore_card(&core_env(tmp.path(), NOW), &b, id("W-9"), "Todo").unwrap_err();
    assert_eq!(e, Error::NotFound("W-9 not found".into()));
    assert_eq!(files(&dir), before);
}

#[test]
fn restore_refuses_a_read_only_card_and_keeps_it_in_trash() {
    let (tmp, dir) = copy();
    fs::create_dir(dir.join(TRASH_DIR)).unwrap();
    let path = dir.join(TRASH_DIR).join("W-5.md");
    fs::write(&path, "---\ncolumn: Todo\n---\n# x\n<<<<<<< ours\n").unwrap();
    let before = files(&dir);
    let b = board(tmp.path(), &dir);
    let e = restore_card(&core_env(tmp.path(), NOW), &b, id("W-5"), "Doing").unwrap_err();
    let want = "W-5.md:5: conflict marker, read only".to_string();
    assert_eq!(e, Error::Unreadable(want));
    assert_eq!(files(&dir), before);
}

#[test]
fn restore_never_replaces_a_card_on_the_board() {
    let (tmp, dir) = copy();
    fs::create_dir(dir.join(TRASH_DIR)).unwrap();
    fs::write(
        dir.join(TRASH_DIR).join("W-12.md"),
        "---\ncolumn: Todo\n---\n# older copy\n",
    )
    .unwrap();
    let before = files(&dir);
    let b = board(tmp.path(), &dir);
    let env = core_env(tmp.path(), NOW);
    assert!(restore_card(&env, &b, id("W-12"), "Done").is_err());
    assert_eq!(files(&dir), before);
}

#[test]
fn trash_lists_cards_newest_trashed_first() {
    let (tmp, dir) = copy();
    let env = core_env(tmp.path(), NOW);
    let b = board(tmp.path(), &dir);
    for card in ["W-9", "W-12", "W-11"] {
        trash_card(&env, &b, id(card)).unwrap();
    }
    let at = |card: &str, secs: u64| {
        let f = fs::File::options()
            .write(true)
            .open(dir.join(TRASH_DIR).join(format!("{card}.md")))
            .unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    };
    at("W-9", 300);
    at("W-12", 100);
    at("W-11", 200);
    let cards = load_trash(&b, &env).unwrap();
    let rows: Vec<(String, &str)> = cards
        .iter()
        .map(|c| (c.id.to_string(), c.title.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("W-9".to_string(), "bump rust-version to 1.89"),
            ("W-11".to_string(), "invoice PDF shows the wrong VAT"),
            ("W-12".to_string(), "migrate invoices to v13"),
        ]
    );
}

#[test]
fn trash_without_a_trash_folder_is_empty() {
    let (tmp, dir) = copy();
    let b = board(tmp.path(), &dir);
    assert_eq!(load_trash(&b, &core_env(tmp.path(), NOW)).unwrap(), []);
}
