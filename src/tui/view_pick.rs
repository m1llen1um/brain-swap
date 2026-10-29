//! The template, board and column pickers, the resume menu and the URL pick list.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use super::app::{App, MenuPurpose, Mode, RESUME_MENU, column_index, create_column};

/// The title, then ` <hotkey>  <name>` per template; the selected row starts `>`, reversed.
pub fn draw_templates(frame: &mut Frame, area: Rect, app: &App) {
    let sel = match app.mode {
        Mode::TemplatePick { sel } => sel,
        _ => 0,
    };
    let column = create_column(&app.board, app.sel.column);
    let mut lines = vec![Line::from(format!(
        " new card in {column}: pick a template"
    ))];
    for (i, (name, key)) in app.templates.iter().enumerate() {
        let (mark, style) = if i == sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        let key = key.unwrap_or(' ');
        lines.push(Line::styled(format!("{mark}{key}  {name}"), style));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// ` switch board`, then ` <name>  <path>` per board with HOME as `~`; the selected row starts `>`, reversed.
pub fn draw_boards(frame: &mut Frame, area: Rect, app: &App) {
    let sel = match app.mode {
        Mode::BoardPick { sel } => sel,
        _ => 0,
    };
    let mut lines = vec![Line::from(" switch board")];
    for (i, (name, path)) in app.boards.iter().enumerate() {
        let (mark, style) = if i == sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        let path = match path.strip_prefix(&app.home) {
            Ok(rel) => format!("~/{}", rel.display()),
            Err(_) => path.display().to_string(),
        };
        lines.push(Line::styled(format!("{mark}{name}  {path}"), style));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// ` new <template> card in <column>` and ` title: <buf>`, the cursor after the title.
pub fn draw_title(frame: &mut Frame, area: Rect, app: &App) {
    let (template, buf) = match &app.mode {
        Mode::TitleInput { template, buf } => (template.as_str(), buf.as_str()),
        _ => ("", ""),
    };
    let column = create_column(&app.board, app.sel.column);
    let title = Line::from(format!(" title: {buf}"));
    let x = u16::try_from(title.width()).unwrap_or(u16::MAX);
    frame.set_cursor_position((area.x.saturating_add(x), area.y + 1));
    let head = Line::from(format!(" new {template} card in {column}"));
    frame.render_widget(Paragraph::new(vec![head, title]), area);
}

/// The purpose line, then each configured column with ` (current)` on the card's own; the
/// selected row starts `>`, reversed.
pub fn draw_columns(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::ColumnMenu { purpose, sel, .. } = &app.mode else {
        return;
    };
    let card = app.menu_card(purpose);
    let current = card.and_then(|c| column_index(&app.board, c));
    let head = match purpose {
        MenuPurpose::Restore(id) => {
            let title = card.map_or("", |c| c.title.as_str());
            format!(" restore {id} {title} to:")
        }
        MenuPurpose::Stray(id) => {
            let (title, column) = card.map_or(("", ""), |c| (&c.title, &c.column));
            format!(" move {id} {title} from {column} to:")
        }
        MenuPurpose::Move(id) => {
            let title = card.map_or("", |c| c.title.as_str());
            format!(" move {id} {title} to:")
        }
    };
    let mut lines = vec![Line::from(head)];
    for (i, name) in app.board.meta.columns.iter().enumerate() {
        let (mark, style) = if i == *sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        let note = if Some(i) == current { " (current)" } else { "" };
        lines.push(Line::styled(format!("{mark}{name}{note}"), style));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// ` resume <ID> <title> in:`, then one row per place; only a selected row starts `>`, reversed.
pub fn draw_resume(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::ResumeMenu { card, sel, .. } = &app.mode else {
        return;
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let mut lines = vec![Line::from(format!(" resume {card} {title} in:"))];
    for (i, (_, name)) in RESUME_MENU.iter().enumerate() {
        let (mark, style) = if Some(i) == *sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        lines.push(Line::styled(format!("{mark}{name}"), style));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// ` open a URL of <ID> <title>:`, then one row per URL; the selected row starts `>`, reversed.
pub fn draw_urls(frame: &mut Frame, area: Rect, app: &App) {
    let Mode::UrlPick {
        card, urls, sel, ..
    } = &app.mode
    else {
        return;
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let mut lines = vec![Line::from(format!(" open a URL of {card} {title}:"))];
    for (i, url) in urls.iter().enumerate() {
        let (mark, style) = if i == *sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        lines.push(Line::styled(format!("{mark}{url}"), style));
    }
    frame.render_widget(Paragraph::new(lines), area);
}
