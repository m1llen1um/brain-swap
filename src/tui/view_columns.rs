//! The column editor and its name prompt.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::app::{App, Mode};
use super::view_modal::Modal;

/// ` columns of <board>`, then ` <name> (<cards>)` per column; the selected row starts `>`, reversed.
pub fn draw(frame: &mut Frame, area: Rect, app: &App, sel: usize) {
    let board = &app.board;
    let mut lines = vec![Line::from(format!(" columns of {}", board.name))];
    for (i, name) in board.meta.columns.iter().enumerate() {
        let (mark, style) = if i == sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        let cards = board.cards_in(i).len();
        lines.push(Line::styled(format!("{mark}{name} ({cards})"), style));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// ` new column after <name>` or ` rename column <name>`, and ` name: <buf>`, the cursor after it.
pub fn name(app: &App) -> Modal {
    let Mode::ColumnName { sel, rename, buf } = &app.mode else {
        return Modal::default();
    };
    let column = app.board.meta.columns.get(*sel).map_or("", String::as_str);
    let head = match rename {
        true => format!(" rename column {column}"),
        false => format!(" new column after {column}"),
    };
    let name = Line::from(format!(" name: {buf}"));
    let x = u16::try_from(name.width()).unwrap_or(u16::MAX);
    Modal {
        lines: vec![Line::from(head), name],
        cursor: Some((x, 1)),
    }
}
