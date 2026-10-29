//! Board loading.

use std::cmp::Reverse;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::core::board_file;
use crate::core::card_file;
use crate::core::env::Env;
use crate::core::error::{Error, Result};
use crate::core::model::{Board, BoardMeta, Card, CardId};

/// The folder inside a board folder that holds its trashed cards.
pub const TRASH_DIR: &str = "trash";

/// The cards of letter `letter` in folder `dir`, by file name; a missing folder has none.
fn read_cards(
    name: &str,
    dir: &Path,
    letter: char,
    default_column: &str,
    env: &Env,
    warnings: &mut Vec<String>,
) -> Result<Vec<Card>> {
    let mut names = match fs::read_dir(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(Error::Io(format!("board {name}: {e}"))),
        Ok(rd) => rd
            .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| Error::Io(format!("board {name}: {e}")))?,
    };
    names.sort();
    let mut cards = Vec::new();
    for file in names {
        let p = dir.join(&file);
        let Some(id) = CardId::from_file_name(&file).filter(|_| p.is_file()) else {
            continue;
        };
        if id.letter != letter {
            warnings.push(format!(
                "{file}: letter {} is not this board's {letter}, ignored",
                id.letter
            ));
            continue;
        }
        let bytes = match fs::read(&p) {
            Ok(b) => b,
            Err(e) => {
                warnings.push(format!("{file}: {e}"));
                continue;
            }
        };
        let mut parsed = card_file::parse(id, &p, &bytes, default_column, &env.tz);
        parsed.card.mtime = fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| jiff::Timestamp::try_from(t).ok())
            .map(|t| t.to_zoned(env.tz.clone()));
        warnings.extend(parsed.warnings);
        cards.push(parsed.card);
    }
    Ok(cards)
}

/// Reads the board folder `path`; creates and locks nothing.
pub fn load(name: &str, path: &Path, env: &Env) -> Result<Board> {
    let mut warnings = Vec::new();
    let md = match fs::read(path.join("board.md")) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            warnings.push(format!("board.md: {e}"));
            None
        }
        r => r.ok(),
    };
    let bf = board_file::parse(name, md.as_deref());
    warnings.extend(bf.warnings);
    let mut cards = read_cards(name, path, bf.letter, &bf.columns[0], env, &mut warnings)?;
    // Sorted by number so extra columns follow first appearance by card number.
    cards.sort_by_key(|c| c.id);
    for c in &mut cards {
        let lower = c.column.to_lowercase();
        match bf.columns.iter().find(|k| k.to_lowercase() == lower) {
            Some(k) => c.column = k.clone(),
            None => warnings.push(format!("{}: unknown column '{}'", c.id, c.column)),
        }
    }
    let highest = cards.iter().map(|c| c.id.number).max().unwrap_or(0);
    Ok(Board {
        name: name.to_string(),
        path: path.to_path_buf(),
        meta: BoardMeta {
            letter: bf.letter,
            columns: bf.columns,
            next: bf.next.unwrap_or(1).max(highest.saturating_add(1)),
        },
        cards,
        warnings,
    })
}

/// The cards in `board`'s trash folder, newest trashed first: trashing rewrites the file, so its
/// mtime is the trash time. Their warnings are dropped, as the trash is not on the board.
pub fn load_trash(board: &Board, env: &Env) -> Result<Vec<Card>> {
    let dir = board.path.join(TRASH_DIR);
    let (letter, column) = (board.meta.letter, &board.meta.columns[0]);
    let mut cards = read_cards(&board.name, &dir, letter, column, env, &mut Vec::new())?;
    cards.sort_by_key(|c| Reverse((c.mtime.as_ref().map(|s| s.timestamp()), c.id.number)));
    Ok(cards)
}

/// The letter of board `name` at `path` and the warnings, reading only `board.md`.
pub fn board_letter(name: &str, path: &Path) -> (char, Vec<String>) {
    // An unreadable board.md reads as absent here; `load` warns about it if the board is chosen.
    let bf = board_file::parse(name, fs::read(path.join("board.md")).ok().as_deref());
    (bf.letter, bf.warnings)
}

/// Loads the first board whose letter is `id.letter`; none is `<ID> not found`.
pub fn find_board(boards: &[(String, PathBuf)], id: CardId, env: &Env) -> Result<Board> {
    let mut hits = boards
        .iter()
        .filter(|(n, p)| board_letter(n, p).0 == id.letter);
    let (name, path) = hits
        .next()
        .ok_or_else(|| Error::NotFound(format!("{id} not found")))?;
    let mut b = load(name, path, env)?;
    for (other, _) in hits {
        b.warnings.push(format!(
            "boards {name} and {other} share letter {}; using {name}",
            id.letter
        ));
    }
    Ok(b)
}

/// Loads the first board whose letter is `id.letter` and checks it holds `id`.
pub fn find_card(boards: &[(String, PathBuf)], id: CardId, env: &Env) -> Result<Board> {
    let b = find_board(boards, id, env)?;
    if b.card(id).is_none() {
        return Err(Error::NotFound(format!("{id} not found")));
    }
    Ok(b)
}

/// A board column; `unknown` marks an extra column holding unmatched cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub unknown: bool,
}

impl Board {
    /// Configured column names, then the unmatched ones in card number order.
    fn names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.meta.columns.iter().map(String::as_str).collect();
        for c in &self.cards {
            if !v.contains(&c.column.as_str()) {
                v.push(&c.column);
            }
        }
        v
    }

    pub fn column_list(&self) -> Vec<Column> {
        let n = self.meta.columns.len();
        self.names()
            .into_iter()
            .enumerate()
            .map(|(i, name)| Column {
                name: if i < n {
                    name.to_string()
                } else {
                    format!("{name} (unknown)")
                },
                unknown: i >= n,
            })
            .collect()
    }

    /// The cards of column `column_index`, newest activity first, ties to the higher number.
    pub fn cards_in(&self, column_index: usize) -> Vec<&Card> {
        let name = self.names()[column_index];
        let mut v: Vec<&Card> = self.cards.iter().filter(|c| c.column == name).collect();
        v.sort_by_key(|c| Reverse((c.activity().map(|s| s.timestamp()), c.id.number)));
        v
    }

    /// Not in the last configured column; extra columns are open.
    pub fn is_open(&self, card: &Card) -> bool {
        self.meta.columns.last() != Some(&card.column)
    }

    pub fn open_cards(&self) -> Vec<&Card> {
        self.cards.iter().filter(|c| self.is_open(c)).collect()
    }

    pub fn card(&self, id: CardId) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    /// The configured column matching `name` ignoring case; extra columns never match.
    pub fn column(&self, name: &str) -> Result<&str> {
        let lower = name.to_lowercase();
        self.meta
            .columns
            .iter()
            .find(|c| c.to_lowercase() == lower)
            .map(String::as_str)
            .ok_or_else(|| {
                Error::NotFound(format!(
                    "unknown column '{name}' on {} ({})",
                    self.name,
                    self.meta.columns.join(", ")
                ))
            })
    }
}
