//! The board's header, columns and cards.

mod common;

use brain_swap::core::model::{Card, CardId};
use brain_swap::tui::app::{App, Input, Selection, update};
use brain_swap::tui::view_board::card_lines;
use brain_swap::tui::{gate, prepare};
use common::tui::{Ev, TuiFixture, render, rows, write_card};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use std::time::Duration;

fn app(fixture: &str) -> App {
    TuiFixture::new(Some(fixture)).app()
}

fn id(s: &str) -> CardId {
    CardId::parse(s).unwrap()
}

fn card(app: &App, s: &str) -> Card {
    app.board.card(id(s)).unwrap().clone()
}

fn w12_selected() -> App {
    let mut app = app("work_example");
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    app
}

/// W-12 with its latest note's Doing and Next replaced.
fn second_line(doing: &str, next: &str) -> String {
    let app = app("work_example");
    let mut c = card(&app, "W-12");
    let n = c.notes.last_mut().unwrap();
    (n.doing, n.next) = (doing.into(), next.into());
    card_lines(&c, &app.now).1
}

#[test]
fn card_lines_show_id_title_age_and_next() {
    let app = app("work_example");
    assert_eq!(
        card_lines(&card(&app, "W-12"), &app.now),
        (
            "W-12 migrate invoices to v13".to_string(),
            "  39 min  open the MR, ask the DBA for the v13 deploy list".to_string()
        )
    );
}

#[test]
fn card_without_notes_shows_no_note() {
    let app = app("work_example");
    assert_eq!(card_lines(&card(&app, "W-11"), &app.now).1, "  no note");
}

#[test]
fn preview_falls_back_to_doing() {
    assert_eq!(second_line("first\nsecond", ""), "  39 min  first");
}

#[test]
fn preview_is_first_line_of_next() {
    assert!(second_line("doing", "a\nb").ends_with("  a"));
}

#[test]
fn empty_next_and_doing_show_only_age() {
    assert_eq!(second_line("", ""), "  39 min");
}

#[test]
fn header_shows_board_name_path_and_card_count() {
    let rows = rows(&render(&app("work_example"), 80, 24));
    assert!(
        rows[0].starts_with(" work   ~/.local/share/brain-swap/work"),
        "{}",
        rows[0]
    );
    assert!(rows[0].ends_with("3 cards"), "{}", rows[0]);
}

/// The x where `text` starts on row `y`.
fn col_of(buf: &Buffer, y: u16, text: &str) -> u16 {
    let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
    let at = row
        .find(text)
        .unwrap_or_else(|| panic!("no {text:?} in {row:?}"));
    u16::try_from(row[..at].chars().count()).unwrap()
}

#[test]
fn column_boxes_are_titled_with_counts_and_the_focused_one_is_bright() {
    let buf = render(&w12_selected(), 80, 24);
    let row = &rows(&buf)[1];
    let at: Vec<usize> = ["╭ Todo 1 ", "╭ Doing 1 ", "╭ Done 1 "]
        .iter()
        .map(|h| row.find(h).unwrap_or_else(|| panic!("{h} in {row}")))
        .collect();
    assert!(at.is_sorted(), "{row}");
    let doing = col_of(&buf, 1, "╭ Doing 1");
    assert_eq!(buf[(doing, 1)].fg, Color::White);
    assert_eq!(buf[(doing + 2, 1)].fg, Color::Cyan);
    let todo = col_of(&buf, 1, "╭ Todo 1");
    assert_eq!(buf[(todo, 1)].fg, Color::DarkGray);
}

#[test]
fn the_selected_card_rows_are_reversed_inside_their_box() {
    let buf = render(&w12_selected(), 80, 24);
    let x0 = col_of(&buf, 2, "W-12");
    let right = col_of(&buf, 1, "╭ Done") - 4;
    for y in 0..24 {
        for x in 0..80 {
            let inside = (2..=4).contains(&y) && (x0..=right).contains(&x);
            let reversed = buf[(x, y)].modifier.contains(Modifier::REVERSED);
            assert_eq!(reversed, inside, "cell ({x}, {y})");
        }
    }
}

/// The text inside column box `k` (0 for the leftmost) on each row between its borders, the
/// padding removed and trailing blanks trimmed.
fn box_rows(rows: &[String], k: usize) -> Vec<String> {
    rows[2..]
        .iter()
        .take_while(|r| !r.starts_with('╰'))
        .map(|r| {
            let t = r.split('│').nth(1 + 2 * k).unwrap_or_default();
            t.strip_prefix(' ').unwrap_or(t).trim_end().to_string()
        })
        .collect()
}

/// `card <id>` with one note, its title made `title`.
fn retitle(fx: &TuiFixture, id: &str, title: &str) {
    let path = fx.board_dir.join(format!("{id}.md"));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen(&format!("# card {id}\n"), &format!("# {title}\n"), 1),
    )
    .unwrap();
}

#[test]
fn a_long_title_wraps_under_itself() {
    let rows = rows(&render(&app("work_example"), 80, 24));
    let todo = box_rows(&rows, 0);
    assert_eq!(
        todo[..3],
        ["W-11 invoice PDF shows", "     the wrong VAT", "  no note"],
        "{rows:#?}"
    );
    assert!(rows.iter().all(|r| r.chars().count() <= 80));
}

#[test]
fn a_title_past_three_rows_is_cut_with_an_ellipsis() {
    let fx = TuiFixture::new(Some("work_example"));
    let title = "Разобраться, почему отчёт по переплатам за ноябрь расходится с выгрузкой из 1С \
                 на несколько копеек у каждой десятой фирмы";
    write_card(
        &fx.board_dir,
        "W-21",
        "Todo",
        "2026-10-08T09:00:00+03:00",
        &[],
    );
    retitle(&fx, "W-21", title);
    let rows = rows(&render(&fx.app(), 120, 40));
    let todo = box_rows(&rows, 0);
    let i = todo
        .iter()
        .position(|r| r.starts_with("W-21 "))
        .unwrap_or_else(|| panic!("{rows:#?}"));
    for r in &todo[i + 1..i + 3] {
        assert!(
            r.starts_with("     ") && !r[5..].starts_with(' '),
            "{rows:#?}"
        );
    }
    assert!(todo[i + 2].ends_with('…'), "{rows:#?}");
    assert_eq!(todo[i + 3], "  no note", "{rows:#?}");
    let shown = [
        &todo[i][5..],
        todo[i + 1].trim(),
        todo[i + 2].trim().trim_end_matches('…'),
    ]
    .join(" ");
    assert!(title.starts_with(&shown), "{shown:?}");
}

#[test]
fn columns_show_whole_cards_and_scroll_to_keep_a_tall_selection_in_view() {
    let fx = TuiFixture::new(None);
    for n in 1..=8 {
        let id = format!("W-{n}");
        let note = format!("2026-10-08T09:0{n}:00+03:00");
        let next = format!("z{n}");
        write_card(
            &fx.board_dir,
            &id,
            "Todo",
            "2026-10-08T08:00:00+03:00",
            &[(&note, &next)],
        );
        retitle(
            &fx,
            &id,
            &format!("card {id} needs a title long enough to wrap onto a third row"),
        );
    }
    write_card(
        &fx.board_dir,
        "W-9",
        "Doing",
        "2026-10-08T08:00:00+03:00",
        &[("2026-10-08T09:00:00+03:00", "z9")],
    );
    let mut app = fx.app();
    // Four rows a card and, beside a three-line note box at 80x24, 14 inside the column box:
    // three whole cards and two blank rows.
    app.sel = Selection {
        column: 1,
        card: Some(id("W-9")),
    };
    let rows_ = rows(&render(&app, 80, 24));
    let todo = box_rows(&rows_, 0);
    assert!(todo[0].starts_with("W-8 "), "{rows_:#?}");
    assert!(todo[11].contains("z6"), "{rows_:#?}");
    assert_eq!(todo[12..], ["", ""], "{rows_:#?}");
    app.sel = Selection {
        column: 0,
        card: Some(id("W-1")),
    };
    let rows_ = rows(&render(&app, 80, 24));
    let todo = box_rows(&rows_, 0);
    assert!(todo[0].starts_with("W-3 "), "{rows_:#?}");
    assert_eq!(todo[8], "W-1 card W-1 needs a", "{rows_:#?}");
    assert!(todo[11].contains("z1"), "{rows_:#?}");
}

#[test]
fn a_stray_card_is_not_drawn() {
    let rows = rows(&render(&app("hand_edit"), 120, 40));
    assert!(rows[1].contains("╭ Done 1 "), "{}", rows[1]);
    assert!(!rows.iter().any(|r| r.contains("W-13")), "{rows:#?}");
}

#[test]
fn ids_are_cyan_and_ages_yellow() {
    let buf = render(&app("work_example"), 120, 40);
    let x = col_of(&buf, 2, "W-9");
    assert_eq!(buf[(x, 2)].fg, Color::Cyan);
    let age = col_of(&buf, 3, "1 d");
    assert_eq!(buf[(age, 3)].fg, Color::Yellow);
}

#[test]
fn preview_skips_blank_first_line_of_next() {
    assert_eq!(
        second_line("doing", "\nopen the MR"),
        "  39 min  open the MR"
    );
}

#[test]
fn blank_next_falls_back_to_doing() {
    assert_eq!(second_line("first", "\n  \n"), "  39 min  first");
}

/// W-12's note row in `lines`, from its ID's column on: the first row under the ID that is not
/// a wrapped title row.
fn w12_note_row(lines: &[String]) -> String {
    let i = lines.iter().position(|r| r.contains("W-12")).unwrap();
    let x = lines[i][..lines[i].find("W-12").unwrap()].chars().count();
    lines[i + 1..]
        .iter()
        .map(|r| r.chars().skip(x).collect::<String>())
        .find(|r| !r.starts_with("     "))
        .unwrap()
}

#[test]
fn card_ages_are_floored() {
    let fx = TuiFixture::new(Some("work_example"));
    let stamps = [
        "2026-10-08T11:51:01+03:00",
        "2026-10-08T11:51:00+03:00",
        "2026-10-08T10:52:01+03:00",
        "2026-10-07T11:53:00+03:00",
        "2026-10-06T17:05:00+03:00",
        "2026-10-08T11:57:00+03:00",
        "someday",
    ];
    for (i, at) in stamps.iter().enumerate() {
        let id = format!("W-{}", i + 1);
        write_card(&fx.board_dir, &id, "Todo", stamps[0], &[(at, "go")]);
    }
    let app = fx.app();
    let ages: Vec<String> = (1..=7)
        .map(|i| card_lines(&card(&app, &format!("W-{i}")), &app.now).1)
        .collect();
    let want = [
        "  now", "  1 min", "  59 min", "  23 h", "  1 d", "  now", "  ?",
    ];
    for (got, want) in ages.iter().zip(want) {
        assert!(got.starts_with(&format!("{want}  ")), "{got:?} vs {want:?}");
    }
}

#[test]
fn tick_refreshes_card_age() {
    let mut app = app("work_example");
    assert!(w12_note_row(&rows(&render(&app, 80, 24))).contains("39 min"));
    let later = app.now.checked_add(Duration::from_secs(60)).unwrap();
    update(&mut app, Input::Tick(later));
    assert!(w12_note_row(&rows(&render(&app, 80, 24))).contains("40 min"));
}

#[test]
fn idle_runtime_refreshes_ages_within_30_seconds() {
    let mut fx = TuiFixture::new(Some("work_example"));
    fx.env.now = fx.env.now.checked_add(Duration::from_secs(30)).unwrap();
    let (mut rt, _guard, events) = fx.runtime(80, 24);
    rt.draw().unwrap();
    let first = rows(rt.terminal.backend().buffer());
    assert!(w12_note_row(&first).contains("39 min"));
    events.push((0..120).map(|_| Ev::Timeout));
    events.push([Ev::Key("q")]);
    rt.run();
    let last = rows(rt.terminal.backend().buffer());
    assert!(w12_note_row(&last).contains("40 min"));
}

/// The rows of the cyan note box at the bottom: from its top border to its bottom one.
fn note_box(rows: &[String]) -> Vec<String> {
    let top = rows.iter().position(|r| r.starts_with("╭ Latest note"));
    let Some(top) = top else {
        return Vec::new();
    };
    let end = top + rows[top..].iter().position(|r| r.starts_with('╰')).unwrap();
    rows[top..=end].to_vec()
}

#[test]
fn note_box_shows_the_latest_note_with_folder_and_pane() {
    let rows = rows(&render(&w12_selected(), 80, 24));
    let note = note_box(&rows);
    assert!(
        note[0].starts_with("╭ Latest note  W-12 · 39 min ago "),
        "{note:#?}"
    );
    assert!(
        note[1].contains("Doing      migration test passes on staging"),
        "{note:#?}"
    );
    assert!(
        note[2].contains("Next       open the MR, ask the DBA for the v13 deploy list"),
        "{note:#?}"
    );
    assert!(note[3].contains("Watch out  nothing new"), "{note:#?}");
    assert!(
        note[4].contains("/home/smilen/Work/ati.billing · pane w4V:p9"),
        "{note:#?}"
    );
}

#[test]
fn note_box_marks_auto() {
    let fx = TuiFixture::new(Some("work_example"));
    let path = fx.board_dir.join("W-12.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace(
            "### 2026-10-08T11:12:40+03:00",
            "### 2026-10-08T11:12:40+03:00 auto",
        ),
    )
    .unwrap();
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    let note = note_box(&rows(&render(&app, 80, 24)));
    assert!(
        note[0].starts_with("╭ Latest note  W-12 · 39 min ago · auto "),
        "{note:#?}"
    );
}

#[test]
fn note_box_without_a_pane_shows_the_folder_only() {
    let mut app = app("work_example");
    app.sel = Selection {
        column: 2,
        card: Some(id("W-9")),
    };
    let note = note_box(&rows(&render(&app, 80, 24)));
    let bottom = note.last().unwrap();
    assert!(
        bottom.contains("/home/smilen/Work/private/brain-swap"),
        "{bottom}"
    );
    assert!(!bottom.contains("pane"), "{bottom}");
}

#[test]
fn note_box_of_a_card_without_notes_says_no_note_yet() {
    let mut app = app("work_example");
    app.sel = Selection {
        column: 0,
        card: Some(id("W-11")),
    };
    let note = note_box(&rows(&render(&app, 80, 24)));
    assert!(note[0].starts_with("╭ Latest note  W-11 "), "{note:#?}");
    assert!(note[1].contains("no note yet"), "{note:#?}");
}

#[test]
fn note_box_shows_every_line_of_a_part() {
    let fx = TuiFixture::new(Some("work_example"));
    let path = fx.board_dir.join("W-12.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace(
            "- Doing: migration test passes on staging",
            "- Doing: first\n  second",
        ),
    )
    .unwrap();
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    let note = note_box(&rows(&render(&app, 80, 24))).join("\n");
    assert!(
        note.contains("Doing      first") && note.contains("second"),
        "{note}"
    );
}

#[test]
fn note_box_with_no_selection_is_empty() {
    let fx = TuiFixture::new(Some("work_example"));
    std::fs::remove_file(fx.board_dir.join("W-11.md")).unwrap();
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: None,
    };
    let rows = rows(&render(&app, 80, 24));
    let note = note_box(&rows);
    assert!(note[0].starts_with("╭ Latest note ─"), "{rows:#?}");
    assert_eq!(note.len(), 2, "{rows:#?}");
}

#[test]
fn note_box_hidden_below_20_rows() {
    let app = w12_selected();
    let low = rows(&render(&app, 80, 19));
    assert!(note_box(&low).is_empty(), "{low:#?}");
    let high = rows(&render(&app, 80, 20));
    assert!(!note_box(&high).is_empty(), "{high:#?}");
}

#[test]
fn a_blank_row_follows_each_card_on_tall_screens_only() {
    let fx = TuiFixture::new(Some("work_example"));
    write_card(
        &fx.board_dir,
        "W-21",
        "Doing",
        "2026-10-08T09:00:00+03:00",
        &[],
    );
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(id("W-12")),
    };
    let tall = rows(&render(&app, 120, 40));
    let at = |rows: &[String], id: &str| rows.iter().position(|r| r.contains(id)).unwrap();
    assert_eq!(at(&tall, "W-21") - at(&tall, "W-12"), 3, "{tall:#?}");
    let short = rows(&render(&app, 120, 24));
    assert_eq!(at(&short, "W-21") - at(&short, "W-12"), 2, "{short:#?}");
}

#[test]
fn board_snapshots() {
    for (w, h) in [(80, 24), (120, 40)] {
        let text = rows(&render(&w12_selected(), w, h)).join("\n");
        insta::assert_snapshot!(format!("board_boxes_{w}x{h}"), text);
    }
}

#[test]
fn hand_made_card_renders_in_first_column_with_no_note() {
    let fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _, _) = fx.runtime(80, 24);
    std::fs::write(fx.board_dir.join("W-20.md"), "# spike on caching\n").unwrap();
    rt.tick();
    rt.draw().unwrap();
    let rows = rows(rt.terminal.backend().buffer());
    let i = rows
        .iter()
        .position(|r| r.contains("W-20 spike on caching"))
        .unwrap_or_else(|| panic!("{rows:#?}"));
    let x = rows[i].find("W-20").unwrap();
    assert!(x < rows[1].find("Doing").unwrap(), "{rows:#?}");
    assert!(rows[i + 1][x..].starts_with("  no note"), "{rows:#?}");
}

#[test]
fn a_card_turned_stray_on_reload_leaves_the_board_without_a_menu_or_warning() {
    let fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _, _) = fx.runtime(120, 40);
    let path = fx.board_dir.join("W-12.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replacen("column: Doing", "column: Doign", 1)).unwrap();
    rt.tick();
    rt.draw().unwrap();
    let rows = rows(rt.terminal.backend().buffer());
    assert!(rows[1].contains("╭ Doing 0 "), "{}", rows[1]);
    assert!(!rows.iter().any(|r| r.contains("W-12")), "{rows:#?}");
    let app = rt.app();
    assert_eq!(app.mode, brain_swap::tui::app::Mode::Board);
    assert!(app.board.warnings.is_empty(), "{:?}", app.board.warnings);
}

#[test]
fn board_snapshot_80x24() {
    // The mtimes of W-13 and W-20 decide the initial selection; pin it to the hand-made card.
    let mut app = app("hand_edit");
    app.sel = Selection {
        column: 0,
        card: Some(id("W-20")),
    };
    let buf = render(&app, 80, 24);
    insta::assert_snapshot!(rows(&buf).join("\n"));
}

#[test]
fn first_run_shows_notice_and_empty_board() {
    let mut fx = TuiFixture::without_config(None);
    let start = gate(&fx.env, None, true).unwrap();
    let path = start.config.as_ref().unwrap().created.clone().unwrap();
    let app = prepare(&mut fx.env, start).unwrap().app;
    let mut rows = rows(&render(&app, 80, 24));
    for want in ["╭ Todo 0 ", "╭ Doing 0 ", "╭ Done 0 "] {
        assert!(rows[1].contains(want), "{want} in {}", rows[1]);
    }
    // A long temp root (macOS TMPDIR) is cut at 80 columns: compare the cut, pin the full notice.
    let notice = format!(" created config {}", path.display());
    assert_eq!(rows[23], notice.chars().take(80).collect::<String>());
    rows[23] = notice;
    let root = fx.home.parent().unwrap().display().to_string();
    insta::assert_snapshot!(rows.join("\n").replace(&root, "<tmp>"));
    assert!(!fx.board_dir.exists());
}
