//! The trash view and the delete confirmation.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::app::{App, Mode};
use super::view_modal::Modal;
use crate::core::keys::Action;

/// ` trash`, then `<ID> <title>` per trashed card, or ` empty`; the selected row starts `>`, reversed.
pub fn draw(frame: &mut Frame, area: Rect, app: &App, sel: usize) {
    let mut lines = vec![Line::from(" trash")];
    if app.trash.is_empty() {
        lines.push(Line::from(" empty"));
    }
    // Scrolls just enough to show the selection under the header, as a board column does.
    let first = (sel + 1).saturating_sub(usize::from(area.height.saturating_sub(1)));
    for (i, card) in app.trash.iter().enumerate().skip(first) {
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
pub fn delete(app: &App) -> Modal {
    let Mode::DeleteConfirm { card, .. } = app.mode else {
        return Modal::default();
    };
    let title = app.board.card(card).map_or("", |c| c.title.as_str());
    let keys: String = [(Action::Confirm, "delete"), (Action::Cancel, "cancel")]
        .iter()
        .filter_map(|&(a, word)| app.keys.keys(a).first().map(|k| format!(" {k} {word} ")))
        .collect();
    let lines = vec![
        Line::from(format!(" Delete {card} {title}?")),
        Line::from(keys.trim_end().to_string()),
    ];
    Modal {
        lines,
        cursor: None,
    }
}
