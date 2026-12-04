//! The frame: the view above, its key hint row, the status line on the last row; a menu, prompt,
//! message or help in a box over the view it came from.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::widgets::Paragraph;

use super::app::{App, Detail, Mode};
use super::view_modal::{self, Modal};
use super::{
    view_board, view_columns, view_detail, view_help, view_message, view_pick, view_sessions,
    view_trash,
};
use crate::core::keys::KeyContext;

/// A screen with a hint row; every other mode opens in a box over one.
enum View<'a> {
    Board,
    Detail(&'a Detail),
    Trash(usize),
    Columns(usize),
}

/// The view `mode` is, or the one its box opens over; `None` for the config error, which has none.
fn view(mode: &Mode) -> Option<View<'_>> {
    match mode {
        Mode::Board
        | Mode::TemplatePick { .. }
        | Mode::TitleInput { .. }
        | Mode::BoardPick { .. } => Some(View::Board),
        Mode::Detail(d) => Some(View::Detail(d)),
        Mode::Trash { sel } => Some(View::Trash(*sel)),
        Mode::Columns { sel } | Mode::ColumnName { sel, .. } => Some(View::Columns(*sel)),
        Mode::Message { back, .. }
        | Mode::Help { back }
        | Mode::DeleteConfirm { back, .. }
        | Mode::ColumnMenu { back, .. }
        | Mode::ResumeMenu { back, .. }
        | Mode::TodoInput { back, .. }
        | Mode::ParkForm { back, .. }
        | Mode::SessionMenu { back, .. }
        | Mode::UrlPick { back, .. } => view(back),
        Mode::ConfigError(_) => None,
    }
}

/// The box of a mode that is not a view.
fn modal(app: &App, screen: Rect) -> Option<Modal> {
    Some(match &app.mode {
        Mode::Board | Mode::Detail(_) | Mode::Trash { .. } | Mode::Columns { .. } => return None,
        Mode::TodoInput { .. } => view_detail::todo(app),
        Mode::ParkForm { .. } => view_detail::park(app),
        Mode::UrlPick { .. } => view_pick::urls(app),
        Mode::TemplatePick { .. } => view_pick::templates(app),
        Mode::BoardPick { .. } => view_pick::boards(app),
        Mode::TitleInput { .. } => view_pick::title(app),
        Mode::Help { .. } => view_help::modal(app),
        Mode::DeleteConfirm { .. } => view_trash::delete(app),
        Mode::ColumnMenu { .. } => view_pick::columns(app),
        Mode::ResumeMenu { .. } => view_pick::resume(app),
        Mode::SessionMenu { .. } => view_sessions::menu(app, view_modal::text_width(screen)),
        Mode::ColumnName { .. } => view_columns::name(app),
        Mode::Message { text, .. } | Mode::ConfigError(text) => {
            view_message::modal(text, view_modal::text_width(screen))
        }
    })
}

/// Draws the view above the status line, and above that its hint row; then the mode's box over
/// them, when it is not the view.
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
    if let Some(v) = view(&app.mode) {
        draw_view(frame, app, &v, screen);
    }
    if let Some(m) = modal(app, screen) {
        view_modal::draw(frame, screen, m);
    }
}

fn draw_view(frame: &mut Frame, app: &App, view: &View, mut screen: Rect) {
    let ctx = match view {
        View::Board => KeyContext::Board,
        View::Detail(_) => KeyContext::Detail,
        View::Trash(_) => KeyContext::Trash,
        View::Columns(_) => KeyContext::Columns,
    };
    if app.hint_line
        && let Some(hint) = screen.height.checked_sub(1)
    {
        screen.height = hint;
        let line = Rect {
            y: screen.y + hint,
            height: 1,
            ..screen
        };
        let text = view_help::hint_line(ctx, &app.keys, screen.width);
        frame.render_widget(Paragraph::new(text), line);
    }
    match view {
        View::Board => view_board::draw(frame, screen, app),
        View::Detail(d) => view_detail::draw(frame, screen, app, d),
        View::Trash(sel) => view_trash::draw(frame, screen, app, *sel),
        View::Columns(sel) => view_columns::draw(frame, screen, app, *sel),
    }
}
