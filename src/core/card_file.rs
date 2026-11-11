//! Card file grammar.

use std::ops::Range;
use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;

use crate::core::error::Error;
use crate::core::frontmatter::{FmRead, line_ending, read};
use crate::core::model::{Card, CardId, Event, HerdrPlace, NewCard, NewNote, Note, Place};
use crate::core::time::{Stamp, format_stamp, parse_stamp};

#[derive(Debug)]
pub struct Parsed {
    pub card: Card,
    pub warnings: Vec<String>,
}

/// Reads a card; the ID always comes from `id`, `mtime` is left `None`.
pub fn parse(id: CardId, path: &Path, bytes: &[u8], default_column: &str, tz: &TimeZone) -> Parsed {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let problem = read_only(&name, bytes);
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    let fm = match read(&text) {
        FmRead::Valid(fm) => Some(fm),
        _ => None,
    };
    let key = |k| {
        fm.as_ref()
            .and_then(|f| f.get(k))
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let Layout {
        title,
        body,
        history,
        rest,
        ..
    } = layout(&text);
    let card = Card {
        id,
        path: path.to_path_buf(),
        title: title.unwrap_or("(untitled)").to_string(),
        column: key("column").unwrap_or(default_column).to_string(),
        template: key("template").map(String::from),
        created: key("created").and_then(|s| parse_stamp(s, tz)),
        body: text[body].to_string() + rest.map_or("", |r| &text[r]),
        history: history.map_or("", |r| text[r].trim()).to_string(),
        notes: note_blocks(&text)
            .into_iter()
            .map(|r| note(&text[r], tz))
            .collect(),
        writable: problem.is_none(),
        mtime: None,
    };
    Parsed {
        card,
        warnings: problem.into_iter().collect(),
    }
}

/// A new card's canonical bytes and its warnings; the ID is never written.
pub fn render_new(card: &NewCard) -> (Vec<u8>, Vec<String>) {
    let mut warnings = Vec::new();
    let (mut body, mut fence) = (String::new(), None);
    for line in card.body.lines() {
        if fence.is_some_and(|f| line.starts_with(f)) {
            fence = None;
        } else if fence.is_none() {
            fence = ["```", "~~~"].into_iter().find(|f| line.starts_with(f));
            if line.trim_end() == "## Timeline" {
                warnings = vec!["## Timeline in body dropped".to_string()];
                continue;
            }
        }
        body += line;
        body += "\n";
    }
    // An unclosed fence would swallow the timeline (layout), so close it.
    if let Some(f) = fence {
        body += f;
    }
    let body = body.trim_end();
    let body = if body.is_empty() {
        String::new()
    } else {
        format!("{body}\n\n")
    };
    let text = format!(
        "---\ncolumn: {}\ntemplate: {}\ncreated: {}\n---\n# {}\n\n{body}## History\n\n{}\n\n## Timeline\n",
        card.column,
        card.template,
        format_stamp(&card.created),
        card.title,
        history_line(&card.created, &Event::Created(card.column.clone())),
    );
    (text.into_bytes(), warnings)
}

/// A card's bytes after an append; `inserted` holds every added byte.
#[derive(Debug)]
pub struct Appended {
    pub bytes: Vec<u8>,
    pub inserted: Range<usize>,
    pub warnings: Vec<String>,
}

/// A note block with `eol` line ends, and its warnings.
pub fn render_note(note: &NewNote, eol: &str) -> (String, Vec<String>) {
    let mut out = format!("\n### {}", format_stamp(&note.at));
    if note.auto {
        out += " auto";
    }
    for (label, part) in [
        ("Doing", &note.doing),
        ("Next", &note.next),
        ("Watch out", &note.watch_out),
    ] {
        let mut lines = part.lines();
        out += &format!("\n- {label}:");
        if let Some(first) = lines.next().filter(|l| !l.is_empty()) {
            out += &format!(" {first}");
        }
        for l in lines {
            out += &format!("\n  {l}");
        }
    }
    let h = note.herdr.as_ref();
    let pairs = [
        (
            "cwd",
            note.cwd.as_ref().map(|c| c.to_string_lossy().into_owned()),
        ),
        ("pane", h.map(|h| h.pane.clone())),
        ("tab", h.and_then(|h| h.tab.clone())),
        ("workspace", h.and_then(|h| h.workspace.clone())),
        ("session", note.session.clone()),
    ];
    let (mut warnings, mut place) = (Vec::new(), String::new());
    for (k, v) in pairs {
        let Some(v) = v else { continue };
        if v.contains("-->") {
            warnings.push(format!("place {k} contains '-->', dropped"));
        } else if v.contains([' ', '"', '\\']) {
            let v = v.replace('\\', "\\\\").replace('"', "\\\"");
            place += &format!(" {k}=\"{v}\"");
        } else {
            place += &format!(" {k}={v}");
        }
    }
    out += &match place.is_empty() {
        true => "\n".to_string(),
        false => format!("\n<!-- where:{place} -->\n"),
    };
    (out.replace('\n', eol), warnings)
}

/// Splices `block` into the timeline after its last non-blank line, before trailing
/// blank lines and the post; without a timeline one is appended.
pub fn append_raw(name: &str, bytes: &[u8], block: &str) -> crate::core::error::Result<Appended> {
    check_writable(name, bytes)?;
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let eol = line_ending(bytes);
    let mut add = block.replace("\r\n", "\n").replace('\n', eol);
    let at = match layout(text).timeline {
        Some(tl) => after_last_line(text, tl),
        None => {
            add = format!("{eol}## Timeline{eol}{add}");
            text.len()
        }
    };
    if !text[..at].is_empty() && !text[..at].ends_with('\n') {
        add = format!("{eol}{add}");
    }
    let mut out = bytes.to_vec();
    out.splice(at..at, add.bytes());
    Ok(Appended {
        bytes: out,
        inserted: at..at + add.len(),
        warnings: Vec::new(),
    })
}

/// One `## History` line: `- <stamp> <event>`.
pub fn history_line(at: &Stamp, event: &Event) -> String {
    format!("- {} {event}", format_stamp(at))
}

/// Splices `line` into `## History` after its last non-blank line; without the section, one is
/// put just before `## Timeline`, or at the end of the file when there is no timeline.
pub fn append_history(
    name: &str,
    bytes: &[u8],
    line: &str,
) -> crate::core::error::Result<Appended> {
    check_writable(name, bytes)?;
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let eol = line_ending(bytes);
    let l = layout(text);
    let (at, mut add) = match (l.history, l.timeline) {
        (Some(h), _) => (after_last_line(text, h), format!("{line}{eol}")),
        // Without a history the body ends at the `## Timeline` line.
        (None, Some(_)) => (l.body.end, format!("## History{eol}{eol}{line}{eol}{eol}")),
        (None, None) => (text.len(), format!("{eol}## History{eol}{eol}{line}{eol}")),
    };
    if !text[..at].is_empty() && !text[..at].ends_with('\n') {
        add = format!("{eol}{add}");
    }
    let mut out = bytes.to_vec();
    out.splice(at..at, add.bytes());
    Ok(Appended {
        bytes: out,
        inserted: at..at + add.len(),
        warnings: Vec::new(),
    })
}

/// The non-blank lines of `## History`, without their line ends.
pub fn history_lines(text: &str) -> Vec<&str> {
    layout(text).history.map_or(Vec::new(), |h| {
        text[h]
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .collect()
    })
}

/// Appends a switch note; all three parts blank is `empty note`.
pub fn append_note(
    name: &str,
    bytes: &[u8],
    note: &NewNote,
) -> crate::core::error::Result<Appended> {
    if [&note.doing, &note.next, &note.watch_out]
        .iter()
        .all(|p| p.trim().is_empty())
    {
        return Err(Error::InvalidInput("empty note".to_string()));
    }
    let (block, warnings) = render_note(note, line_ending(bytes));
    let mut a = append_raw(name, bytes, &block)?;
    a.warnings = warnings;
    Ok(a)
}

/// One todo item: a `- [ ]` or `- [x]` line outside code fences, indented or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Todo {
    /// Its line without the line end.
    pub line: Range<usize>,
    pub done: bool,
    /// The text after the box.
    pub text: String,
}

/// A part of a card body that card detail lists: a `##` section with text, or the text above
/// the first `##` heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyPart {
    /// The heading without `## `; `Body` for the text above the first heading.
    pub name: String,
    pub text: String,
}

/// The parts of a card body with text, in file order, then `## History` when it has lines;
/// `## Todo` is left out, its items being the todo list. A `## ` line in a code fence is text.
pub fn body_parts(body: &str, history: &str) -> Vec<BodyPart> {
    let mut parts: Vec<(String, Vec<&str>)> = vec![("Body".to_string(), Vec::new())];
    let mut fence = None;
    for line in body.lines() {
        let item = line.trim_start_matches([' ', '\t']);
        let heading = match fence {
            Some(f) => {
                if item.starts_with(f) {
                    fence = None;
                }
                None
            }
            None => {
                fence = ["```", "~~~"].into_iter().find(|f| item.starts_with(f));
                line.strip_prefix("## ").filter(|_| fence.is_none())
            }
        };
        match heading {
            Some(name) => parts.push((name.trim().to_string(), Vec::new())),
            None => parts.last_mut().expect("never empty").1.push(line),
        }
    }
    let history = ("History".to_string(), history.lines().collect());
    parts
        .into_iter()
        .chain([history])
        .filter(|(name, _)| name != "Todo")
        .filter_map(|(name, lines)| {
            let text = lines.join("\n");
            let text = text.trim_start_matches(['\r', '\n']).trim_end();
            (!text.trim().is_empty()).then(|| BodyPart {
                name,
                text: text.to_string(),
            })
        })
        .collect()
}

/// The todo items of `body`, in order, with ranges into it.
pub fn todos(body: &str) -> Vec<Todo> {
    let (mut out, mut fence, mut at) = (Vec::new(), None, 0);
    for raw in body.split_inclusive('\n') {
        let (from, line) = (at, raw.trim_end());
        at += raw.len();
        // A fence may be indented under a list item.
        let item = line.trim_start_matches([' ', '\t']);
        if let Some(f) = fence {
            if item.starts_with(f) {
                fence = None;
            }
            continue;
        }
        fence = ["```", "~~~"].into_iter().find(|f| item.starts_with(f));
        let Some((done, rest)) = [(false, "- [ ]"), (true, "- [x]")]
            .into_iter()
            .find_map(|(d, b)| Some((d, item.strip_prefix(b)?)))
        else {
            continue;
        };
        if rest.is_empty() || rest.starts_with(' ') {
            out.push(Todo {
                line: from..from + line.len(),
                done,
                text: rest.trim().to_string(),
            });
        }
    }
    out
}

/// The todo items of a card file's text, with ranges into it; the body may resume after the
/// history.
fn file_todos(text: &str) -> Vec<Todo> {
    let l = layout(text);
    let mut items = Vec::new();
    for part in [Some(l.body), l.rest].into_iter().flatten() {
        items.extend(todos(&text[part.clone()]).into_iter().map(|mut t| {
            t.line = t.line.start + part.start..t.line.end + part.start;
            t
        }));
    }
    items
}

/// Flips the box of todo item `index`, which must still read `text`, by a one-byte splice.
pub fn toggle_todo(
    name: &str,
    bytes: &[u8],
    index: usize,
    text: &str,
) -> crate::core::error::Result<Vec<u8>> {
    check_writable(name, bytes)?;
    let items = file_todos(std::str::from_utf8(bytes).unwrap_or_default());
    let item = items
        .get(index)
        .filter(|t| t.text == text)
        .ok_or_else(|| Error::InvalidInput(format!("{name}: todo item changed, try again")))?;
    // The mark sits after the indent and `- [`.
    let at = bytes[item.line.clone()]
        .iter()
        .position(|&b| b == b'[')
        .map_or(item.line.start, |i| item.line.start + i + 1);
    let mut out = bytes.to_vec();
    out[at] = if item.done { b' ' } else { b'x' };
    Ok(out)
}

/// Inserts `- [ ] <text>` after the last todo item and the deeper lines under it; with none, under a new
/// `## Todo` heading after the body's last non-blank line.
pub fn add_todo(name: &str, bytes: &[u8], text: &str) -> crate::core::error::Result<Appended> {
    check_writable(name, bytes)?;
    let all = std::str::from_utf8(bytes).unwrap_or_default();
    let eol = line_ending(bytes);
    let item = format!("- [ ] {}{eol}", text.trim());
    let (at, mut add) = match file_todos(all).last() {
        Some(t) => {
            let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
            let own = indent(&all[t.line.clone()]);
            let mut end = all[t.line.end..]
                .find('\n')
                .map_or(all.len(), |i| t.line.end + i + 1);
            // Its sub-items and continuation lines, indented deeper, go with it.
            for raw in all[end..].split_inclusive('\n') {
                let line = raw.trim_end();
                if line.is_empty() || indent(line) <= own {
                    break;
                }
                end += raw.len();
            }
            (end, item)
        }
        None => (
            after_last_line(all, layout(all).body),
            format!("{eol}## Todo{eol}{eol}{item}"),
        ),
    };
    if !all[..at].is_empty() && !all[..at].ends_with('\n') {
        add = format!("{eol}{add}");
    }
    let mut out = bytes.to_vec();
    out.splice(at..at, add.bytes());
    Ok(Appended {
        bytes: out,
        inserted: at..at + add.len(),
        warnings: Vec::new(),
    })
}

/// Sets the card's column by a one-line frontmatter splice.
pub fn set_column(name: &str, bytes: &[u8], column: &str) -> crate::core::error::Result<Vec<u8>> {
    check_writable(name, bytes)?;
    crate::core::frontmatter::set(bytes, "column", column)
}

/// Refuses a read-only card: invalid frontmatter, non-UTF-8 bytes or a conflict marker.
pub fn check_writable(name: &str, bytes: &[u8]) -> crate::core::error::Result<()> {
    read_only(name, bytes).map_or(Ok(()), |w| Err(Error::Unreadable(w)))
}

/// The warning for the first read-only problem of a card, if any.
fn read_only(name: &str, bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    if let Some(n) = text.lines().position(|l| l.starts_with("<<<<<<<")) {
        return Some(format!("{name}:{}: conflict marker, read only", n + 1));
    }
    if let FmRead::Invalid { line, problem } = read(&text) {
        return Some(format!("{name}:{line}: invalid frontmatter: {problem}"));
    }
    std::str::from_utf8(bytes)
        .is_err()
        .then(|| format!("{name}: not UTF-8, read only"))
}

/// Each note's bytes, from its `### ` heading to its last non-blank line.
pub fn note_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let Some(tl) = layout(text).timeline else {
        return blocks;
    };
    let mut at = tl.start;
    for raw in text[tl].split_inclusive('\n') {
        let (from, line) = (at, raw.trim_end());
        at += raw.len();
        if line.starts_with("### ") {
            blocks.push(from..from + line.len());
        } else if let Some(b) = blocks.last_mut()
            && !line.is_empty()
        {
            b.end = from + line.len();
        }
    }
    blocks
}

/// The end of the last non-blank line in `range`, else its start.
fn after_last_line(text: &str, range: Range<usize>) -> usize {
    let (mut at, mut from) = (range.start, range.start);
    for raw in text[range].split_inclusive('\n') {
        from += raw.len();
        if !raw.trim().is_empty() {
            at = from;
        }
    }
    at
}

/// A card's parts as byte ranges of its text.
struct Layout<'a> {
    title: Option<&'a str>,
    body: Range<usize>,
    /// After the last `## History` before the timeline, up to the next heading.
    history: Option<Range<usize>>,
    /// Body text again: from a heading after the history up to `## Timeline`.
    rest: Option<Range<usize>>,
    /// After `## Timeline`, up to the post.
    timeline: Option<Range<usize>>,
}

/// Finds the parts outside code fences; a `# ` line after `## History` is not the title.
fn layout(text: &str) -> Layout<'_> {
    let start = match read(text) {
        FmRead::Valid(fm) => fm.end,
        _ => 0,
    };
    let (mut title, mut body) = (None, start..text.len());
    let (mut history, mut rest, mut timeline): (Option<Range<usize>>, Option<Range<usize>>, _) =
        (None, None, None::<Range<usize>>);
    let mut fence = None;
    let mut at = start;
    for raw in text[start..].split_inclusive('\n') {
        let (from, line) = (at, raw.trim_end());
        at += raw.len();
        if let Some(f) = fence {
            if line.starts_with(f) {
                fence = None;
            }
        } else if let Some(f) = ["```", "~~~"].into_iter().find(|f| line.starts_with(f)) {
            fence = Some(f);
        } else if let Some(t) = &mut timeline {
            if line.starts_with("# ") || line.starts_with("## ") {
                t.end = from;
                break;
            }
        } else if line == "## Timeline" {
            match (&mut rest, &mut history) {
                (Some(r), _) => r.end = from,
                (None, Some(h)) => h.end = from,
                (None, None) => body.end = from,
            }
            timeline = Some(at..text.len());
        } else if line == "## History" {
            // The last one wins: an earlier one and what follows it are body text.
            body.end = from;
            rest = None;
            history = Some(at..text.len());
        } else if let (Some(h), None) = (&mut history, &rest)
            && (line.starts_with("# ") || line.starts_with("## "))
        {
            // A section added after the history, above the timeline.
            h.end = from;
            rest = Some(from..text.len());
        } else if title.is_none()
            && history.is_none()
            && let Some(t) = line.strip_prefix("# ")
        {
            title = Some(t.trim());
            body.start = at;
        }
    }
    Layout {
        title,
        body,
        history,
        rest,
        timeline,
    }
}

fn note(block: &str, tz: &TimeZone) -> Note {
    let mut lines = block.lines();
    let heading = lines.next().unwrap_or_default().trim_end();
    let stamp = heading.get(4..).unwrap_or_default().trim();
    let (stamp, auto) = match stamp.strip_suffix(" auto") {
        Some(s) => (s.trim_end(), true),
        None => (stamp, false),
    };
    let mut parts: [String; 3] = Default::default();
    let (mut place, mut extra, mut cur) = (Place::default(), Vec::new(), None);
    for line in lines {
        if let (Some(i), Some(c)) = (cur, line.strip_prefix("  ")) {
            parts[i] = format!("{}\n{c}", parts[i]);
            continue;
        }
        cur = None;
        let l = line.strip_prefix("- ").unwrap_or(line);
        let (l, b) = l.strip_prefix("**").map_or((l, ""), |l| (l, "**"));
        if let Some((label, t)) = l.split_once(':')
            && let Some(i) = ["doing", "next", "watch out"].iter().position(|x| {
                label
                    .strip_suffix(b)
                    .unwrap_or(label)
                    .eq_ignore_ascii_case(x)
            })
        {
            let t = t.strip_prefix(b).unwrap_or(t);
            parts[i] = t.strip_prefix(' ').unwrap_or(t).to_string();
            cur = Some(i);
        } else if let Some(pairs) = line
            .strip_prefix("<!-- where: ")
            .and_then(|r| r.trim_end().strip_suffix(" -->"))
        {
            place = where_line(pairs);
        } else if !line.trim().is_empty() {
            extra.push(line.to_string());
        }
    }
    let [doing, next, watch_out] = parts;
    let words: Vec<&str> = stamp.split_whitespace().collect();
    Note {
        heading: heading.to_string(),
        at: [2, 1]
            .into_iter()
            .find_map(|n| parse_stamp(&words.get(..n)?.join(" "), tz)),
        auto,
        doing,
        next,
        watch_out,
        place,
        extra,
    }
}

/// `k=v` pairs of a place line, values bare or quoted with `\"` and `\\`; unknown keys are ignored here.
fn where_line(pairs: &str) -> Place {
    let mut p = Place::default();
    let (mut pane, mut tab, mut workspace) = (None, None, None);
    let mut toks = vec![String::new()];
    let (mut quoted, mut escaped) = (false, false);
    for c in pairs.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => {
                escaped = true;
                continue;
            }
            '"' => {
                quoted = !quoted;
                continue;
            }
            ' ' if !quoted => {
                toks.push(String::new());
                continue;
            }
            _ => {}
        }
        toks.last_mut().unwrap().push(c);
    }
    for (k, v) in toks.iter().filter_map(|p| p.split_once('=')) {
        let v = Some(v.to_string());
        match k {
            "cwd" => p.cwd = v.map(PathBuf::from),
            "pane" => pane = v,
            "tab" => tab = v,
            "workspace" => workspace = v,
            "session" => p.session = v,
            _ => {}
        }
    }
    p.herdr = pane.map(|pane| HerdrPlace {
        pane,
        tab,
        workspace,
    });
    p
}
