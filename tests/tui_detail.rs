//! Card detail: the header, the sidebar of sections, the latest note and the section box.

mod common;

use brain_swap::adapters::herdr::LiveSession;
use brain_swap::core::keys::KeyMap;
use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Detail, Effect, Input, Mode, Pick, Section, Selection, update};
use common::tui::{TuiFixture, press, render, rows};
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use std::fs;

const W12: CardId = CardId {
    letter: 'W',
    number: 12,
};
const LIVE: &str = "55583127-a22a-49bc-a803-e777c377a595";

fn w(number: u32) -> CardId {
    CardId {
        letter: 'W',
        number,
    }
}

/// The `work_example` app in card detail of W-12 (Doing; Goal, empty Acceptance, Context; two
/// notes).
fn detail_on_w12() -> App {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.sel = Selection {
        column: 1,
        card: Some(W12),
    };
    press(&mut app, &["o"]);
    app
}

/// The `detail` fixture with W-4's file replaced by `text`, in card detail of W-4.
fn detail_of(text: &str) -> App {
    let fx = TuiFixture::new(Some("detail"));
    fs::write(fx.board_dir.join("W-4.md"), text).unwrap();
    let mut app = fx.app();
    app.mode = Mode::Detail(Detail::open(fx.board().card(w(4)).unwrap()));
    app
}

/// A W-4 card in Todo with `body` and no notes.
fn card_with(body: &str) -> String {
    format!("---\ncolumn: Todo\n---\n# tidy notes\n\n{body}\n\n## Timeline\n")
}

fn state(app: &App) -> &Detail {
    match &app.mode {
        Mode::Detail(d) => d,
        m => panic!("not in Detail: {m:?}"),
    }
}

/// The sidebar's rows (24 columns wide at 120x40): the text between its borders, from the row
/// under its top border to the row above its bottom one, blank rows left out.
fn sidebar(buf: &Buffer) -> Vec<String> {
    let rows = rows(buf);
    rows.iter()
        .skip(2)
        .map(|r| r.chars().take(24).collect::<String>())
        .take_while(|r| !r.starts_with('╰'))
        .map(|r| r.trim_matches('│').trim().to_string())
        .filter(|r| !r.is_empty())
        .collect()
}

/// The sidebar rows' names, without counts.
fn names(buf: &Buffer) -> Vec<String> {
    sidebar(buf)
        .iter()
        .map(|r| r.split_whitespace().next().unwrap_or("").to_string())
        .collect()
}

/// The x where `text` starts on row `y`.
fn col_of(buf: &Buffer, y: u16, text: &str) -> u16 {
    let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
    let at = row
        .find(text)
        .unwrap_or_else(|| panic!("no {text:?} in {row:?}"));
    u16::try_from(row[..at].chars().count()).unwrap()
}

fn screen(app: &App) -> Vec<String> {
    rows(&render(app, 120, 40))
}

#[test]
fn open_selects_todo_and_asks_for_the_markers() {
    let mut app = TuiFixture::new(Some("work_example")).app();
    app.sel = Selection {
        column: 1,
        card: Some(W12),
    };
    assert_eq!(press(&mut app, &["o"]), [Effect::LoadLive]);
    let d = state(&app);
    assert_eq!(
        (d.card, d.focus, d.todo, d.session),
        (W12, Section::Todo, 0, 0)
    );
}

#[test]
fn the_top_row_shows_id_title_column_and_last_park() {
    let rows = screen(&detail_on_w12());
    assert!(
        rows[0].starts_with(" W-12  migrate invoices to v13"),
        "{}",
        rows[0]
    );
    assert!(
        rows[0].trim_end().ends_with("Doing · last park 39 min ago"),
        "{}",
        rows[0]
    );
}

#[test]
fn layout_puts_the_sidebar_left_the_note_top_right_and_the_section_below() {
    let buf = render(&detail_on_w12(), 120, 40);
    let rows = rows(&buf);
    assert!(rows[1].starts_with("╭ Sections "), "{}", rows[1]);
    assert!(
        rows[1][..].contains("╭ Latest note  2/2 · 2026-10-08T11:12:40+03:00 · 39 min ago "),
        "{}",
        rows[1]
    );
    let note_x = col_of(&buf, 1, "╭ Latest note");
    assert_eq!(note_x, 25, "the sidebar is 24 wide on a 120-column screen");
    let todo = rows.iter().position(|r| r.contains("╭ Todo 0/0")).unwrap();
    assert!(todo > 1);
    assert!(
        rows[2].contains("Doing      migration test passes on staging"),
        "{}",
        rows[2]
    );
    assert!(
        rows[3].contains("Next       open the MR, ask the DBA for the v13 deploy list"),
        "{}",
        rows[3]
    );
    assert!(rows[4].contains("Watch out  nothing new"), "{}", rows[4]);
    assert!(
        rows[5].contains("/home/smilen/Work/ati.billing · pane w4V:p9 · session 55583127"),
        "{}",
        rows[5]
    );
}

#[test]
fn the_note_box_is_cyan_and_its_labels_yellow() {
    let buf = render(&detail_on_w12(), 120, 40);
    let x = col_of(&buf, 1, "╭ Latest note");
    assert_eq!(buf[(x, 1)].fg, Color::Cyan);
    let label = col_of(&buf, 2, "Doing");
    assert_eq!(buf[(label, 2)].fg, Color::Yellow);
}

#[test]
fn sidebar_lists_lists_then_non_empty_headings_with_context_and_history_dim() {
    let body = "## Goal\nship it\n\n## Acceptance\n\n## Context\nai notes\n\n## History\n\n- 2026-10-06T10:00:00+03:00 created in Todo";
    let app = detail_of(&card_with(body));
    let buf = render(&app, 120, 40);
    assert_eq!(
        names(&buf),
        ["Todo", "Sessions", "Timeline", "Goal", "Context", "History"]
    );
    let rows = rows(&buf);
    let y = rows.iter().position(|r| r.contains("│ Context")).unwrap();
    let x = col_of(&buf, u16::try_from(y).unwrap(), "Context");
    assert_eq!(buf[(x, u16::try_from(y).unwrap())].fg, Color::DarkGray);
    let y = rows.iter().position(|r| r.contains("│ Goal")).unwrap();
    let x = col_of(&buf, u16::try_from(y).unwrap(), "Goal");
    assert_ne!(buf[(x, u16::try_from(y).unwrap())].fg, Color::DarkGray);
}

#[test]
fn counts_sit_at_the_right_of_the_list_rows() {
    let body = "- [x] one\n- [ ] two\n- [ ] three";
    let app = detail_of(&card_with(body));
    let side = sidebar(&render(&app, 120, 40));
    assert!(
        side[0].starts_with("Todo") && side[0].ends_with("1/3"),
        "{side:?}"
    );
    assert!(
        side[1].starts_with("Sessions") && side[1].ends_with('0'),
        "{side:?}"
    );
    assert!(
        side[2].starts_with("Timeline") && side[2].ends_with('0'),
        "{side:?}"
    );
}

#[test]
fn empty_lists_still_have_rows_and_say_so() {
    let mut app = detail_of(&card_with("plain text"));
    assert!(screen(&app).iter().any(|r| r.contains("no todo items")));
    press(&mut app, &["tab"]);
    assert!(screen(&app).iter().any(|r| r.contains("no sessions")));
    press(&mut app, &["tab"]);
    assert!(screen(&app).iter().any(|r| r.contains("no older notes")));
}

#[test]
fn open_highlights_the_first_todo_item() {
    let app = detail_of(&card_with("- [ ] first\n- [ ] second"));
    let buf = render(&app, 120, 40);
    let rows = rows(&buf);
    let y = rows.iter().position(|r| r.contains("[ ] first")).unwrap();
    let x = col_of(&buf, u16::try_from(y).unwrap(), "[ ] first");
    let cell = &buf[(x, u16::try_from(y).unwrap())];
    assert!(cell.modifier.contains(ratatui::style::Modifier::REVERSED));
}

#[test]
fn tab_walks_the_rows_and_shift_tab_walks_back() {
    let mut app = detail_on_w12();
    press(&mut app, &["tab", "tab"]);
    assert_eq!(state(&app).focus, Section::Timeline);
    assert!(screen(&app).iter().any(|r| r.contains("╭ Timeline 1")));
    press(&mut app, &["backtab"]);
    assert_eq!(state(&app).focus, Section::Sessions);
}

#[test]
fn tab_on_the_last_row_wraps_to_todo_and_shift_tab_on_todo_to_the_last() {
    let mut app = detail_on_w12();
    press(&mut app, &["backtab"]);
    assert_eq!(
        state(&app).focus,
        Section::Part(1),
        "Context, the last part"
    );
    press(&mut app, &["tab"]);
    assert_eq!(state(&app).focus, Section::Todo);
}

#[test]
fn a_part_shows_its_text_wrapped_to_the_box_and_the_note_stays() {
    let long = "word ".repeat(40);
    let mut app = detail_of(&card_with(&format!("## Goal\n{}", long.trim_end())));
    let before: Vec<String> = screen(&app)[..3].to_vec();
    press(&mut app, &["tab", "tab", "tab"]);
    assert_eq!(state(&app).focus, Section::Part(0));
    let rows = screen(&app);
    assert_eq!(rows[..3], before[..]);
    let words: Vec<&String> = rows.iter().filter(|r| r.contains("word word")).collect();
    assert!(words.len() >= 2, "wrapped onto several rows: {rows:#?}");
}

#[test]
fn j_scrolls_a_long_part_and_the_note_stays() {
    let lines: Vec<String> = (1..=60).map(|i| format!("line {i:02}")).collect();
    let mut app = detail_of(&card_with(&format!("## Context\n{}", lines.join("\n"))));
    press(&mut app, &["backtab"]);
    assert!(screen(&app).iter().any(|r| r.contains("line 01")));
    press(&mut app, &["j", "j"]);
    assert_eq!(state(&app).scroll, 2);
    let rows = screen(&app);
    assert!(
        !rows.iter().any(|r| r.contains("line 01")) && rows.iter().any(|r| r.contains("line 03"))
    );
    assert!(rows[1].contains("╭ Latest note") || rows[2].contains("no note yet"));
    press(&mut app, &["ctrl+d"]);
    assert_eq!(state(&app).scroll, 12);
}

#[test]
fn r_on_the_selected_older_note_resumes_that_note() {
    let mut app = detail_on_w12();
    press(&mut app, &["tab", "tab"]);
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(W12, Pick::Note(0))]
    );
}

#[test]
fn r_with_todo_selected_takes_the_card_sessions() {
    let mut app = detail_on_w12();
    assert_eq!(
        press(&mut app, &["r"]),
        [Effect::Resume(W12, Pick::Latest(Some(1)))]
    );
}

#[test]
fn y_with_todo_selected_copies_the_latest_note() {
    let mut app = detail_on_w12();
    let effects = press(&mut app, &["y"]);
    let [Effect::Copy(text)] = &effects[..] else {
        panic!("{effects:?}");
    };
    assert!(text.contains("migration test passes on staging"), "{text}");
}

#[test]
fn the_note_title_ends_with_auto_and_live() {
    let text = "---\ncolumn: Todo\n---\n# tidy notes\n\n## Timeline\n\n### 2026-10-08T11:00:00+03:00 auto\n- Doing: d\n- Next: n\n- Watch out: w\n<!-- where: cwd=/w pane=w4V:p9 session=55583127-a22a-49bc-a803-e777c377a595 -->\n";
    let mut app = detail_of(text);
    let live = vec![LiveSession {
        session: LIVE.into(),
        title: None,
    }];
    update(&mut app, Input::Live(Some(live)));
    let rows = screen(&app);
    assert!(
        rows[1].contains("· 52 min ago · auto · live ╮") || rows[1].contains("· auto · live "),
        "{}",
        rows[1]
    );
}

#[test]
fn a_card_without_a_note_says_so_in_the_box_and_the_top_row() {
    let app = detail_of(&card_with("text"));
    let rows = screen(&app);
    assert!(
        rows[0].trim_end().ends_with("Todo · no note"),
        "{}",
        rows[0]
    );
    assert!(rows[2].contains("no note yet"), "{}", rows[2]);
}

#[test]
fn z_does_nothing_and_help_lists_no_collapse() {
    let mut app = detail_on_w12();
    let before = app.mode.clone();
    assert!(press(&mut app, &["z"]).is_empty());
    assert_eq!(app.mode, before);
    press(&mut app, &["?"]);
    assert!(!screen(&app).iter().any(|r| r.contains("collapse")));
}

#[test]
fn a_config_that_sets_collapse_warns_it_is_unknown() {
    let (_, warnings) = KeyMap::build(&[("collapse".to_string(), vec!["z".to_string()])]);
    assert_eq!(warnings, ["key config: collapse: unknown action"]);
}

#[test]
fn on_80x24_the_sidebar_is_19_wide_and_every_box_shows() {
    let buf = render(&detail_on_w12(), 80, 24);
    assert_eq!(col_of(&buf, 1, "╭ Latest note"), 20);
    let rows = rows(&buf);
    assert!(rows[1].starts_with("╭ Sections"));
    assert!(rows.iter().any(|r| r.contains("╭ Todo 0/0")));
}

#[test]
fn a_todo_heading_gets_no_row_of_its_own() {
    let app = detail_of(&card_with(
        "## Goal\ng\n\n## Todo\n- [ ] run gate\n- [x] write spec",
    ));
    let buf = render(&app, 120, 40);
    assert_eq!(names(&buf), ["Todo", "Sessions", "Timeline", "Goal"]);
    let rows = rows(&buf);
    assert!(rows.iter().any(|r| r.contains("[ ] run gate")));
}

#[test]
fn text_above_the_first_heading_gets_a_body_row_after_timeline() {
    let mut app = detail_of(&card_with("a loose line\n\n## Goal\ng"));
    assert_eq!(
        names(&render(&app, 120, 40)),
        ["Todo", "Sessions", "Timeline", "Body", "Goal"]
    );
    press(&mut app, &["tab", "tab", "tab"]);
    assert!(screen(&app).iter().any(|r| r.contains("a loose line")));
}

#[test]
fn quit_returns_to_the_board() {
    let mut app = detail_on_w12();
    press(&mut app, &["q"]);
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn enter_outside_the_sessions_box_does_nothing() {
    let mut app = detail_on_w12();
    let before = app.mode.clone();
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, before);
}

#[test]
fn reload_with_the_card_gone_returns_to_the_board() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    app.mode = Mode::Detail(Detail::open(fx.board().card(W12).unwrap()));
    fs::remove_file(fx.board_dir.join("W-12.md")).unwrap();
    update(&mut app, Input::Reloaded(fx.board()));
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn reload_that_drops_the_selected_part_selects_todo() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = fx.app();
    app.mode = Mode::Detail(Detail::open(fx.board().card(W12).unwrap()));
    press(&mut app, &["backtab"]);
    assert_eq!(state(&app).focus, Section::Part(1));
    let text = fs::read_to_string(fx.board_dir.join("W-12.md")).unwrap();
    let text = text.replace(
        "The DBA applies the procedure on staging; we hand over the SQL only.\n",
        "",
    );
    fs::write(fx.board_dir.join("W-12.md"), text).unwrap();
    update(&mut app, Input::Reloaded(fx.board()));
    assert_eq!(state(&app).focus, Section::Todo);
}

#[test]
fn detail_snapshots() {
    for (w, h) in [(80, 24), (120, 40)] {
        let text = rows(&render(&detail_on_w12(), w, h)).join("\n");
        insta::assert_snapshot!(format!("detail_sidebar_w12_{w}x{h}"), text);
    }
}
