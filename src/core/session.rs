//! Session identity (2 and 4).

use crate::core::env::{Env, encode_file_name};
use crate::core::error::{Error, Result};
use crate::core::model::{Card, CardId, HerdrPlace, Place, SessionRef};
use crate::core::time::Stamp;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const WARN_NOT_SUBSTITUTED: &str = "session id not substituted";
pub const WARN_INVALID: &str = "invalid session id";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdCheck {
    Valid,
    Placeholder,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    pub session: Option<String>,
    pub warnings: Vec<String>,
}

/// Empty or `$`, `{`, `}` is a placeholder; else valid when `[A-Za-z0-9._-]{1,128}`.
pub fn check_id(s: &str) -> IdCheck {
    if s.is_empty() || s.contains(['$', '{', '}']) {
        IdCheck::Placeholder
    } else if s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        IdCheck::Valid
    } else {
        IdCheck::Invalid
    }
}

/// Session resolution: `flag` (step 1), else `env.session` (step 2, empty counts as unset), else
/// none (step 4); never fails.
/// A `None` session means steps 1 and 2 gave no valid ID; only the caller may then try step 3
/// (herdr's pane session), `resolve` reads nothing but `env.session` and calls no herdr.
pub fn resolve(flag: Option<&str>, env: &Env) -> Resolution {
    let mut warnings: Vec<String> = Vec::new();
    let env_session = env.session.as_deref().filter(|s| !s.is_empty());
    for id in [flag, env_session].into_iter().flatten() {
        let warn = match check_id(id) {
            IdCheck::Valid => {
                return Resolution {
                    session: Some(id.to_string()),
                    warnings,
                };
            }
            IdCheck::Placeholder => WARN_NOT_SUBSTITUTED,
            IdCheck::Invalid => WARN_INVALID,
        };
        if !warnings.iter().any(|w| w == warn) {
            warnings.push(warn.to_string());
        }
    }
    Resolution {
        session: None,
        warnings,
    }
}

/// `sessions/<session>.toml` for a valid session ID, else `None`.
pub fn reference_path(env: &Env, session: &str) -> Option<PathBuf> {
    (check_id(session) == IdCheck::Valid)
        .then(|| env.sessions_dir().join(format!("{session}.toml")))
}

/// The on-disk form of a `SessionRef`; key order is file order.
#[derive(Serialize, Deserialize)]
struct RefFile {
    card: String,
    board: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pane: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cwd: Option<PathBuf>,
    #[serde(with = "stamp_serde")]
    set_at: Stamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

/// `set_at` as a string: written with `format_stamp`, read with `parse_stamp` in UTC.
pub mod stamp_serde {
    use crate::core::time::{Stamp, format_stamp, parse_stamp};
    use jiff::tz::TimeZone;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(stamp: &Stamp, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format_stamp(stamp))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Stamp, D::Error> {
        let text = String::deserialize(d)?;
        parse_stamp(&text, &TimeZone::UTC).ok_or_else(|| D::Error::custom("bad stamp"))
    }
}

/// Writes the reference of `session` atomically through `store::write_atomic`.
pub fn write_reference(env: &Env, session: &str, r: &SessionRef) -> Result<()> {
    let path = reference_path(env, session).ok_or(Error::InvalidInput(WARN_INVALID.into()))?;
    let file = RefFile {
        card: r.card.to_string(),
        board: r.board.clone(),
        pane: r.pane.clone(),
        cwd: r.cwd.clone(),
        set_at: r.set_at.clone(),
        name: r.name.clone(),
    };
    let text = toml::to_string(&file)
        .map_err(|e| Error::InvalidInput(format!("{}: {e}", path.display())))?;
    write(env, &env.sessions_dir(), &path, &text)?;
    let Some(hint) = r.pane.as_deref().and_then(|p| hint_path(env, p)) else {
        return Ok(());
    };
    let file = HintFile {
        card: r.card.to_string(),
        session: session.to_string(),
    };
    let text = toml::to_string(&file)
        .map_err(|e| Error::InvalidInput(format!("{}: {e}", hint.display())))?;
    write(env, &env.panes_dir(), &hint, &text)
}

/// Creates `dir` and writes `text` to `path` in it through `write_atomic`, accepting any bytes.
fn write(env: &Env, dir: &std::path::Path, path: &std::path::Path, text: &str) -> Result<()> {
    fs::create_dir_all(dir).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    crate::core::store::write_atomic(env, path, text.as_bytes(), &|_| true, None)
}

/// The reference of `session`; `None` for an invalid ID, a missing or unparsable file.
pub fn read_reference(env: &Env, session: &str) -> Option<SessionRef> {
    let text = fs::read_to_string(reference_path(env, session)?).ok()?;
    let f: RefFile = toml::from_str(&text).ok()?;
    Some(SessionRef {
        card: CardId::parse(&f.card)?,
        board: f.board,
        pane: f.pane,
        cwd: f.cwd,
        set_at: f.set_at,
        name: f.name,
    })
}

/// Every readable reference in `sessions/`, with its session, in folder order.
pub fn references(env: &Env) -> Vec<(String, SessionRef)> {
    fs::read_dir(env.sessions_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let session = e.file_name().to_str()?.strip_suffix(".toml")?.to_string();
            let r = read_reference(env, &session)?;
            Some((session, r))
        })
        .collect()
}

/// The session whose reference names `card` on `board` with the latest `set_at`, and that
/// reference; `None` when no session last parked, linked or created the card.
pub fn newest_reference(env: &Env, board: &str, card: CardId) -> Option<(String, SessionRef)> {
    references(env)
        .into_iter()
        .filter(|(_, r)| r.card == card && r.board == board)
        .max_by_key(|(_, r)| r.set_at.timestamp())
}

/// The place a reference points at: its folder, its pane and the session.
pub fn reference_place(session: &str, r: &SessionRef) -> Place {
    Place {
        cwd: r.cwd.clone(),
        herdr: r.pane.clone().map(|pane| HerdrPlace {
            pane,
            tab: None,
            workspace: None,
        }),
        session: Some(session.to_string()),
    }
}

/// One session that worked on a card, as the session list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardSession {
    pub session: String,
    /// Its last activity on the card; `None` for a note with an unreadable stamp.
    pub at: Option<Stamp>,
    /// The last activity is a note; else the reference (a create or a link).
    pub parked: bool,
    /// The place of the last activity.
    pub place: Place,
    /// The first line of Next of its newest note on the card.
    pub next: Option<String>,
    /// The name saved in its reference, whichever card that names now.
    pub name: Option<String>,
}

/// The sessions of `card` on `board`: each session with a valid ID that parked a note on the
/// card or whose reference names it, newest last activity first. A note wins a tie with the
/// reference.
pub fn card_sessions(env: &Env, board: &str, card: &Card) -> Vec<CardSession> {
    let ts = |at: &Option<Stamp>| at.as_ref().map(Stamp::timestamp);
    let mut out: Vec<CardSession> = Vec::new();
    for note in &card.notes {
        let Some(s) = note.place.session.as_deref() else {
            continue;
        };
        if check_id(s) != IdCheck::Valid {
            continue;
        }
        let entry = CardSession {
            session: s.to_string(),
            at: note.at.clone(),
            parked: true,
            place: note.place.clone(),
            next: note
                .next
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(String::from),
            name: None,
        };
        match out.iter_mut().find(|e| e.session == s) {
            Some(e) if ts(&e.at) > ts(&entry.at) => {}
            Some(e) => *e = entry,
            None => out.push(entry),
        }
    }
    for (session, r) in references(env) {
        let ours = r.card == card.id && r.board == board;
        let found = out.iter_mut().find(|e| e.session == session);
        match found {
            Some(e) => {
                e.name = r.name.clone();
                if ours && ts(&e.at) < Some(r.set_at.timestamp()) {
                    e.at = Some(r.set_at.clone());
                    e.parked = false;
                    e.place = reference_place(&session, &r);
                }
            }
            None if ours => out.push(CardSession {
                place: reference_place(&session, &r),
                at: Some(r.set_at.clone()),
                parked: false,
                next: None,
                name: r.name.clone(),
                session,
            }),
            None => {}
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(ts(&e.at)));
    out
}

/// The pane hint `panes/<pane>`: the card and session last set in that pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneHint {
    pub card: CardId,
    pub session: String,
}

#[derive(Serialize, Deserialize)]
struct HintFile {
    card: String,
    session: String,
}

/// `[A-Za-z0-9:._-]{1,128}`, but neither `.` nor `..`, which name folders.
pub fn valid_pane_id(p: &str) -> bool {
    (1..=128).contains(&p.len())
        && p != "."
        && p != ".."
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":._-".contains(&b))
}

/// `panes/<encoded pane>` for a valid pane ID, else `None`.
pub fn hint_path(env: &Env, pane: &str) -> Option<PathBuf> {
    valid_pane_id(pane).then(|| env.panes_dir().join(encode_file_name(pane)))
}

/// The hint of `pane`; `None` for an invalid ID, a missing or unparsable file.
pub fn read_pane_hint(env: &Env, pane: &str) -> Option<PaneHint> {
    let f: HintFile = toml::from_str(&fs::read_to_string(hint_path(env, pane)?).ok()?).ok()?;
    Some(PaneHint {
        card: CardId::parse(&f.card)?,
        session: f.session,
    })
}

/// Age after which `prune` removes a file from `sessions/` or `panes/`.
pub const PRUNE_AFTER: SignedDuration = SignedDuration::from_hours(720);

/// Removes every regular file in `sessions/` and `panes/` whose mtime lies more than
/// `PRUNE_AFTER` before `env.now`; missing folders and every error are ignored.
pub fn prune(env: &Env) {
    let now = env.now.timestamp();
    for dir in [env.sessions_dir(), env.panes_dir()] {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let old = entry
                .metadata()
                .ok()
                .filter(|m| m.is_file())
                .and_then(|m| m.modified().ok())
                .and_then(|t| Timestamp::try_from(t).ok())
                .is_some_and(|t| now.duration_since(t) > PRUNE_AFTER);
            if old {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}
