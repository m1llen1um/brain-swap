//! Menus, prompts, messages and help open in a box over the view they came from.

mod common;

use brain_swap::core::time::parse_stamp;
use brain_swap::tui::app::{App, Mode};
use common::tui::{
    NOW, TuiFixture, assert_modal_no_colour, modal, modal_area, press, render, rows,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;

fn board() -> App {
    TuiFixture::new(Some("work_example")).app()
}

/// `app` after the presses.
fn after(keys: &[&str]) -> App {
    let mut app = board();
    press(&mut app, keys);
    app
}

/// The board's app with `mode`, its view behind it being the board.
fn with_mode(mode: Mode) -> App {
    let mut app = board();
    app.mode = mode;
    app
}

/// Every cell of `boxed` outside `area`'s border is the cell of `view` there.
fn assert_view_behind(boxed: &Buffer, view: &Buffer, area: Rect) {
    let border = Rect::new(area.x - 1, area.y - 1, area.width + 2, area.height + 2);
    for y in 0..view.area.height {
        for x in 0..view.area.width {
            if !border.contains(Position::new(x, y)) {
                assert_eq!(boxed[(x, y)].symbol(), view[(x, y)].symbol(), "({x}, {y})");
            }
        }
    }
}

#[test]
fn a_menu_opens_in_a_box_over_the_board_which_stays_around_it() {
    let app = after(&["b"]);
    let buf = render(&app, 80, 24);
    let area = modal_area(&buf).expect("a box");
    assert!(area.width < 70 && area.height < 20, "{area:?}");
    assert_eq!(modal(&buf)[0], " switch board");
    assert_view_behind(&buf, &render(&board(), 80, 24), area);
    assert_modal_no_colour(&buf);
}

#[test]
fn the_view_behind_a_box_is_dimmed_and_the_box_and_status_line_are_not() {
    let buf = render(&after(&["b"]), 80, 24);
    let area = modal_area(&buf).unwrap();
    assert!(buf[(0, 0)].modifier.contains(Modifier::DIM));
    assert!(!buf[(area.x, area.y)].modifier.contains(Modifier::DIM));
    assert!(!buf[(0, 23)].modifier.contains(Modifier::DIM));
}

#[test]
fn a_view_has_no_box_and_is_not_dimmed() {
    let buf = render(&board(), 80, 24);
    assert_eq!(modal_area(&buf), None);
    assert!(!buf[(0, 0)].modifier.contains(Modifier::DIM));
}

#[test]
fn the_box_sits_in_the_middle_of_the_screen_above_the_status_line() {
    let buf = render(&after(&["b"]), 80, 24);
    let area = modal_area(&buf).unwrap();
    let (left, right) = (area.x - 1, 80 - area.right() - 1);
    let (top, bottom) = (area.y - 1, 23 - area.bottom() - 1);
    assert!(left.abs_diff(right) <= 1, "{left} {right}");
    assert!(top.abs_diff(bottom) <= 1, "{top} {bottom}");
}

#[test]
fn the_park_form_opens_over_card_detail() {
    let detail = after(&["o"]);
    assert!(matches!(detail.mode, Mode::Detail(_)));
    let buf = render(&after(&["o", "p"]), 80, 24);
    let area = modal_area(&buf).expect("a box");
    assert!(modal(&buf)[0].starts_with(" park a note on "));
    assert_view_behind(&buf, &render(&detail, 80, 24), area);
}

#[test]
fn the_column_name_prompt_opens_over_the_column_editor() {
    let editor = after(&["c"]);
    assert!(matches!(editor.mode, Mode::Columns { .. }));
    let buf = render(&after(&["c", "a"]), 80, 24);
    let area = modal_area(&buf).expect("a box");
    assert!(modal(&buf)[0].starts_with(" new column after "));
    assert_view_behind(&buf, &render(&editor, 80, 24), area);
}

#[test]
fn a_prompt_box_on_a_wide_screen_leaves_room_to_type_and_grows_with_the_text() {
    let mut app = after(&["n", "b"]);
    let area = modal_area(&render(&app, 200, 24)).expect("a box");
    assert_eq!(area.width, 74);
    press(&mut app, &["x"; 100]);
    let buf = render(&app, 200, 24);
    let area = modal_area(&buf).expect("a box");
    assert_eq!(area.width, (" title: ".len() + 100 + 1) as u16);
    assert!(modal(&buf)[1].ends_with('x'));
}

#[test]
fn a_prompt_at_80_columns_takes_the_widest_box_with_the_cursor_after_the_text() {
    let app = after(&["n", "b", "x"]);
    let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
    t.draw(|f| brain_swap::tui::view_frame::draw(f, &app))
        .unwrap();
    let buf = t.backend().buffer().clone();
    let area = modal_area(&buf).expect("a box");
    assert_eq!(modal(&buf)[1], " title: x");
    assert_eq!(area.width, 80 - 2 * 2 - 2);
    let cursor = Position::new(area.x + " title: x".len() as u16, area.y + 1);
    assert_eq!(t.get_cursor_position().unwrap(), cursor);
}

#[test]
fn a_long_message_wraps_at_spaces_inside_its_box() {
    let text = "word ".repeat(40).trim_end().to_string();
    let app = with_mode(Mode::Message {
        text: text.clone(),
        back: Box::new(Mode::Board),
    });
    let buf = render(&app, 80, 24);
    let area = modal_area(&buf).expect("a box");
    let shown = modal(&buf);
    assert!(shown.len() > 1, "{shown:?}");
    for row in &shown {
        assert!(row.starts_with(" word"), "{row:?}");
        assert!(row.len() < usize::from(area.width), "{row:?}");
    }
    let words: Vec<&str> = shown.iter().flat_map(|r| r.split_whitespace()).collect();
    assert_eq!(words.join(" "), text);
}

#[test]
fn a_word_wider_than_the_box_is_broken_where_it_fills_a_row() {
    let text = "x".repeat(200);
    let app = with_mode(Mode::Message {
        text: text.clone(),
        back: Box::new(Mode::Board),
    });
    let shown = modal(&render(&app, 80, 24));
    assert_eq!(shown.concat().replace(' ', ""), text);
}

#[test]
fn the_config_error_opens_in_a_box_on_an_empty_screen() {
    let now = parse_stamp(NOW, &jiff::tz::TimeZone::UTC).unwrap();
    let app = App::config_error("config x.toml:1:1: expected '='".into(), now);
    let buf = render(&app, 80, 24);
    let area = modal_area(&buf).expect("a box");
    assert_eq!(modal(&buf), [" config x.toml:1:1: expected '='"]);
    let outside: Vec<String> = rows(&buf)
        .into_iter()
        .enumerate()
        .filter(|&(y, _)| (y as u16) + 1 < area.y || y as u16 > area.bottom())
        .map(|(_, r)| r)
        .collect();
    assert!(outside.iter().all(String::is_empty), "{outside:?}");
}

#[test]
fn help_opens_in_a_box_over_the_view_it_was_opened_from() {
    let buf = render(&after(&["?"]), 80, 24);
    let area = modal_area(&buf).expect("a box");
    assert_eq!(
        modal(&buf)[0],
        format!(" help  brain-swap {}", env!("CARGO_PKG_VERSION"))
    );
    assert_view_behind(&buf, &render(&board(), 80, 24), area);
}
