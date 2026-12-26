//! `restore`, and a trashed card unseen by every other command.

mod common;

use common::bytes::with_history;
use common::cli::Sandbox;
use std::fs;
use std::path::PathBuf;
use std::process::Output;

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

fn sandbox() -> Sandbox {
    let s = Sandbox::new();
    s.write_config();
    s.copy_board("work", "work");
    s
}

fn run(s: &Sandbox, args: &[&str], code: i32) -> Output {
    s.cmd(args).assert().code(code).get_output().clone()
}

fn card(s: &Sandbox, id: &str) -> PathBuf {
    s.root().join(format!("boards/work/{id}.md"))
}

fn trashed(s: &Sandbox, id: &str) -> PathBuf {
    s.root().join(format!("boards/work/trash/{id}.md"))
}

/// Moves card `id` of board `work` into its trash folder and returns its bytes.
fn trash(s: &Sandbox, id: &str) -> String {
    fs::create_dir_all(s.root().join("boards/work/trash")).unwrap();
    fs::rename(card(s, id), trashed(s, id)).unwrap();
    fs::read_to_string(trashed(s, id)).unwrap()
}

#[test]
fn restore_moves_the_card_back_into_the_column_and_records_restored() {
    let s = sandbox();
    let before = trash(&s, "W-12");
    let out = run(&s, &["restore", "W-12", "Todo"], 0);
    assert_eq!(text(&out.stdout), "restored W-12 to Todo\n");
    assert!(!trashed(&s, "W-12").exists());
    let moved = before.replacen("column: Doing\n", "column: Todo\n", 1);
    let line = "- 2026-10-08T08:52:00+00:00 restored";
    assert_eq!(
        fs::read_to_string(card(&s, "W-12")).unwrap(),
        with_history(&moved, &[line])
    );
    let ls = text(&run(&s, &["ls"], 0).stdout);
    assert!(ls.contains("W-12 migrate invoices to v13 [Todo]"), "{ls}");
}

#[test]
fn restore_json_returns_the_card() {
    let s = sandbox();
    trash(&s, "W-12");
    let out = run(&s, &["--json", "restore", "w-12", "todo"], 0);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let c = &v["card"];
    assert_eq!(c["id"], "W-12");
    assert_eq!(c["column"], "Todo");
    assert_eq!(c["open"], true);
    assert!(card(&s, "W-12").exists());
}

#[test]
fn restore_of_a_card_not_in_the_trash_exits_3() {
    let s = sandbox();
    let before = fs::read(card(&s, "W-9")).unwrap();
    for id in ["W-9", "W-99", "Z-1"] {
        let out = run(&s, &["restore", id, "Todo"], 3);
        assert_eq!(text(&out.stderr), format!("brain-swap: {id} not found\n"));
    }
    let out = run(&s, &["--json", "restore", "W-9", "Todo"], 3);
    let stdout = text(&out.stdout);
    assert!(stdout.contains("\"code\":\"not_found\""), "{stdout}");
    assert_eq!(fs::read(card(&s, "W-9")).unwrap(), before);
}

#[test]
fn restore_to_an_unknown_column_fails_as_move_does() {
    let s = sandbox();
    let moved = run(&s, &["move", "W-11", "Nope"], 3);
    let before = trash(&s, "W-12");
    let out = run(&s, &["restore", "W-12", "Nope"], 3);
    assert_eq!(text(&out.stderr), text(&moved.stderr));
    assert_eq!(fs::read_to_string(trashed(&s, "W-12")).unwrap(), before);
    assert!(!card(&s, "W-12").exists());
}

#[test]
fn trashed_card_is_not_listed() {
    let s = sandbox();
    trash(&s, "W-12");
    for args in [
        &["ls"][..],
        &["ls", "--open"],
        &["ls", "--guess"],
        &["context", "--session", "s9"],
    ] {
        let out = text(&run(&s, args, 0).stdout);
        assert!(!out.contains("W-12"), "{args:?}: {out}");
        assert!(
            out.contains("W-7 fix rounding in act export"),
            "{args:?}: {out}"
        );
    }
}

#[test]
fn only_restore_finds_a_trashed_card() {
    let s = sandbox();
    trash(&s, "W-12");
    let before = fs::read(trashed(&s, "W-12")).unwrap();
    for args in [
        &["show", "W-12"][..],
        &["jump", "W-12"],
        &["locate", "W-12"],
        &["move", "W-12", "Done"],
        &["link", "W-12", "--session", "s9"],
        &["park", "--card", "W-12"],
    ] {
        let out = s.cmd(args).write_stdin("Doing: x\n").assert().code(3);
        let err = text(&out.get_output().stderr);
        assert_eq!(err, "brain-swap: W-12 not found\n", "{args:?}");
    }
    assert_eq!(fs::read(trashed(&s, "W-12")).unwrap(), before);
}
