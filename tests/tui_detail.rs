//! Card detail: its layout, sections, focus, collapse and scrolling.

mod common;

use brain_swap::core::keys::KeyMap;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Detail, Effect, Input, Mode, Section, Selection, update};
use common::tui::{TuiFixture, assert_no_colour, press, render, rows};

const W12: CardId = CardId {
    letter: 'W',
    number: 12,
};

fn w(number: u32) -> CardId {
    CardId {
        letter: 'W',
        number,
    }
}

/// The `work_example` app with W-12 (Doing) selected.
fn board_on_w12() -> App {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.sel = Selection {
        column: 1,
        card: Some(W12),
    };
    app
}

fn detail_on_w12() -> App {
    let mut app = board_on_w12();
    press(&mut app, &["o"]);
    app
}

fn detail_rows() -> Vec<String> {
    rows(&render(&detail_on_w12(), 80, 24))
}

/// The `detail` fixture with `W-<number>` selected in `column`, still on the board.
fn board_on(number: u32, column: usize) -> App {
    let mut app = TuiFixture::new(Some("detail")).app();
    app.sel = Selection {
        column,
        card: Some(w(number)),
    };
    app
}

/// Card detail of W-5: a 40-line body and three notes.
fn detail_on_w5() -> App {
    let mut app = board_on(5, 1);
    press(&mut app, &["o"]);
    app
}

fn state(app: &App) -> &Detail {
    match &app.mode {
        Mode::Detail(d) => d,
        m => panic!("not in Detail: {m:?}"),
    }
}

/// The first row starting with `prefix`.
fn row_of(rows: &[String], prefix: &str) -> usize {
    let found = rows.iter().position(|r| r.starts_with(prefix));
    found.unwrap_or_else(|| panic!("no row {prefix:?}: {rows:#?}"))
}

#[test]
fn open_starts_on_the_body_with_nothing_collapsed_and_asks_for_the_markers() {
    let mut app = board_on_w12();
    assert_eq!(press(&mut app, &["o"]), [Effect::LoadLive]);
    let d = state(&app);
    assert_eq!((d.card, d.focus), (W12, Section::Body));
    assert!(d.collapsed.is_empty());
    assert_eq!((d.scroll, d.body, d.todo, d.note), (0, 0, 0, 0));
}

#[test]
fn open_without_selected_card_does_nothing() {
    let mut app = TuiFixture::new(None).app();
    assert!(press(&mut app, &["o"]).is_empty());
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn header_shows_id_title_column_and_note_age() {
    let buf = render(&detail_on_w12(), 80, 24);
    assert_eq!(
        rows(&buf)[0],
        " W-12 migrate invoices to v13 (Doing, 39 min ago)"
    );
    assert_no_colour(&buf);
}

#[test]
fn header_of_a_card_without_notes_says_so() {
    let mut app = board_on(4, 0);
    press(&mut app, &["o"]);
    assert_eq!(
        rows(&render(&app, 80, 24))[0],
        " W-4 tidy notes (Todo, no note)"
    );
}

#[test]
fn detail_shows_header_latest_note_body_todo_and_timeline_in_order() {
    let rows = detail_rows();
    let at = [
        row_of(&rows, " W-12 migrate invoices to v13"),
        row_of(&rows, " note 2/2,"),
        row_of(&rows, ">-- body "),
        row_of(&rows, "--- todo "),
        row_of(&rows, "--- timeline "),
        row_of(&rows, " note 1/2,"),
    ];
    assert!(at.windows(2).all(|p| p[0] < p[1]), "{at:?}: {rows:#?}");
    assert_eq!(
        rows[at[2] + 1..at[2] + 3],
        [
            " ## Goal",
            " Switch invoice reads and writes to the v13 procedures."
        ]
    );
    assert_eq!(rows[at[3] + 1], " no todo items");
}

#[test]
fn latest_note_shows_indicator_stamp_and_age() {
    assert_eq!(
        detail_rows()[1],
        " note 2/2, 2026-10-08T11:12:40+03:00, 39 min ago"
    );
}

#[test]
fn latest_note_shows_three_parts_and_its_place() {
    assert_eq!(
        detail_rows()[2..6],
        [
            " Doing:      migration test passes on staging",
            " Next:       open the MR, ask the DBA for the v13 deploy list",
            " Watch out:  nothing new",
            " Where: /home/smilen/Work/ati.billing (pane w4V:p9)",
        ]
    );
}

#[test]
fn section_headings_span_the_width() {
    let rows = detail_rows();
    let body = &rows[row_of(&rows, ">-- body ")];
    assert_eq!(body.chars().count(), 80);
    assert!(body.ends_with("---"), "{body}");
}

#[test]
fn timeline_lists_the_older_notes_newest_first_in_full() {
    let mut app = detail_on_w5();
    press(&mut app, &["z"]);
    let rows = rows(&render(&app, 80, 24));
    let tl = row_of(&rows, "--- timeline ");
    assert_eq!(
        rows[tl + 1..tl + 12],
        [
            " note 2/3, 2026-10-08T10:00:00+03:00, 1 h ago",
            " Doing:      two runs done",
            "             third run pending",
            " Next:       compare with v12",
            " Watch out:  nothing",
            " Where: /w/latency",
            " note 1/3, 2026-10-07T09:00:00+03:00, 1 d ago, auto",
            " Doing:      profiled the merge",
            " Next:       try a smaller lock",
            " Watch out:  numbers are noisy",
            " Where: /w/latency (pane w4V:p3)",
        ]
    );
}

#[test]
fn a_card_with_one_note_has_no_older_notes() {
    let rows = rows(&render(
        &{
            let mut app = board_on(6, 0);
            press(&mut app, &["o"]);
            app
        },
        80,
        24,
    ));
    assert_eq!(rows[row_of(&rows, "--- timeline ") + 1], " no older notes");
    assert_eq!(rows[1], " note 1/1, someday, ? ago");
}

#[test]
fn detail_never_shows_the_history_section() {
    let fx = TuiFixture::new(Some("detail"));
    let text = "---\ncolumn: Todo\n---\n# tidy notes\n\nthe body\n\n## History\n\n- 2026-10-06T10:00:00+03:00 created in Todo\n\n## Timeline\n";
    std::fs::write(fx.board_dir.join("W-4.md"), text).unwrap();
    let mut app = fx.app();
    app.mode = Mode::Detail(Detail::open(fx.board().card(w(4)).unwrap()));
    let rows = rows(&render(&app, 80, 24));
    assert!(rows.contains(&" the body".to_string()), "{rows:#?}");
    assert!(
        !rows
            .iter()
            .any(|r| r.contains("History") || r.contains("created in"))
    );
}

#[test]
fn collapse_leaves_the_body_heading_and_expanding_shows_it_again() {
    let mut app = detail_on_w12();
    assert!(press(&mut app, &["z"]).is_empty());
    let rows_folded = rows(&render(&app, 80, 24));
    let head = row_of(&rows_folded, ">-- body (collapsed) ");
    assert!(
        rows_folded[head + 1].starts_with("--- todo "),
        "{rows_folded:#?}"
    );
    assert!(!rows_folded.iter().any(|r| r == " ## Goal"));
    press(&mut app, &["z"]);
    assert_eq!(rows(&render(&app, 80, 24)), detail_rows());
}

#[test]
fn tab_moves_focus_from_body_to_todo_to_timeline_and_back() {
    let mut app = detail_on_w12();
    for want in [Section::Todo, Section::Timeline, Section::Body] {
        assert!(press(&mut app, &["tab"]).is_empty());
        assert_eq!(state(&app).focus, want);
    }
    press(&mut app, &["tab"]);
    let rows = rows(&render(&app, 80, 24));
    assert!(rows[row_of(&rows, "--- body ")].starts_with("--- body "));
    assert!(rows.iter().any(|r| r.starts_with(">-- todo ")), "{rows:#?}");
}

#[test]
fn z_collapses_the_focused_section_only() {
    let mut app = detail_on_w12();
    press(&mut app, &["tab", "tab", "z"]);
    assert_eq!(state(&app).collapsed, [Section::Timeline]);
    let rows = rows(&render(&app, 80, 24));
    let tl = row_of(&rows, ">-- timeline (collapsed) ");
    assert_eq!(rows[tl + 1], "");
    assert!(rows.iter().any(|r| r == " ## Goal"));
}

#[test]
fn reopening_detail_starts_on_the_body_with_nothing_collapsed() {
    let mut app = detail_on_w12();
    let fresh = app.mode.clone();
    press(&mut app, &["tab", "z", "q", "o"]);
    assert_eq!(app.mode, fresh);
}

#[test]
fn j_and_k_in_the_body_scroll_it_one_line() {
    let mut app = detail_on_w5();
    let body = |app: &App| {
        let rows = rows(&render(app, 80, 24));
        rows[row_of(&rows, ">-- body ") + 1].clone()
    };
    assert_eq!(body(&app), " ## Question");
    press(&mut app, &["j", "j"]);
    assert_eq!((state(&app).body, body(&app)), (2, " line 2".to_string()));
    press(&mut app, &["k"]);
    assert_eq!(body(&app), " line 1");
    press(&mut app, &["k", "k"]);
    assert_eq!(state(&app).body, 0);
}

#[test]
fn body_scroll_stops_at_its_last_line() {
    let mut app = detail_on_w5();
    press(&mut app, &["j"; 50]);
    assert_eq!(state(&app).body, 40);
    let rows = rows(&render(&app, 80, 24));
    assert_eq!(rows[row_of(&rows, ">-- body ") + 1], " line 40");
}

#[test]
fn timeline_j_selects_the_older_note_and_k_the_newer() {
    let mut app = detail_on_w5();
    press(&mut app, &["z", "tab", "tab"]);
    let selected = |app: &App| {
        let rows = rows(&render(app, 80, 24));
        rows.into_iter().find(|r| r.starts_with(">note ")).unwrap()
    };
    assert!(selected(&app).starts_with(">note 2/3,"));
    press(&mut app, &["j"]);
    assert!(selected(&app).starts_with(">note 1/3,"));
    press(&mut app, &["j"]);
    assert_eq!(state(&app).note, 0);
    press(&mut app, &["k", "k", "k"]);
    assert_eq!(state(&app).note, 1);
    assert!(selected(&app).starts_with(">note 2/3,"));
}

#[test]
fn unfocused_sections_show_no_cursor() {
    let mut app = detail_on_w5();
    press(&mut app, &["z"]);
    let rows = rows(&render(&app, 80, 24));
    assert!(!rows.iter().any(|r| r.starts_with(">note ")), "{rows:#?}");
}

#[test]
fn j_and_k_in_a_collapsed_section_do_nothing() {
    let mut app = detail_on_w5();
    press(&mut app, &["z", "j", "j"]);
    assert_eq!(state(&app).body, 0);
    press(&mut app, &["tab", "tab", "z", "j"]);
    assert_eq!(state(&app).note, 1);
}

#[test]
fn rebound_down_moves_within_the_section() {
    let mut app = detail_on_w5();
    app.keys = KeyMap::build(&[("down".into(), vec!["x".into()])]).0;
    press(&mut app, &["x"]);
    assert_eq!(state(&app).body, 1);
    assert!(press(&mut app, &["j"]).is_empty());
    assert_eq!(state(&app).body, 1);
}

#[test]
fn scroll_down_pages_the_whole_view_by_step() {
    let mut app = detail_on_w5();
    assert!(press(&mut app, &["ctrl+d"]).is_empty());
    assert_eq!(state(&app).scroll, 10);
    assert_eq!(rows(&render(&app, 80, 24))[0], " line 3");
    press(&mut app, &["ctrl+u"]);
    assert_eq!(state(&app).scroll, 0);
    assert!(rows(&render(&app, 80, 24))[0].starts_with(" W-5 "));
}

#[test]
fn scroll_up_clamps_at_top_and_scroll_down_at_the_last_row() {
    let mut app = detail_on_w5();
    press(&mut app, &["ctrl+u"]);
    assert_eq!(state(&app).scroll, 0);
    press(&mut app, &["ctrl+d"; 10]);
    let d = state(&app).clone();
    let total = brain_swap::tui::view_detail::lines(&app, &d, 80).len();
    assert_eq!(usize::from(d.scroll), total - 1);
    assert_eq!(
        rows(&render(&app, 80, 24))[0],
        " Where: /w/latency (pane w4V:p3)"
    );
}

#[test]
fn hint_row_shows_current_keys() {
    let mut app = detail_on_w5();
    assert_eq!(
        rows(&render(&app, 80, 24))[22],
        " r resume  p park  tab section  space toggle  a add  e edit  m move      ? help"
    );
    app.keys = KeyMap::build(&[("park".into(), vec!["x".into()])]).0;
    assert!(rows(&render(&app, 80, 24))[22].starts_with(" r resume  x park  tab section"));
}

#[test]
fn wide_body_line_cut_not_wrapped() {
    let fx = TuiFixture::new(Some("detail"));
    let wide = "界".repeat(60);
    let text = format!(
        "---\ncolumn: Doing\n---\n# wide\n{wide}\nsecond\n\n## Timeline\n\n### 2026-10-08T11:40:00+03:00\n- Doing: d\n- Next: n\n- Watch out: w\n"
    );
    std::fs::write(fx.board_dir.join("W-7.md"), text).unwrap();
    let mut app = fx.app();
    app.mode = Mode::Detail(Detail::open(fx.board().card(w(7)).unwrap()));
    let rows = rows(&render(&app, 80, 24));
    let at = row_of(&rows, " 界");
    assert_eq!(rows[at + 1], " second");
}

#[test]
fn ts5_2_quit_in_detail_returns_to_board() {
    for k in ["q", "esc"] {
        let mut app = detail_on_w12();
        assert!(press(&mut app, &[k]).is_empty(), "{k}");
        assert_eq!(app.mode, Mode::Board, "{k}");
        assert_eq!(app.sel.card, Some(W12), "{k}");
    }
}

#[test]
fn ts5_2_board_keys_do_nothing_in_detail() {
    let mut app = detail_on_w12();
    let mode = app.mode.clone();
    assert!(press(&mut app, &["n", "H", "L", "b", "l", "h", "o", "t", "c"]).is_empty());
    assert_eq!(app.mode, mode);
}

#[test]
fn enter_in_detail_does_nothing() {
    let mut app = detail_on_w12();
    let mode = app.mode.clone();
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, mode);
}

#[test]
fn detail_snapshots() {
    let mut w12 = detail_on_w12();
    let mut frames = vec![
        ("w12_80x24", render(&w12, 80, 24)),
        ("w12_120x40", render(&w12, 120, 40)),
    ];
    press(&mut w12, &["tab", "tab"]);
    frames.push(("w12_timeline_80x24", render(&w12, 80, 24)));
    let mut w5 = detail_on_w5();
    press(&mut w5, &["z", "tab", "z", "tab"]);
    frames.push(("w5_timeline_80x24", render(&w5, 80, 24)));
    let mut w4 = board_on(4, 0);
    press(&mut w4, &["o"]);
    frames.push(("no_note_80x24", render(&w4, 80, 24)));
    for (name, buf) in frames {
        assert_no_colour(&buf);
        insta::assert_snapshot!(format!("detail_{name}"), rows(&buf).join("\n"));
    }
}

#[test]
fn note_without_place_shows_where_none() {
    let rows = rows(&render(&detail_on_w5(), 80, 24));
    assert_eq!(rows[5], " Where: none");
}

#[test]
fn help_from_detail_returns_to_detail() {
    let mut app = detail_on_w5();
    press(&mut app, &["ctrl+d", "tab", "z"]);
    let want = app.mode.clone();
    assert!(press(&mut app, &["?"]).is_empty());
    assert_eq!(
        app.mode,
        Mode::Help {
            back: Box::new(want.clone())
        }
    );
    assert!(press(&mut app, &["x"]).is_empty());
    assert_eq!(app.mode, want);
}

/// Appends a note to W-5 on disk.
fn park_on_w5(fx: &TuiFixture) {
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(fx.board_dir.join("W-5.md"))
        .unwrap();
    std::io::Write::write_all(
        &mut f,
        b"\n### 2026-10-08T11:50:00+03:00\n- Doing: d\n- Next: n\n- Watch out: w\n",
    )
    .unwrap();
}

#[test]
fn reload_in_detail_keeps_the_selected_timeline_note() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = fx.app();
    app.mode = Mode::Detail(Detail::open(fx.board().card(w(5)).unwrap()));
    press(&mut app, &["z", "tab", "tab", "j"]);
    assert_eq!(state(&app).note, 0);
    park_on_w5(&fx);
    assert!(update(&mut app, Input::Reloaded(fx.board())).is_empty());
    assert_eq!(state(&app).note, 0);
    let rows = rows(&render(&app, 80, 40));
    assert_eq!(rows[1], " note 4/4, 2026-10-08T11:50:00+03:00, 2 min ago");
    assert!(
        rows.iter().any(|r| r.starts_with(">note 1/4,")),
        "{rows:#?}"
    );
}

#[test]
fn reload_clamps_the_cursors_of_a_card_that_shrank() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    let mut d = Detail::open(fx.board().card(W12).unwrap());
    (d.body, d.todo, d.note) = (100, 5, 9);
    app.mode = Mode::Detail(d);
    update(&mut app, Input::Reloaded(fx.board()));
    let d = state(&app);
    assert_eq!((d.body, d.todo, d.note), (6, 0, 0));
}

#[test]
fn reload_with_card_gone_returns_to_board() {
    let fx = TuiFixture::new(Some("detail"));
    let detail = Mode::Detail(Detail::open(fx.board().card(w(5)).unwrap()));
    let help = Mode::Help {
        back: Box::new(detail.clone()),
    };
    std::fs::remove_file(fx.board_dir.join("W-5.md")).unwrap();
    for mode in [detail, help] {
        let mut app = fx.app();
        app.mode = mode;
        update(&mut app, Input::Reloaded(fx.board()));
        assert_eq!(app.mode, Mode::Board);
    }
}

#[test]
fn focusing_a_section_below_the_screen_scrolls_it_into_view() {
    let mut app = detail_on_w5();
    press(&mut app, &["tab"]);
    row_of(&rows_of(&app), ">-- todo ");
    press(&mut app, &["tab"]);
    let shown = rows_of(&app);
    row_of(&shown, ">-- timeline ");
    row_of(&shown, ">note 2/3,");
    press(&mut app, &["tab"]);
    row_of(&rows_of(&app), ">-- body ");
}

#[test]
fn moving_in_the_timeline_keeps_the_selected_note_on_screen() {
    let mut app = detail_on_w5();
    press(&mut app, &["tab", "tab", "j"]);
    let shown = rows_of(&app);
    let at = row_of(&shown, ">note 1/3,");
    // The whole note, down to its `Where:` line, above the hint row.
    assert!(
        shown[at..22].iter().any(|r| r.starts_with(" Where:")),
        "{shown:#?}"
    );
    press(&mut app, &["k"]);
    row_of(&rows_of(&app), ">note 2/3,");
}

#[test]
fn a_cursor_already_on_screen_keeps_the_scroll() {
    let mut app = detail_on_w12();
    press(&mut app, &["tab", "tab", "j", "k"]);
    assert_eq!(state(&app).scroll, 0);
}

/// The rows of `app` at 80x24.
fn rows_of(app: &App) -> Vec<String> {
    rows(&render(app, 80, 24))
}
