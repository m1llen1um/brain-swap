//! The frame: the mode's screen above, a view's key hint row, the status line on the last row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;

use super::app::{App, Mode, context};
use super::{
    view_board, view_columns, view_detail, view_help, view_message, view_pick, view_trash,
};
use crate::core::keys::Action;

/// Draws the mode's screen above the status line, and above that a view's hint row.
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
    let mut screen = Rect {
        height: row,
        ..area
    };
    // A view is a mode whose keys include help; menus and prompts have no hint row.
    let view = context(&app.mode).filter(|c| c.actions().contains(&Action::Help));
    if app.hint_line
        && let Some(ctx) = view
        && let Some(hint) = row.checked_sub(1)
    {
        screen.height = hint;
        let line = Rect {
            y: area.y + hint,
            height: 1,
            ..area
        };
        let text = view_help::hint_line(ctx, &app.keys, area.width);
        frame.render_widget(Paragraph::new(text), line);
    }
    match &app.mode {
        Mode::Board => view_board::draw(frame, screen, app),
        Mode::Detail(_) => view_detail::draw(frame, screen, app),
        Mode::TodoInput { .. } => view_detail::draw_todo(frame, screen, app),
        Mode::ParkForm { .. } => view_detail::draw_park(frame, screen, app),
        Mode::UrlPick { .. } => view_pick::draw_urls(frame, screen, app),
        Mode::TemplatePick { .. } => view_pick::draw_templates(frame, screen, app),
        Mode::BoardPick { .. } => view_pick::draw_boards(frame, screen, app),
        Mode::TitleInput { .. } => view_pick::draw_title(frame, screen, app),
        Mode::Help { .. } => view_help::draw(frame, app, screen),
        Mode::DeleteConfirm { .. } => view_trash::draw_delete(frame, screen, app),
        Mode::Trash { .. } => view_trash::draw(frame, screen, app),
        Mode::ColumnMenu { .. } => view_pick::draw_columns(frame, screen, app),
        Mode::ResumeMenu { .. } => view_pick::draw_resume(frame, screen, app),
        Mode::Columns { .. } => view_columns::draw(frame, screen, app),
        Mode::ColumnName { .. } => view_columns::draw_name(frame, screen, app),
        Mode::Message { text, .. } | Mode::ConfigError(text) => {
            view_message::draw(frame, text, screen)
        }
    }
}
