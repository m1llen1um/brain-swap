//! The trash view and the delete confirmation.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::app::{App, Mode};
use crate::core::keys::Action;

/// ` trash`, then `<ID> <title>` per trashed card, or ` empty`; the selected row starts `>`, reversed.
pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let sel = match app.mode {
        Mode::Trash { sel } => sel,
        _ => 0,
    };
    let mut lines = vec![Line::from(" trash")];
    if app.trash.is_empty() {
        lines.push(Line::from(" empty"));
    }
    for (i, card) in app.trash.iter().enumerate() {
        let (mark, style) = if i == sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        lines.push(Line::styled(
            format!("{mark}{} {}", card.id, card.title),
            style,
        ));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// ` Delete <ID> <title>?` and the first `confirm` and `cancel` keys.
pub fn draw_delete(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::DeleteConfirm { card, .. } = app.mode else {
        return;
    };
    let title = app.board.card(card).map_or("", |c| c.title.as_str());
    let keys: String = [(Action::Confirm, "delete"), (Action::Cancel, "cancel")]
        .iter()
        .filter_map(|&(a, word)| app.keys.keys(a).first().map(|k| format!(" {k} {word} ")))
        .collect();
    let text = format!(" Delete {card} {title}?\n{}", keys.trim_end());
    frame.render_widget(Paragraph::new(text), area);
}
