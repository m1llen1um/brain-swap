//! Card detail: the header, the sidebar of sections, the latest note and the selected
//! section's box; its todo prompt and park form.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph};

use super::app::{App, Detail, Mode, Section, sections};
use super::view_board::age_ago;
use super::view_modal::Modal;
use super::view_sessions;
use crate::core::card_file::{body_parts, todos};
use crate::core::model::{Card, Note, Place};
use crate::core::time::{Age, Stamp, age, format_stamp};

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const LABEL: Color = Color::Yellow;

/// The sidebar's width on a screen of `WIDE` columns or more, and below.
const SIDEBAR: (u16, u16) = (24, 19);
const WIDE: u16 = 100;

/// Rows the section box keeps when a long note grows its box.
const SECTION_ROWS: u16 = 5;

/// Label width of the latest note's parts: `Watch out` and two spaces.
const LABEL_WIDTH: usize = 11;

/// The parts of the body whose rows are dim.
const DIM: [&str; 2] = ["Context", "History"];

pub fn draw(frame: &mut Frame, area: Rect, app: &App, d: &Detail) {
    let Some(card) = app.board.card(d.card) else {
        return;
    };
    let [top, rest] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    header(frame, top, app, card);
    let side = if area.width >= WIDE {
        SIDEBAR.0
    } else {
        SIDEBAR.1
    };
    let [side, right] = Layout::horizontal([Constraint::Length(side), Constraint::Fill(1)])
        .spacing(1)
        .areas(rest);
    let text = usize::from(right.width.saturating_sub(4));
    let note = latest_lines(card, text);
    let most = rest.height.saturating_sub(SECTION_ROWS).max(3);
    let tall = u16::try_from(note.len() + 2).unwrap_or(u16::MAX).min(most);
    let [top_right, below] =
        Layout::vertical([Constraint::Length(tall), Constraint::Fill(1)]).areas(right);
    let block = latest_block(app, card, usize::from(right.width.saturating_sub(4)));
    frame.render_widget(Paragraph::new(note).block(block), top_right);
    sidebar(frame, side, card, d);
    section(frame, below, app, card, d);
}

fn muted() -> Style {
    Style::new().fg(MUTED)
}

/// ` W-12 ` in a cyan block, the title, and at the right the column and the last park's age.
fn header(frame: &mut Frame, area: Rect, app: &App, card: &Card) {
    let left = Line::from(vec![
        Span::styled(
            format!(" {} ", card.id),
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            card.title.clone(),
            Style::new().add_modifier(Modifier::BOLD),
        ),
    ]);
    let park = match card.latest_note() {
        Some(n) => format!(" · last park {} ", age_ago(n.at.as_ref(), &app.now)),
        None => " · no note ".to_string(),
    };
    let right = Line::from(vec![
        Span::styled(card.column.clone(), Style::new().fg(ACCENT)),
        Span::styled(park, muted()),
    ])
    .right_aligned();
    frame.render_widget(Paragraph::new(left), area);
    frame.render_widget(Paragraph::new(right), area);
}

/// `text` word-wrapped to `width` columns; a word longer than the width is cut.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        for word in line.split(' ') {
            let (used, w) = (cur.chars().count(), word.chars().count());
            if used > 0 && used + 1 + w > width {
                out.push(std::mem::take(&mut cur));
            } else if used > 0 {
                cur.push(' ');
            }
            cur.push_str(word);
            while cur.chars().count() > width {
                let rest: String = cur.chars().skip(width).collect();
                cur = cur.chars().take(width).collect();
                out.push(std::mem::replace(&mut cur, rest));
            }
        }
        out.push(cur);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// A `- ` item wraps under its text; other lines wrap at the margin.
fn wrap_item(line: &str, width: usize) -> Vec<String> {
    let indent = line.len() - line.trim_start().len();
    let lead = match line.trim_start().strip_prefix("- ") {
        Some(_) => indent + 2,
        None => indent,
    };
    let rows = wrap(line, width);
    let pad = " ".repeat(lead.min(width / 2));
    rows.into_iter()
        .enumerate()
        .map(|(i, r)| match i {
            0 => r,
            _ => format!("{pad}{}", r.trim_start()),
        })
        .collect()
}

/// The latest note's Doing, Next and Watch out, yellow labels and continuation rows indented
/// to the text, wrapped to `width`; `no note yet` without one.
pub(super) fn latest_lines(card: &Card, width: usize) -> Vec<Line<'static>> {
    let Some(n) = card.latest_note() else {
        return vec![Line::from("no note yet")];
    };
    let label = Style::new().fg(LABEL).add_modifier(Modifier::BOLD);
    let mut out = Vec::new();
    for (name, text) in [
        ("Doing", &n.doing),
        ("Next", &n.next),
        ("Watch out", &n.watch_out),
    ] {
        let rows = wrap(text, width.saturating_sub(LABEL_WIDTH));
        for (i, row) in rows.into_iter().enumerate() {
            let lab = match i {
                0 => format!("{name:<LABEL_WIDTH$}"),
                _ => " ".repeat(LABEL_WIDTH),
            };
            out.push(Line::from(vec![Span::styled(lab, label), Span::raw(row)]));
        }
    }
    out
}

/// `live` or `dead` for a note with a session, once herdr answered.
pub(super) fn marker(app: &App, note: &Note) -> Option<Span<'static>> {
    match note.place.session.as_deref().and_then(|s| app.is_live(s)) {
        Some(true) => Some(Span::styled("live", Style::new().fg(Color::Green))),
        Some(false) => Some(Span::styled("dead", Style::new().fg(Color::Red))),
        None => None,
    }
}

/// The latest note's cyan box: its title names the note, its stamp, age, `auto` and marker; its
/// bottom border the folder, pane and session.
fn latest_block(app: &App, card: &Card, width: usize) -> Block<'static> {
    let mut title = vec![
        Span::raw(" "),
        Span::styled(
            "Latest note",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
    ];
    let mut place = Line::default();
    if let Some(n) = card.latest_note() {
        let ago = match age(n.at.as_ref(), &app.now) {
            Age::Now => "now".to_string(),
            a => format!("{a} ago"),
        };
        let stamp = n.at.as_ref().map_or_else(
            || n.heading.get(4..).unwrap_or_default().trim().to_string(),
            format_stamp,
        );
        let count = card.notes.len();
        title.push(Span::raw("  "));
        title.push(Span::styled(
            format!("{count}/{count}"),
            Style::new().add_modifier(Modifier::BOLD),
        ));
        let mut tail = vec![Span::styled(format!(" · {ago}"), muted())];
        if n.auto {
            tail.push(Span::styled(" · auto", muted()));
        }
        if let Some(m) = marker(app, n) {
            tail.push(Span::styled(" · ", muted()));
            tail.push(m);
        }
        // The stamp goes first when the title does not fit above the text.
        let used: usize = title.iter().chain(&tail).map(Span::width).sum();
        if used + 4 + stamp.chars().count() <= width + 1 {
            title.push(Span::styled(format!(" · {stamp}"), muted()));
        }
        title.extend(tail);
        place = place_line(app, &n.place, width);
    }
    title.push(Span::raw(" "));
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Line::from(title))
        .title_bottom(place)
        .padding(Padding::horizontal(1))
}

/// ` <folder> · pane <pane> · session <short id> `, whichever parts are known, at the right;
/// within `width` the session goes first, then the folder.
pub(super) fn place_line(app: &App, place: &Place, width: usize) -> Line<'static> {
    let folder = place
        .cwd
        .as_ref()
        .map(|cwd| match cwd.strip_prefix(&app.home) {
            Ok(rel) => format!("~/{}", rel.display()),
            Err(_) => cwd.display().to_string(),
        });
    let pane = place.herdr.as_ref().map(|h| format!("pane {}", h.pane));
    let session = place.session.as_ref().map(|s| {
        let short: String = s.chars().take(8).collect();
        format!("session {short}")
    });
    let text = |parts: [&Option<String>; 3]| {
        let parts: Vec<&str> = parts.into_iter().flatten().map(String::as_str).collect();
        format!(" {} ", parts.join(" · "))
    };
    let fits = |s: &String| s.chars().count() <= width;
    let line = [
        text([&folder, &pane, &session]),
        text([&folder, &pane, &None]),
        text([&None, &pane, &None]),
    ]
    .into_iter()
    .find(fits)
    .unwrap_or_default();
    if line.trim().is_empty() {
        return Line::default();
    }
    Line::from(Span::styled(line, muted())).right_aligned()
}

/// A row's name and the count after it, `None` for a part.
fn row_label(card: &Card, d: &Detail, s: Section) -> (String, Option<String>) {
    match s {
        Section::Todo => {
            let items = todos(&card.body);
            let done = items.iter().filter(|t| t.done).count();
            ("Todo".into(), Some(format!("{done}/{}", items.len())))
        }
        Section::Sessions => ("Sessions".into(), Some(d.sessions.len().to_string())),
        Section::Timeline => (
            "Timeline".into(),
            Some(card.notes.len().saturating_sub(1).to_string()),
        ),
        Section::Part(i) => {
            let parts = body_parts(&card.body, &card.history);
            (
                parts.get(i).map_or_else(String::new, |p| p.name.clone()),
                None,
            )
        }
    }
}

fn dim(name: &str) -> bool {
    DIM.contains(&name)
}

/// The grey sidebar: one row per section, the count at the right, the selected row cyan.
fn sidebar(frame: &mut Frame, area: Rect, card: &Card, d: &Detail) {
    let width = usize::from(area.width.saturating_sub(4));
    let rows: Vec<Line> = sections(card)
        .into_iter()
        .map(|s| {
            let (name, count) = row_label(card, d, s);
            let count = count.unwrap_or_default();
            let name: String = name
                .chars()
                .take(width.saturating_sub(count.chars().count() + 1))
                .collect();
            let gap = width.saturating_sub(name.chars().count() + count.chars().count());
            let style = match (s == d.focus, dim(&name)) {
                (true, _) => Style::new().fg(Color::Black).bg(ACCENT),
                (false, true) => muted(),
                _ => Style::new(),
            };
            let count_style = if s == d.focus { style } else { muted() };
            Line::from(vec![
                Span::styled(name, style),
                Span::styled(" ".repeat(gap), style),
                Span::styled(count, count_style),
            ])
        })
        .collect();
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(muted())
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled("Sections", Style::new().add_modifier(Modifier::BOLD)),
            Span::raw(" "),
        ]))
        .padding(Padding::horizontal(1));
    frame.render_widget(Paragraph::new(rows).block(block), area);
}

/// The first row to show so rows `sel` stay within `height`.
fn offset(sel: std::ops::Range<usize>, height: usize) -> usize {
    sel.end.saturating_sub(height).min(sel.start)
}

/// The bright box of the selected section.
fn section(frame: &mut Frame, area: Rect, app: &App, card: &Card, d: &Detail) {
    let (name, count) = row_label(card, d, d.focus);
    let mut title = vec![
        Span::raw(" "),
        Span::styled(name.clone(), Style::new().add_modifier(Modifier::BOLD)),
    ];
    if let Some(c) = count {
        title.push(Span::styled(format!(" {c}"), muted()));
    }
    title.push(Span::raw(" "));
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(Color::White).add_modifier(Modifier::BOLD))
        .title(Line::from(title))
        .padding(Padding::horizontal(1));
    let width = usize::from(area.width.saturating_sub(4));
    let height = usize::from(area.height.saturating_sub(2));
    let (lines, sel) = section_lines(app, card, d, width);
    let skip = match (d.focus, sel) {
        (Section::Part(_), _) => usize::from(d.scroll),
        (_, Some(sel)) => offset(sel, height),
        _ => 0,
    };
    let shown: Vec<Line> = lines.into_iter().skip(skip).collect();
    frame.render_widget(Paragraph::new(shown).block(block), area);
}

/// The rows of the selected section at `width`, and the range of the selected item's rows.
fn section_lines(
    app: &App,
    card: &Card,
    d: &Detail,
    width: usize,
) -> (Vec<Line<'static>>, Option<std::ops::Range<usize>>) {
    let reversed = Style::new().add_modifier(Modifier::REVERSED);
    match d.focus {
        Section::Todo => {
            let items = todos(&card.body);
            if items.is_empty() {
                return (vec![Line::from("no todo items")], None);
            }
            let lines = items
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let (mark, mark_style, text_style) = match t.done {
                        true => ("[x] ", Style::new().fg(Color::Green), muted()),
                        false => ("[ ] ", Style::new(), Style::new()),
                    };
                    let text: String = t.text.chars().take(width.saturating_sub(4)).collect();
                    let pad = width.saturating_sub(4 + text.chars().count());
                    let line = Line::from(vec![
                        Span::styled(mark, mark_style),
                        Span::styled(text, text_style),
                        Span::raw(" ".repeat(pad)),
                    ]);
                    match i == d.todo {
                        true => line.style(reversed),
                        false => line,
                    }
                })
                .collect();
            (lines, Some(d.todo..d.todo + 1))
        }
        Section::Sessions => {
            if d.sessions.is_empty() {
                return (vec![Line::from("no sessions")], None);
            }
            let sel = d.session.min(d.sessions.len() - 1);
            let lines = view_sessions::rows(app, &d.sessions, width, Some(sel), false);
            // A session's rows: one, plus one for its Next.
            let rows = |s: &crate::core::session::CardSession| 1 + usize::from(s.next.is_some());
            let start: usize = d.sessions[..sel].iter().map(rows).sum();
            (lines, Some(start..start + rows(&d.sessions[sel])))
        }
        Section::Timeline => {
            let n = card.notes.len();
            if n < 2 {
                return (vec![Line::from("no older notes")], None);
            }
            let mut out = Vec::new();
            let mut sel = None;
            for i in (0..n - 1).rev() {
                let selected = i == d.note.min(n - 2);
                let from = out.len();
                out.extend(note_rows(app, &card.notes[i], i, n, selected));
                if selected {
                    sel = Some(from..out.len());
                }
            }
            (out, sel)
        }
        Section::Part(i) => {
            let parts = body_parts(&card.body, &card.history);
            let Some(part) = parts.get(i) else {
                return (Vec::new(), None);
            };
            let style = if dim(&part.name) {
                muted()
            } else {
                Style::new()
            };
            let lines = part
                .text
                .lines()
                .flat_map(|l| wrap_item(l, width))
                .map(|r| Line::styled(r, style))
                .collect();
            (lines, None)
        }
    }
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
    let mut rows = note_lines(note, index, count, &app.now);
    if let Some(m) = marker(app, note) {
        rows[0] += &format!(", {}", m.content);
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
pub fn todo(app: &App) -> Modal {
    let Mode::TodoInput { card, buf, .. } = &app.mode else {
        return Modal::default();
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let field = Line::from(format!(" todo: {buf}"));
    let x = u16::try_from(field.width()).unwrap_or(u16::MAX);
    let head = Line::from(format!(" add a todo item to {card} {title}"));
    Modal {
        lines: vec![head, field],
        cursor: Some((x, 1)),
    }
}

/// ` park a note on <ID> <title>`, then the three fields, the focused one starting `>`, with
/// the cursor at its end.
pub fn park(app: &App) -> Modal {
    let Mode::ParkForm { form, .. } = &app.mode else {
        return Modal::default();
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
    Modal {
        lines,
        cursor: Some((x, y)),
    }
}
