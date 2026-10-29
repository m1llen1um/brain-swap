//! TUI state machine: pure, no I/O.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::adapters::herdr::{PaneStatus, Target};
use crate::core::board_file::ColumnOp;
use crate::core::keys::{Action, Key, KeyContext, KeyMap, KeyPress};
use crate::core::model::{Board, BoardMeta, Card, CardId};
use crate::core::time::Stamp;

/// Lines `scroll_down` and `scroll_up` move the Detail body.
pub const SCROLL_STEP: u16 = 10;

/// The rows of the resume menu, in order.
pub const RESUME_MENU: [(Target, &str); 3] = [
    (Target::Pane, "new pane"),
    (Target::Tab, "new tab"),
    (Target::Workspace, "new workspace"),
];

/// The card body without its leading and trailing blank lines.
pub fn body_lines(body: &str) -> Vec<&str> {
    body.trim_start_matches(['\r', '\n'])
        .trim_end()
        .lines()
        .collect()
}

#[derive(Debug, Clone)]
pub struct App {
    pub mode: Mode,
    pub board: Board,
    pub sel: Selection,
    pub keys: KeyMap,
    pub status: Option<String>,
    pub now: Stamp,
    pub warnings: Vec<String>,
    /// Shown as `~` in the board header.
    pub home: PathBuf,
    /// Name and final hotkey, in load order; `App::new` starts with the built-ins.
    pub templates: Vec<(String, Option<char>)>,
    /// Name and folder of each configured board, in config order.
    pub boards: Vec<(String, PathBuf)>,
    /// The board's trashed cards, newest trashed first, as last loaded for the Trash view.
    pub trash: Vec<Card>,
    /// Each view shows its key hint row.
    pub hint_line: bool,
}

/// `column` indexes the board's columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub column: usize,
    pub card: Option<CardId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Board,
    Detail {
        card: CardId,
        note: usize,
        scroll: u16,
    },
    TemplatePick {
        sel: usize,
    },
    TitleInput {
        template: String,
        buf: String,
    },
    BoardPick {
        sel: usize,
    },
    Message {
        text: String,
        back: Box<Mode>,
    },
    Help {
        back: Box<Mode>,
    },
    DeleteConfirm {
        card: CardId,
        back: Box<Mode>,
    },
    /// `sel` indexes `App::trash`.
    Trash {
        sel: usize,
    },
    /// `sel` indexes the board's columns.
    ColumnMenu {
        purpose: MenuPurpose,
        sel: usize,
        back: Box<Mode>,
    },
    /// Where to resume the dead session of the card's note; `sel` indexes `RESUME_MENU`, none
    /// at first.
    ResumeMenu {
        card: CardId,
        note: usize,
        sel: Option<usize>,
        back: Box<Mode>,
    },
    /// The column editor; `sel` indexes the board's columns.
    Columns {
        sel: usize,
    },
    /// The name of a new column after the editor's `sel`, or with `rename`, its new name.
    ColumnName {
        sel: usize,
        rename: bool,
        buf: String,
    },
    ConfigError(String),
}

/// What picking a column in the column menu does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuPurpose {
    /// Restores the trashed card into the column.
    Restore(CardId),
    /// Moves the card, whose column is not on the board, into the column.
    Stray(CardId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Key(KeyEvent),
    Tick(Stamp),
    Reloaded(Board),
    TrashLoaded(Vec<Card>),
    Done(Outcome),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Moved(CardId),
    Created(CardId),
    Edited(CardId),
    Restored(CardId),
    Failed(String),
    /// Focused a live session or resumed one; the TUI quits.
    Jumped,
    NotJumped(PaneStatus, Option<PathBuf>),
    FocusFailed(String, Option<PathBuf>),
    /// The note has no valid session or no herdr pane; its folder.
    NoSession(Option<PathBuf>),
    /// The session is dead and resume is off: the config file to turn it on in, the folder.
    ResumeOff(PathBuf, Option<PathBuf>),
    /// The session of the card's note is dead, resume is on and its folder exists.
    Dead(CardId, usize),
    /// The dead session's folder no longer exists.
    FolderGone(PathBuf),
    /// The column editor's change is written.
    Columns(ColumnOp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Move(CardId, String),
    Create {
        template: String,
        title: String,
        column: String,
    },
    Edit(CardId),
    LoadBoard(String),
    /// The card and the index into its `notes`.
    Resume(CardId, usize),
    /// Resumes the dead session of the card's note at the target.
    ResumeIn(CardId, usize, Target),
    Trash(CardId),
    LoadTrash,
    Restore(CardId, String),
    Columns(ColumnOp),
    Quit,
}

impl App {
    pub fn new(board: Board, keys: KeyMap, now: Stamp, home: PathBuf) -> App {
        App {
            mode: Mode::Board,
            sel: initial_selection(&board),
            board,
            keys,
            status: None,
            now,
            warnings: Vec::new(),
            home,
            templates: crate::core::template::builtins()
                .into_iter()
                .map(|t| (t.name, t.key))
                .collect(),
            boards: Vec::new(),
            trash: Vec::new(),
            hint_line: true,
        }
    }

    pub fn config_error(text: String, now: Stamp) -> App {
        let defaults = crate::core::board_file::parse("", None);
        let board = Board {
            name: String::new(),
            path: Default::default(),
            meta: BoardMeta {
                letter: defaults.letter,
                columns: defaults.columns,
                next: 1,
            },
            cards: Vec::new(),
            warnings: Vec::new(),
        };
        App {
            mode: Mode::ConfigError(text),
            ..App::new(board, KeyMap::defaults(), now, PathBuf::new())
        }
    }

    pub fn selected_card(&self) -> Option<&Card> {
        self.board
            .cards
            .iter()
            .find(|c| Some(c.id) == self.sel.card)
    }

    /// The card the column menu is for.
    pub fn menu_card(&self, purpose: &MenuPurpose) -> Option<&Card> {
        match purpose {
            MenuPurpose::Restore(id) => self.trash.iter().find(|c| c.id == *id),
            MenuPurpose::Stray(id) => self.board.card(*id),
        }
    }
}

/// One column menu per stray card of `board`, in card number order, each over the next one,
/// the last over the board; the board itself when there is none.
pub fn stray_menus(board: &Board) -> Mode {
    board
        .strays()
        .iter()
        .rev()
        .fold(Mode::Board, |back, card| Mode::ColumnMenu {
            purpose: MenuPurpose::Stray(card.id),
            sel: 0,
            back: Box::new(back),
        })
}

/// The open card of newest activity and its column, else column 0.
pub fn initial_selection(board: &Board) -> Selection {
    let newest = board
        .open_cards()
        .into_iter()
        .max_by_key(|c| (c.activity().map(|s| s.timestamp()), c.id.number));
    let Some(card) = newest else {
        return Selection {
            column: 0,
            card: board.cards_in(0).first().map(|c| c.id),
        };
    };
    let column = (0..board.meta.columns.len())
        .find(|&i| board.cards_in(i).iter().any(|c| c.id == card.id))
        .unwrap_or(0);
    Selection {
        column,
        card: Some(card.id),
    }
}

/// The neighbouring column of the card's.
pub fn move_target(board: &Board, card: &Card, right: bool) -> Option<String> {
    let cols = &board.meta.columns;
    let i = cols.iter().position(|c| *c == card.column)?;
    let j = if right { i + 1 } else { i.checked_sub(1)? };
    cols.get(j).cloned()
}

/// The index among the board's columns of the card's column, matched as `move` matches it.
pub fn column_index(board: &Board, card: &Card) -> Option<usize> {
    let name = board.column(&card.column).ok()?;
    board.meta.columns.iter().position(|c| c == name)
}

/// The column at `column`, or the first one.
pub fn create_column(board: &Board, column: usize) -> String {
    let cols = &board.meta.columns;
    cols.get(column)
        .or(cols.first())
        .cloned()
        .unwrap_or_default()
}

/// Replaces the board, keeping the selected card wherever it now is; a vanished card gives
/// the card at its old row in the same column, clamped.
fn reload(app: &mut App, board: Board) {
    let sel = &app.sel;
    let row = app
        .board
        .cards_in(sel.column)
        .iter()
        .position(|c| Some(c.id) == sel.card)
        .unwrap_or(0);
    let columns = board.meta.columns.len();
    let kept = sel
        .card
        .and_then(|id| (0..columns).find(|&i| board.cards_in(i).iter().any(|c| c.id == id)));
    app.sel = match kept {
        Some(column) => Selection {
            column,
            card: sel.card,
        },
        None => {
            let column = sel.column.min(columns.saturating_sub(1));
            let cards = board.cards_in(column);
            Selection {
                column,
                card: cards
                    .get(row.min(cards.len().saturating_sub(1)))
                    .map(|c| c.id),
            }
        }
    };
    app.board = board;
}

pub fn update(app: &mut App, input: Input) -> Vec<Effect> {
    // Nothing but Quit leaves ConfigError, so no effect can name a folder.
    if let Mode::ConfigError(_) = app.mode {
        return match input {
            Input::Key(e) if e.kind != KeyEventKind::Release => vec![Effect::Quit],
            _ => Vec::new(),
        };
    }
    let event = match input {
        Input::Key(event) => event,
        Input::Done(Outcome::Failed(text)) => {
            app.status = Some(text);
            return Vec::new();
        }
        Input::Tick(now) => {
            app.now = now;
            return Vec::new();
        }
        Input::Reloaded(board) if board.name == app.board.name => {
            reload(app, board);
            // A Detail, shown or behind Help, the delete confirmation or the resume menu, keeps
            // its note clamped, or leaves when its card is gone; so do those over the board.
            let detail = match &mut app.mode {
                Mode::Help { back }
                | Mode::DeleteConfirm { back, .. }
                | Mode::ResumeMenu { back, .. } => &mut **back,
                m => m,
            };
            if let Mode::Detail { card, note, .. } = detail {
                match app.board.card(*card) {
                    Some(c) => *note = (*note).min(c.notes.len().saturating_sub(1)),
                    None => app.mode = Mode::Board,
                }
            }
            if let Mode::DeleteConfirm { card, .. } | Mode::ResumeMenu { card, .. } = app.mode
                && app.board.card(card).is_none()
            {
                app.mode = Mode::Board;
            }
            // The editor, shown or behind Help, keeps its row clamped.
            let last = app.board.meta.columns.len() - 1;
            let editor = match &mut app.mode {
                Mode::Help { back } => &mut **back,
                m => m,
            };
            if let Mode::Columns { sel } | Mode::ColumnName { sel, .. } = editor {
                *sel = (*sel).min(last);
            }
            return Vec::new();
        }
        Input::TrashLoaded(cards) => {
            app.trash = cards;
            if let Mode::Trash { sel } = &mut app.mode {
                *sel = (*sel).min(app.trash.len().saturating_sub(1));
            }
            return Vec::new();
        }
        // Another board, after `LoadBoard`: the start selection.
        Input::Reloaded(board) => {
            app.sel = initial_selection(&board);
            app.board = board;
            app.mode = Mode::Board;
            return Vec::new();
        }
        // Selects the card and focuses its column; the mode stays.
        Input::Done(
            Outcome::Moved(id) | Outcome::Created(id) | Outcome::Edited(id) | Outcome::Restored(id),
        ) => {
            if let Some(column) = (0..app.board.meta.columns.len())
                .find(|&i| app.board.cards_in(i).iter().any(|c| c.id == id))
            {
                app.sel = Selection {
                    column,
                    card: Some(id),
                };
            }
            return Vec::new();
        }
        // The editor selects the column the change named; a removal keeps the row.
        Input::Done(Outcome::Columns(op)) => {
            let name = match &op {
                ColumnOp::Add { name, .. } | ColumnOp::Move { name, .. } => Some(name),
                ColumnOp::Rename { to, .. } => Some(to),
                ColumnOp::Remove { .. } => None,
            };
            let cols = &app.board.meta.columns;
            let found = name
                .and_then(|n| app.board.column(n.trim()).ok())
                .and_then(|n| cols.iter().position(|c| c == n));
            if let (Mode::Columns { sel }, Some(i)) = (&mut app.mode, found) {
                *sel = i;
            }
            return Vec::new();
        }
        Input::Done(Outcome::Jumped) => return vec![Effect::Quit],
        // Over the mode the resume started from.
        Input::Done(Outcome::Dead(card, note)) => {
            app.status = None;
            app.mode = Mode::ResumeMenu {
                card,
                note,
                sel: None,
                back: Box::new(app.mode.clone()),
            };
            return Vec::new();
        }
        Input::Done(
            outcome @ (Outcome::NotJumped(..)
            | Outcome::FocusFailed(..)
            | Outcome::NoSession(_)
            | Outcome::ResumeOff(..)
            | Outcome::FolderGone(_)),
        ) => {
            app.status = None;
            if let Some(text) = resume_message(&outcome) {
                app.mode = Mode::Message {
                    text,
                    back: Box::new(app.mode.clone()),
                };
            }
            return Vec::new();
        }
    };
    app.status = None;
    if let Mode::Help { back } | Mode::Message { back, .. } = &mut app.mode {
        if event.kind != KeyEventKind::Release {
            app.mode = std::mem::replace(&mut **back, Mode::Board);
        }
        return Vec::new();
    }
    let press = key_press(&event);
    let action = press
        .zip(context(&app.mode))
        .and_then(|(p, ctx)| app.keys.action(ctx, &p));
    match (&app.mode, action) {
        (Mode::Board, Some(Action::Quit)) => vec![Effect::Quit],
        (Mode::Board, Some(Action::New)) => {
            app.mode = Mode::TemplatePick { sel: 0 };
            Vec::new()
        }
        // Action keys first, then a template hotkey.
        (&Mode::TemplatePick { sel }, a) => {
            let hotkey = match press {
                Some(KeyPress {
                    key: Key::Char(c),
                    ctrl: false,
                    alt: false,
                    ..
                }) if a.is_none() => app.templates.iter().position(|t| t.1 == Some(c)),
                _ => None,
            };
            let chosen = if a == Some(Action::Confirm) {
                Some(sel)
            } else {
                hotkey
            };
            let last = app.templates.len().saturating_sub(1);
            app.mode = match (a, chosen.and_then(|i| app.templates.get(i))) {
                (_, Some((name, _))) => Mode::TitleInput {
                    template: name.clone(),
                    buf: String::new(),
                },
                (Some(Action::Up), _) => Mode::TemplatePick {
                    sel: sel.saturating_sub(1),
                },
                (Some(Action::Down), _) => Mode::TemplatePick {
                    sel: (sel + 1).min(last),
                },
                (Some(Action::Cancel), _) => Mode::Board,
                _ => Mode::TemplatePick { sel },
            };
            Vec::new()
        }
        (Mode::Board, Some(Action::SwitchBoard)) => {
            let sel = app.boards.iter().position(|b| b.0 == app.board.name);
            app.mode = Mode::BoardPick {
                sel: sel.unwrap_or(0),
            };
            Vec::new()
        }
        (&Mode::BoardPick { sel }, a) => {
            let last = app.boards.len().saturating_sub(1);
            let mut effects = Vec::new();
            app.mode = match a {
                Some(Action::Up) => Mode::BoardPick {
                    sel: sel.saturating_sub(1),
                },
                Some(Action::Down) => Mode::BoardPick {
                    sel: (sel + 1).min(last),
                },
                Some(Action::Confirm) => {
                    effects.extend(app.boards.get(sel).map(|b| Effect::LoadBoard(b.0.clone())));
                    Mode::Board
                }
                Some(Action::Cancel) => Mode::Board,
                _ => Mode::BoardPick { sel },
            };
            effects
        }
        // A text field: only `confirm` and `cancel` are actions there.
        (Mode::TitleInput { template, buf }, a) => match a {
            Some(Action::Confirm) if !buf.trim().is_empty() => {
                let effect = Effect::Create {
                    template: template.clone(),
                    title: buf.trim().to_string(),
                    column: create_column(&app.board, app.sel.column),
                };
                app.mode = Mode::Board;
                vec![effect]
            }
            Some(Action::Cancel) => {
                app.mode = Mode::Board;
                Vec::new()
            }
            _ => {
                if let (None, Mode::TitleInput { buf, .. }) = (a, &mut app.mode) {
                    type_into(buf, press);
                }
                Vec::new()
            }
        },
        (Mode::Board, Some(Action::Columns)) => {
            let last = app.board.meta.columns.len() - 1;
            app.mode = Mode::Columns {
                sel: app.sel.column.min(last),
            };
            Vec::new()
        }
        (Mode::Columns { .. }, Some(a @ (Action::Up | Action::Down))) => {
            let last = app.board.meta.columns.len() - 1;
            if let Mode::Columns { sel } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        // The store checks every change and refuses with the status line.
        (
            &Mode::Columns { sel },
            Some(a @ (Action::ColumnUp | Action::ColumnDown | Action::Delete)),
        ) => {
            let name = app.board.meta.columns[sel].clone();
            let op = match a {
                Action::Delete => ColumnOp::Remove { name },
                _ => ColumnOp::Move {
                    name,
                    up: a == Action::ColumnUp,
                },
            };
            vec![Effect::Columns(op)]
        }
        (&Mode::Columns { sel }, Some(a @ (Action::Add | Action::Edit))) => {
            app.mode = Mode::ColumnName {
                sel,
                rename: a == Action::Edit,
                buf: String::new(),
            };
            Vec::new()
        }
        (Mode::Columns { .. }, Some(Action::Quit)) => {
            app.mode = Mode::Board;
            Vec::new()
        }
        // A text field, as the title; the store checks the name.
        (
            &Mode::ColumnName {
                sel,
                rename,
                ref buf,
            },
            a,
        ) => {
            let effects = match a {
                Some(Action::Confirm) => {
                    let (name, new) = (app.board.meta.columns[sel].clone(), buf.clone());
                    vec![Effect::Columns(match rename {
                        true => ColumnOp::Rename {
                            from: name,
                            to: new,
                        },
                        false => ColumnOp::Add {
                            after: name,
                            name: new,
                        },
                    })]
                }
                Some(_) => Vec::new(),
                None => {
                    if let Mode::ColumnName { buf, .. } = &mut app.mode {
                        type_into(buf, press);
                    }
                    return Vec::new();
                }
            };
            app.mode = Mode::Columns { sel };
            effects
        }
        (Mode::Board, Some(Action::Open)) => {
            if let Some(card) = app.selected_card() {
                let note = card.notes.len().saturating_sub(1);
                app.mode = Mode::Detail {
                    card: card.id,
                    note,
                    scroll: 0,
                };
            }
            Vec::new()
        }
        // Same row in the target column, clamped to its last card; nothing wraps.
        (Mode::Board, Some(a @ (Action::Up | Action::Down | Action::Left | Action::Right))) => {
            let (b, col) = (&app.board, app.sel.column);
            let row = b
                .cards_in(col)
                .iter()
                .position(|c| Some(c.id) == app.sel.card)
                .unwrap_or(0);
            let (column, row) = match a {
                Action::Up => (col, row.saturating_sub(1)),
                Action::Down => (col, row + 1),
                Action::Left => (col.saturating_sub(1), row),
                _ => ((col + 1).min(b.meta.columns.len() - 1), row),
            };
            let cards = b.cards_in(column);
            let card = cards.get(row.min(cards.len().saturating_sub(1)));
            app.sel = Selection {
                column,
                card: card.map(|c| c.id),
            };
            Vec::new()
        }
        (Mode::Board, Some(a @ (Action::MoveLeft | Action::MoveRight))) => app
            .selected_card()
            .and_then(|c| {
                Some(Effect::Move(
                    c.id,
                    move_target(&app.board, c, a == Action::MoveRight)?,
                ))
            })
            .into_iter()
            .collect(),
        (Mode::Detail { .. }, Some(a @ (Action::Up | Action::Down))) => {
            if let Mode::Detail { card, note, .. } = &mut app.mode {
                let last = app
                    .board
                    .card(*card)
                    .map_or(0, |c| c.notes.len().saturating_sub(1));
                *note = match a {
                    Action::Up => (*note + 1).min(last),
                    _ => note.saturating_sub(1),
                };
            }
            Vec::new()
        }
        (Mode::Detail { .. }, Some(a @ (Action::ScrollDown | Action::ScrollUp))) => {
            if let Mode::Detail { card, scroll, .. } = &mut app.mode {
                let lines = app
                    .board
                    .card(*card)
                    .map_or(0, |c| body_lines(&c.body).len());
                let last = u16::try_from(lines.saturating_sub(1)).unwrap_or(u16::MAX);
                *scroll = match a {
                    Action::ScrollDown => scroll.saturating_add(SCROLL_STEP).min(last),
                    _ => scroll.saturating_sub(SCROLL_STEP),
                };
            }
            Vec::new()
        }
        (Mode::Detail { .. }, Some(Action::Quit)) => {
            app.mode = Mode::Board;
            Vec::new()
        }
        // Board targets the jump note, Detail the note shown; no card, no resume.
        (Mode::Board | Mode::Detail { .. }, Some(Action::Resume)) => {
            let target = match &app.mode {
                &Mode::Detail { card, note, .. } => app
                    .board
                    .card(card)
                    .map(|c| (card, (note < c.notes.len()).then_some(note))),
                _ => app.selected_card().map(|c| (c.id, c.jump_note())),
            };
            match target {
                Some((card, Some(note))) => {
                    app.status = Some("jumping...".into());
                    vec![Effect::Resume(card, note)]
                }
                Some((_, None)) => {
                    app.mode = Mode::Message {
                        text: "no note yet".into(),
                        back: Box::new(app.mode.clone()),
                    };
                    Vec::new()
                }
                None => Vec::new(),
            }
        }
        (Mode::Board, Some(Action::Edit)) => app.sel.card.map(Effect::Edit).into_iter().collect(),
        (Mode::Detail { card, .. }, Some(Action::Edit)) => vec![Effect::Edit(*card)],
        (Mode::Board | Mode::Detail { .. }, Some(Action::Delete)) => {
            let card = match app.mode {
                Mode::Detail { card, .. } => Some(card),
                _ => app.sel.card,
            };
            if let Some(card) = card {
                app.mode = Mode::DeleteConfirm {
                    card,
                    back: Box::new(app.mode.clone()),
                };
            }
            Vec::new()
        }
        // Only `confirm` and `cancel` act here.
        (Mode::DeleteConfirm { card, back }, Some(a @ (Action::Confirm | Action::Cancel))) => {
            let effects = match a {
                Action::Confirm => vec![Effect::Trash(*card)],
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        (Mode::Board, Some(Action::Trash)) => {
            app.mode = Mode::Trash { sel: 0 };
            vec![Effect::LoadTrash]
        }
        (Mode::Trash { .. }, Some(a @ (Action::Up | Action::Down))) => {
            let last = app.trash.len().saturating_sub(1);
            if let Mode::Trash { sel } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        // The menu starts on the card's column when the board has it, else on the first.
        (&Mode::Trash { sel }, Some(Action::Confirm)) => {
            if let Some(card) = app.trash.get(sel) {
                app.mode = Mode::ColumnMenu {
                    purpose: MenuPurpose::Restore(card.id),
                    sel: column_index(&app.board, card).unwrap_or(0),
                    back: Box::new(app.mode.clone()),
                };
            }
            Vec::new()
        }
        (Mode::Trash { .. }, Some(Action::Quit)) => {
            app.mode = Mode::Board;
            Vec::new()
        }
        (Mode::ColumnMenu { .. }, Some(a @ (Action::Up | Action::Down))) => {
            let last = app.board.meta.columns.len().saturating_sub(1);
            if let Mode::ColumnMenu { sel, .. } = &mut app.mode {
                *sel = match a {
                    Action::Up => sel.saturating_sub(1),
                    _ => (*sel + 1).min(last),
                };
            }
            Vec::new()
        }
        (Mode::ColumnMenu { purpose, sel, back }, Some(a @ (Action::Confirm | Action::Cancel))) => {
            let column = app.board.meta.columns.get(*sel).cloned();
            let effects = match (a, purpose, column) {
                (Action::Confirm, MenuPurpose::Restore(id), Some(c)) => {
                    vec![Effect::Restore(*id, c)]
                }
                (Action::Confirm, MenuPurpose::Stray(id), Some(c)) => vec![Effect::Move(*id, c)],
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        // The first up or down selects a row; confirm acts only on a selected one.
        (Mode::ResumeMenu { .. }, Some(a @ (Action::Up | Action::Down))) => {
            if let Mode::ResumeMenu { sel, .. } = &mut app.mode {
                *sel = Some(match (a, *sel) {
                    (_, None) => 0,
                    (Action::Up, Some(i)) => i.saturating_sub(1),
                    (_, Some(i)) => (i + 1).min(RESUME_MENU.len() - 1),
                });
            }
            Vec::new()
        }
        (
            Mode::ResumeMenu {
                card,
                note,
                sel,
                back,
            },
            Some(a @ (Action::Confirm | Action::Cancel)),
        ) => {
            let effects = match (a, sel) {
                (Action::Confirm, None) => return Vec::new(),
                (Action::Confirm, Some(i)) => {
                    app.status = Some("resuming...".into());
                    vec![Effect::ResumeIn(*card, *note, RESUME_MENU[*i].0)]
                }
                _ => Vec::new(),
            };
            app.mode = (**back).clone();
            effects
        }
        // Only a view's keys include help.
        (_, Some(Action::Help)) => {
            app.mode = Mode::Help {
                back: Box::new(app.mode.clone()),
            };
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// The Message of a resume that neither jumped nor reached the menu, one item per line;
/// `None` for any other outcome.
pub fn resume_message(outcome: &Outcome) -> Option<String> {
    let (first, cwd) = match outcome {
        Outcome::NotJumped(status, cwd) => {
            let first = match status {
                PaneStatus::Closed => "pane closed".to_string(),
                PaneStatus::OutsideHerdr => "not in herdr".into(),
                PaneStatus::NoPane => "no pane recorded".into(),
                PaneStatus::NotResponding => "herdr not responding".into(),
                PaneStatus::HerdrError(m) => format!("herdr: {m}"),
                PaneStatus::Live(_) | PaneStatus::Moved(_) => return None,
            };
            (first, cwd)
        }
        Outcome::FocusFailed(pane, cwd) => (format!("focus failed: {pane}"), cwd),
        Outcome::NoSession(cwd) => ("no session to resume".into(), cwd),
        Outcome::ResumeOff(_, cwd) => ("session not running".into(), cwd),
        Outcome::FolderGone(cwd) => return Some(format!("folder {} is gone", cwd.display())),
        _ => return None,
    };
    let mut lines = vec![first];
    lines.extend(cwd.iter().map(|p| p.display().to_string()));
    if let Outcome::ResumeOff(config, _) = outcome {
        lines.push("to resume it, set claude_resume = true at the top of".into());
        lines.push(config.display().to_string());
    }
    Some(lines.join("\n"))
}

/// A text field's typing: a character or space without ctrl or alt, or backspace.
fn type_into(buf: &mut String, press: Option<KeyPress>) {
    match press.map(|p| (p.key, p.ctrl || p.alt)) {
        Some((Key::Backspace, _)) => {
            buf.pop();
        }
        Some((Key::Char(c), false)) => buf.push(c),
        Some((Key::Space, false)) => buf.push(' '),
        _ => {}
    }
}

/// The one crossterm conversion point; release events give `None`.
pub fn key_press(event: &KeyEvent) -> Option<KeyPress> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    let key = match event.code {
        KeyCode::Char(' ') => Key::Space,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::F(n @ 1..=12) => Key::F(n),
        _ => return None,
    };
    let m = event.modifiers;
    Some(KeyPress {
        key,
        ctrl: m.contains(KeyModifiers::CONTROL),
        alt: m.contains(KeyModifiers::ALT),
        // crossterm reports Shift+Tab as BackTab with SHIFT set; the SHIFT is part of the key.
        shift: m.contains(KeyModifiers::SHIFT) && key != Key::BackTab,
    })
}

/// Help, Message and ConfigError take any key, so they have no context. The delete
/// confirmation and the resume menu use the picker's keys.
pub fn context(mode: &Mode) -> Option<KeyContext> {
    match mode {
        Mode::Board => Some(KeyContext::Board),
        Mode::Detail { .. } => Some(KeyContext::Detail),
        Mode::TemplatePick { .. }
        | Mode::BoardPick { .. }
        | Mode::DeleteConfirm { .. }
        | Mode::ColumnMenu { .. }
        | Mode::ResumeMenu { .. } => Some(KeyContext::Picker),
        Mode::TitleInput { .. } | Mode::ColumnName { .. } => Some(KeyContext::TitleInput),
        Mode::Trash { .. } => Some(KeyContext::Trash),
        Mode::Columns { .. } => Some(KeyContext::Columns),
        Mode::Message { .. } | Mode::Help { .. } | Mode::ConfigError(_) => None,
    }
}
