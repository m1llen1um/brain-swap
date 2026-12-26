//! The herdr adapter: herdr runs through its public CLI only.

use crate::adapters::runner::{RunOutcome, RunResult, Runner};
use crate::core::env::Env;
use crate::core::model::{HerdrPlace, Place};
use serde_json::Value;
use std::cell::Cell;
use std::path::Path;
use std::time::Duration;

/// The timeout every herdr call asks for.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// The budget `locate` and `focus` share.
pub const BUDGET: Duration = Duration::from_secs(3);

/// A `Runner` over another that gives each call `min(timeout, left())`.
pub struct Budget<'a> {
    runner: &'a dyn Runner,
    left: Cell<Duration>,
}

impl<'a> Budget<'a> {
    pub fn new(runner: &'a dyn Runner, total: Duration) -> Budget<'a> {
        Budget {
            runner,
            left: Cell::new(total),
        }
    }

    pub fn left(&self) -> Duration {
        self.left.get()
    }
}

impl Runner for Budget<'_> {
    fn run(&self, args: &[&str], timeout: Duration) -> RunResult {
        if self.left().is_zero() {
            return RunResult {
                outcome: RunOutcome::TimedOut,
                took: Duration::ZERO,
            };
        }
        let r = self.runner.run(args, timeout.min(self.left()));
        self.left.set(self.left().saturating_sub(r.took));
        r
    }
}

/// The herdr part of a note's place at park time; runs no herdr command.
pub fn capture(env: &Env, _runner: &dyn Runner) -> Option<HerdrPlace> {
    let set = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
    if !env.herdr_active() {
        return None;
    }
    Some(HerdrPlace {
        pane: set(&env.herdr_pane_id)?,
        tab: set(&env.herdr_tab_id),
        workspace: set(&env.herdr_workspace_id),
    })
}

/// The current pane's `agent_session.value`; `None` outside herdr or on any failure.
pub fn pane_session(env: &Env, runner: &dyn Runner) -> Option<String> {
    pane_info(env, runner)?.session
}

/// The current pane's `terminal_title_stripped`; `None` outside herdr, for an empty title or
/// on any failure.
pub fn pane_title(env: &Env, runner: &dyn Runner) -> Option<String> {
    pane_info(env, runner)?.title
}

/// The session and title of one pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaneInfo {
    pub session: Option<String>,
    pub title: Option<String>,
}

/// The current pane's session and title from one `pane get`; `None` outside herdr or on any
/// failure.
pub fn pane_info(env: &Env, runner: &dyn Runner) -> Option<PaneInfo> {
    let pane = env.herdr_pane_id.as_deref().filter(|p| !p.is_empty());
    let pane = pane.filter(|_| env.herdr_active())?;
    let RunOutcome::Exited {
        code: Some(0),
        stdout,
        ..
    } = runner.run(&["pane", "get", pane], CALL_TIMEOUT).outcome
    else {
        return None;
    };
    let v: Value = serde_json::from_str(&stdout).ok()?;
    let p = PaneJson::from_response(&v)?;
    Some(PaneInfo {
        session: p.session().map(String::from),
        title: p.title().map(String::from),
    })
}

/// A tolerant reader over one herdr pane object; no serde-derived herdr types.
pub struct PaneJson<'a>(&'a Value);

impl<'a> PaneJson<'a> {
    /// The pane at `result.pane` of a `pane get` answer, else `None`.
    pub fn from_response(v: &'a Value) -> Option<PaneJson<'a>> {
        v.pointer("/result/pane")
            .filter(|p| p.is_object())
            .map(PaneJson)
    }

    /// A pane object taken from a list.
    pub fn new(v: &'a Value) -> PaneJson<'a> {
        PaneJson(v)
    }

    fn text(&self, path: &str) -> Option<&'a str> {
        self.0.pointer(path)?.as_str().filter(|s| !s.is_empty())
    }

    pub fn id(&self) -> Option<&str> {
        self.text("/pane_id")
    }

    pub fn tab(&self) -> Option<&str> {
        self.text("/tab_id")
    }

    pub fn workspace(&self) -> Option<&str> {
        self.text("/workspace_id")
    }

    /// `agent_session.value`, non-empty.
    pub fn session(&self) -> Option<&str> {
        self.text("/agent_session/value")
    }

    /// `terminal_title_stripped`, non-empty after trimming.
    pub fn title(&self) -> Option<&str> {
        self.text("/terminal_title_stripped")
            .map(str::trim)
            .filter(|t| !t.is_empty())
    }

    /// The `LivePane.agent` rule.
    pub fn has_agent(&self) -> bool {
        let status = self.0.get("agent_status").and_then(Value::as_str);
        self.0.get("agent").is_some()
            || self.0.get("agent_session").is_some()
            || status.is_some_and(|s| s != "unknown")
    }
}

/// The `workspace_id`s of a `workspace list` answer, in listed order.
pub fn workspace_ids(v: &Value) -> Vec<String> {
    let all = v.pointer("/result/workspaces").and_then(Value::as_array);
    let ids = all.into_iter().flatten();
    let ids = ids.filter_map(|w| w.get("workspace_id")?.as_str());
    ids.filter(|id| !id.is_empty()).map(String::from).collect()
}

/// The panes of a `pane list` answer, in listed order.
pub fn list_panes(v: &Value) -> Vec<PaneJson<'_>> {
    let all = v.pointer("/result/panes").and_then(Value::as_array);
    all.into_iter().flatten().map(PaneJson::new).collect()
}

/// Each listed pane with an ID of each workspace, in listed order, with its workspace, until
/// `visit` returns true; `Err` holds the status of a failed call.
fn walk_panes(
    runner: &dyn Runner,
    visit: &mut dyn FnMut(&PaneJson, &str) -> bool,
) -> Result<(), PaneStatus> {
    let list = |args: &[&str]| match runner.run(args, CALL_TIMEOUT).outcome {
        RunOutcome::Exited {
            code: Some(0),
            stdout,
            ..
        } => serde_json::from_str::<Value>(&stdout).map_err(|_| PaneStatus::Closed),
        RunOutcome::TimedOut => Err(PaneStatus::NotResponding),
        _ => Err(PaneStatus::Closed),
    };
    for ws in workspace_ids(&list(&["workspace", "list"])?) {
        let v = list(&["pane", "list", "--workspace", &ws])?;
        if list_panes(&v)
            .iter()
            .any(|p| p.id().is_some() && visit(p, &ws))
        {
            break;
        }
    }
    Ok(())
}

/// The moved search: the first listed pane running `session`; `Err` holds the status otherwise.
fn find_session(session: &str, runner: &dyn Runner) -> Result<LivePane, PaneStatus> {
    let mut found = None;
    walk_panes(runner, &mut |p, ws| {
        let hit = p.session() == Some(session);
        if hit {
            found = Some(LivePane {
                pane: p.id().unwrap_or_default().into(),
                tab: p.tab().unwrap_or_default().into(),
                workspace: p.workspace().unwrap_or(ws).into(),
                agent: p.has_agent(),
            });
        }
        hit
    })?;
    found.ok_or(PaneStatus::Closed)
}

/// A session a listed pane reports, with that pane's title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveSession {
    pub session: String,
    pub title: Option<String>,
}

/// The session every listed pane reports, as the moved search reads them, with the pane's
/// title: a session is live when it is in the list. `None` when herdr does not answer.
pub fn live_sessions(runner: &dyn Runner) -> Option<Vec<LiveSession>> {
    let mut all = Vec::new();
    walk_panes(runner, &mut |p, _| {
        all.extend(p.session().map(|s| LiveSession {
            session: s.to_string(),
            title: p.title().map(String::from),
        }));
        false
    })
    .ok()?;
    Some(all)
}

/// `error.code` of herdr's JSON stderr, else `None`.
pub fn error_code(stderr: &str) -> Option<String> {
    let v: Value = serde_json::from_str(stderr).ok()?;
    Some(v.pointer("/error/code")?.as_str()?.to_string())
}

/// A pane herdr answered for, with live IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LivePane {
    pub pane: String,
    pub tab: String,
    pub workspace: String,
    pub agent: bool,
}

/// What `locate` found for a note's place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaneStatus {
    Live(LivePane),
    Moved(LivePane),
    Closed,
    OutsideHerdr,
    NoPane,
    NotResponding,
    HerdrError(String),
}

impl PaneStatus {
    /// The `status` name of the `locate` and `jump` objects.
    pub fn json_status(&self) -> &'static str {
        match self {
            PaneStatus::Live(_) => "live",
            PaneStatus::Moved(_) => "moved",
            PaneStatus::Closed => "closed",
            PaneStatus::OutsideHerdr => "outside",
            PaneStatus::NoPane => "none",
            PaneStatus::NotResponding => "not_responding",
            PaneStatus::HerdrError(_) => "herdr_error",
        }
    }
}

/// Turns a note's place into a `PaneStatus`.
pub fn locate(place: &Place, env: &Env, runner: &dyn Runner) -> PaneStatus {
    if !env.herdr_active() {
        return PaneStatus::OutsideHerdr;
    }
    let Some(h) = &place.herdr else {
        return PaneStatus::NoPane;
    };
    let runner = &Budget::new(runner, BUDGET);
    let stdout = match runner.run(&["pane", "get", &h.pane], CALL_TIMEOUT).outcome {
        RunOutcome::Exited {
            code: Some(0),
            stdout,
            ..
        } => stdout,
        RunOutcome::TimedOut => return PaneStatus::NotResponding,
        RunOutcome::SpawnFailed(msg) => return PaneStatus::HerdrError(msg),
        RunOutcome::Exited { code, stderr, .. } => {
            if error_code(&stderr).as_deref() == Some("pane_not_found") {
                return match &place.session {
                    Some(s) => find_session(s, runner).map_or_else(|e| e, PaneStatus::Moved),
                    None => PaneStatus::Closed,
                };
            }
            let code = code.map_or("signal".into(), |c| c.to_string());
            let first = stderr.lines().find(|l| !l.trim().is_empty());
            return PaneStatus::HerdrError(first.map_or(format!("exit {code}"), String::from));
        }
    };
    let v: Value = serde_json::from_str(&stdout).unwrap_or_default();
    let Some(p) = PaneJson::from_response(&v) else {
        return PaneStatus::HerdrError("pane get: unreadable answer".into());
    };
    // The pane runs another session than the note's, or none: search as for a moved pane.
    if let Some(s) = &place.session
        && p.session() != Some(s)
    {
        return find_session(s, runner).map_or_else(|e| e, PaneStatus::Moved);
    }
    let or = |live: Option<&str>, stored: &Option<String>| {
        live.or(stored.as_deref()).unwrap_or_default().to_string()
    };
    let live = LivePane {
        pane: or(p.id(), &Some(h.pane.clone())),
        tab: or(p.tab(), &h.tab),
        workspace: or(p.workspace(), &h.workspace),
        agent: p.has_agent(),
    };
    match live.pane == h.pane {
        true => PaneStatus::Live(live),
        false => PaneStatus::Moved(live),
    }
}

/// How `focus` reached a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focused {
    Agent,
    Tab,
}

/// Why `focus` did not reach a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusError {
    Failed,
    NotResponding,
}

/// Focuses a located pane; herdr has no focus by pane ID.
pub fn focus(p: &LivePane, runner: &dyn Runner) -> Result<Focused, FocusError> {
    // Ok(true) on exit 0, Ok(false) on any other failure; stderr is never read.
    let ok = |args: &[&str]| match runner.run(args, CALL_TIMEOUT) {
        r if r.outcome == RunOutcome::TimedOut => Err(FocusError::NotResponding),
        r => Ok(r.succeeded()),
    };
    if p.agent && ok(&["agent", "focus", &p.pane])? {
        return Ok(Focused::Agent);
    }
    if ok(&["workspace", "focus", &p.workspace])? && ok(&["tab", "focus", &p.tab])? {
        return Ok(Focused::Tab);
    }
    Err(FocusError::Failed)
}

/// Where `start` opens its pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// A split to the right of the focused pane of the focused workspace.
    Pane,
    /// A new tab in the focused workspace.
    Tab,
    /// A new workspace.
    Workspace,
}

/// One call of `start`: its answer (null when not JSON), else `<command>: <why>`.
fn call(runner: &dyn Runner, args: &[&str]) -> Result<Value, String> {
    let why = match runner.run(args, CALL_TIMEOUT).outcome {
        RunOutcome::Exited {
            code: Some(0),
            stdout,
            ..
        } => return Ok(serde_json::from_str(&stdout).unwrap_or_default()),
        RunOutcome::TimedOut => "not responding".into(),
        RunOutcome::SpawnFailed(msg) => msg,
        RunOutcome::Exited { stderr, .. } => error_code(&stderr)
            .or_else(|| {
                stderr
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .map(Into::into)
            })
            .unwrap_or_else(|| "failed".into()),
    };
    Err(format!("{} {}: {why}", args[0], args[1]))
}

/// The ID of the focused workspace or pane in the answer to `workspace list` or `pane list`.
fn focused(runner: &dyn Runner, args: &[&str]) -> Result<String, String> {
    let kind = args[0];
    let v = call(runner, args)?;
    let list = v
        .pointer(&format!("/result/{kind}s"))
        .and_then(Value::as_array);
    let mut all = list.into_iter().flatten().filter(|x| x["focused"] == true);
    let id = all.find_map(|x| x[format!("{kind}_id")].as_str());
    id.map(String::from)
        .ok_or_else(|| format!("{kind} list: nothing focused"))
}

/// Opens a focused pane in `cwd` at `target` (a new workspace is labelled `label`) and runs
/// `command` in it, within a budget of its own; a create is never retried. `Err` names the
/// call that failed and why.
pub fn start(
    target: Target,
    cwd: &Path,
    label: &str,
    command: &str,
    runner: &dyn Runner,
) -> Result<(), String> {
    let runner = &Budget::new(runner, BUDGET);
    let (ws, pane);
    let (mut args, at) = match target {
        Target::Pane => {
            ws = focused(runner, &["workspace", "list"])?;
            pane = focused(runner, &["pane", "list", "--workspace", &ws])?;
            let split = vec!["pane", "split", &pane, "--direction", "right"];
            (split, "/result/pane/pane_id")
        }
        Target::Tab => {
            ws = focused(runner, &["workspace", "list"])?;
            let tab = vec!["tab", "create", "--workspace", &ws];
            (tab, "/result/root_pane/pane_id")
        }
        Target::Workspace => {
            let new = vec!["workspace", "create", "--label", label];
            (new, "/result/root_pane/pane_id")
        }
    };
    let cwd = cwd.to_string_lossy();
    args.extend(["--cwd", &cwd, "--focus"]);
    let answer = call(runner, &args)?;
    let new = answer.pointer(at).and_then(Value::as_str);
    let new = new.ok_or_else(|| format!("{} {}: unreadable answer", args[0], args[1]))?;
    call(runner, &["pane", "run", new, command]).map(|_| ())
}

/// The key binding with `command` as a TOML basic string.
pub fn key_snippet(command: &str) -> String {
    let command = command.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "# brain-swap: open the board in a popup (change the key if it collides)\n\
         [[keys.command]]\n\
         key = \"prefix+shift+b\"\n\
         type = \"popup\"\n\
         command = \"{command}\"\n\
         width = \"90%\"\n\
         height = \"90%\"\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str = include_str!("../../tests/fixtures/herdr/pane_agent.json");
    const SHELL: &str = include_str!("../../tests/fixtures/herdr/pane_shell.json");
    const NOT_FOUND: &str = include_str!("../../tests/fixtures/herdr/pane_not_found.stderr");

    fn json(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    fn with(s: &str, edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Value {
        let mut v = json(s);
        edit(v["result"]["pane"].as_object_mut().unwrap());
        v
    }

    #[test]
    fn pane_json_reads_agent_session_value() {
        let v = json(AGENT);
        let p = PaneJson::from_response(&v).unwrap();
        assert_eq!(p.session(), Some("55583127-a22a-49bc-a803-e777c377a595"));
    }

    #[test]
    fn ts9_2_shell_pane_has_no_session() {
        let v = json(SHELL);
        assert_eq!(PaneJson::from_response(&v).unwrap().session(), None);
    }

    #[test]
    fn ts9_2_empty_session_value_is_none() {
        let v = with(AGENT, |p| p["agent_session"]["value"] = "".into());
        assert_eq!(PaneJson::from_response(&v).unwrap().session(), None);
    }

    #[test]
    fn ts9_3_pane_json_reads_ids() {
        let v = json(AGENT);
        let p = PaneJson::from_response(&v).unwrap();
        assert_eq!(p.id(), Some("w4V:p9"));
        assert_eq!(p.tab(), Some("w4V:t1"));
        assert_eq!(p.workspace(), Some("w4V"));
    }

    #[test]
    fn ts9_3_from_response_needs_result_pane() {
        assert!(PaneJson::from_response(&json(r#"{"result":{}}"#)).is_none());
        assert!(PaneJson::from_response(&json("[]")).is_none());
    }

    #[test]
    fn ts9_3_agent_session_key_means_agent() {
        let v = with(AGENT, |p| {
            p.insert("agent_status".into(), "unknown".into());
        });
        assert!(PaneJson::from_response(&v).unwrap().has_agent());
    }

    #[test]
    fn ts9_3_agent_key_means_agent() {
        let v = with(SHELL, |p| {
            p.insert("agent".into(), "claude".into());
        });
        assert!(PaneJson::from_response(&v).unwrap().has_agent());
    }

    #[test]
    fn ts9_3_known_agent_status_means_agent() {
        let v = with(SHELL, |p| {
            p.insert("agent_status".into(), "working".into());
        });
        assert!(PaneJson::from_response(&v).unwrap().has_agent());
    }

    #[test]
    fn ts9_3_unknown_or_missing_status_means_no_agent() {
        let v = json(SHELL);
        assert!(!PaneJson::from_response(&v).unwrap().has_agent());
        let v = with(SHELL, |p| {
            p.remove("agent_status");
        });
        assert!(!PaneJson::from_response(&v).unwrap().has_agent());
    }

    #[test]
    fn ts9_3_error_code_reads_pane_not_found() {
        assert_eq!(error_code(NOT_FOUND), Some("pane_not_found".into()));
    }

    #[test]
    fn ts9_3_error_code_none_for_plain_text() {
        assert_eq!(error_code("herdr: cannot connect"), None);
        assert_eq!(error_code(""), None);
    }

    #[test]
    fn ts6_7_status_json_names() {
        let p = LivePane {
            pane: "w4V:p9".into(),
            tab: "w4V:t1".into(),
            workspace: "w4V".into(),
            agent: true,
        };
        let all = [
            PaneStatus::Live(p.clone()),
            PaneStatus::Moved(p),
            PaneStatus::Closed,
            PaneStatus::OutsideHerdr,
            PaneStatus::NoPane,
            PaneStatus::NotResponding,
            PaneStatus::HerdrError("x".into()),
        ];
        let names: Vec<_> = all.iter().map(PaneStatus::json_status).collect();
        assert_eq!(
            names,
            [
                "live",
                "moved",
                "closed",
                "outside",
                "none",
                "not_responding",
                "herdr_error"
            ]
        );
    }

    #[test]
    fn ts9_4_snippet_parses_as_a_herdr_key_command() {
        let v: toml::Value = toml::from_str(&key_snippet("/x/brain-swap")).unwrap();
        let k = &v["keys"]["command"][0];
        assert_eq!(k["key"].as_str(), Some("prefix+shift+b"));
        assert_eq!(k["type"].as_str(), Some("popup"));
        assert_eq!(k["command"].as_str(), Some("/x/brain-swap"));
        assert_eq!(k["width"].as_str(), Some("90%"));
        assert_eq!(k["height"].as_str(), Some("90%"));
    }

    #[test]
    fn ts9_4_command_is_escaped_as_toml_string() {
        let text = key_snippet("/a \"b\"\\c");
        assert!(text.contains(r#"command = "/a \"b\"\\c""#), "{text}");
        let v: toml::Value = toml::from_str(&text).unwrap();
        assert_eq!(
            v["keys"]["command"][0]["command"].as_str(),
            Some("/a \"b\"\\c")
        );
    }
}
