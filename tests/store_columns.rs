//! Editing a board's columns: add, move, rename and remove, written to `board.md`.

mod common;

use brain_swap::core::board::load;
use brain_swap::core::board_file::ColumnOp;
use brain_swap::core::error::Error;
use brain_swap::core::model::{Board, CardId};
use brain_swap::core::store::{CreateRequest, create, edit_columns};
use brain_swap::core::template::builtins;
use common::env::core_env;
use std::fs;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-08T11:52:00+03:00";
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/boards");

/// A temp home holding a copy of fixture board `name` at `<home>/work`.
fn copy(name: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    fs::create_dir(&dir).unwrap();
    for e in fs::read_dir(Path::new(FIXTURES).join(name)).unwrap() {
        let e = e.unwrap();
        fs::copy(e.path(), dir.join(e.file_name())).unwrap();
    }
    (tmp, dir)
}

/// `work_example` with `columns:` set to `columns`.
fn with_columns(columns: &str) -> (tempfile::TempDir, PathBuf) {
    let (tmp, dir) = copy("work_example");
    let md = format!("---\nletter: W\ncolumns: {columns}\nnext: 13\n---\n# work\n");
    fs::write(dir.join("board.md"), md).unwrap();
    (tmp, dir)
}

fn board(home: &Path, dir: &Path) -> Board {
    load("work", dir, &core_env(home, NOW)).unwrap()
}

fn edit(tmp: &tempfile::TempDir, dir: &Path, op: ColumnOp) -> Result<(), Error> {
    edit_columns(&core_env(tmp.path(), NOW), &board(tmp.path(), dir), &op)
}

fn board_md(dir: &Path) -> String {
    fs::read_to_string(dir.join("board.md")).unwrap()
}

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

fn add(after: &str, name: &str) -> ColumnOp {
    ColumnOp::Add {
        after: after.into(),
        name: name.into(),
    }
}

fn mv(name: &str, up: bool) -> ColumnOp {
    ColumnOp::Move {
        name: name.into(),
        up,
    }
}

fn rename(from: &str, to: &str) -> ColumnOp {
    ColumnOp::Rename {
        from: from.into(),
        to: to.into(),
    }
}

fn remove(name: &str) -> ColumnOp {
    ColumnOp::Remove { name: name.into() }
}

fn refused(text: &str) -> Error {
    Error::InvalidInput(text.into())
}

#[test]
fn adding_a_column_after_doing_puts_it_before_done() {
    let (tmp, dir) = copy("work_example");
    edit(&tmp, &dir, add("Doing", "Review")).unwrap();
    assert_eq!(
        board_md(&dir),
        "---\nletter: W\ncolumns: Todo, Doing, Review, Done\nnext: 13\n---\n# work\n"
    );
    assert_eq!(
        board(tmp.path(), &dir).meta.columns,
        ["Todo", "Doing", "Review", "Done"]
    );
}

#[test]
fn a_new_column_name_is_trimmed() {
    let (tmp, dir) = copy("work_example");
    edit(&tmp, &dir, add("Todo", "  Review ")).unwrap();
    assert!(board_md(&dir).contains("\ncolumns: Todo, Review, Doing, Done\n"));
}

#[test]
fn a_middle_column_moves_among_the_middle_columns() {
    let (tmp, dir) = with_columns("Todo, Doing, Review, Done");
    edit(&tmp, &dir, mv("Review", true)).unwrap();
    assert!(board_md(&dir).contains("\ncolumns: Todo, Review, Doing, Done\n"));
    edit(&tmp, &dir, mv("review", false)).unwrap();
    assert!(board_md(&dir).contains("\ncolumns: Todo, Doing, Review, Done\n"));
}

#[test]
fn the_first_and_last_columns_never_move() {
    let (tmp, dir) = with_columns("Todo, Doing, Review, Done");
    let before = board_md(&dir);
    for op in [
        mv("Todo", true),
        mv("Todo", false),
        mv("Done", true),
        mv("Done", false),
        mv("Doing", true),
        mv("Review", false),
    ] {
        assert_eq!(
            edit(&tmp, &dir, op.clone()),
            Err(refused("the first and last columns stay in place")),
            "{op:?}"
        );
        assert_eq!(board_md(&dir), before, "{op:?}");
    }
}

#[test]
fn nothing_is_added_after_the_last_column() {
    let (tmp, dir) = copy("work_example");
    let before = board_md(&dir);
    assert_eq!(
        edit(&tmp, &dir, add("Done", "Archive")),
        Err(refused("the first and last columns stay in place"))
    );
    assert_eq!(board_md(&dir), before);
}

#[test]
fn the_first_and_last_columns_cannot_be_removed() {
    let (tmp, dir) = with_columns("Todo, Doing, Review, Done");
    fs::remove_file(dir.join("W-11.md")).unwrap();
    fs::remove_file(dir.join("W-9.md")).unwrap();
    let before = board_md(&dir);
    for name in ["Todo", "Done"] {
        assert_eq!(
            edit(&tmp, &dir, remove(name)),
            Err(refused("the first and last columns cannot be removed")),
            "{name}"
        );
    }
    assert_eq!(board_md(&dir), before);
}

#[test]
fn a_board_keeps_at_least_three_columns() {
    let (tmp, dir) = copy("work_example");
    fs::remove_file(dir.join("W-12.md")).unwrap();
    let before = board_md(&dir);
    assert_eq!(
        edit(&tmp, &dir, remove("Doing")),
        Err(refused("a board keeps at least 3 columns"))
    );
    assert_eq!(board_md(&dir), before);
}

#[test]
fn a_column_with_cards_is_not_removed_even_when_a_card_arrived_after_loading() {
    let (tmp, dir) = with_columns("Todo, Doing, Review, Done");
    let loaded = board(tmp.path(), &dir);
    assert!(loaded.cards_in(2).is_empty());
    let before = board_md(&dir);
    // Moved into Review by another process after the board was loaded.
    fs::write(dir.join("W-20.md"), "---\ncolumn: review\n---\n# late\n").unwrap();
    let env = core_env(tmp.path(), NOW);
    assert_eq!(
        edit_columns(&env, &loaded, &remove("Review")),
        Err(refused("Review has cards"))
    );
    assert_eq!(board_md(&dir), before);
}

#[test]
fn an_empty_middle_column_is_removed() {
    let (tmp, dir) = with_columns("Todo, Doing, Review, Done");
    edit(&tmp, &dir, remove("Review")).unwrap();
    assert_eq!(
        board_md(&dir),
        "---\nletter: W\ncolumns: Todo, Doing, Done\nnext: 13\n---\n# work\n"
    );
}

#[test]
fn renaming_a_column_moves_its_cards_with_it_and_records_no_event() {
    let (tmp, dir) = copy("work_example");
    let w12 = fs::read_to_string(dir.join("W-12.md")).unwrap();
    let w13 = "---\ncolumn: doing\n---\n# lower case\n\n## Timeline\n";
    fs::write(dir.join("W-13.md"), w13).unwrap();
    let others = ["W-11.md", "W-9.md"].map(|f| fs::read(dir.join(f)).unwrap());
    edit(&tmp, &dir, rename("Doing", "Active")).unwrap();
    assert!(board_md(&dir).contains("\ncolumns: Todo, Active, Done\n"));
    assert_eq!(
        fs::read_to_string(dir.join("W-12.md")).unwrap(),
        w12.replacen("column: Doing\n", "column: Active\n", 1)
    );
    assert_eq!(
        fs::read_to_string(dir.join("W-13.md")).unwrap(),
        w13.replacen("column: doing\n", "column: Active\n", 1)
    );
    assert_eq!(
        ["W-11.md", "W-9.md"].map(|f| fs::read(dir.join(f)).unwrap()),
        others
    );
    let b = board(tmp.path(), &dir);
    let mut active: Vec<CardId> = b.cards_in(1).iter().map(|c| c.id).collect();
    active.sort();
    assert_eq!(active, [id("W-12"), id("W-13")]);
}

#[test]
fn renaming_the_first_column_keeps_its_cards_first_and_new_cards_go_there() {
    let (tmp, dir) = copy("hand_edit");
    edit(&tmp, &dir, rename("Todo", "Backlog")).unwrap();
    let b = board(tmp.path(), &dir);
    assert_eq!(b.meta.columns, ["Backlog", "Doing", "Done"]);
    let first: Vec<CardId> = b.cards_in(0).iter().map(|c| c.id).collect();
    assert_eq!(first.len(), 2);
    assert!(first.contains(&id("W-11")) && first.contains(&id("W-20")));
    let template = &builtins()[0];
    let req = CreateRequest {
        title: "fresh",
        template,
        column: None,
        body: None,
    };
    let created = create(&core_env(tmp.path(), NOW), &b, &req).unwrap();
    assert_eq!(created.card.column, "Backlog");
    let b = board(tmp.path(), &dir);
    assert!(b.cards_in(0).iter().any(|c| c.id == created.card.id));
}

#[test]
fn a_column_name_is_unique_ignoring_case_without_commas_and_not_empty() {
    let (tmp, dir) = copy("work_example");
    let before = board_md(&dir);
    for (name, why) in [
        ("done", "column Done already exists"),
        ("a, b", "column name has a comma"),
        ("", "column name is empty"),
        ("   ", "column name is empty"),
    ] {
        assert_eq!(
            edit(&tmp, &dir, rename("Doing", name)),
            Err(refused(why)),
            "{name:?}"
        );
        assert_eq!(
            edit(&tmp, &dir, add("Todo", name)),
            Err(refused(why)),
            "{name:?}"
        );
    }
    assert_eq!(board_md(&dir), before);
    assert_eq!(
        fs::read_to_string(dir.join("W-12.md")).unwrap(),
        fs::read_to_string(Path::new(FIXTURES).join("work_example/W-12.md")).unwrap()
    );
}

#[test]
fn a_column_may_be_renamed_to_another_case_of_its_own_name() {
    let (tmp, dir) = copy("work_example");
    edit(&tmp, &dir, rename("Doing", "DOING")).unwrap();
    assert!(board_md(&dir).contains("\ncolumns: Todo, DOING, Done\n"));
    assert!(
        fs::read_to_string(dir.join("W-12.md"))
            .unwrap()
            .contains("\ncolumn: DOING\n")
    );
}

#[test]
fn editing_columns_without_a_columns_line_adds_one_and_keeps_the_other_fields() {
    let (tmp, dir) = copy("work_example");
    fs::write(
        dir.join("board.md"),
        "---\nletter: W\nnext: 13\n---\n# work\n",
    )
    .unwrap();
    edit(&tmp, &dir, add("Doing", "Review")).unwrap();
    assert_eq!(
        board_md(&dir),
        "---\nletter: W\nnext: 13\ncolumns: Todo, Doing, Review, Done\n---\n# work\n"
    );
}

#[test]
fn editing_columns_without_board_md_creates_it() {
    let (tmp, dir) = copy("work_example");
    fs::remove_file(dir.join("board.md")).unwrap();
    edit(&tmp, &dir, add("Doing", "Review")).unwrap();
    assert_eq!(
        board_md(&dir),
        "---\ncolumns: Todo, Doing, Review, Done\n---\n"
    );
}

#[test]
fn a_rename_with_a_read_only_card_changes_nothing_and_names_the_card() {
    let (tmp, dir) = copy("work_example");
    let w13 = "---\ncolumn: Doing\n---\n# conflicted\n<<<<<<< ours\n";
    fs::write(dir.join("W-13.md"), w13).unwrap();
    let (md, w12) = (board_md(&dir), fs::read(dir.join("W-12.md")).unwrap());
    assert_eq!(
        edit(&tmp, &dir, rename("Doing", "Active")),
        Err(Error::Unreadable(
            "W-13.md:5: conflict marker, read only".into()
        ))
    );
    assert_eq!(board_md(&dir), md);
    assert_eq!(fs::read(dir.join("W-12.md")).unwrap(), w12);
    assert_eq!(fs::read_to_string(dir.join("W-13.md")).unwrap(), w13);
}

#[test]
fn an_unreadable_board_md_is_never_rewritten() {
    let (tmp, dir) = copy("work_example");
    fs::write(dir.join("board.md"), "---\nletter W\n---\n").unwrap();
    let r = edit(&tmp, &dir, add("Doing", "Review"));
    assert!(matches!(r, Err(Error::Unreadable(_))), "{r:?}");
    assert_eq!(board_md(&dir), "---\nletter W\n---\n");
}
