//! Number keys pick rows in list menus.

mod common;

use brain_swap::adapters::herdr::Target;
use brain_swap::core::board::load_trash;
use brain_swap::core::config::load;
use brain_swap::core::model::{CardId, Place};
use brain_swap::core::store::trash_card;
use brain_swap::tui::app::{App, Effect, Input, MenuPurpose, Mode, Selection, update};
use brain_swap::tui::{TuiStart, prepare};
use common::tui::{TuiFixture, modal, press, render};
use std::fs;

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// The `work_example` app through `tui::prepare`, so the configured boards are known.
fn prepared() -> App {
    let mut fx = TuiFixture::new(Some("work_example"));
    let start = TuiStart {
        config: load(&fx.env),
        board: None,
    };
    prepare(&mut fx.env, start).unwrap().app
}

/// The `detail` fixture's app in card detail of W-4 (Todo).
fn w4_detail(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(id("W-4")),
    };
    press(&mut app, &["o"]);
    app
}

/// The `detail` fixture with W-4's body holding `urls`, one per line.
fn w4_with_urls(urls: &[String]) -> TuiFixture {
    let fx = TuiFixture::new(Some("detail"));
    let body = urls.join("\n");
    let text = format!("---\ncolumn: Todo\n---\n# tidy notes\n\n{body}\n\n## Timeline\n");
    fs::write(fx.board_dir.join("W-4.md"), text).unwrap();
    fx
}

fn boxed(app: &App) -> Vec<String> {
    modal(&render(app, 80, 24))
}

#[test]
fn switch_board_rows_are_numbered() {
    let mut app = prepared();
    press(&mut app, &["b"]);
    let rows = boxed(&app);
    assert!(rows[1].starts_with(">1. work  "), "{rows:?}");
    assert!(rows[2].starts_with(" 2. home  "), "{rows:?}");
    assert!(rows[3].starts_with(" 3. personal  "), "{rows:?}");
}

#[test]
fn a_board_number_switches_to_that_board() {
    let mut app = prepared();
    press(&mut app, &["b"]);
    assert_eq!(press(&mut app, &["2"]), [Effect::LoadBoard("home".into())]);
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn a_number_without_a_row_or_another_key_does_nothing() {
    let mut app = prepared();
    press(&mut app, &["b"]);
    for k in ["4", "0", "x"] {
        assert!(press(&mut app, &[k]).is_empty(), "{k}");
        assert_eq!(app.mode, Mode::BoardPick { sel: 0 }, "{k}");
    }
}

#[test]
fn a_column_number_moves_the_card() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = w4_detail(&fx);
    press(&mut app, &["m"]);
    assert_eq!(
        press(&mut app, &["2"]),
        [Effect::Move(id("W-4"), "Doing".into())]
    );
    assert!(matches!(app.mode, Mode::Detail(_)));
}

#[test]
fn the_current_column_number_changes_nothing() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = w4_detail(&fx);
    press(&mut app, &["m"]);
    assert!(press(&mut app, &["1"]).is_empty());
    assert!(matches!(app.mode, Mode::Detail(_)));
}

#[test]
fn a_column_number_restores_a_trashed_card() {
    let fx = TuiFixture::new(Some("work_example"));
    trash_card(&fx.env, &fx.board(), id("W-12")).unwrap();
    let mut app = fx.app();
    press(&mut app, &["t"]);
    let cards = load_trash(&fx.board(), &fx.env).unwrap();
    update(&mut app, Input::TrashLoaded(cards));
    press(&mut app, &["enter"]);
    assert!(matches!(
        app.mode,
        Mode::ColumnMenu {
            purpose: MenuPurpose::Restore(_),
            ..
        }
    ));
    assert_eq!(
        press(&mut app, &["3"]),
        [Effect::Restore(id("W-12"), "Done".into())]
    );
}

#[test]
fn a_resume_menu_number_picks_that_target() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    let place: Place = fx.board().card(id("W-12")).unwrap().notes[1].place.clone();
    app.mode = Mode::ResumeMenu {
        card: id("W-12"),
        place: place.clone(),
        sel: None,
        back: Box::new(Mode::Board),
    };
    assert_eq!(
        press(&mut app, &["2"]),
        [Effect::ResumeIn(id("W-12"), place, Target::Tab)]
    );
}

#[test]
fn a_url_number_opens_that_url() {
    let urls = [
        "https://example.com/a".to_string(),
        "https://example.com/b".to_string(),
    ];
    let fx = w4_with_urls(&urls);
    let mut app = w4_detail(&fx);
    press(&mut app, &["u"]);
    assert_eq!(
        press(&mut app, &["2"]),
        [Effect::OpenUrl("https://example.com/b".into())]
    );
}

#[test]
fn rows_from_ten_on_have_no_number_and_stay_aligned() {
    let urls: Vec<String> = (1..=11)
        .map(|i| format!("https://example.com/{i:02}"))
        .collect();
    let fx = w4_with_urls(&urls);
    let mut app = w4_detail(&fx);
    press(&mut app, &["u"]);
    let rows = boxed(&app);
    assert!(
        rows[1].starts_with(">1. https://example.com/01"),
        "{rows:?}"
    );
    assert!(
        rows[9].starts_with(" 9. https://example.com/09"),
        "{rows:?}"
    );
    assert!(
        rows[10].starts_with("    https://example.com/10"),
        "{rows:?}"
    );
    assert!(
        rows[11].starts_with("    https://example.com/11"),
        "{rows:?}"
    );
}

#[test]
fn the_template_menu_keeps_letters_and_ignores_numbers() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    press(&mut app, &["n"]);
    let rows = boxed(&app);
    assert!(
        rows[1..].iter().all(|r| !r[1..].starts_with("1.")),
        "{rows:?}"
    );
    assert!(press(&mut app, &["1"]).is_empty());
    assert_eq!(app.mode, Mode::TemplatePick { sel: 0 });
}

#[test]
fn the_delete_confirmation_ignores_numbers() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = w4_detail(&fx);
    press(&mut app, &["d"]);
    let confirm = app.mode.clone();
    assert!(matches!(confirm, Mode::DeleteConfirm { .. }));
    assert!(press(&mut app, &["1"]).is_empty());
    assert_eq!(app.mode, confirm);
}
