//! The template, board and column pickers, the resume menu and the URL pick list.

use ratatui::style::{Modifier, Style};
use ratatui::text::Line;

use super::app::{App, MenuPurpose, Mode, RESUME_MENU, column_index, create_column, row_number};
use super::view_modal::Modal;

/// The title, then ` <hotkey>  <name>` per template; the selected row starts `>`, reversed.
pub fn templates(app: &App) -> Modal {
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
    Modal {
        lines,
        cursor: None,
    }
}

/// ` switch board`, then ` <n>. <name>  <path>` per board with HOME as `~`; the selected row starts `>`, reversed.
pub fn boards(app: &App) -> Modal {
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
        lines.push(Line::styled(
            format!("{mark}{}{name}  {path}", row_number(i)),
            style,
        ));
    }
    Modal {
        lines,
        cursor: None,
    }
}

/// ` new <template> card in <column>` and ` title: <buf>`, the cursor after the title.
pub fn title(app: &App) -> Modal {
    let (template, buf) = match &app.mode {
        Mode::TitleInput { template, buf } => (template.as_str(), buf.as_str()),
        _ => ("", ""),
    };
    let column = create_column(&app.board, app.sel.column);
    let title = Line::from(format!(" title: {buf}"));
    let x = u16::try_from(title.width()).unwrap_or(u16::MAX);
    let head = Line::from(format!(" new {template} card in {column}"));
    Modal {
        lines: vec![head, title],
        cursor: Some((x, 1)),
    }
}

/// The purpose line, then each configured column with ` (current)` on the card's own; the
/// selected row starts `>`, reversed.
pub fn columns(app: &App) -> Modal {
    let Mode::ColumnMenu { purpose, sel, .. } = &app.mode else {
        return Modal::default();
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
        lines.push(Line::styled(
            format!("{mark}{}{name}{note}", row_number(i)),
            style,
        ));
    }
    Modal {
        lines,
        cursor: None,
    }
}

/// ` resume <ID> <title> in:`, then one row per place; only a selected row starts `>`, reversed.
pub fn resume(app: &App) -> Modal {
    let Mode::ResumeMenu { card, sel, .. } = &app.mode else {
        return Modal::default();
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let mut lines = vec![Line::from(format!(" resume {card} {title} in:"))];
    for (i, (_, name)) in RESUME_MENU.iter().enumerate() {
        let (mark, style) = if Some(i) == *sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        lines.push(Line::styled(
            format!("{mark}{}{name}", row_number(i)),
            style,
        ));
    }
    Modal {
        lines,
        cursor: None,
    }
}

/// ` open a URL of <ID> <title>:`, then one row per URL; the selected row starts `>`, reversed.
pub fn urls(app: &App) -> Modal {
    let Mode::UrlPick {
        card, urls, sel, ..
    } = &app.mode
    else {
        return Modal::default();
    };
    let title = app.board.card(*card).map_or("", |c| c.title.as_str());
    let mut lines = vec![Line::from(format!(" open a URL of {card} {title}:"))];
    for (i, url) in urls.iter().enumerate() {
        let (mark, style) = if i == *sel {
            ('>', Style::default().add_modifier(Modifier::REVERSED))
        } else {
            (' ', Style::default())
        };
        lines.push(Line::styled(format!("{mark}{}{url}", row_number(i)), style));
    }
    Modal {
        lines,
        cursor: None,
    }
}
