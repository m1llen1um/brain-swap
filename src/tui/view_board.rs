//! The board screen: header, column boxes and cards, the selected card's note box, and the
//! preview pane `v` shows.

use std::ops::Range;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding, Paragraph};

use super::app::App;
use super::view_detail::{latest_lines, place_line, wrap};
use super::view_sessions;
use crate::core::card_file::todos;
use crate::core::model::Card;
use crate::core::time::{Age, Stamp, age};

/// Narrowest column box before the board shows a window of columns.
pub const MIN_COLUMN_WIDTH: u16 = 20;

/// Terminal rows below which the bottom note box is hidden.
pub const PANEL_MIN_ROWS: u16 = 20;

/// Narrowest terminal that shows the preview pane.
pub const PREVIEW_MIN_WIDTH: u16 = 100;

/// Terminal rows from which a blank row follows each card.
const GAP_MIN_ROWS: u16 = 30;

/// The share of the width the column boxes keep beside the preview pane.
const COLUMNS_SHARE: u16 = 62;

const ACCENT: Color = Color::Cyan;
const MUTED: Color = Color::DarkGray;
const LABEL: Color = Color::Yellow;

/// Most rows a card's title wraps to; past them it is cut with `…`.
pub const TITLE_ROWS: usize = 3;

/// Width of a folded column's bar.
pub const FOLDED_WIDTH: u16 = 3;

/// The columns drawn at `width`, a window around `focused` when not all fit; `folded` marks the
/// folded ones, counted at their bar's width instead of `MIN_COLUMN_WIDTH`.
pub fn shown_columns(folded: &[bool], focused: usize, width: u16) -> Range<usize> {
    if !folded.contains(&true) {
        return visible_columns(folded.len(), focused, width);
    }
    // Each column with the one-column gap after it; the last one needs no gap.
    let need = |i: usize| {
        1 + if folded[i] {
            FOLDED_WIDTH
        } else {
            MIN_COLUMN_WIDTH
        }
    };
    let budget = width.saturating_add(1);
    let (mut start, mut end, mut used) = (focused, focused + 1, need(focused));
    loop {
        let mut grew = false;
        if end < folded.len() && used + need(end) <= budget {
            used += need(end);
            end += 1;
            grew = true;
        }
        if start > 0 && used + need(start - 1) <= budget {
            used += need(start - 1);
            start -= 1;
            grew = true;
        }
        if !grew {
            return start..end;
        }
    }
}

/// The columns drawn at `width`, a window around `focused` when not all fit.
pub fn visible_columns(count: usize, focused: usize, width: u16) -> Range<usize> {
    let fit = ((width.saturating_sub(1) / MIN_COLUMN_WIDTH).max(1) as usize).min(count);
    let start = focused.saturating_sub(fit / 2).min(count - fit);
    start..start + fit
}

/// The age of the card's latest note and its first non-empty line of Next, else of Doing;
/// `None` without a note.
fn summary(card: &Card, now: &Stamp) -> Option<(String, String)> {
    let n = card.latest_note()?;
    let mut lines = n.next.lines().chain(n.doing.lines()).map(str::trim);
    let text = lines.find(|l| !l.is_empty()).unwrap_or_default();
    Some((age(n.at.as_ref(), now).to_string(), text.to_string()))
}

/// `<ID> <title>` and `  <age>  <preview>`, uncut.
pub fn card_lines(card: &Card, now: &Stamp) -> (String, String) {
    let second = match summary(card, now) {
        None => "  no note".to_string(),
        Some((age, text)) if text.is_empty() => format!("  {age}"),
        Some((age, text)) => format!("  {age}  {text}"),
    };
    (format!("{} {}", card.id, card.title), second)
}

/// `now`, else `<age> ago`.
pub fn age_ago(at: Option<&Stamp>, now: &Stamp) -> String {
    match age(at, now) {
        Age::Now => "now".into(),
        a => format!("{a} ago"),
    }
}

fn muted() -> Style {
    Style::new().fg(MUTED)
}

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

/// `text` cut to `width` columns, `…` at the end when cut.
fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut t: String = text.chars().take(width.saturating_sub(1)).collect();
    t.push('…');
    t
}

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let [top, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    header(frame, top, app);
    let screen = frame.area();
    let preview = app.preview && screen.width >= PREVIEW_MIN_WIDTH;
    let (left, pane) = match preview {
        true => {
            let [l, p] =
                Layout::horizontal([Constraint::Percentage(COLUMNS_SHARE), Constraint::Fill(1)])
                    .spacing(1)
                    .areas(body);
            (l, Some(p))
        }
        false => (body, None),
    };
    let card = app.sel.card.and_then(|id| app.board.card(id));
    let note = !preview && screen.height >= PANEL_MIN_ROWS;
    let text = usize::from(left.width.saturating_sub(4));
    let lines = match (note, card) {
        (true, Some(c)) => latest_lines(c, text),
        _ => Vec::new(),
    };
    let tall = match note {
        true => u16::try_from(lines.len() + 2)
            .unwrap_or(u16::MAX)
            .min(body.height / 2),
        false => 0,
    };
    let [cols, bottom] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(tall)]).areas(left);
    columns(frame, cols, app, screen.height >= GAP_MIN_ROWS);
    if note {
        let block = note_block(app, card, text);
        frame.render_widget(Paragraph::new(lines).block(block), bottom);
    }
    if let Some(p) = pane {
        preview_pane(frame, p, app, card);
    }
}

/// The board name in a cyan block, its folder, and at the right the number of cards.
fn header(frame: &mut Frame, area: Rect, app: &App) {
    let board = &app.board;
    let path = match board.path.strip_prefix(&app.home) {
        Ok(rel) => format!("~/{}", rel.display()),
        Err(_) => board.path.display().to_string(),
    };
    let left = Line::from(vec![
        Span::styled(
            format!(" {} ", board.name),
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  {path}"), muted()),
    ]);
    let count: usize = (0..board.meta.columns.len())
        .map(|i| board.cards_in(i).len())
        .sum();
    let right = Line::from(Span::styled(format!("{count} cards "), muted())).right_aligned();
    frame.render_widget(Paragraph::new(left), area);
    frame.render_widget(Paragraph::new(right), area);
}

/// The shown columns as rounded boxes, the focused one bright; each card its title rows and a
/// note row, the selected one reversed, and with `gap` a blank row after each. A column shows
/// whole cards only.
fn columns(frame: &mut Frame, area: Rect, app: &App, gap: bool) {
    let board = &app.board;
    let names = &board.meta.columns;
    let folded = app.folded();
    let shown = shown_columns(&folded, app.sel.column, area.width);
    let constraints: Vec<Constraint> = shown
        .clone()
        .map(|i| match folded[i] {
            true => Constraint::Length(FOLDED_WIDTH),
            false => Constraint::Fill(1),
        })
        .collect();
    let boxes = Layout::horizontal(constraints).spacing(1).split(area);
    for (k, i) in shown.enumerate() {
        let cards = board.cards_in(i);
        let focused = i == app.sel.column;
        if folded[i] {
            bar(frame, boxes[k], &names[i], cards.len(), focused);
            continue;
        }
        let (border, name) = match focused {
            true => (
                Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            false => (muted(), bold()),
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(border)
            .title(Line::from(vec![
                Span::raw(" "),
                Span::styled(names[i].clone(), name),
                Span::styled(format!(" {}", cards.len()), muted()),
                Span::raw(" "),
            ]))
            .padding(Padding::horizontal(1));
        let inner = block.inner(boxes[k]);
        let width = usize::from(inner.width);
        let rows: Vec<Vec<Line>> = cards
            .iter()
            .map(|card| {
                let mut rows = card_rows(card, &app.now, width, app.sel.card == Some(card.id));
                if gap {
                    rows.push(Line::default());
                }
                rows
            })
            .collect();
        // The last card needs no blank row after it.
        let room = usize::from(inner.height) + usize::from(gap);
        // The focused column scrolls just enough to show its selection, the others show their top.
        let mut first = 0;
        if let Some(r) = cards.iter().position(|c| Some(c.id) == app.sel.card)
            && focused
        {
            while first < r && rows[first..=r].iter().map(Vec::len).sum::<usize>() > room {
                first += 1;
            }
        }
        let mut lines = Vec::new();
        for card in rows.into_iter().skip(first) {
            if !lines.is_empty() && lines.len() + card.len() > room {
                break;
            }
            lines.extend(card);
        }
        frame.render_widget(Paragraph::new(lines).block(block), boxes[k]);
    }
}

/// A folded column: its name one letter per row, a blank row, then its count one digit per
/// row, in a box three columns wide; bright with a cyan name when it has the focus.
fn bar(frame: &mut Frame, area: Rect, name: &str, count: usize, focused: bool) {
    let (border, letters) = match focused {
        true => (
            Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        false => (muted(), bold()),
    };
    let mut lines: Vec<Line> = name
        .chars()
        .map(|c| Line::styled(c.to_string(), letters))
        .collect();
    lines.push(Line::default());
    lines.extend(
        count
            .to_string()
            .chars()
            .map(|c| Line::styled(c.to_string(), muted())),
    );
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// `title` wrapped to `width`, at most `TITLE_ROWS` rows, the last one cut with `…` when more
/// is left.
fn title_rows(title: &str, width: usize) -> Vec<String> {
    let mut rows = wrap(title, width);
    if rows.len() > TITLE_ROWS {
        let rest = rows.split_off(TITLE_ROWS - 1).join(" ");
        rows.push(cut(&rest, width));
    }
    rows
}

/// A card's rows, `width` wide: the ID in cyan and the title wrapped under itself, then the age
/// in yellow and the Next line in grey, or `no note`; all reversed when `on`.
fn card_rows(card: &Card, now: &Stamp, width: usize, on: bool) -> Vec<Line<'static>> {
    let id = card.id.to_string();
    let lead = id.chars().count() + 1;
    let title = title_rows(&card.title, width.saturating_sub(lead));
    let mut rows: Vec<Vec<Span>> = Vec::new();
    for (i, text) in title.into_iter().enumerate() {
        rows.push(match i {
            0 => vec![
                Span::styled(id.clone(), Style::new().fg(ACCENT)),
                Span::raw(" "),
                Span::raw(text),
            ],
            _ => vec![Span::raw(" ".repeat(lead)), Span::raw(text)],
        });
    }
    let note = match summary(card, now) {
        None => vec![Span::raw("  "), Span::styled("no note", muted())],
        Some((age, text)) => {
            let rest = width.saturating_sub(age.chars().count() + 4);
            vec![
                Span::raw("  "),
                Span::styled(age, Style::new().fg(LABEL)),
                Span::styled(format!("  {}", cut(&text, rest)), muted()),
            ]
        }
    };
    rows.push(note);
    rows.into_iter()
        .map(|mut spans| {
            let used: usize = spans.iter().map(Span::width).sum();
            spans.push(Span::raw(" ".repeat(width.saturating_sub(used))));
            let line = Line::from(spans);
            match on {
                true => line.style(Style::new().add_modifier(Modifier::REVERSED)),
                false => line,
            }
        })
        .collect()
}

/// The cyan box of the selected card's latest note: `Latest note  <ID> · <age> ago`, `· auto`
/// for a drafted note, the folder and pane on its bottom border.
fn note_block(app: &App, card: Option<&Card>, width: usize) -> Block<'static> {
    let mut title = vec![
        Span::raw(" "),
        Span::styled(
            "Latest note",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
    ];
    let mut place = Line::default();
    if let Some(c) = card {
        title.push(Span::raw("  "));
        title.push(Span::styled(c.id.to_string(), bold()));
        if let Some(n) = c.latest_note() {
            title.push(Span::styled(
                format!(" · {}", age_ago(n.at.as_ref(), &app.now)),
                muted(),
            ));
            if n.auto {
                title.push(Span::styled(" · auto", muted()));
            }
            place = place_line(app, &n.place, width);
        }
    }
    title.push(Span::raw(" "));
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .title(Line::from(title))
        .title_bottom(place)
        .padding(Padding::horizontal(1))
}

/// The preview pane of `card`: its title, `<ID> · <column> · <template>`, the note box, the
/// todo items and the sessions, cut at the bottom.
fn preview_pane(frame: &mut Frame, area: Rect, app: &App, card: Option<&Card>) {
    let pane = Block::new()
        .borders(Borders::LEFT)
        .border_style(muted())
        .padding(Padding::new(2, 0, 0, 0));
    let inner = pane.inner(area);
    frame.render_widget(pane, area);
    let Some(card) = card else {
        return;
    };
    let width = usize::from(inner.width);
    let title: Vec<Line> = wrap(&card.title, width)
        .into_iter()
        .map(|r| {
            Line::styled(
                r,
                Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
            )
        })
        .collect();
    let mut meta = vec![
        Span::styled(
            card.id.to_string(),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" · ", muted()),
        Span::styled(card.column.clone(), Style::new().fg(ACCENT)),
    ];
    if let Some(t) = &card.template {
        meta.push(Span::styled(format!(" · {t}"), muted()));
    }
    let note = latest_lines(card, width.saturating_sub(4));
    let heights = [
        Constraint::Length(u16::try_from(title.len()).unwrap_or(u16::MAX)),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(u16::try_from(note.len() + 2).unwrap_or(u16::MAX)),
        Constraint::Length(1),
        Constraint::Fill(1),
    ];
    let [t, m, _, n, _, rest] = Layout::vertical(heights).areas(inner);
    frame.render_widget(Paragraph::new(title), t);
    frame.render_widget(Paragraph::new(Line::from(meta)), m);
    let block = note_block(app, Some(card), width.saturating_sub(4));
    frame.render_widget(Paragraph::new(note).block(block), n);
    let items = todos(&card.body);
    let done = items.iter().filter(|t| t.done).count();
    let mut lines = vec![Line::from(vec![
        Span::styled("Todo", bold()),
        Span::styled(format!("  {done}/{}", items.len()), muted()),
    ])];
    for t in &items {
        let (mark, mark_style, text_style) = match t.done {
            true => ("[x] ", Style::new().fg(Color::Green), muted()),
            false => ("[ ] ", Style::new(), Style::new()),
        };
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(mark, mark_style),
            Span::styled(cut(&t.text, width.saturating_sub(6)), text_style),
        ]));
    }
    let sessions = match &app.board_sessions {
        Some((id, list)) if *id == card.id => list.as_slice(),
        _ => &[],
    };
    lines.push(Line::default());
    lines.push(Line::from(vec![
        Span::styled("Sessions", bold()),
        Span::styled(format!("  {}", sessions.len()), muted()),
    ]));
    let rows = view_sessions::rows(app, sessions, width.saturating_sub(2), None, false);
    lines.extend(rows.into_iter().map(|l| {
        let mut spans = vec![Span::raw(" ")];
        spans.extend(l.spans);
        Line::from(spans)
    }));
    frame.render_widget(Paragraph::new(lines), rest);
}
