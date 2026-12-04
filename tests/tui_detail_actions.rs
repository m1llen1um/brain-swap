//! Card detail's note and card actions: promote, open URL, copy the note or the ID.

mod common;

use brain_swap::cli::out::{SessionView, card_block};
use brain_swap::core::config::load;
use brain_swap::core::model::CardId;
use brain_swap::tui::Prepared;
use brain_swap::tui::app::{App, Draft, Effect, Input, Mode, Selection, card_urls, note_text};
use brain_swap::tui::runtime::Runtime;
use common::tui::{
    Desk, FakeClipboard, FakeGuard, FakeOpener, NoLauncher, TuiFixture, assert_modal_no_colour,
    fake_runtime_desk, key, modal, no_runner, press, render, rows,
};
use ratatui::backend::TestBackend;
use std::fs;

const W4: CardId = CardId {
    letter: 'W',
    number: 4,
};
const W12: CardId = CardId {
    letter: 'W',
    number: 12,
};
const PR: &str = "https://github.com/m1llen1um/brain-swap/pull/2";

/// The `work_example` app with `card` of `column` selected.
fn board_on(fx: &TuiFixture, column: usize, card: CardId) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column,
        card: Some(card),
    };
    app
}

/// The `detail` fixture with W-4 (Todo) written with `body` and no notes.
fn w4_with(body: &str) -> TuiFixture {
    let fx = TuiFixture::new(Some("detail"));
    let text = format!("---\ncolumn: Todo\n---\n# tidy notes\n\n{body}\n\n## Timeline\n");
    fs::write(fx.board_dir.join("W-4.md"), text).unwrap();
    fx
}

/// A runtime on `fx` with `card` of `column` selected, `desk` as opener and clipboard.
fn runtime(fx: &TuiFixture, column: usize, card: CardId, desk: Desk) -> Runtime<TestBackend> {
    let prepared = Prepared {
        app: board_on(fx, column, card),
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    let (launcher, guard) = (Box::new(NoLauncher), FakeGuard::default());
    fake_runtime_desk(
        &fx.env,
        prepared,
        80,
        24,
        launcher,
        guard,
        no_runner(),
        desk,
    )
    .0
}

fn desk() -> (Desk, FakeOpener, FakeClipboard) {
    let (opener, clipboard) = (FakeOpener::default(), FakeClipboard::default());
    let desk = Desk {
        opener: opener.clone(),
        clipboard: clipboard.clone(),
    };
    (desk, opener, clipboard)
}

fn keys(rt: &mut Runtime<TestBackend>, keys: &[&str]) {
    for k in keys {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
}

fn frame(rt: &mut Runtime<TestBackend>) -> Vec<String> {
    rt.draw().unwrap();
    rows(rt.terminal.backend().buffer())
}

#[test]
fn promote_of_an_older_note_appends_a_copy_that_back_shows() {
    let fx = TuiFixture::new(Some("work_example"));
    let older = fx.board().card(W12).unwrap().notes[0].clone();
    let (desk, _, _) = desk();
    let mut rt = runtime(&fx, 1, W12, desk);
    keys(&mut rt, &["o", "tab", "tab", "P"]);
    let board = fx.board();
    let card = board.card(W12).unwrap();
    assert_eq!(card.notes.len(), 3);
    let latest = card.latest_note().unwrap();
    assert_eq!(
        (&latest.doing, &latest.next, &latest.watch_out),
        (&older.doing, &older.next, &older.watch_out)
    );
    assert_eq!((&latest.place, latest.auto), (&older.place, true));
    assert_eq!(latest.at, Some(fx.env.now.clone()));
    // `/bs-back` prints the context block, whose latest note is the copy.
    let block = card_block(card, &board, &fx.env.now, &SessionView::Resolved(None));
    let want = "latest note: 2026-10-08T11:52:00+03:00, now, auto, by another session\n\
                Doing: switched InvoiceRepository to v13, unit tests green\n\
                Next: rerun the migration test against the staging copy\n";
    assert!(block.contains(want), "{block}");
    assert!(matches!(rt.app().mode, Mode::Detail(_)));
}

#[test]
fn promote_on_the_latest_note_appends_anyway() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on(&fx, 1, W12);
    let latest = fx.board().card(W12).unwrap().notes[1].clone();
    press(&mut app, &["o"]);
    assert_eq!(
        press(&mut app, &["P"]),
        [Effect::Park(W12, Draft::of(&latest))]
    );
}

#[test]
fn promote_and_copy_without_a_note_say_so() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = board_on(&fx, 0, W4);
    press(&mut app, &["o"]);
    let detail = app.mode.clone();
    for k in ["P", "y"] {
        assert!(press(&mut app, &[k]).is_empty(), "{k}");
        assert_eq!(
            app.mode,
            Mode::Message {
                text: "no note yet".into(),
                back: Box::new(detail.clone())
            }
        );
        press(&mut app, &["x"]);
    }
}

#[test]
fn open_url_with_one_url_opens_it_at_once() {
    let fx = w4_with(&format!("See {PR} for the review."));
    let (desk, opener, _) = desk();
    let mut rt = runtime(&fx, 0, W4, desk);
    keys(&mut rt, &["o", "u"]);
    assert_eq!(*opener.0.borrow(), [PR]);
    assert!(matches!(rt.app().mode, Mode::Detail(_)));
}

#[test]
fn open_url_with_two_urls_shows_both_to_pick_from() {
    let fx = w4_with(&format!("{PR}\nsee also <https://example.com/b>."));
    let mut app = board_on(&fx, 0, W4);
    press(&mut app, &["o"]);
    let detail = app.mode.clone();
    assert!(press(&mut app, &["u"]).is_empty());
    let buf = render(&app, 80, 24);
    assert_modal_no_colour(&buf);
    assert_eq!(
        modal(&buf),
        [
            " open a URL of W-4 tidy notes:",
            &format!(">1. {PR}"),
            " 2. https://example.com/b",
        ]
    );
    assert_eq!(
        press(&mut app, &["j", "j", "enter"]),
        [Effect::OpenUrl("https://example.com/b".into())]
    );
    assert_eq!(app.mode, detail);
    press(&mut app, &["u", "esc"]);
    assert_eq!(app.mode, detail);
}

#[test]
fn picking_a_url_opens_it() {
    let fx = w4_with(&format!("{PR}\nhttps://example.com/b"));
    let (desk, opener, _) = desk();
    let mut rt = runtime(&fx, 0, W4, desk);
    keys(&mut rt, &["o", "u", "enter", "u", "esc"]);
    assert_eq!(*opener.0.borrow(), [PR]);
}

#[test]
fn open_url_without_a_url_says_so() {
    let fx = w4_with("no links here");
    let mut app = board_on(&fx, 0, W4);
    press(&mut app, &["o"]);
    let detail = app.mode.clone();
    assert!(press(&mut app, &["u"]).is_empty());
    assert_eq!(
        app.mode,
        Mode::Message {
            text: "no URL in this card".into(),
            back: Box::new(detail)
        }
    );
    assert_eq!(modal(&render(&app, 80, 24)), [" no URL in this card"]);
}

#[test]
fn card_urls_scan_title_body_and_notes_once_each_in_file_order() {
    let fx = TuiFixture::new(Some("detail"));
    let text = format!(
        "---\ncolumn: Todo\n---\n# fix http://a.example/x\n\nsee [the PR]({PR}), then {PR}.\n`https://c.example/q?a=1`\nhttp://\n\n## History\n\n- 2026-10-08T09:00:00+03:00 created in Todo\n\n## Timeline\n\n### 2026-10-08T10:00:00+03:00\n- Doing: read https://d.example/doc;\n- Next: http://a.example/x\n- Watch out: w\n"
    );
    fs::write(fx.board_dir.join("W-4.md"), text).unwrap();
    assert_eq!(
        card_urls(fx.board().card(W4).unwrap()),
        [
            "http://a.example/x",
            PR,
            "https://c.example/q?a=1",
            "https://d.example/doc",
        ]
    );
}

#[test]
fn copy_note_copies_the_latest_note_as_three_lines() {
    let fx = TuiFixture::new(Some("work_example"));
    let (desk, _, clipboard) = desk();
    let mut rt = runtime(&fx, 1, W12, desk);
    keys(&mut rt, &["o", "y"]);
    assert_eq!(
        *clipboard.copied.borrow(),
        ["Doing: migration test passes on staging\n\
          Next: open the MR, ask the DBA for the v13 deploy list\n\
          Watch out: nothing new"]
    );
    assert_eq!(rt.app().status.as_deref(), Some("copied"));
    assert_eq!(frame(&mut rt)[23], " copied");
}

#[test]
fn copy_note_in_the_timeline_copies_the_selected_note() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = board_on(&fx, 1, W12);
    press(&mut app, &["o", "tab", "tab"]);
    let older = fx.board().card(W12).unwrap().notes[0].clone();
    assert_eq!(press(&mut app, &["y"]), [Effect::Copy(note_text(&older))]);
}

#[test]
fn copied_note_leaves_out_empty_parts_and_keeps_multi_line_ones() {
    let fx = TuiFixture::new(Some("detail"));
    let w5 = fx
        .board()
        .card(CardId::parse("W-5").unwrap())
        .unwrap()
        .clone();
    let mut n = w5.notes[1].clone();
    n.next = " ".into();
    assert_eq!(
        note_text(&n),
        "Doing: two runs done\nthird run pending\nWatch out: nothing"
    );
}

#[test]
fn copy_id_copies_the_card_id() {
    let fx = TuiFixture::new(Some("detail"));
    let (desk, _, clipboard) = desk();
    let mut rt = runtime(&fx, 0, W4, desk);
    keys(&mut rt, &["o", "Y"]);
    assert_eq!(*clipboard.copied.borrow(), ["W-4"]);
}

#[test]
fn copy_without_a_clipboard_tool_says_none_was_found() {
    let fx = TuiFixture::new(Some("work_example"));
    let (_, opener, _) = desk();
    let clipboard = FakeClipboard {
        missing: true,
        ..Default::default()
    };
    let desk = Desk { opener, clipboard };
    let mut rt = runtime(&fx, 1, W12, desk);
    keys(&mut rt, &["o", "y"]);
    let text = "no clipboard tool found (wl-copy, xclip or pbcopy)";
    assert!(matches!(&rt.app().mode, Mode::Message { text: t, .. } if t == text));
    rt.draw().unwrap();
    assert_eq!(modal(rt.terminal.backend().buffer()), [format!(" {text}")]);
    keys(&mut rt, &["x"]);
    assert!(matches!(rt.app().mode, Mode::Detail(_)));
}
