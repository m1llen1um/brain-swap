//! Keyboard accessibility of the defaults and the shell screens.

mod common;

use brain_swap::core::keys::{Action, KeyMap};
use brain_swap::core::model::CardId;
use brain_swap::core::time::parse_stamp;
use brain_swap::tui::app::{App, Effect, MenuPurpose, Mode};
use common::tui::{
    NOW, TuiFixture, assert_modal_no_colour, assert_no_colour, assert_row_no_colour, press, render,
};

fn board() -> App {
    TuiFixture::new(Some("work_example")).app()
}

fn with_mode(mode: Mode) -> App {
    let mut app = board();
    app.mode = mode;
    app
}

fn help() -> App {
    with_mode(Mode::Help {
        back: Box::new(Mode::Board),
    })
}

fn message() -> App {
    with_mode(Mode::Message {
        text: "pane closed".into(),
        back: Box::new(Mode::Board),
    })
}

fn delete_confirm() -> App {
    with_mode(Mode::DeleteConfirm {
        card: CardId::parse("W-12").unwrap(),
        back: Box::new(Mode::Board),
    })
}

fn column_menu() -> App {
    with_mode(Mode::ColumnMenu {
        purpose: MenuPurpose::Restore(CardId::parse("W-12").unwrap()),
        sel: 0,
        back: Box::new(Mode::Board),
    })
}

fn stray_menu() -> App {
    with_mode(Mode::ColumnMenu {
        purpose: MenuPurpose::Stray(CardId::parse("W-12").unwrap()),
        sel: 0,
        back: Box::new(Mode::Board),
    })
}

fn config_error() -> App {
    let now = parse_stamp(NOW, &jiff::tz::TimeZone::UTC).unwrap();
    App::config_error("config x.toml:1:1: expected '='".into(), now)
}

#[test]
fn every_action_has_a_default_key() {
    let keys = KeyMap::defaults();
    assert_eq!(Action::all().count(), 33);
    for a in Action::all() {
        assert!(!keys.keys(a).is_empty(), "{}", a.config_name());
    }
}

#[test]
fn defaults_need_no_modifier_beyond_shift_except_scrolling() {
    let keys = KeyMap::defaults();
    for a in Action::all() {
        let scroll = matches!(a, Action::ScrollDown | Action::ScrollUp);
        for b in keys.keys(a) {
            assert_eq!(b.ctrl, scroll, "{} {b}", a.config_name());
            assert!(!b.alt, "{} {b}", a.config_name());
        }
    }
}

#[test]
fn shell_modes_have_a_default_way_out() {
    for (mut app, k, out) in [
        (help(), "x", None),
        (message(), "x", None),
        (config_error(), "x", Some(Effect::Quit)),
        (board(), "q", Some(Effect::Quit)),
        (with_mode(Mode::Trash { sel: 0 }), "q", None),
        (with_mode(Mode::Trash { sel: 0 }), "esc", None),
        (delete_confirm(), "esc", None),
        (column_menu(), "esc", None),
        (stray_menu(), "esc", None),
        (with_mode(Mode::Columns { sel: 1 }), "q", None),
        (with_mode(Mode::Columns { sel: 1 }), "esc", None),
    ] {
        let effects = press(&mut app, &[k]);
        match out {
            None => {
                assert!(effects.is_empty(), "{k}");
                assert_eq!(app.mode, Mode::Board, "{k}");
            }
            Some(e) => assert_eq!(effects, [e], "{k}"),
        }
    }
}

#[test]
fn the_column_name_prompt_has_a_default_way_back_to_the_editor() {
    let mut app = with_mode(Mode::ColumnName {
        sel: 1,
        rename: true,
        buf: "x".into(),
    });
    assert!(press(&mut app, &["esc"]).is_empty());
    assert_eq!(app.mode, Mode::Columns { sel: 1 });
}

#[test]
fn shell_screens_use_no_colour() {
    let mut status = board();
    status.status = Some("move failed: card 4 is locked".into());
    for app in [help(), message()] {
        assert_modal_no_colour(&render(&app, 80, 24));
    }
    assert_no_colour(&render(&config_error(), 80, 24));
    assert_row_no_colour(&render(&status, 80, 24), 23);
}
