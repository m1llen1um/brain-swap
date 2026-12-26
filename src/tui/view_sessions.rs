//! Session rows, shared by card detail's Sessions box and the board's session menu.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::app::{App, Mode, row_number};
use super::view_board::age_ago;
use super::view_modal::Modal;
use crate::core::session::CardSession;

/// Characters of the session ID a row shows when the session has no name.
const SHORT_ID: usize = 8;

/// The name a row shows: the live pane's title, else the saved name, else the short ID.
pub fn name(app: &App, s: &CardSession) -> String {
    let live = app.live_title(&s.session).map(String::from);
    live.or_else(|| s.name.clone())
        .unwrap_or_else(|| s.session.chars().take(SHORT_ID).collect())
}

/// `text` cut to `width` columns.
fn cut(text: &str, width: usize) -> String {
    let mut used = 0;
    text.chars()
        .take_while(|c| {
            used += Span::raw(c.to_string()).width();
            used <= width
        })
        .collect()
}

/// The two lines of session `s`, `width` columns wide after `lead` (the mark and the number):
/// the dot, name, state, pane, last activity and folder, the rightmost parts left out when they
/// do not fit; then `Next:` under the name, when the session has a note on the card.
fn session_lines(app: &App, s: &CardSession, lead: &str, width: usize) -> Vec<Line<'static>> {
    let (dot, state) = match app.is_live(&s.session) {
        Some(true) => (
            Span::styled("● ", Style::new().fg(Color::Green)),
            Span::styled("live", Style::new().fg(Color::Green)),
        ),
        Some(false) => (
            Span::styled("○ ", Style::new().fg(Color::DarkGray)),
            Span::styled("dead", Style::new().fg(Color::Red)),
        ),
        None => (Span::raw("○ "), Span::raw("")),
    };
    let did = if s.parked { "parked" } else { "linked" };
    let mut tail = vec![Span::raw(format!(
        "{did} {}",
        age_ago(s.at.as_ref(), &app.now)
    ))];
    if let Some(h) = &s.place.herdr {
        tail.insert(0, Span::raw(format!("pane {}", h.pane)));
    }
    if let Some(cwd) = &s.place.cwd {
        let folder = match cwd.strip_prefix(&app.home) {
            Ok(rel) => format!("~/{}", rel.display()),
            Err(_) => cwd.display().to_string(),
        };
        tail.push(Span::styled(folder, Style::new().fg(Color::DarkGray)));
    }
    let lead_w = lead.chars().count();
    let room = width.saturating_sub(lead_w + 2);
    let mut name = name(app, s);
    let fixed = |name: &str, tail: &[Span]| {
        let state = if state.content.is_empty() {
            0
        } else {
            2 + state.width()
        };
        Span::raw(name.to_string()).width()
            + state
            + tail.iter().map(|t| 2 + t.width()).sum::<usize>()
    };
    while fixed(&name, &tail) > room && !tail.is_empty() {
        tail.pop();
    }
    if fixed(&name, &tail) > room {
        let state = if state.content.is_empty() {
            0
        } else {
            2 + state.width()
        };
        name = cut(&name, room.saturating_sub(state));
    }
    let mut first = vec![
        Span::raw(lead.to_string()),
        dot,
        Span::styled(name, Style::new().add_modifier(Modifier::BOLD)),
    ];
    if !state.content.is_empty() {
        first.push(Span::raw("  "));
        first.push(state);
    }
    for t in tail {
        first.push(Span::raw("  "));
        first.push(t);
    }
    let mut out = vec![Line::from(first)];
    if let Some(next) = &s.next {
        let indent = " ".repeat(lead_w + 2);
        let text = cut(&format!("Next: {next}"), width.saturating_sub(lead_w + 2));
        out.push(Line::from(vec![
            Span::raw(indent),
            Span::styled(text, Style::new().fg(Color::DarkGray)),
        ]));
    }
    out
}

/// The rows of `sessions`, `width` wide; the selected one starts `>` and is reversed, and with
/// `numbered` rows 1 to 9 show their number.
pub fn rows(
    app: &App,
    sessions: &[CardSession],
    width: usize,
    sel: Option<usize>,
    numbered: bool,
) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for (i, s) in sessions.iter().enumerate() {
        let on = Some(i) == sel;
        let mark = if on { '>' } else { ' ' };
        let number = if numbered {
            row_number(i)
        } else {
            String::new()
        };
        let lines = session_lines(app, s, &format!("{mark}{number}"), width);
        out.extend(lines.into_iter().map(|l| match on {
            true => l.style(Style::new().add_modifier(Modifier::REVERSED)),
            false => l,
        }));
    }
    out
}

/// ` resume <ID> <title> in session:`, then the numbered rows, `width` the box's text width.
pub fn menu(app: &App, width: usize) -> Modal {
    let Mode::SessionMenu {
        card,
        sessions,
        sel,
        ..
    } = &app.mode
    else {
        return Modal::default();
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let mut lines = vec![Line::from(format!(" resume {card} {title} in session:"))];
    lines.extend(rows(app, sessions, width, Some(*sel), true));
    Modal {
        lines,
        cursor: None,
    }
}
