//! `d` deletes a card to the trash after a confirmation, `t` opens the trash, Enter restores.

mod common;

use brain_swap::core::board::{TRASH_DIR, load_trash};
use brain_swap::core::keys::KeyMap;
use brain_swap::core::model::CardId;
use brain_swap::core::store::trash_card;
use brain_swap::tui::app::{App, Effect, Input, MenuPurpose, Mode, Selection, update};
use common::bytes::with_history;
use common::tui::{
    TuiFixture, assert_modal_no_colour, assert_no_colour, detail, key, modal, press, render, rows,
};
use std::fs;
use std::time::{Duration, SystemTime};

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

/// `work_example` with W-12 (Doing) selected.
fn board_on_w12(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    app
}

fn confirm(card: &str, back: Mode) -> Mode {
    Mode::DeleteConfirm {
        card: id(card),
        back: Box::new(back),
    }
}

fn w12_detail() -> Mode {
    detail(&TuiFixture::new(Some("work_example")), "W-12")
}

/// Trashes `cards` in order through the store, the first one trashed longest ago.
fn trash(fx: &TuiFixture, cards: &[&str]) {
    for (i, c) in cards.iter().enumerate() {
        trash_card(&fx.env, &fx.board(), id(c)).unwrap();
        let f = fs::File::options()
            .write(true)
            .open(fx.board_dir.join(TRASH_DIR).join(format!("{c}.md")))
            .unwrap();
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64);
        f.set_modified(at).unwrap();
    }
}

/// The app of `fx` in the trash view, loaded as the runtime loads it.
fn trash_view(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    assert_eq!(press(&mut app, &["t"]), [Effect::LoadTrash]);
    let cards = load_trash(&fx.board(), &fx.env).unwrap();
    assert!(update(&mut app, Input::TrashLoaded(cards)).is_empty());
    app
}

fn screen(app: &App) -> Vec<String> {
    let buf = render(app, 80, 24);
    assert_no_colour(&buf);
    rows(&buf)
}

/// The rows of the box the mode opens in, at 80x24.
fn boxed(app: &App) -> Vec<String> {
    let buf = render(app, 80, 24);
    assert_modal_no_colour(&buf);
    modal(&buf)
}

#[test]
fn delete_in_card_detail_asks_to_confirm_naming_the_card() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on_w12(&fx);
    press(&mut app, &["o"]);
    assert_eq!(press(&mut app, &["d"]), []);
    assert_eq!(app.mode, confirm("W-12", w12_detail()));
    assert_eq!(
        boxed(&app),
        [
            " Delete W-12 migrate invoices to v13?",
            " enter delete  esc cancel"
        ]
    );
}

#[test]
fn delete_on_the_board_asks_the_same_confirmation() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on_w12(&fx);
    assert_eq!(press(&mut app, &["d"]), []);
    assert_eq!(app.mode, confirm("W-12", Mode::Board));
    assert_eq!(boxed(&app)[0], " Delete W-12 migrate invoices to v13?");
}

#[test]
fn delete_without_a_selected_card_does_nothing() {
    let mut app = TuiFixture::new(None).app();
    assert_eq!(press(&mut app, &["d"]), []);
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn confirming_emits_trash_and_cancelling_goes_back() {
    let fx = TuiFixture::new(Some("work_example"));
    for back in [Mode::Board, w12_detail()] {
        let mut app = board_on_w12(&fx);
        app.mode = confirm("W-12", back.clone());
        assert_eq!(press(&mut app, &["enter"]), [Effect::Trash(id("W-12"))]);
        assert_eq!(app.mode, back);
        app.mode = confirm("W-12", back.clone());
        assert_eq!(press(&mut app, &["esc"]), []);
        assert_eq!(app.mode, back);
    }
}

#[test]
fn confirmation_ignores_other_keys() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on_w12(&fx);
    press(&mut app, &["d"]);
    assert_eq!(press(&mut app, &["q", "d", "j", "?"]), []);
    assert_eq!(app.mode, confirm("W-12", Mode::Board));
}

#[test]
fn confirmation_leaves_for_the_board_when_its_card_is_gone() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on_w12(&fx);
    for back in [Mode::Board, w12_detail()] {
        app.mode = confirm("W-12", back);
        let mut gone = fx.board();
        gone.cards.retain(|c| c.id != id("W-12"));
        assert_eq!(update(&mut app, Input::Reloaded(gone)), []);
        assert_eq!(app.mode, Mode::Board);
    }
}

#[test]
fn confirmed_delete_moves_the_card_to_the_trash_and_records_trashed() {
    let fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _, _) = fx.runtime(80, 24);
    assert_eq!(rt.app().sel.card, Some(id("W-11")));
    let before = fs::read_to_string(fx.board_dir.join("W-11.md")).unwrap();
    assert_eq!(rt.dispatch(Input::Key(key("o"))), None);
    rt.dispatch(Input::Key(key("d")));
    rt.dispatch(Input::Key(key("enter")));
    assert!(!fx.board_dir.join("W-11.md").exists());
    let line = "- 2026-10-08T11:52:00+03:00 trashed";
    assert_eq!(
        fs::read_to_string(fx.board_dir.join(TRASH_DIR).join("W-11.md")).unwrap(),
        with_history(&before, &[line])
    );
    assert!(rt.app().board.card(id("W-11")).is_none());
    assert_eq!(rt.app().mode, Mode::Board);
    assert_eq!(rt.app().status, None);
}

#[test]
fn cancelled_delete_changes_nothing() {
    let fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _, _) = fx.runtime(80, 24);
    let before = fs::read(fx.board_dir.join("W-11.md")).unwrap();
    rt.dispatch(Input::Key(key("d")));
    rt.dispatch(Input::Key(key("esc")));
    assert_eq!(rt.app().mode, Mode::Board);
    assert_eq!(fs::read(fx.board_dir.join("W-11.md")).unwrap(), before);
    assert!(!fx.board_dir.join(TRASH_DIR).exists());
}

#[test]
fn failed_delete_sets_status_line() {
    let fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _, _) = fx.runtime(80, 24);
    let path = fx.board_dir.join("W-11.md");
    let bytes = b"---\ncolumn: Todo\n---\n# x\n<<<<<<< ours\n".to_vec();
    fs::write(&path, &bytes).unwrap();
    rt.dispatch(Input::Key(key("d")));
    rt.dispatch(Input::Key(key("enter")));
    assert_eq!(
        rt.app().status.as_deref(),
        Some("W-11.md:5: conflict marker, read only")
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn trash_view_lists_cards_newest_trashed_first() {
    let fx = TuiFixture::new(Some("work_example"));
    trash(&fx, &["W-12", "W-9"]);
    let app = trash_view(&fx);
    assert_eq!(app.mode, Mode::Trash { sel: 0 });
    assert_eq!(
        screen(&app)[..3],
        [
            " trash",
            ">W-9 bump rust-version to 1.89",
            " W-12 migrate invoices to v13"
        ]
    );
}

#[test]
fn empty_trash_view_says_so_and_enter_does_nothing() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = trash_view(&fx);
    assert_eq!(screen(&app)[..2], [" trash", " empty"]);
    assert_eq!(press(&mut app, &["enter", "j"]), []);
    assert_eq!(app.mode, Mode::Trash { sel: 0 });
}

#[test]
fn trash_view_moves_the_selection_and_quits_to_the_board() {
    let fx = TuiFixture::new(Some("work_example"));
    trash(&fx, &["W-12", "W-9"]);
    let mut app = trash_view(&fx);
    press(&mut app, &["j", "j"]);
    assert_eq!(app.mode, Mode::Trash { sel: 1 });
    assert_eq!(screen(&app)[2], ">W-12 migrate invoices to v13");
    press(&mut app, &["k", "k"]);
    assert_eq!(app.mode, Mode::Trash { sel: 0 });
    for k in ["q", "esc"] {
        let mut app = app.clone();
        assert_eq!(press(&mut app, &[k]), [], "{k}");
        assert_eq!(app.mode, Mode::Board, "{k}");
    }
}

#[test]
fn help_from_the_trash_view_returns_to_it() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = trash_view(&fx);
    press(&mut app, &["?"]);
    assert!(matches!(app.mode, Mode::Help { .. }), "{:?}", app.mode);
    press(&mut app, &["x"]);
    assert_eq!(app.mode, Mode::Trash { sel: 0 });
}

#[test]
fn enter_in_the_trash_lists_every_column_starting_on_the_stored_one() {
    let fx = TuiFixture::new(Some("work_example"));
    trash(&fx, &["W-12"]);
    let mut app = trash_view(&fx);
    assert_eq!(press(&mut app, &["enter"]), []);
    assert_eq!(
        app.mode,
        Mode::ColumnMenu {
            purpose: MenuPurpose::Restore(id("W-12")),
            sel: 1,
            back: Box::new(Mode::Trash { sel: 0 }),
        }
    );
    assert_eq!(
        boxed(&app),
        [
            " restore W-12 migrate invoices to v13 to:",
            " 1. Todo",
            ">2. Doing (current)",
            " 3. Done",
        ]
    );
}

#[test]
fn menu_starts_on_the_first_column_when_the_board_lacks_the_stored_one() {
    let fx = TuiFixture::new(Some("work_example"));
    fs::create_dir(fx.board_dir.join(TRASH_DIR)).unwrap();
    let text = "---\ncolumn: doing\n---\n# lower case\n";
    fs::write(fx.board_dir.join(TRASH_DIR).join("W-5.md"), text).unwrap();
    let text = "---\ncolumn: Old\n---\n# stray\n";
    fs::write(fx.board_dir.join(TRASH_DIR).join("W-6.md"), text).unwrap();
    let mut app = trash_view(&fx);
    let rows: Vec<String> = screen(&app)[1..3].to_vec();
    let at = |id: &str| rows.iter().position(|r| r.contains(id)).unwrap();
    app.mode = Mode::Trash { sel: at("W-5") };
    press(&mut app, &["enter"]);
    assert!(matches!(app.mode, Mode::ColumnMenu { sel: 1, .. }));
    assert_eq!(boxed(&app)[2], ">2. Doing (current)");
    app.mode = Mode::Trash { sel: at("W-6") };
    press(&mut app, &["enter"]);
    assert!(matches!(app.mode, Mode::ColumnMenu { sel: 0, .. }));
    assert_eq!(boxed(&app)[1..], [">1. Todo", " 2. Doing", " 3. Done"]);
}

#[test]
fn picking_a_column_restores_the_card_into_it() {
    let fx = TuiFixture::new(Some("work_example"));
    let before = fs::read_to_string(fx.board_dir.join("W-11.md")).unwrap();
    trash(&fx, &["W-11"]);
    let (mut rt, _, _) = fx.runtime(80, 24);
    for k in ["t", "enter", "j", "enter"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
    assert!(!fx.board_dir.join(TRASH_DIR).join("W-11.md").exists());
    let moved = before.replacen("column: Todo\n", "column: Doing\n", 1);
    let lines = [
        "- 2026-10-08T11:52:00+03:00 trashed",
        "- 2026-10-08T11:52:00+03:00 restored",
    ];
    assert_eq!(
        fs::read_to_string(fx.board_dir.join("W-11.md")).unwrap(),
        with_history(&moved, &lines)
    );
    let app = rt.app();
    assert_eq!(app.mode, Mode::Trash { sel: 0 });
    assert_eq!(app.trash, []);
    assert_eq!(app.board.card(id("W-11")).unwrap().column, "Doing");
    assert_eq!(app.sel.card, Some(id("W-11")));
    assert_eq!(app.status, None);
}

#[test]
fn esc_in_the_menu_keeps_the_card_in_the_trash() {
    let fx = TuiFixture::new(Some("work_example"));
    trash(&fx, &["W-11"]);
    let before = fs::read(fx.board_dir.join(TRASH_DIR).join("W-11.md")).unwrap();
    let (mut rt, _, _) = fx.runtime(80, 24);
    for k in ["t", "enter", "j", "esc"] {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
    assert_eq!(rt.app().mode, Mode::Trash { sel: 0 });
    let after = fs::read(fx.board_dir.join(TRASH_DIR).join("W-11.md")).unwrap();
    assert_eq!(after, before);
    assert!(!fx.board_dir.join("W-11.md").exists());
}

#[test]
fn failed_restore_sets_status_line_and_reloads_the_trash() {
    let fx = TuiFixture::new(Some("work_example"));
    trash(&fx, &["W-11"]);
    let (mut rt, _, _) = fx.runtime(80, 24);
    rt.dispatch(Input::Key(key("t")));
    rt.dispatch(Input::Key(key("enter")));
    // Restored by another process meanwhile.
    fs::rename(
        fx.board_dir.join(TRASH_DIR).join("W-11.md"),
        fx.board_dir.join("W-11.md"),
    )
    .unwrap();
    rt.dispatch(Input::Key(key("enter")));
    assert_eq!(rt.app().status.as_deref(), Some("W-11 not found"));
    assert_eq!(rt.app().mode, Mode::Trash { sel: 0 });
    assert_eq!(rt.app().trash, []);
}

#[test]
fn rebound_delete_and_trash_keys() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on_w12(&fx);
    let user = [
        ("delete".to_string(), vec!["x".to_string()]),
        ("trash".to_string(), vec!["T".to_string()]),
    ];
    app.keys = KeyMap::build(&user).0;
    assert_eq!(press(&mut app, &["d", "t"]), []);
    assert_eq!(app.mode, Mode::Board);
    assert_eq!(press(&mut app, &["T"]), [Effect::LoadTrash]);
    app.mode = Mode::Board;
    press(&mut app, &["x"]);
    assert_eq!(app.mode, confirm("W-12", Mode::Board));
}

#[test]
fn trash_view_scrolls_to_keep_the_selection_on_screen() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    let card = fx.board().card(id("W-12")).unwrap().clone();
    app.trash = (1..=30)
        .map(|number| {
            let mut c = card.clone();
            c.id.number = number;
            c
        })
        .collect();
    app.mode = Mode::Trash { sel: 0 };
    press(&mut app, &["j"; 29]);
    let rows = screen(&app);
    // The header stays; 21 card rows fit above the hint row.
    assert_eq!(rows[0], " trash");
    assert_eq!(rows[1], " W-10 migrate invoices to v13");
    assert_eq!(rows[21], ">W-30 migrate invoices to v13");
    press(&mut app, &["k"; 29]);
    assert_eq!(screen(&app)[1], ">W-1 migrate invoices to v13");
}
