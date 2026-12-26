//! Every write to a board.

use crate::core::board::TRASH_DIR;
use crate::core::board_file::ColumnOp;
use crate::core::env::{Env, encode_file_name};
use crate::core::error::{Error, Result};
use crate::core::model::{Board, Card, CardId, Event, NewCard, NewNote};
use crate::core::template::Template;
use crate::core::{board_file, card_file, failpoint, frontmatter, log, session};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The exclusive per-board lock; dropping it closes the file and releases the lock.
pub struct BoardLock {
    _file: File,
}

fn io(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}

/// `<locks>/<encoded canonical board_dir>.lock`; creates nothing.
pub fn lock_path(env: &Env, board_dir: &Path) -> Result<PathBuf> {
    let canonical = board_dir.canonicalize().map_err(io)?;
    let name = encode_file_name(&canonical.to_string_lossy());
    Ok(env.locks_dir().join(format!("{name}.lock")))
}

/// Creates `board_dir`, then takes its lock within 2 seconds or fails `Busy`.
pub fn lock_board(env: &Env, board_dir: &Path) -> Result<BoardLock> {
    fs::create_dir_all(board_dir).map_err(io)?;
    let path = lock_path(env, board_dir)?;
    fs::create_dir_all(env.locks_dir()).map_err(io)?;
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(io)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::Error(e)) => return Err(io(e)),
            Err(TryLockError::WouldBlock) if start.elapsed() >= Duration::from_secs(2) => {
                return Err(Error::Busy("board busy, try again".to_string()));
            }
            Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(10)),
        }
    }
    let ms = start.elapsed().as_millis();
    if ms > 100 {
        let canonical = board_dir.canonicalize().unwrap_or_default();
        log::event(env, "lock_wait", &format!("{} {ms}", canonical.display()));
    }
    Ok(BoardLock { _file: file })
}

/// `.<file name>.bs-tmp-<pid>` beside `target`.
pub fn temp_path(target: &Path, pid: u32) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(".{name}.bs-tmp-{pid}"))
}

/// Verifies `bytes`, then writes them to a temp file and renames it over `target`.
/// Errors remove the temp file, except a failpoint, which leaves it as a crash would.
pub fn write_atomic(
    env: &Env,
    target: &Path,
    bytes: &[u8],
    verify: &dyn Fn(&[u8]) -> bool,
    failpoint: Option<&str>,
) -> Result<()> {
    if !verify(bytes) {
        log::event(env, "verify_failed", &target.display().to_string());
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        return Err(Error::Verify(format!("{name}: verify failed")));
    }
    let tmp = temp_path(target, env.pid);
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", target.display()));
    let written = File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(io(e));
    }
    if let Some(name) = failpoint {
        failpoint::check(env, name)?;
    }
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(io(e));
    }
    let dir = target.parent().unwrap_or(Path::new("/"));
    File::open(dir).and_then(|d| d.sync_all()).map_err(io)
}

/// Prunes old session files and removes `.*.bs-tmp-*` entries in `board_dir` over an hour old;
/// every error is ignored. Callers run it after releasing the board lock.
pub fn cleanup(env: &Env, board_dir: &Path) {
    session::prune(env);
    let now = env.now.timestamp();
    for entry in fs::read_dir(board_dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let stale = name.starts_with('.')
            && name.contains(".bs-tmp-")
            && entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| Timestamp::try_from(t).ok())
                .is_some_and(|t| now.duration_since(t) > SignedDuration::from_hours(1));
        if stale {
            let _ = fs::remove_file(entry.path());
        }
    }
}

// Create.

/// Maps a `hard_link` error other than `AlreadyExists` to `Error::Io` for board `board`.
pub fn link_error(board: &str, e: &std::io::Error) -> Error {
    match e.kind() {
        ErrorKind::Unsupported | ErrorKind::PermissionDenied => {
            Error::Io(format!("board {board}: hard links not supported"))
        }
        _ => Error::Io(format!("board {board}: {e}")),
    }
}

/// Link attempts before `create` gives up on finding a free number.
pub const MAX_LINK_ATTEMPTS: u32 = 100;

/// What `create` writes: the column defaults to the board's first, the body to the skeleton.
pub struct CreateRequest<'a> {
    pub title: &'a str,
    pub template: &'a Template,
    pub column: Option<&'a str>,
    pub body: Option<&'a str>,
}

#[derive(Debug)]
pub struct Created {
    pub card: Card,
    pub warnings: Vec<String>,
}

/// Allocates `<L>-<n>.md` inside the board lock and links the rendered card there.
pub fn create(env: &Env, board: &Board, req: &CreateRequest) -> Result<Created> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err(Error::InvalidInput("no title".to_string()));
    }
    let column = match req.column {
        Some(c) => board.column(c)?,
        None => &board.meta.columns[0],
    };
    let lock = lock_board(env, &board.path)?;
    let md_path = board.path.join("board.md");
    let md = match fs::read(&md_path) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        r => Some(r.map_err(io)?),
    };
    let bf = board_file::parse(&board.name, md.as_deref());
    if !bf.writable {
        return Err(Error::Unreadable(bf.warnings.concat()));
    }
    // Trashed cards keep their numbers.
    let mut highest = 0;
    for dir in [board.path.clone(), board.path.join(TRASH_DIR)] {
        let entries = match fs::read_dir(&dir) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            r => r.map_err(io)?,
        };
        for e in entries {
            let e = e.map_err(io)?;
            if let Some(id) = CardId::from_file_name(&e.file_name().to_string_lossy())
                && id.letter == bf.letter
                && e.path().is_file()
            {
                highest = highest.max(id.number);
            }
        }
    }
    let mut n = bf.next.unwrap_or(1).max(highest + 1);
    for _ in 0..MAX_LINK_ATTEMPTS {
        let next = board_file::set_next(md.as_deref(), n + 1)?;
        let verify = |b: &[u8]| board_file::parse(&board.name, Some(b)).next == Some(n + 1);
        write_atomic(env, &md_path, &next, &verify, None)?;
        failpoint::check(env, "create:after_next")?;

        let id = CardId {
            letter: bf.letter,
            number: n,
        };
        let target = board.path.join(id.file_name());
        let new = NewCard {
            title: title.to_string(),
            template: req.template.name.clone(),
            column: column.to_string(),
            created: env.now.clone(),
            body: req.body.unwrap_or(&req.template.skeleton).to_string(),
        };
        let (bytes, warnings) = card_file::render_new(&new);
        let card = card_file::parse(id, &target, &bytes, column, &env.tz).card;
        if (
            &card.title,
            &card.column,
            card.template.as_ref(),
            card.created.as_ref(),
        ) != (
            &new.title,
            &new.column,
            Some(&new.template),
            Some(&new.created),
        ) {
            log::event(env, "verify_failed", &target.display().to_string());
            return Err(Error::Verify(format!("{id}.md: verify failed")));
        }
        let tmp = temp_path(&target, env.pid);
        File::create(&tmp)
            .and_then(|mut f| {
                f.write_all(&bytes)?;
                f.sync_all()
            })
            .map_err(io)?;
        failpoint::check(env, "create:after_tmp")?;
        // Linking never overwrites: a name taken meanwhile fails with AlreadyExists.
        if let Err(e) = fs::hard_link(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            if e.kind() == ErrorKind::AlreadyExists {
                n += 1;
                continue;
            }
            return Err(link_error(&board.name, &e));
        }
        failpoint::check(env, "create:after_link")?;
        fs::remove_file(&tmp).map_err(io)?;
        drop(lock);
        cleanup(env, &board.path);
        return Ok(Created { card, warnings });
    }
    Err(Error::Io(format!(
        "board {}: no free card number after {MAX_LINK_ATTEMPTS} tries",
        board.name
    )))
}

/// The card after a move; `changed` is false when it already sat in the column.
#[derive(Debug)]
pub struct Moved {
    pub card: Card,
    pub changed: bool,
}

/// Moves card `id` to `column` and records the move, re-reading its file inside the lock.
pub fn move_card(env: &Env, board: &Board, id: CardId, column: &str) -> Result<Moved> {
    let column = board.column(column)?;
    let lock = lock_board(env, &board.path)?;
    let name = id.file_name();
    let path = board.path.join(&name);
    let before = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(Error::NotFound(format!("{id} not found")));
        }
        r => r.map_err(io)?,
    };
    card_file::check_writable(&name, &before)?;
    let parse = |b: &[u8]| card_file::parse(id, &path, b, &board.meta.columns[0], &env.tz).card;
    let mut card = parse(&before);
    if card.column.to_lowercase() == column.to_lowercase() {
        card.column = column.to_string();
        return Ok(Moved {
            card,
            changed: false,
        });
    }
    let moved = card_file::set_column(&name, &before, column)?;
    let from = board.column(&card.column).unwrap_or(&card.column);
    let event = Event::Moved(from.to_string(), column.to_string());
    let line = card_file::history_line(&env.now, &event);
    let a = card_file::append_history(&name, &moved, &line)?;
    let verify = |after: &[u8]| {
        verify_move(&before, &moved, column) && spliced(&moved, after, a.inserted.clone())
    };
    write_atomic(env, &path, &a.bytes, &verify, None)?;
    drop(lock);
    cleanup(env, &board.path);
    Ok(Moved {
        card: parse(&a.bytes),
        changed: true,
    })
}

/// The verify step for a move: `after` parses to `column` and differs from `before` only by the column splice.
pub fn verify_move(before: &[u8], after: &[u8], column: &str) -> bool {
    let id = CardId {
        letter: 'X',
        number: 1,
    };
    let parsed = card_file::parse(id, Path::new(""), after, "", &TimeZone::UTC).card;
    let b: Vec<&[u8]> = before.split_inclusive(|&c| c == b'\n').collect();
    let a: Vec<&[u8]> = after.split_inclusive(|&c| c == b'\n').collect();
    let pre = b.iter().zip(&a).take_while(|(x, y)| x == y).count();
    let suf = b[pre..]
        .iter()
        .rev()
        .zip(a[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (removed, added) = (b.len() - pre - suf, a.len() - pre - suf);
    // One line changed, added or already right, or a three-line frontmatter put in front.
    let r2 = (removed <= added && added <= 1) || (pre == 0 && removed == 0 && added == 3);
    r2 && parsed.column == column
}

// Columns.

/// Applies `op` to the columns of `board.md` and the cards as they are inside the lock, never
/// as `board` was loaded. A removed column must hold no card. A rename first sets `column:` in
/// every card of the column, keeping each file's mtime so the activity order stays; it records
/// no event, and a read-only card refuses the whole rename.
pub fn edit_columns(env: &Env, board: &Board, op: &ColumnOp) -> Result<()> {
    let lock = lock_board(env, &board.path)?;
    let md_path = board.path.join("board.md");
    let md = match fs::read(&md_path) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        r => Some(r.map_err(io)?),
    };
    let bf = board_file::parse(&board.name, md.as_deref());
    if !bf.writable {
        return Err(Error::Unreadable(bf.warnings.concat()));
    }
    let columns = board_file::apply(&bf.columns, op)?;
    let current = crate::core::board::load(&board.name, &board.path, env)?;
    if let ColumnOp::Remove { name } = op {
        let name = current.column(name)?;
        if current.cards.iter().any(|c| c.column == name) {
            return Err(Error::InvalidInput(format!("{name} has cards")));
        }
    }
    if let ColumnOp::Rename { from, to } = op {
        let (from, to) = (current.column(from)?, to.trim());
        let mut cards = Vec::new();
        for c in current.cards.iter().filter(|c| c.column == from) {
            let name = c.id.file_name();
            let bytes = fs::read(&c.path).map_err(io)?;
            card_file::check_writable(&name, &bytes)?;
            cards.push((c, name, bytes));
        }
        for (c, name, before) in cards {
            let mtime = fs::metadata(&c.path).and_then(|m| m.modified());
            let after = card_file::set_column(&name, &before, to)?;
            let verify = |b: &[u8]| verify_move(&before, b, to);
            write_atomic(env, &c.path, &after, &verify, None)?;
            // Best effort: the card is already in its renamed column.
            if let Ok(t) = mtime {
                let _ = File::options()
                    .write(true)
                    .open(&c.path)
                    .and_then(|f| f.set_modified(t));
            }
        }
    }
    let bytes = board_file::set_columns(md.as_deref(), &columns)?;
    let verify = |b: &[u8]| board_file::parse(&board.name, Some(b)).columns == columns;
    write_atomic(env, &md_path, &bytes, &verify, None)?;
    drop(lock);
    cleanup(env, &board.path);
    Ok(())
}

// Trash.

/// Records `trashed` on card `id` and moves its file into the trash folder, re-reading it
/// inside the lock; a card of that ID already in the trash is never replaced.
pub fn trash_card(env: &Env, board: &Board, id: CardId) -> Result<()> {
    let lock = lock_board(env, &board.path)?;
    let name = id.file_name();
    let path = board.path.join(&name);
    let before = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(Error::NotFound(format!("{id} not found")));
        }
        r => r.map_err(io)?,
    };
    let line = card_file::history_line(&env.now, &Event::Trashed);
    let a = card_file::append_history(&name, &before, &line)?;
    let trash = board.path.join(TRASH_DIR);
    let target = trash.join(&name);
    if target.exists() {
        return Err(Error::Io(format!("{} already exists", target.display())));
    }
    fs::create_dir_all(&trash).map_err(io)?;
    let verify = |after: &[u8]| spliced(&before, after, a.inserted.clone());
    write_atomic(env, &path, &a.bytes, &verify, None)?;
    fs::rename(&path, &target).map_err(io)?;
    drop(lock);
    cleanup(env, &board.path);
    Ok(())
}

/// Sets `column` on trashed card `id`, records `restored` and moves its file back into the
/// board folder, re-reading it inside the lock; a card of that ID on the board is never replaced.
pub fn restore_card(env: &Env, board: &Board, id: CardId, column: &str) -> Result<Card> {
    let column = board.column(column)?;
    let lock = lock_board(env, &board.path)?;
    let name = id.file_name();
    let path = board.path.join(TRASH_DIR).join(&name);
    let before = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(Error::NotFound(format!("{id} not found")));
        }
        r => r.map_err(io)?,
    };
    let moved = card_file::set_column(&name, &before, column)?;
    let line = card_file::history_line(&env.now, &Event::Restored);
    let a = card_file::append_history(&name, &moved, &line)?;
    let target = board.path.join(&name);
    if target.exists() {
        return Err(Error::Io(format!("{} already exists", target.display())));
    }
    let verify = |after: &[u8]| {
        verify_move(&before, &moved, column) && spliced(&moved, after, a.inserted.clone())
    };
    write_atomic(env, &path, &a.bytes, &verify, None)?;
    fs::rename(&path, &target).map_err(io)?;
    drop(lock);
    cleanup(env, &board.path);
    Ok(card_file::parse(id, &target, &a.bytes, &board.meta.columns[0], &env.tz).card)
}

// Todo items.

/// The todo items of card bytes `b`, each as its box state and text.
fn todo_items(b: &[u8]) -> Vec<(bool, String)> {
    let id = CardId {
        letter: 'X',
        number: 1,
    };
    let card = card_file::parse(id, Path::new(""), b, "", &TimeZone::UTC).card;
    let items = card_file::todos(&card.body).into_iter();
    items.map(|t| (t.done, t.text)).collect()
}

/// The verify step for a toggle: `after` differs from `before` in one byte, which flips item
/// `index` and leaves every other item as it was.
pub fn verify_toggle(before: &[u8], after: &[u8], index: usize) -> bool {
    let differ = before.iter().zip(after).filter(|(x, y)| x != y).count();
    let mut want = todo_items(before);
    if let Some(item) = want.get_mut(index) {
        item.0 = !item.0;
    }
    before.len() == after.len() && differ == 1 && todo_items(after) == want
}

/// The verify step for an added item: `after` equals `before` outside `inserted` and holds one
/// more item, open and reading `text`, after the others.
pub fn verify_add(before: &[u8], after: &[u8], inserted: Range<usize>, text: &str) -> bool {
    let mut want = todo_items(before);
    want.push((false, text.trim().to_string()));
    spliced(before, after, inserted) && todo_items(after) == want
}

/// Applies `change` to card `id` as read inside the lock and records `edited` in the same write;
/// `verify` checks the changed bytes against the bytes read.
fn change_card(
    env: &Env,
    board: &Board,
    id: CardId,
    failpoint: &str,
    change: &dyn Fn(&str, &[u8]) -> Result<card_file::Appended>,
    verify: &dyn Fn(&[u8], &card_file::Appended) -> bool,
) -> Result<Card> {
    let lock = lock_board(env, &board.path)?;
    let name = id.file_name();
    let path = board.path.join(&name);
    let before = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(Error::NotFound(format!("{id} not found")));
        }
        r => r.map_err(io)?,
    };
    let changed = change(&name, &before)?;
    let line = card_file::history_line(&env.now, &Event::Edited);
    let a = card_file::append_history(&name, &changed.bytes, &line)?;
    let check = |after: &[u8]| {
        verify(&before, &changed) && spliced(&changed.bytes, after, a.inserted.clone())
    };
    write_atomic(env, &path, &a.bytes, &check, Some(failpoint))?;
    drop(lock);
    cleanup(env, &board.path);
    Ok(card_file::parse(id, &path, &a.bytes, &board.meta.columns[0], &env.tz).card)
}

/// Flips the box of todo item `index` of card `id`, which must still read `text`, and records
/// `edited`.
pub fn toggle_todo(env: &Env, board: &Board, id: CardId, index: usize, text: &str) -> Result<Card> {
    let change = |name: &str, b: &[u8]| {
        Ok(card_file::Appended {
            bytes: card_file::toggle_todo(name, b, index, text)?,
            inserted: 0..0,
            warnings: Vec::new(),
        })
    };
    let verify = |b: &[u8], a: &card_file::Appended| verify_toggle(b, &a.bytes, index);
    change_card(env, board, id, "toggle:after_tmp", &change, &verify)
}

/// Adds the open todo item `text` to card `id` after its last item, or under a new `## Todo`
/// heading, and records `edited`.
pub fn add_todo(env: &Env, board: &Board, id: CardId, text: &str) -> Result<Card> {
    if text.trim().is_empty() {
        return Err(Error::InvalidInput("empty todo item".to_string()));
    }
    let change = |name: &str, b: &[u8]| card_file::add_todo(name, b, text);
    let verify =
        |b: &[u8], a: &card_file::Appended| verify_add(b, &a.bytes, a.inserted.clone(), text);
    change_card(env, board, id, "todo:after_tmp", &change, &verify)
}

// Park.

/// A parked card re-read from the written bytes, and the splice warnings.
#[derive(Debug)]
pub struct Parked {
    pub card: Card,
    pub warnings: Vec<String>,
}

/// `after` equals `before` outside `inserted`, the only bytes it adds.
fn spliced(before: &[u8], after: &[u8], inserted: Range<usize>) -> bool {
    let (s, e) = (inserted.start, inserted.end);
    after.len() == before.len() + inserted.len()
        && after.get(..s) == before.get(..s)
        && after.get(e..) == before.get(s..)
}

/// The verify step for park: `after` holds exactly one more note and equals `before` outside `inserted`.
pub fn verify_park(before: &[u8], after: &[u8], inserted: Range<usize>) -> bool {
    let notes = |b: &[u8]| card_file::note_blocks(&String::from_utf8_lossy(b)).len();
    spliced(before, after, inserted) && notes(after) == notes(before) + 1
}

/// Appends `note` to card `id` under the board lock, re-reading the file inside it.
pub fn park(env: &Env, board: &Board, id: CardId, note: &NewNote) -> Result<Parked> {
    if [&note.doing, &note.next, &note.watch_out]
        .iter()
        .all(|p| p.trim().is_empty())
    {
        return Err(Error::InvalidInput("empty note".to_string()));
    }
    let lock = lock_board(env, &board.path)?;
    let path = board.path.join(id.file_name());
    let before = fs::read(&path).map_err(|e| match e.kind() {
        ErrorKind::NotFound => Error::NotFound(format!("{id} not found")),
        _ => Error::Io(format!("{}: {e}", path.display())),
    })?;
    let a = card_file::append_note(&id.file_name(), &before, note)?;
    let verify = |after: &[u8]| verify_park(&before, after, a.inserted.clone());
    write_atomic(env, &path, &a.bytes, &verify, Some("park:after_tmp"))?;
    drop(lock);
    cleanup(env, &board.path);
    let card = card_file::parse(id, &path, &a.bytes, &board.meta.columns[0], &env.tz).card;
    Ok(Parked {
        card,
        warnings: a.warnings,
    })
}

// Editor merge.

/// What `merge_edit` did: whether it wrote, and how many parked notes it carried over.
#[derive(Debug)]
pub struct Merged {
    pub written: bool,
    pub added_notes: usize,
}

/// Writes the editor's bytes `edited` over card `id`, merging what changed on disk since `c0`.
/// The only store function that writes bytes it did not splice itself: the user's bytes, plus
/// the note blocks parked meanwhile, plus the file's column line when only the file changed it,
/// plus the history lines recorded meanwhile and an `edited` line stamped `env.now`.
pub fn merge_edit(
    env: &Env,
    board: &Board,
    id: CardId,
    c0: &[u8],
    edited: &[u8],
) -> Result<Merged> {
    if edited == c0 {
        return Ok(Merged {
            written: false,
            added_notes: 0,
        });
    }
    let lock = lock_board(env, &board.path)?;
    let name = id.file_name();
    let path = board.path.join(&name);
    let f = match fs::read(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(Error::NotFound(format!("{id} not found")));
        }
        r => r.map_err(io)?,
    };
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let blocks = |t: &str| -> Vec<String> {
        card_file::note_blocks(t)
            .into_iter()
            .map(|r| t[r].to_string())
            .collect()
    };
    let column = |t: &str| match frontmatter::read(t) {
        frontmatter::FmRead::Valid(fm) => fm.get("column").map(str::to_string),
        _ => None,
    };
    let (f_text, c0_text) = (text(&f), text(c0));
    let old = blocks(&c0_text);
    let added: Vec<String> = if f == c0 {
        Vec::new()
    } else {
        blocks(&f_text)
            .into_iter()
            .filter(|b| !old.contains(b))
            .collect()
    };
    let f_column = column(&f_text).filter(|c| {
        f != c0 && column(&text(edited)) == column(&c0_text) && Some(c) != column(&c0_text).as_ref()
    });
    let mut history: Vec<String> = if f == c0 {
        Vec::new()
    } else {
        let old = card_file::history_lines(&c0_text);
        card_file::history_lines(&f_text)
            .into_iter()
            .filter(|l| !old.contains(l))
            .map(String::from)
            .collect()
    };
    let writable = card_file::check_writable(&name, edited);
    if !added.is_empty() || f_column.is_some() || !history.is_empty() {
        writable.clone()?;
    }
    // Read-only bytes with nothing to merge are written as saved, without an `edited` line.
    if writable.is_ok() {
        history.push(card_file::history_line(&env.now, &Event::Edited));
    }
    let mut out = edited.to_vec();
    for b in &added {
        out = card_file::append_raw(&name, &out, &format!("\n{b}\n"))?.bytes;
    }
    if let Some(c) = &f_column {
        out = frontmatter::set(&out, "column", c)?;
    }
    for line in &history {
        out = card_file::append_history(&name, &out, line)?.bytes;
    }
    let lf = |s: &str| s.replace("\r\n", "\n");
    let verify = |b: &[u8]| {
        let t = lf(&text(b));
        added.iter().chain(&history).all(|a| t.contains(&lf(a)))
    };
    write_atomic(env, &path, &out, &verify, Some("edit:after_tmp"))?;
    drop(lock);
    cleanup(env, &board.path);
    log::event(env, "merge", &format!("{id} +{} notes", added.len()));
    Ok(Merged {
        written: true,
        added_notes: added.len(),
    })
}
