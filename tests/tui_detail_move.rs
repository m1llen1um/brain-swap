//! Moving a card from card detail through the column menu.

mod common;

use brain_swap::core::config::load;
use brain_swap::core::model::CardId;
use brain_swap::tui::Prepared;
use brain_swap::tui::app::{App, Effect, Input, MenuPurpose, Mode, Selection};
use common::tui::{
    TuiFixture, assert_modal_no_colour, fake_runtime, key, modal, press, render, rows,
};
use std::fs;

const W4: CardId = CardId {
    letter: 'W',
    number: 4,
};

/// The `detail` fixture's app in card detail of W-4, in Todo.
fn detail(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(W4),
    };
    press(&mut app, &["o"]);
    app
}

#[test]
fn m_opens_the_menu_of_all_columns_on_the_card_column_marked_current() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = detail(&fx);
    let back = app.mode.clone();
    assert!(press(&mut app, &["m"]).is_empty());
    assert_eq!(
        app.mode,
        Mode::ColumnMenu {
            purpose: MenuPurpose::Move(W4),
            sel: 0,
            back: Box::new(back),
        }
    );
    let buf = render(&app, 80, 24);
    assert_modal_no_colour(&buf);
    assert_eq!(
        modal(&buf),
        [
            " move W-4 tidy notes to:",
            ">1. Todo (current)",
            " 2. Doing",
            " 3. Done"
        ]
    );
}

#[test]
fn the_menu_starts_on_the_stored_column_matched_as_move_matches() {
    let fx = TuiFixture::new(Some("detail"));
    let path = fx.board_dir.join("W-5.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("column: Doing", "column: doing")).unwrap();
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(CardId::parse("W-5").unwrap()),
    };
    press(&mut app, &["o", "m"]);
    assert!(
        matches!(app.mode, Mode::ColumnMenu { sel: 1, .. }),
        "{:?}",
        app.mode
    );
    assert_eq!(modal(&render(&app, 80, 24))[2], ">2. Doing (current)");
}

#[test]
fn picking_another_column_emits_the_move_and_returns_to_detail() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = detail(&fx);
    let back = app.mode.clone();
    assert_eq!(
        press(&mut app, &["m", "j", "enter"]),
        [Effect::Move(W4, "Doing".into())]
    );
    assert_eq!(app.mode, back);
}

#[test]
fn picking_the_current_column_or_esc_changes_nothing() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = detail(&fx);
    let back = app.mode.clone();
    for keys in [
        &["m", "enter"][..],
        &["m", "j", "esc"],
        &["m", "j", "k", "enter"],
    ] {
        assert!(press(&mut app, keys).is_empty(), "{keys:?}");
        assert_eq!(app.mode, back, "{keys:?}");
    }
}

#[test]
fn h_and_l_do_not_move_the_card_in_detail() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = detail(&fx);
    let back = app.mode.clone();
    assert!(press(&mut app, &["H", "L"]).is_empty());
    assert_eq!(app.mode, back);
}

/// A runtime on the `detail` fixture with W-4 selected on the board.
fn runtime(fx: &TuiFixture) -> brain_swap::tui::runtime::Runtime<ratatui::backend::TestBackend> {
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(W4),
    };
    let prepared = Prepared {
        app,
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    fake_runtime(&fx.env, prepared, 80, 24).0
}

#[test]
fn move_from_detail_writes_the_column_records_moved_and_stays_in_detail() {
    let fx = TuiFixture::new(Some("detail"));
    let mut rt = runtime(&fx);
    for k in ["o", "m", "j", "enter"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
    let text = fs::read_to_string(fx.board_dir.join("W-4.md")).unwrap();
    assert!(text.contains("column: Doing\n"), "{text}");
    assert!(
        text.contains("## History\n\n- 2026-10-08T11:52:00+03:00 moved Todo -> Doing\n"),
        "{text}"
    );
    assert!(matches!(&rt.app().mode, Mode::Detail(d) if d.card == W4));
    assert_eq!(rt.app().board.card(W4).unwrap().column, "Doing");
    assert_eq!(rt.app().sel.column, 1);
    rt.draw().unwrap();
    let top = rows(rt.terminal.backend().buffer())[0].clone();
    assert!(top.starts_with(" W-4  tidy notes"), "{top}");
    assert!(top.trim_end().ends_with("Doing · no note"), "{top}");
}

#[test]
fn h_l_and_a_menu_left_unpicked_write_nothing() {
    let fx = TuiFixture::new(Some("detail"));
    let before = fs::read(fx.board_dir.join("W-4.md")).unwrap();
    let mut rt = runtime(&fx);
    for k in ["o", "H", "L", "m", "enter", "m", "j", "esc"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
    assert_eq!(fs::read(fx.board_dir.join("W-4.md")).unwrap(), before);
}
