//! Message and ConfigError: the text, one row per line, wrapped to the box.

use ratatui::text::Line;

use super::view_modal::{Modal, wrap};

/// The rows of `text`, each wrapped to `width` columns.
pub fn modal(text: &str, width: usize) -> Modal {
    let lines = text
        .lines()
        .flat_map(|l| wrap(&format!(" {l}"), width))
        .map(Line::from)
        .collect();
    Modal {
        lines,
        cursor: None,
    }
}
