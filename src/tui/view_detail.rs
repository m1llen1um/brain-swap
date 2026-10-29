//! Card detail: header, latest note, body, todo list and timeline; its todo prompt and park form.

use std::ops::Range;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::app::{App, Detail, Mode, Section, body_lines};
use super::view_board::age_ago;
use crate::core::card_file::todos;
use crate::core::model::{Note, Place};
use crate::core::time::{Age, Stamp, age, format_stamp};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::Detail(d) = &app.mode else {
        return;
    };
    let text = lines(app, d, area.width);
    let view = Paragraph::new(text)
        .wrap(Wrap { trim: false })
        .scroll((d.scroll, 0));
    frame.render_widget(view, area);
}

/// `text` cut to `width` columns, so the wrap never splits it.
fn cut(text: &str, width: u16) -> String {
    let mut used = 0;
    text.chars()
        .take_while(|c| {
            used += Span::raw(c.to_string()).width();
            used <= usize::from(width)
        })
        .collect()
}

/// `text` after a one-column mark, `>` in `style` when `on`, else `off`; cut to `width`.
fn marked(on: bool, off: char, style: Modifier, text: &str, width: u16) -> Line<'static> {
    let row = cut(&format!("{}{text}", if on { '>' } else { off }), width);
    match on {
        true => Line::styled(row, Style::new().add_modifier(style)),
        false => Line::from(row),
    }
}

/// The rows of card detail at `width`, before the view's scroll: headings, body and todo rows
/// are cut to the width, note rows wrap; their number does not depend on the width.
pub fn lines(app: &App, d: &Detail, width: u16) -> Vec<Line<'static>> {
    build(app, d, width).0
}

/// The view's scroll that keeps the cursor on screen at the last drawn size: the focused
/// heading, the selected todo item or the selected note, each with the row above it.
pub fn follow(app: &App, d: &Detail) -> u16 {
    let (width, height) = app.size;
    // Below the view: the hint row, then the status line.
    let height = usize::from(height.saturating_sub(1 + u16::from(app.hint_line)));
    let (lines, cursor) = build(app, d, width);
    // A note row wraps, every other row is cut to the width.
    let wrapped = |l: &Line| l.width().div_ceil(usize::from(width.max(1))).max(1);
    let row = |i: usize| lines[..i].iter().map(wrapped).sum::<usize>();
    let (top, end) = (row(cursor.start), row(cursor.end));
    let scroll = usize::from(d.scroll);
    let scroll = if top < scroll {
        top
    } else if end > scroll + height {
        top.min(end - height)
    } else {
        scroll
    };
    u16::try_from(scroll).unwrap_or(u16::MAX)
}

/// The rows of `lines` and the range of them that `follow` keeps on screen.
fn build(app: &App, d: &Detail, width: u16) -> (Vec<Line<'static>>, Range<usize>) {
    let Some(card) = app.board.card(d.card) else {
        return (Vec::new(), 0..0);
    };
    let (n, latest) = (card.notes.len(), card.latest_note());
    let ago = latest.map_or("no note".into(), |l| age_ago(l.at.as_ref(), &app.now));
    let mut out = vec![Line::from(format!(
        " {} {} ({}, {ago})",
        card.id, card.title, card.column
    ))];
    match latest {
        Some(l) => out.extend(note_rows(app, l, n - 1, n, false)),
        None => out.push(Line::from(" no note yet")),
    }
    let sections = [
        (Section::Body, "body"),
        (Section::Todo, "todo"),
        (Section::Timeline, "timeline"),
    ];
    let mut cursor = 0..0;
    for (section, name) in sections {
        let focused = d.focus == section;
        if focused {
            // The heading and the row after it, unless a selected row below replaces them.
            cursor = out.len()..out.len() + 2;
        }
        let fold = if d.expanded(section) {
            ""
        } else {
            " (collapsed)"
        };
        let dashes = "-".repeat(usize::from(width));
        let head = format!("-- {name}{fold} {dashes}");
        out.push(marked(focused, '-', Modifier::BOLD, &head, width));
        if !d.expanded(section) {
            continue;
        }
        match section {
            Section::Body => {
                let shown = body_lines(&card.body).into_iter().skip(usize::from(d.body));
                out.extend(shown.map(|l| Line::from(cut(&format!(" {l}"), width))));
            }
            Section::Todo => {
                let items = todos(&card.body);
                if items.is_empty() {
                    out.push(Line::from(" no todo items"));
                }
                for (i, t) in items.iter().enumerate() {
                    let on = focused && i == d.todo;
                    if on {
                        cursor = out.len() - 1..out.len() + 1;
                    }
                    let line = &card.body[t.line.clone()];
                    out.push(marked(on, ' ', Modifier::REVERSED, line, width));
                }
            }
            // Newest first.
            Section::Timeline => {
                if n < 2 {
                    out.push(Line::from(" no older notes"));
                }
                for i in (0..n.saturating_sub(1)).rev() {
                    let selected = focused && i == d.note.min(n - 2);
                    let from = out.len();
                    out.extend(note_rows(app, &card.notes[i], i, n, selected));
                    if selected {
                        cursor = from - 1..out.len();
                    }
                }
            }
        }
    }
    let cursor = cursor.start.min(out.len())..cursor.end.min(out.len());
    (out, cursor)
}

/// A note's rows: `note_lines` with the session marker, then its `Where:` line; `selected`
/// marks the first row.
fn note_rows(
    app: &App,
    note: &Note,
    index: usize,
    count: usize,
    selected: bool,
) -> Vec<Line<'static>> {
    let marker = match (&app.live, &note.place.session) {
        (Some(live), Some(s)) if live.contains(s) => Some("live"),
        (Some(_), Some(_)) => Some("dead"),
        _ => None,
    };
    let mut rows = note_lines(note, index, count, &app.now);
    if let Some(m) = marker {
        rows[0] += &format!(", {m}");
    }
    rows.push(where_line(&note.place));
    let mut out: Vec<Line<'static>> = rows.into_iter().map(Line::from).collect();
    if selected {
        let first = out[0].to_string().replacen(' ', ">", 1);
        out[0] = Line::styled(first, Style::new().add_modifier(Modifier::REVERSED));
    }
    out
}

/// The `note n/N` line, then the three parts with continuation lines indented to the text.
pub fn note_lines(note: &Note, index: usize, count: usize, now: &Stamp) -> Vec<String> {
    let ago = match age(note.at.as_ref(), now) {
        Age::Now => "now".to_string(),
        a => format!("{a} ago"),
    };
    // A bad stamp shows the heading text after `### `.
    let stamp = note.at.as_ref().map_or_else(
        || note.heading.get(4..).unwrap_or_default().trim().to_string(),
        format_stamp,
    );
    let auto = if note.auto { ", auto" } else { "" };
    let mut lines = vec![format!(" note {}/{count}, {stamp}, {ago}{auto}", index + 1)];
    for (label, text) in LABELS
        .into_iter()
        .zip([&note.doing, &note.next, &note.watch_out])
    {
        lines.extend(part_rows(label, text));
    }
    lines
}

const LABELS: [&str; 3] = ["Doing:", "Next:", "Watch out:"];

/// One labelled part, its continuation lines indented to the text.
fn part_rows(label: &str, text: &str) -> Vec<String> {
    let indented = text.replace('\n', &format!("\n{:13}", ""));
    format!(" {label:<12}{indented}")
        .lines()
        .map(String::from)
        .collect()
}

pub fn where_line(place: &Place) -> String {
    match (&place.cwd, &place.herdr) {
        (Some(cwd), Some(h)) => format!(" Where: {} (pane {})", cwd.display(), h.pane),
        (Some(cwd), None) => format!(" Where: {}", cwd.display()),
        _ => " Where: none".to_string(),
    }
}

/// ` add a todo item to <ID> <title>` and ` todo: <buf>`, the cursor after the text.
pub fn draw_todo(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::TodoInput { card, buf, .. } = &app.mode else {
        return;
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let field = Line::from(format!(" todo: {buf}"));
    let x = u16::try_from(field.width()).unwrap_or(u16::MAX);
    frame.set_cursor_position((area.x.saturating_add(x), area.y + 1));
    let head = Line::from(format!(" add a todo item to {card} {title}"));
    frame.render_widget(Paragraph::new(vec![head, field]), area);
}

/// ` park a note on <ID> <title>`, then the three fields, the focused one starting `>`, with
/// the cursor at its end.
pub fn draw_park(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::ParkForm { form, .. } = &app.mode else {
        return;
    };
    let title = app.board.card(form.card).map_or("", |c| c.title.as_str());
    let mut lines = vec![Line::from(format!(" park a note on {} {title}", form.card))];
    let mut at = (0, 0);
    for (i, (label, part)) in LABELS.into_iter().zip(&form.parts).enumerate() {
        for (k, row) in part_rows(label, part).into_iter().enumerate() {
            let row = match (i == form.field, k) {
                (true, 0) => row.replacen(' ', ">", 1),
                _ => row,
            };
            if i == form.field {
                at = (Line::from(row.as_str()).width(), lines.len());
            }
            lines.push(Line::from(row));
        }
    }
    let x = u16::try_from(at.0).unwrap_or(u16::MAX);
    let y = u16::try_from(at.1).unwrap_or(u16::MAX);
    frame.set_cursor_position((area.x.saturating_add(x), area.y.saturating_add(y)));
    frame.render_widget(Paragraph::new(lines), area);
}
