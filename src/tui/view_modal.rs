//! The box a menu, prompt, message or help opens in: bordered, in the middle of the screen, over
//! its view, which stays in sight dimmed.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};

/// The rows of a box and, for a prompt, where the cursor goes in them.
#[derive(Default)]
pub struct Modal {
    pub lines: Vec<Line<'static>>,
    /// Column and row in `lines`; a box with a cursor is at least `PROMPT` wide, for typing.
    pub cursor: Option<(u16, u16)>,
}

/// Columns kept free of the box on each side; a tall box, as card detail's help, takes every row.
const MARGIN: u16 = 2;

/// The width a prompt's box starts at, the room permitting; it grows with the typed text.
const PROMPT: u16 = 76;

/// The widest box `area` takes: its width without the margins.
fn room(area: Rect) -> u16 {
    area.width.saturating_sub(2 * MARGIN)
}

/// The widest row of text in a box over `area`: inside the border, with a blank column on the right.
pub fn text_width(area: Rect) -> usize {
    usize::from(room(area).saturating_sub(3))
}

/// `row` broken at spaces into rows of at most `width` columns, each after the first starting with
/// a space as `row` does; a word that fills a row on its own is broken there.
pub fn wrap(row: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut out = vec![String::new()];
    for word in row.split_inclusive(' ') {
        let mut word = word;
        loop {
            let line = out.last_mut().expect("never empty");
            let used = line.chars().count();
            let fits = word.trim_end().chars().count();
            if used + fits <= width {
                line.push_str(word);
                break;
            }
            if used > 1 {
                *line = line.trim_end().to_string();
                out.push(" ".to_string());
                continue;
            }
            let cut = word
                .char_indices()
                .nth(width - used)
                .map_or(word.len(), |c| c.0);
            line.push_str(&word[..cut]);
            out.push(" ".to_string());
            word = &word[cut..];
        }
    }
    out.iter().map(|l| l.trim_end().to_string()).collect()
}

/// Dims `area`, then draws `modal` in a box sized to its rows in the middle of `area`; rows and
/// columns beyond the room are cut.
pub fn draw(frame: &mut Frame, area: Rect, modal: Modal) {
    frame
        .buffer_mut()
        .set_style(area, Style::new().add_modifier(Modifier::DIM));
    let text = modal.lines.iter().map(Line::width).max().unwrap_or(0);
    let least = if modal.cursor.is_some() { PROMPT } else { 0 };
    let width = u16::try_from(text + 3)
        .unwrap_or(u16::MAX)
        .max(least)
        .min(room(area));
    let rows = u16::try_from(modal.lines.len()).unwrap_or(u16::MAX);
    let height = rows.saturating_add(2).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered();
    let inner = block.inner(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    if let Some((x, y)) = modal.cursor {
        let x = x.min(inner.width.saturating_sub(1));
        let y = y.min(inner.height.saturating_sub(1));
        frame.set_cursor_position((inner.x + x, inner.y + y));
    }
    frame.render_widget(Paragraph::new(modal.lines), inner);
}
