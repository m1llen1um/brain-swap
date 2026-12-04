//! Folding a board column into a thin bar with `z`.

mod common;

use brain_swap::core::config::load;
use brain_swap::core::keys::KeyMap;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Effect, Input, Outcome, Selection, update};
use brain_swap::tui::runtime::{TuiState, read_state, write_state};
use brain_swap::tui::view_board::shown_columns;
use brain_swap::tui::{TuiStart, prepare};
use common::tui::{Ev, TuiFixture, press, render, rows};
use std::collections::BTreeMap;
use std::fs;

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// `work_example` (Todo W-11, Doing W-12, Done W-9) focused on `column` with `card` selected.
fn on(fx: &TuiFixture, column: usize, card: Option<&str>) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column,
        card: card.map(id),
    };
    app
}

/// The work board's app with Done folded and focused.
fn done_folded(fx: &TuiFixture) -> App {
    let mut app = on(fx, 2, Some("W-9"));
    assert_eq!(press(&mut app, &["z"]), [Effect::SaveState]);
    app
}

fn screen(app: &App) -> Vec<String> {
    rows(&render(app, 120, 40))
}

/// The last three columns of each row from row 1 on, as long as they form the bar.
fn bar(rows: &[String]) -> Vec<String> {
    rows[1..]
        .iter()
        .map(|r| {
            let c: Vec<char> = r.chars().collect();
            c[c.len().saturating_sub(3)..].iter().collect::<String>()
        })
        .collect()
}

#[test]
fn z_folds_the_focused_column_into_a_bar_with_its_name_and_count() {
    let fx = TuiFixture::new(Some("work_example"));
    let app = done_folded(&fx);
    assert!(app.is_folded(2));
    assert_eq!(
        app.sel,
        Selection {
            column: 2,
            card: None
        }
    );
    let rows = screen(&app);
    assert_eq!(
        bar(&rows)[..8],
        ["╭─╮", "│D│", "│o│", "│n│", "│e│", "│ │", "│1│", "│ │"],
        "{rows:#?}"
    );
    assert!(
        !rows.iter().any(|r| r.contains("W-9")),
        "its cards are not shown: {rows:#?}"
    );
    let todo = rows[1].find("╭ Doing").unwrap();
    assert!(todo > 50, "the other columns are wider: {}", rows[1]);
}

#[test]
fn z_on_a_folded_column_unfolds_it_and_selects_its_first_card() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = done_folded(&fx);
    assert_eq!(press(&mut app, &["z"]), [Effect::SaveState]);
    assert!(!app.is_folded(2));
    assert_eq!(
        app.sel,
        Selection {
            column: 2,
            card: Some(id("W-9"))
        }
    );
    assert!(screen(&app)[1].contains("╭ Done 1 "));
}

#[test]
fn moving_onto_a_folded_column_selects_no_card_and_card_keys_do_nothing() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = done_folded(&fx);
    press(&mut app, &["h"]);
    press(&mut app, &["l"]);
    assert_eq!(
        app.sel,
        Selection {
            column: 2,
            card: None
        }
    );
    for k in ["o", "r", "e", "d", "j", "k"] {
        assert!(press(&mut app, &[k]).is_empty(), "{k}");
        assert_eq!(
            app.sel,
            Selection {
                column: 2,
                card: None
            },
            "{k}"
        );
    }
}

#[test]
fn moving_off_a_folded_column_selects_the_card_on_the_same_row() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = done_folded(&fx);
    press(&mut app, &["h"]);
    assert_eq!(
        app.sel,
        Selection {
            column: 1,
            card: Some(id("W-12"))
        }
    );
}

#[test]
fn a_card_moved_into_a_folded_column_leaves_the_focus_on_the_bar() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = done_folded(&fx);
    press(&mut app, &["h"]);
    assert_eq!(
        press(&mut app, &["L"]),
        [Effect::Move(id("W-12"), "Done".into())]
    );
    let path = fx.board_dir.join("W-12.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replacen("column: Doing", "column: Done", 1)).unwrap();
    update(&mut app, Input::Reloaded(fx.board()));
    update(&mut app, Input::Done(Outcome::Moved(id("W-12"))));
    assert_eq!(
        app.sel,
        Selection {
            column: 2,
            card: None
        }
    );
}

#[test]
fn folds_are_saved_per_board_and_read_back_at_start() {
    let mut fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _guard, events) = fx.runtime(120, 40);
    events.push([Ev::Key("l"), Ev::Key("l"), Ev::Key("z"), Ev::Key("q")]);
    rt.run();
    let state = read_state(&fx.env);
    assert_eq!(state.folded.get("work"), Some(&vec!["Done".to_string()]));
    assert_eq!(state.folded.get("home"), None);
    let start = TuiStart {
        config: load(&fx.env),
        board: None,
    };
    let app = prepare(&mut fx.env, start).unwrap().app;
    assert_eq!(app.folded(), [false, false, true]);
}

#[test]
fn the_board_starts_on_the_newest_card_of_an_unfolded_column() {
    let mut fx = TuiFixture::new(Some("work_example"));
    let mut folded = BTreeMap::new();
    folded.insert("work".to_string(), vec!["Doing".to_string()]);
    write_state(
        &fx.env,
        &TuiState {
            preview: false,
            folded,
        },
    )
    .unwrap();
    let start = TuiStart {
        config: load(&fx.env),
        board: None,
    };
    let app = prepare(&mut fx.env, start).unwrap().app;
    assert_eq!(
        app.sel,
        Selection {
            column: 0,
            card: Some(id("W-11"))
        }
    );
}

#[test]
fn a_fold_of_a_column_the_board_lacks_folds_nothing() {
    let mut fx = TuiFixture::new(Some("work_example"));
    let mut folded = BTreeMap::new();
    folded.insert("work".to_string(), vec!["Old".to_string()]);
    write_state(
        &fx.env,
        &TuiState {
            preview: false,
            folded,
        },
    )
    .unwrap();
    let start = TuiStart {
        config: load(&fx.env),
        board: None,
    };
    let app = prepare(&mut fx.env, start).unwrap().app;
    assert_eq!(app.folded(), [false, false, false]);
}

#[test]
fn folded_columns_let_more_columns_show() {
    assert_eq!(shown_columns(&[false; 6], 0, 80), 0..3);
    let shown = shown_columns(&[false, true, true, false, false, false], 0, 80);
    assert!(shown.len() > 3, "{shown:?}");
    assert_eq!(shown.start, 0);
}

#[test]
fn a_rebound_fold_key_folds_and_unfolds() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = on(&fx, 2, Some("W-9"));
    let (keys, warnings) = KeyMap::build(&[("fold".to_string(), vec!["x".to_string()])]);
    assert!(warnings.is_empty(), "{warnings:?}");
    app.keys = keys;
    press(&mut app, &["x"]);
    assert!(app.is_folded(2));
    press(&mut app, &["x"]);
    assert!(!app.is_folded(2));
}

#[test]
fn the_preview_pane_shows_beside_a_folded_column() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = done_folded(&fx);
    press(&mut app, &["h", "v"]);
    let rows = screen(&app);
    assert!(
        rows.iter().any(|r| r.contains("W-12 · Doing · Feature")),
        "{rows:#?}"
    );
    assert!(
        rows.iter().any(|r| r.contains("╭─╮ │")),
        "the bar before the pane: {rows:#?}"
    );
}
