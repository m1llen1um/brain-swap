//! The frame: the mode's screen above, the status line on the last row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;

use super::app::{App, Mode};
use super::{view_board, view_detail, view_help, view_message, view_pick, view_trash};

/// Draws the mode's screen above the status line.
pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let Some(row) = area.height.checked_sub(1) else {
        return;
    };
    let line = Rect {
        y: area.y + row,
        height: 1,
        ..area
    };
    let status = app.status.as_deref().map(|s| format!(" {s}"));
    frame.render_widget(Paragraph::new(status.unwrap_or_default()), line);
    let screen = Rect {
        height: row,
        ..area
    };
    match &app.mode {
        Mode::Board => view_board::draw(frame, screen, app),
        Mode::Detail { .. } => view_detail::draw(frame, screen, app),
        Mode::TemplatePick { .. } => view_pick::draw_templates(frame, screen, app),
        Mode::BoardPick { .. } => view_pick::draw_boards(frame, screen, app),
        Mode::TitleInput { .. } => view_pick::draw_title(frame, screen, app),
        Mode::Help { .. } => view_help::draw(frame, app, screen),
        Mode::DeleteConfirm { .. } => view_trash::draw_delete(frame, screen, app),
        Mode::Trash { .. } => view_trash::draw(frame, screen, app),
        Mode::ColumnMenu { .. } => view_pick::draw_columns(frame, screen, app),
        Mode::ResumeMenu { .. } => view_pick::draw_resume(frame, screen, app),
        Mode::Message { text, .. } | Mode::ConfigError(text) => {
            view_message::draw(frame, text, screen)
        }
    }
}
