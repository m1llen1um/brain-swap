//! Help: its title with the version, the keys of the view it was opened from, then all warnings;
//! and the view's hint row.

use ratatui::text::Line;

use super::app::{App, Mode, context};
use super::view_modal::Modal;
use crate::core::keys::{Action, KeyContext, KeyMap};

/// The hint-row word and the help description of `action` in the view of `ctx`.
pub fn label(ctx: KeyContext, action: Action) -> Option<(&'static str, &'static str)> {
    use Action::*;
    use KeyContext as K;
    Some(match (ctx, action) {
        (K::Board | K::Trash, Up) => ("up", "select card above"),
        (K::Board | K::Trash, Down) => ("down", "select card below"),
        (K::Board, Left) => ("left", "focus column left"),
        (K::Board, Right) => ("right", "focus column right"),
        (K::Board, MoveLeft) => ("move left", "move card left"),
        (K::Board, MoveRight) => ("move right", "move card right"),
        (K::Board, Open) => ("open", "open card detail"),
        (K::Board | K::Detail, Resume) => ("resume", "jump to or resume session"),
        (K::Board, New) => ("new", "new card"),
        (K::Board | K::Detail, Edit) => ("edit", "edit card in editor"),
        (K::Board, SwitchBoard) => ("board", "switch board"),
        (K::Board | K::Detail, Delete) => ("delete", "delete card"),
        (K::Board, Trash) => ("trash", "open trash"),
        (K::Board, Columns) => ("columns", "edit columns"),
        (K::Board, Preview) => ("preview", "show or hide the preview"),
        (K::Board, Fold) => ("fold", "fold or unfold the column"),
        (K::Board, Quit) => ("quit", "quit"),
        (K::Detail, Up) => ("up", "up in section"),
        (K::Detail, Down) => ("down", "down in section"),
        (K::Detail, ScrollDown) => ("page down", "scroll down"),
        (K::Detail, ScrollUp) => ("page up", "scroll up"),
        (K::Detail, Move) => ("move", "move card to column"),
        (K::Detail, Toggle) => ("toggle", "toggle todo item"),
        (K::Detail, Add) => ("add", "add todo item"),
        (K::Detail, Park) => ("park", "park a note"),
        (K::Detail, Promote) => ("promote", "promote note to latest"),
        (K::Detail, OpenUrl) => ("url", "open URL"),
        (K::Detail, CopyNote) => ("copy", "copy note"),
        (K::Detail, CopyId) => ("copy id", "copy card ID"),
        (K::Detail, NextSection) => ("section", "next section"),
        (K::Detail, PrevSection) => ("back section", "previous section"),
        (K::Detail, Open) => ("open", "go to the selected session"),
        (K::Detail | K::Trash | K::Columns, Quit) => ("back", "back to board"),
        (K::Trash, Confirm) => ("restore", "restore card"),
        (K::Columns, Up) => ("up", "select column above"),
        (K::Columns, Down) => ("down", "select column below"),
        (K::Columns, Edit) => ("rename", "rename column"),
        (K::Columns, Delete) => ("remove", "remove column"),
        (K::Columns, ColumnUp) => ("move up", "move column up"),
        (K::Columns, ColumnDown) => ("move down", "move column down"),
        (K::Columns, Add) => ("add", "add column after"),
        (_, Help) => ("help", "this help"),
        _ => return None,
    })
}

/// The view's own actions in keymap order, then help, then quit.
fn actions(ctx: KeyContext) -> impl Iterator<Item = Action> {
    Action::all()
        .filter(move |a| ctx.actions().contains(a) && !matches!(a, Action::Help | Action::Quit))
        .chain([Action::Help, Action::Quit])
}

/// The actions a view's hint row shows first, most used first; the view's other actions follow
/// in help order, so moving the selection comes last.
fn hint_first(ctx: KeyContext) -> &'static [Action] {
    use Action::*;
    match ctx {
        KeyContext::Board => &[
            Open,
            Resume,
            New,
            Edit,
            Delete,
            Trash,
            SwitchBoard,
            Quit,
            Columns,
            Preview,
            Fold,
        ],
        KeyContext::Detail => &[
            Resume,
            Park,
            NextSection,
            Toggle,
            Add,
            Edit,
            Move,
            Delete,
            Quit,
        ],
        KeyContext::Trash => &[Confirm, Quit],
        KeyContext::Columns => &[Add, Edit, Delete, ColumnUp, ColumnDown, Quit],
        _ => &[],
    }
}

/// The view's hint row: each action's first key and word, most used first, cut to fit `width`,
/// with help's at the far right; an action without a key is left out.
pub fn hint_line(ctx: KeyContext, keys: &KeyMap, width: u16) -> String {
    let hint = |a| Some(format!(" {} {} ", keys.keys(a).first()?, label(ctx, a)?.0));
    let first = hint_first(ctx);
    let order = first
        .iter()
        .copied()
        .chain(actions(ctx).filter(|a| !first.contains(a)));
    let help = hint(Action::Help).unwrap_or_default();
    let help = help.trim();
    let (width, help_width) = (usize::from(width), help.chars().count());
    // A hint's trailing space is the first of two columns before help, which keeps a right margin.
    let room = width.saturating_sub(help_width + 2);
    let mut line = String::new();
    for h in order.filter(|&a| a != Action::Help).filter_map(hint) {
        if line.chars().count() + h.chars().count() > room {
            break;
        }
        line += &h;
    }
    let pad = width.saturating_sub(help_width + 1);
    format!("{line:<pad$}{help}")
}

pub fn modal(app: &App) -> Modal {
    let Mode::Help { back } = &app.mode else {
        return Modal::default();
    };
    let Some(ctx) = context(back) else {
        return Modal::default();
    };
    let keyed: Vec<(String, &str, &str)> = actions(ctx)
        .map(|a| {
            let keys: Vec<String> = app.keys.keys(a).iter().map(|k| k.to_string()).collect();
            let keys = if keys.is_empty() {
                "unbound".to_string()
            } else {
                keys.join(", ")
            };
            (keys, label(ctx, a).map_or("", |l| l.1), a.config_name())
        })
        .collect();
    let key_width = keyed.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
    let text_width = keyed.iter().map(|r| r.1.chars().count()).max().unwrap_or(0);
    let mut rows = vec![format!(" help  brain-swap {}", env!("CARGO_PKG_VERSION"))];
    for (keys, text, name) in &keyed {
        rows.push(format!(" {keys:<key_width$}  {text:<text_width$}  {name}"));
    }
    let warnings: Vec<&String> = app.warnings.iter().chain(&app.board.warnings).collect();
    if !warnings.is_empty() {
        rows.push(String::new());
        rows.push(" warnings:".into());
        rows.extend(warnings.iter().map(|w| format!(" {w}")));
    }
    Modal {
        lines: rows.into_iter().map(Line::from).collect(),
        cursor: None,
    }
}
