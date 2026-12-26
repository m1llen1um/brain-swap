//! `board.md`: reader, writers and the column rules.

use crate::core::error::{Error, Result};
use crate::core::frontmatter::{FmRead, read};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardFile {
    pub letter: char,
    pub columns: Vec<String>,
    pub next: Option<u32>,
    pub writable: bool,
    pub warnings: Vec<String>,
}

const DEFAULT_COLUMNS: [&str; 3] = ["Todo", "Doing", "Done"];

pub fn parse(board_name: &str, bytes: Option<&[u8]>) -> BoardFile {
    let derived = board_name
        .chars()
        .next()
        .unwrap_or('A')
        .to_ascii_uppercase();
    let mut b = BoardFile {
        letter: derived,
        columns: DEFAULT_COLUMNS.map(String::from).to_vec(),
        next: None,
        writable: true,
        warnings: Vec::new(),
    };
    let text = String::from_utf8_lossy(bytes.unwrap_or_default());
    let fm = match read(&text) {
        FmRead::None => return b,
        FmRead::Invalid { line, problem } => {
            b.writable = false;
            b.warnings.push(format!("board.md:{line}: {problem}"));
            return b;
        }
        FmRead::Valid(fm) => fm,
    };
    if let Some(v) = fm.get("letter").map(str::trim) {
        match v
            .chars()
            .map(|c| c.to_ascii_uppercase())
            .collect::<Vec<_>>()[..]
        {
            [c @ 'A'..='Z'] => b.letter = c,
            _ => b
                .warnings
                .push(format!("board.md: invalid letter '{v}', using {derived}")),
        }
    }
    if let Some(v) = fm.get("columns") {
        b.columns.clear();
        for c in v.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            if b.columns
                .iter()
                .any(|d| d.to_lowercase() == c.to_lowercase())
            {
                b.warnings
                    .push(format!("board.md: duplicate column '{c}' dropped"));
            } else {
                b.columns.push(c.to_string());
            }
        }
        if b.columns.is_empty() {
            b.columns = DEFAULT_COLUMNS.map(String::from).to_vec();
            b.warnings
                .push("board.md: no columns, using Todo, Doing, Done".to_string());
        }
    }
    if let Some(v) = fm.get("next").map(str::trim) {
        b.next = v.parse().ok().filter(|n| *n > 0);
        if b.next.is_none() {
            b.warnings.push(format!("board.md: invalid next '{v}'"));
        }
    }
    b
}

/// `existing` with `next: <n>`: created, prepended or spliced.
pub fn set_next(existing: Option<&[u8]>, n: u32) -> Result<Vec<u8>> {
    set(existing, "next", &n.to_string())
}

/// `existing` with `columns:` listing `columns`: created, prepended or spliced.
pub fn set_columns(existing: Option<&[u8]>, columns: &[String]) -> Result<Vec<u8>> {
    set(existing, "columns", &columns.join(", "))
}

fn set(existing: Option<&[u8]>, key: &str, value: &str) -> Result<Vec<u8>> {
    match existing {
        None => Ok(format!("---\n{key}: {value}\n---\n").into_bytes()),
        Some(b) => crate::core::frontmatter::set(b, key, value),
    }
}

/// A change to a board's columns; columns are named as `move` names them, ignoring case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnOp {
    /// A new middle column `name` right after `after`.
    Add {
        after: String,
        name: String,
    },
    /// Middle column `name` one place up (towards the first column) or down.
    Move {
        name: String,
        up: bool,
    },
    Rename {
        from: String,
        to: String,
    },
    Remove {
        name: String,
    },
}

/// `columns` after `op`, or why not: the first and last columns stay in place, at least 3
/// remain, and a name is trimmed, not empty, without a comma and unique ignoring case.
/// Whether a removed column has cards is the caller's check.
pub fn apply(columns: &[String], op: &ColumnOp) -> Result<Vec<String>> {
    let refuse = |why: &str| Error::InvalidInput(why.to_string());
    let find = |name: &str| {
        let lower = name.to_lowercase();
        columns
            .iter()
            .position(|c| c.to_lowercase() == lower)
            .ok_or_else(|| Error::NotFound(format!("unknown column '{name}'")))
    };
    // A new or renamed name; `own` is the renamed column, which may change its case.
    let check = |name: &str, own: Option<usize>| {
        let name = name.trim();
        if name.is_empty() {
            return Err(refuse("column name is empty"));
        }
        if name.contains(',') {
            return Err(refuse("column name has a comma"));
        }
        let lower = name.to_lowercase();
        match columns
            .iter()
            .enumerate()
            .find(|&(i, c)| Some(i) != own && c.to_lowercase() == lower)
        {
            Some((_, c)) => Err(refuse(&format!("column {c} already exists"))),
            None => Ok(name.to_string()),
        }
    };
    let last = columns.len().saturating_sub(1);
    let middle = |i: usize| 0 < i && i < last;
    let mut out = columns.to_vec();
    match op {
        ColumnOp::Add { after, name } => {
            let i = find(after)?;
            if i == last {
                return Err(refuse("the first and last columns stay in place"));
            }
            out.insert(i + 1, check(name, None)?);
        }
        ColumnOp::Move { name, up } => {
            let i = find(name)?;
            let j = if *up { i.saturating_sub(1) } else { i + 1 };
            if !middle(i) || !middle(j) {
                return Err(refuse("the first and last columns stay in place"));
            }
            out.swap(i, j);
        }
        ColumnOp::Rename { from, to } => {
            let i = find(from)?;
            out[i] = check(to, Some(i))?;
        }
        ColumnOp::Remove { name } => {
            let i = find(name)?;
            if !middle(i) {
                return Err(refuse("the first and last columns cannot be removed"));
            }
            if columns.len() <= 3 {
                return Err(refuse("a board keeps at least 3 columns"));
            }
            out.remove(i);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> BoardFile {
        i3(parse("work", Some(text.as_bytes())))
    }

    /// Asserts that columns are non-empty and unique ignoring case.
    fn i3(b: BoardFile) -> BoardFile {
        assert!(!b.columns.is_empty());
        for (i, c) in b.columns.iter().enumerate() {
            assert!(
                !b.columns[..i]
                    .iter()
                    .any(|d| d.to_lowercase() == c.to_lowercase())
            );
        }
        b
    }

    fn defaults(b: &BoardFile) {
        assert_eq!(b.letter, 'W');
        assert_eq!(b.columns, ["Todo", "Doing", "Done"]);
        assert_eq!(b.next, None);
    }

    #[test]
    fn missing_board_md_gives_defaults() {
        let b = i3(parse("work", None));
        defaults(&b);
        assert!(b.writable);
        assert!(b.warnings.is_empty());
    }

    #[test]
    fn reads_letter_columns_next() {
        let b = p("---\nletter: W\ncolumns: Todo, Doing, Done\nnext: 13\n---\n");
        assert_eq!(b.letter, 'W');
        assert_eq!(b.columns, ["Todo", "Doing", "Done"]);
        assert_eq!(b.next, Some(13));
        assert!(b.warnings.is_empty());
    }

    #[test]
    fn ts4_3_lower_case_letter_is_upper_cased() {
        let b = p("---\nletter: w\n---\n");
        assert_eq!(b.letter, 'W');
        assert!(b.warnings.is_empty());
    }

    #[test]
    fn ts4_3_invalid_letter_warns_and_derives() {
        for v in ["7", "WX"] {
            let b = p(&format!("---\nletter: {v}\n---\n"));
            assert_eq!(b.letter, 'W');
            assert_eq!(
                b.warnings,
                [format!("board.md: invalid letter '{v}', using W")]
            );
        }
    }

    #[test]
    fn ts4_3_columns_are_a_trimmed_comma_list() {
        let b = p("---\ncolumns: Backlog ,Doing,  Review, Done\n---\n");
        assert_eq!(b.columns, ["Backlog", "Doing", "Review", "Done"]);
    }

    #[test]
    fn duplicate_columns_dropped_with_warning() {
        let b = p("---\ncolumns: Todo, todo, Done\n---\n");
        assert_eq!(b.columns, ["Todo", "Done"]);
        assert_eq!(b.warnings, ["board.md: duplicate column 'todo' dropped"]);
        let b = p("---\ncolumns: Ärger, ärger, Done\n---\n");
        assert_eq!(b.columns, ["Ärger", "Done"]);
        assert_eq!(b.warnings, ["board.md: duplicate column 'ärger' dropped"]);
    }

    #[test]
    fn empty_columns_give_defaults() {
        let b = p("---\ncolumns:\n---\n");
        assert_eq!(b.columns, ["Todo", "Doing", "Done"]);
        assert_eq!(
            b.warnings,
            ["board.md: no columns, using Todo, Doing, Done"]
        );
    }

    #[test]
    fn ts4_3_board_md_without_frontmatter_gives_defaults() {
        let b = p("# work\n");
        defaults(&b);
        assert!(b.writable);
        assert!(b.warnings.is_empty());
    }

    #[test]
    fn ts4_3_invalid_frontmatter_warns_and_blocks_writes() {
        let b = p("---\nletter W\n---\n");
        defaults(&b);
        assert!(!b.writable);
        assert_eq!(b.warnings.len(), 1);
        assert!(
            b.warnings[0].starts_with("board.md:2: "),
            "{:?}",
            b.warnings
        );
        assert!(b.warnings[0].len() > "board.md:2: ".len());
    }

    #[test]
    fn ts4_3_bad_next_warns() {
        let b = p("---\nnext: x\n---\n");
        assert_eq!(b.next, None);
        assert_eq!(b.warnings, ["board.md: invalid next 'x'"]);
    }

    #[test]
    fn boards_of_one_or_two_columns_refuse_what_they_cannot_do() {
        let cols = |v: &[&str]| v.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        let op = |name: &str, f: fn(String) -> ColumnOp| f(name.to_string());
        let one = cols(&["Todo"]);
        for o in [
            op("Todo", |n| ColumnOp::Move { name: n, up: true }),
            op("Todo", |n| ColumnOp::Move { name: n, up: false }),
            op("Todo", |n| ColumnOp::Remove { name: n }),
            op("Todo", |after| ColumnOp::Add {
                after,
                name: "New".into(),
            }),
        ] {
            assert!(
                matches!(apply(&one, &o), Err(Error::InvalidInput(_))),
                "{o:?}"
            );
        }
        let two = cols(&["Todo", "Done"]);
        let add = ColumnOp::Add {
            after: "todo".into(),
            name: "Doing".into(),
        };
        assert_eq!(apply(&two, &add).unwrap(), ["Todo", "Doing", "Done"]);
        let remove = ColumnOp::Remove {
            name: "Done".into(),
        };
        assert!(apply(&two, &remove).is_err());
    }

    #[test]
    fn ts4_3_set_next_creates_absent_board_md() {
        assert_eq!(set_next(None, 2).unwrap(), b"---\nnext: 2\n---\n");
    }

    #[test]
    fn ts4_3_set_next_prepends_to_board_md_without_frontmatter() {
        assert_eq!(
            set_next(Some(b"# work\n"), 2).unwrap(),
            b"---\nnext: 2\n---\n# work\n"
        );
    }

    #[test]
    fn ts4_3_set_next_splices_next_line_of_frontmatter() {
        let md = b"---\nletter: W\nnext: 13\n---\n# work\n";
        assert_eq!(
            set_next(Some(md), 14).unwrap(),
            b"---\nletter: W\nnext: 14\n---\n# work\n"
        );
    }
}
