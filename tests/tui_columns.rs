//! `c` opens the column editor: add, move, rename and remove columns, each written at once.

mod common;

use brain_swap::core::board_file::ColumnOp;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Effect, Input, Mode, Selection};
use brain_swap::tui::runtime::Runtime;
use common::tui::{TuiFixture, assert_no_colour, key, modal, press, render, rows};
use ratatui::backend::TestBackend;
use std::fs;

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// `work_example` with `columns:` set to `columns`.
fn with_columns(columns: &str) -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    let md = format!("---\nletter: W\ncolumns: {columns}\nnext: 13\n---\n# work\n");
    fs::write(fx.board_dir.join("board.md"), md).unwrap();
    fx
}

fn board_md(fx: &TuiFixture) -> String {
    fs::read_to_string(fx.board_dir.join("board.md")).unwrap()
}

fn columns_line(fx: &TuiFixture) -> String {
    let md = board_md(fx);
    md.lines()
        .find_map(|l| l.strip_prefix("columns: "))
        .unwrap_or_default()
        .to_string()
}

/// Each key, then each character of `text` typed, as the runtime gets them.
fn keys(rt: &mut Runtime<TestBackend>, keys: &[&str]) {
    for k in keys {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
}

fn typed(rt: &mut Runtime<TestBackend>, text: &str) {
    for c in text.chars() {
        rt.dispatch(Input::Key(key(&c.to_string())));
    }
}

/// The runtime of `fx` with the editor open on column `sel`.
fn editor(fx: &TuiFixture, sel: usize) -> Runtime<TestBackend> {
    let (mut rt, _, _) = fx.runtime(80, 24);
    keys(&mut rt, &["c", "k", "k", "k", "k"]);
    for _ in 0..sel {
        keys(&mut rt, &["j"]);
    }
    assert_eq!(rt.app().mode, Mode::Columns { sel });
    rt
}

fn screen(app: &App) -> Vec<String> {
    let buf = render(app, 80, 24);
    assert_no_colour(&buf);
    rows(&buf)
}

/// The rows of the box the mode opens in, at 80x24.
fn boxed(app: &App) -> Vec<String> {
    let buf = render(app, 80, 24);
    assert_no_colour(&buf);
    modal(&buf)
}

#[test]
fn c_opens_the_editor_on_the_focused_column_listing_each_with_its_cards() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    assert_eq!(press(&mut app, &["c"]), []);
    assert_eq!(app.mode, Mode::Columns { sel: 1 });
    assert_eq!(
        screen(&app)[..4],
        [" columns of work", " Todo (1)", ">Doing (1)", " Done (1)"]
    );
}

#[test]
fn j_and_k_select_a_column_and_stop_at_the_ends() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.mode = Mode::Columns { sel: 0 };
    press(&mut app, &["k"]);
    assert_eq!(app.mode, Mode::Columns { sel: 0 });
    press(&mut app, &["j", "j", "j"]);
    assert_eq!(app.mode, Mode::Columns { sel: 2 });
    assert_eq!(screen(&app)[3], ">Done (1)");
}

#[test]
fn q_and_esc_close_the_editor() {
    for k in ["q", "esc"] {
        let mut app = TuiFixture::new(Some("work_example")).app();
        app.mode = Mode::Columns { sel: 1 };
        assert_eq!(press(&mut app, &[k]), [], "{k}");
        assert_eq!(app.mode, Mode::Board, "{k}");
    }
}

#[test]
fn help_from_the_editor_returns_to_it() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.mode = Mode::Columns { sel: 1 };
    press(&mut app, &["?"]);
    assert!(matches!(app.mode, Mode::Help { .. }), "{:?}", app.mode);
    press(&mut app, &["x"]);
    assert_eq!(app.mode, Mode::Columns { sel: 1 });
}

#[test]
fn a_asks_for_the_name_of_a_column_after_the_selected_one() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.mode = Mode::Columns { sel: 1 };
    assert_eq!(press(&mut app, &["a", "R", "e", "v"]), []);
    assert_eq!(
        app.mode,
        Mode::ColumnName {
            sel: 1,
            rename: false,
            buf: "Rev".into()
        }
    );
    assert_eq!(boxed(&app), [" new column after Doing", " name: Rev"]);
    let effects = press(&mut app, &["i", "e", "w", "enter"]);
    let op = ColumnOp::Add {
        after: "Doing".into(),
        name: "Review".into(),
    };
    assert_eq!(effects, [Effect::Columns(op)]);
    assert_eq!(app.mode, Mode::Columns { sel: 1 });
}

#[test]
fn e_asks_for_the_new_name_of_the_selected_column() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.mode = Mode::Columns { sel: 1 };
    press(&mut app, &["e"]);
    assert_eq!(boxed(&app), [" rename column Doing", " name:"]);
    let effects = press(&mut app, &["A", "enter"]);
    let op = ColumnOp::Rename {
        from: "Doing".into(),
        to: "A".into(),
    };
    assert_eq!(effects, [Effect::Columns(op)]);
}

#[test]
fn the_name_prompt_takes_action_keys_as_text_and_esc_returns_to_the_editor() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.mode = Mode::Columns { sel: 1 };
    assert_eq!(
        press(&mut app, &["e", "j", "q", "space", "x", "backspace"]),
        []
    );
    assert!(matches!(&app.mode, Mode::ColumnName { buf, .. } if buf == "jq "));
    assert_eq!(press(&mut app, &["esc"]), []);
    assert_eq!(app.mode, Mode::Columns { sel: 1 });
}

#[test]
fn adding_a_column_writes_it_at_once_and_selects_it() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut rt = editor(&fx, 1);
    keys(&mut rt, &["a"]);
    typed(&mut rt, "Review");
    keys(&mut rt, &["enter"]);
    assert_eq!(columns_line(&fx), "Todo, Doing, Review, Done");
    assert_eq!(rt.app().mode, Mode::Columns { sel: 2 });
    assert_eq!(rt.app().status, None);
    assert_eq!(screen(rt.app())[3], ">Review (0)");
}

#[test]
fn a_middle_column_moves_up_and_down_with_the_selection() {
    let fx = with_columns("Todo, Doing, Review, Done");
    let mut rt = editor(&fx, 2);
    keys(&mut rt, &["K"]);
    assert_eq!(columns_line(&fx), "Todo, Review, Doing, Done");
    assert_eq!(rt.app().mode, Mode::Columns { sel: 1 });
    keys(&mut rt, &["J"]);
    assert_eq!(columns_line(&fx), "Todo, Doing, Review, Done");
    assert_eq!(rt.app().mode, Mode::Columns { sel: 2 });
}

#[test]
fn the_editor_refuses_to_move_the_first_or_last_column() {
    let fx = with_columns("Todo, Doing, Review, Done");
    let before = board_md(&fx);
    for (sel, k) in [(0, "K"), (0, "J"), (3, "K"), (3, "J"), (1, "K"), (2, "J")] {
        let mut rt = editor(&fx, sel);
        keys(&mut rt, &[k]);
        assert_eq!(
            rt.app().status.as_deref(),
            Some("the first and last columns stay in place"),
            "{sel} {k}"
        );
        assert_eq!(rt.app().mode, Mode::Columns { sel }, "{sel} {k}");
        assert_eq!(board_md(&fx), before, "{sel} {k}");
    }
}

#[test]
fn the_editor_refuses_to_remove_the_first_or_last_column() {
    let fx = with_columns("Todo, Doing, Review, Done");
    let before = board_md(&fx);
    for sel in [0, 3] {
        let mut rt = editor(&fx, sel);
        keys(&mut rt, &["d"]);
        assert_eq!(
            rt.app().status.as_deref(),
            Some("the first and last columns cannot be removed"),
            "{sel}"
        );
        assert_eq!(board_md(&fx), before, "{sel}");
    }
}

#[test]
fn the_editor_refuses_to_go_below_three_columns() {
    let fx = TuiFixture::new(Some("work_example"));
    fs::remove_file(fx.board_dir.join("W-12.md")).unwrap();
    let before = board_md(&fx);
    let mut rt = editor(&fx, 1);
    keys(&mut rt, &["d"]);
    assert_eq!(
        rt.app().status.as_deref(),
        Some("a board keeps at least 3 columns")
    );
    assert_eq!(board_md(&fx), before);
}

#[test]
fn the_editor_refuses_to_remove_a_column_with_cards() {
    let fx = with_columns("Todo, Doing, Review, Done");
    let path = fx.board_dir.join("W-12.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replacen("column: Doing", "column: Review", 1)).unwrap();
    let before = board_md(&fx);
    let mut rt = editor(&fx, 2);
    keys(&mut rt, &["d"]);
    assert_eq!(rt.app().status.as_deref(), Some("Review has cards"));
    assert_eq!(board_md(&fx), before);
}

#[test]
fn removing_an_empty_column_writes_it_at_once() {
    let fx = with_columns("Todo, Doing, Review, Done");
    let mut rt = editor(&fx, 2);
    keys(&mut rt, &["d"]);
    assert_eq!(columns_line(&fx), "Todo, Doing, Done");
    assert_eq!(rt.app().mode, Mode::Columns { sel: 2 });
    assert_eq!(
        screen(rt.app())[1..4],
        [" Todo (1)", " Doing (1)", ">Done (1)"]
    );
}

#[test]
fn renaming_a_column_keeps_its_cards_in_it() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut rt = editor(&fx, 1);
    keys(&mut rt, &["e"]);
    typed(&mut rt, "Active");
    keys(&mut rt, &["enter"]);
    assert_eq!(columns_line(&fx), "Todo, Active, Done");
    let w12 = fs::read_to_string(fx.board_dir.join("W-12.md")).unwrap();
    assert!(w12.contains("\ncolumn: Active\n"), "{w12}");
    assert!(!w12.contains("## History"), "{w12}");
    assert_eq!(rt.app().mode, Mode::Columns { sel: 1 });
    keys(&mut rt, &["q"]);
    assert_eq!(rt.app().board.cards_in(1)[0].id, id("W-12"));
    assert!(screen(rt.app())[1].contains("Active (1)"));
}

#[test]
fn the_editor_refuses_a_duplicate_a_comma_or_an_empty_name() {
    let fx = TuiFixture::new(Some("work_example"));
    let before = board_md(&fx);
    for (name, why) in [
        ("done", "column Done already exists"),
        ("a, b", "column name has a comma"),
        ("", "column name is empty"),
    ] {
        let mut rt = editor(&fx, 1);
        keys(&mut rt, &["e"]);
        typed(&mut rt, name);
        keys(&mut rt, &["enter"]);
        assert_eq!(rt.app().status.as_deref(), Some(why), "{name:?}");
        assert_eq!(rt.app().mode, Mode::Columns { sel: 1 }, "{name:?}");
        assert_eq!(board_md(&fx), before, "{name:?}");
    }
}

#[test]
fn editing_columns_on_a_board_without_a_columns_line_adds_one() {
    let fx = TuiFixture::new(Some("work_example"));
    let md = "---\nletter: W\nnext: 13\n---\n# work\n";
    fs::write(fx.board_dir.join("board.md"), md).unwrap();
    let mut rt = editor(&fx, 0);
    keys(&mut rt, &["a"]);
    typed(&mut rt, "Next");
    keys(&mut rt, &["enter"]);
    assert_eq!(
        board_md(&fx),
        "---\nletter: W\nnext: 13\ncolumns: Todo, Next, Doing, Done\n---\n# work\n"
    );
}

#[test]
fn the_board_keeps_its_selected_card_after_the_editor_closes() {
    let fx = with_columns("Todo, Doing, Review, Done");
    let mut rt = editor(&fx, 2);
    keys(&mut rt, &["d", "q"]);
    let app = rt.app();
    assert_eq!(app.mode, Mode::Board);
    assert!(app.sel.column < app.board.meta.columns.len());
    assert_eq!(app.sel.card, Some(id("W-11")));
}
