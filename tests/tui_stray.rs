//! A card whose column is not on the board gets a column menu when the TUI opens.

mod common;

use brain_swap::core::config::load;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Input, MenuPurpose, Mode};
use brain_swap::tui::runtime::Runtime;
use brain_swap::tui::{TuiStart, prepare};
use common::tui::{TuiFixture, assert_box_no_colour, key, modal, render, rows};
use ratatui::backend::TestBackend;
use std::fs;

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// `work_example` with each `(card, column)` written as a hand-made card titled `stray <card>`.
fn with_strays(strays: &[(&str, &str)]) -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    for (card, column) in strays {
        let text = format!("---\ncolumn: {column}\n---\n# stray {card}\n");
        fs::write(fx.board_dir.join(format!("{card}.md")), text).unwrap();
    }
    fx
}

fn menu(card: &str, back: Mode) -> Mode {
    Mode::ColumnMenu {
        purpose: MenuPurpose::Stray(id(card)),
        sel: 0,
        back: Box::new(back),
    }
}

fn keys(rt: &mut Runtime<TestBackend>, keys: &[&str]) {
    for k in keys {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
}

fn screen(app: &App) -> Vec<String> {
    let buf = render(app, 80, 24);
    assert_box_no_colour(&buf);
    rows(&buf)
}

/// The rows of the box the mode opens in, at 80x24.
fn boxed(app: &App) -> Vec<String> {
    let buf = render(app, 80, 24);
    assert_box_no_colour(&buf);
    modal(&buf)
}

#[test]
fn the_tui_opens_with_a_menu_naming_the_stray_card_and_its_column() {
    let fx = with_strays(&[("W-5", "Old")]);
    let (rt, _, _) = fx.runtime(80, 24);
    assert_eq!(rt.app().mode, menu("W-5", Mode::Board));
    let rows = boxed(rt.app());
    assert_eq!(
        rows,
        [
            " move W-5 stray W-5 from Old to:",
            ">1. Todo",
            " 2. Doing",
            " 3. Done"
        ]
    );
    assert!(!rows.iter().any(|r| r.ends_with("? help")), "{rows:#?}");
}

#[test]
fn picking_a_column_puts_the_stray_card_there_and_records_the_move() {
    let fx = with_strays(&[("W-5", "Old")]);
    let (mut rt, _, _) = fx.runtime(80, 24);
    keys(&mut rt, &["j", "enter"]);
    let text = fs::read_to_string(fx.board_dir.join("W-5.md")).unwrap();
    assert!(text.starts_with("---\ncolumn: Doing\n---\n"), "{text}");
    assert!(
        text.contains("\n- 2026-10-08T11:52:00+03:00 moved Old -> Doing\n"),
        "{text}"
    );
    let app = rt.app();
    assert_eq!(app.mode, Mode::Board);
    assert_eq!(app.status, None);
    assert!(app.board.strays().is_empty());
    assert_eq!(app.board.cards_in(1).len(), 2);
    assert_eq!((app.sel.column, app.sel.card), (1, Some(id("W-5"))));
}

#[test]
fn esc_skips_the_stray_card_until_the_tui_opens_again() {
    let fx = with_strays(&[("W-5", "Old")]);
    let before = fs::read(fx.board_dir.join("W-5.md")).unwrap();
    let (mut rt, _, _) = fx.runtime(80, 24);
    keys(&mut rt, &["esc"]);
    assert_eq!(rt.app().mode, Mode::Board);
    assert!(!screen(rt.app()).iter().any(|r| r.contains("W-5")));
    assert_eq!(fs::read(fx.board_dir.join("W-5.md")).unwrap(), before);
    let (again, _, _) = fx.runtime(80, 24);
    assert_eq!(again.app().mode, menu("W-5", Mode::Board));
}

#[test]
fn each_stray_card_gets_its_own_menu_in_card_number_order() {
    let fx = with_strays(&[("W-5", "Old"), ("W-3", "Gone")]);
    let (mut rt, _, _) = fx.runtime(80, 24);
    assert_eq!(rt.app().mode, menu("W-3", menu("W-5", Mode::Board)));
    keys(&mut rt, &["esc"]);
    assert_eq!(rt.app().mode, menu("W-5", Mode::Board));
    assert_eq!(boxed(rt.app())[0], " move W-5 stray W-5 from Old to:");
    keys(&mut rt, &["enter"]);
    assert_eq!(rt.app().mode, Mode::Board);
    let strays: Vec<CardId> = rt.app().board.strays().iter().map(|c| c.id).collect();
    assert_eq!(strays, [id("W-3")]);
    let text = fs::read_to_string(fx.board_dir.join("W-5.md")).unwrap();
    assert!(text.contains(" moved Old -> Todo\n"), "{text}");
}

/// Writes stray H-1 into the `home` board folder of `fx`.
fn stray_on_home(fx: &TuiFixture) {
    let home = fx.env.default_board_dir("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("H-1.md"), "---\ncolumn: Old\n---\n# stray H-1\n").unwrap();
}

#[test]
fn a_board_switch_never_shows_the_menu() {
    let fx = TuiFixture::new(Some("work_example"));
    stray_on_home(&fx);
    let (mut rt, _, _) = fx.runtime(80, 24);
    assert_eq!(rt.app().mode, Mode::Board);
    keys(&mut rt, &["b", "j", "enter"]);
    assert_eq!(rt.app().board.name, "home");
    assert_eq!(rt.app().mode, Mode::Board);
    assert!(!screen(rt.app()).iter().any(|r| r.contains("H-1")));
}

#[test]
fn the_menu_shows_for_the_board_the_tui_opens_on() {
    let fx = TuiFixture::new(Some("work_example"));
    stray_on_home(&fx);
    let mut env = fx.env.clone();
    let start = TuiStart {
        config: load(&env),
        board: Some("home".into()),
    };
    let app = prepare(&mut env, start).unwrap().app;
    assert_eq!(app.mode, menu("H-1", Mode::Board));
}
