//! `capture` builds the herdr place from `HERDR_*` and runs no herdr command.
//! `pane_session` reads the current pane's agent session in at most one call.
//! `locate` turns a note's place into a `PaneStatus`; a live pane running another session than
//! the note's counts as moved.
//! `locate` and its callers share a 3 second budget, each call asking for `min(2 s, rest)`.
//! `focus` uses `agent focus` for an agent pane, else `workspace focus` then `tab focus`.
//! `start` opens a focused pane, tab or workspace and runs a command in it, on its own budget.
//! `live_sessions` lists the session of every pane, as the moved search reads them.

mod common;

use brain_swap::adapters::herdr::{
    BUDGET, Budget, CALL_TIMEOUT, FocusError, Focused, LivePane, LiveSession, PaneStatus, Target,
    capture, focus, list_panes, live_sessions, locate, pane_session, start, workspace_ids,
};
use brain_swap::adapters::runner::{Answer, FakeRunner, RunOutcome, Runner};
use brain_swap::core::env::Env;
use brain_swap::core::model::{HerdrPlace, Place};
use common::env::core_env;
use std::time::Duration;

const AGENT: &str = include_str!("fixtures/herdr/pane_agent.json");
const SHELL: &str = include_str!("fixtures/herdr/pane_shell.json");
const NOT_FOUND: &str = include_str!("fixtures/herdr/pane_not_found.stderr");

fn env(herdr: Option<&str>, pane: Option<&str>, tab: Option<&str>, ws: Option<&str>) -> Env {
    let mut env = core_env(std::path::Path::new("/nonexistent"), "2026-05-01 09:00");
    env.herdr_env = herdr.map(String::from);
    env.herdr_pane_id = pane.map(String::from);
    env.herdr_tab_id = tab.map(String::from);
    env.herdr_workspace_id = ws.map(String::from);
    env
}

#[test]
fn capture_builds_place_from_herdr_variables() {
    let fake = FakeRunner::new();
    let e = env(Some("1"), Some("w4V:p9"), Some("w4V:t1"), Some("w4V"));
    assert_eq!(
        capture(&e, &fake),
        Some(HerdrPlace {
            pane: "w4V:p9".into(),
            tab: Some("w4V:t1".into()),
            workspace: Some("w4V".into()),
        })
    );
    assert!(fake.calls().is_empty());
}

#[test]
fn no_capture_outside_herdr() {
    let fake = FakeRunner::new();
    let e = env(None, Some("w4V:p9"), Some("w4V:t1"), Some("w4V"));
    assert_eq!(capture(&e, &fake), None);
}

#[test]
fn herdr_env_must_be_1() {
    let fake = FakeRunner::new();
    for v in ["0", "true"] {
        let e = env(Some(v), Some("w4V:p9"), Some("w4V:t1"), Some("w4V"));
        assert_eq!(capture(&e, &fake), None, "HERDR_ENV={v}");
    }
}

#[test]
fn ts9_1_empty_tab_and_missing_workspace_are_absent() {
    let fake = FakeRunner::new();
    let e = env(Some("1"), Some("w4V:p9"), Some(""), None);
    assert_eq!(
        capture(&e, &fake),
        Some(HerdrPlace {
            pane: "w4V:p9".into(),
            tab: None,
            workspace: None,
        })
    );
}

#[test]
fn ts9_1_missing_pane_id_captures_nothing() {
    let fake = FakeRunner::new();
    let e = env(Some("1"), None, Some("w4V:t1"), None);
    assert_eq!(capture(&e, &fake), None);
}

fn in_pane() -> Env {
    env(Some("1"), Some("w4V:p9"), None, None)
}

fn answering(answer: Answer) -> FakeRunner {
    FakeRunner::new().on("pane get w4V:p9", answer)
}

#[test]
fn pane_session_returns_agent_session_value() {
    let fake = answering(Answer::ok(AGENT));
    assert_eq!(
        pane_session(&in_pane(), &fake),
        Some("55583127-a22a-49bc-a803-e777c377a595".into())
    );
    assert_eq!(fake.calls(), ["pane get w4V:p9"]);
    assert_eq!(fake.timeouts(), [Duration::from_secs(2)]);
}

#[test]
fn pane_without_agent_returns_none() {
    let fake = answering(Answer::ok(SHELL));
    assert_eq!(pane_session(&in_pane(), &fake), None);
    assert_eq!(fake.calls().len(), 1);
}

#[test]
fn pane_session_outside_herdr_calls_nothing() {
    let fake = FakeRunner::new();
    let e = env(None, Some("w4V:p9"), None, None);
    assert_eq!(pane_session(&e, &fake), None);
    assert!(fake.calls().is_empty());
}

#[test]
fn ts9_2_missing_pane_id_calls_nothing() {
    let fake = FakeRunner::new();
    let e = env(Some("1"), None, None, None);
    assert_eq!(pane_session(&e, &fake), None);
    assert!(fake.calls().is_empty());
}

#[test]
fn ts9_2_pane_not_found_returns_none() {
    let fake = answering(Answer::fail(1, NOT_FOUND));
    assert_eq!(pane_session(&in_pane(), &fake), None);
    assert_eq!(fake.calls().len(), 1);
}

#[test]
fn ts9_2_timeout_returns_none() {
    let fake = answering(Answer::Hang);
    assert_eq!(pane_session(&in_pane(), &fake), None);
    assert_eq!(fake.calls().len(), 1);
}

#[test]
fn ts9_2_unreadable_answer_returns_none() {
    let fake = answering(Answer::ok("not json"));
    assert_eq!(pane_session(&in_pane(), &fake), None);
    assert_eq!(fake.calls().len(), 1);
}

/// The place of W-12's second note in the example board.
fn w12_place() -> Place {
    Place {
        cwd: Some("/home/smilen/Work/ati.billing".into()),
        herdr: Some(HerdrPlace {
            pane: "w4V:p9".into(),
            tab: Some("w4V:t1".into()),
            workspace: Some("w4V".into()),
        }),
        session: Some("55583127-a22a-49bc-a803-e777c377a595".into()),
    }
}

fn in_herdr() -> Env {
    env(Some("1"), None, None, None)
}

/// `pane_agent.json` with its pane object edited.
fn agent_with(edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) -> String {
    let mut v: serde_json::Value = serde_json::from_str(AGENT).unwrap();
    edit(v["result"]["pane"].as_object_mut().unwrap());
    v.to_string()
}

fn live(status: PaneStatus) -> LivePane {
    match status {
        PaneStatus::Live(p) => p,
        other => panic!("expected Live, got {other:?}"),
    }
}

#[test]
fn outside_herdr_is_outside_without_call() {
    let fake = FakeRunner::new();
    let e = env(None, None, None, None);
    assert_eq!(locate(&w12_place(), &e, &fake), PaneStatus::OutsideHerdr);
    assert!(fake.calls().is_empty());
}

#[test]
fn pane_variables_alone_do_not_enable_herdr() {
    let fake = FakeRunner::new();
    let e = env(None, Some("w4V:p11"), None, None);
    assert_eq!(locate(&w12_place(), &e, &fake), PaneStatus::OutsideHerdr);
    assert!(fake.calls().is_empty());
}

#[test]
fn note_without_pane_is_no_pane_without_call() {
    let fake = FakeRunner::new();
    let place = Place {
        cwd: Some("/home/smilen/Work/private/brain-swap".into()),
        ..Place::default()
    };
    assert_eq!(locate(&place, &in_herdr(), &fake), PaneStatus::NoPane);
    assert!(fake.calls().is_empty());
}

#[test]
fn live_pane_is_live() {
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::ok(AGENT));
    assert_eq!(
        locate(&w12_place(), &in_herdr(), &fake),
        PaneStatus::Live(LivePane {
            pane: "w4V:p9".into(),
            tab: "w4V:t1".into(),
            workspace: "w4V".into(),
            agent: true,
        })
    );
    assert_eq!(fake.calls(), ["pane get w4V:p9"]);
    assert_eq!(fake.timeouts(), [Duration::from_secs(2)]);
}

#[test]
fn ts9_3_live_ids_win_over_stored() {
    let answer = agent_with(|p| p["tab_id"] = "w4V:t3".into());
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::ok(&answer));
    assert_eq!(live(locate(&w12_place(), &in_herdr(), &fake)).tab, "w4V:t3");
}

#[test]
fn ts9_3_live_shell_pane_has_no_agent() {
    let fake = FakeRunner::new().on("pane get w4V:p3", Answer::ok(SHELL));
    let place = Place {
        herdr: Some(HerdrPlace {
            pane: "w4V:p3".into(),
            tab: None,
            workspace: None,
        }),
        ..Place::default()
    };
    let p = live(locate(&place, &in_herdr(), &fake));
    assert_eq!(p.tab, "w4V:t2");
    assert!(!p.agent);
}

#[test]
fn ts9_3_live_answer_without_tab_keeps_stored_tab() {
    let answer = agent_with(|p| {
        p.remove("tab_id");
    });
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::ok(&answer));
    assert_eq!(live(locate(&w12_place(), &in_herdr(), &fake)).tab, "w4V:t1");
}

#[test]
fn ts9_3_unreadable_live_answer_is_herdr_error() {
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::ok("not json"));
    assert_eq!(
        locate(&w12_place(), &in_herdr(), &fake),
        PaneStatus::HerdrError("pane get: unreadable answer".into())
    );
}

#[test]
fn old_id_of_moved_pane_is_moved() {
    let answer = agent_with(|p| {
        p["pane_id"] = "w7Q:p2".into();
        p["tab_id"] = "w7Q:t1".into();
        p["workspace_id"] = "w7Q".into();
    });
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::ok(&answer));
    assert_eq!(
        locate(&w12_place(), &in_herdr(), &fake),
        PaneStatus::Moved(LivePane {
            pane: "w7Q:p2".into(),
            tab: "w7Q:t1".into(),
            workspace: "w7Q".into(),
            agent: true,
        })
    );
    assert_eq!(fake.calls(), ["pane get w4V:p9"]);
}

/// `locate` of the W-12 place against one `pane get w4V:p9` answer, with the calls made.
fn locate_failing(place: &Place, answer: Answer) -> (PaneStatus, Vec<String>) {
    let fake = FakeRunner::new().on("pane get w4V:p9", answer);
    let status = locate(place, &in_herdr(), &fake);
    (status, fake.calls())
}

#[test]
fn pane_not_found_without_session_is_closed() {
    let place = Place {
        session: None,
        ..w12_place()
    };
    let (status, calls) = locate_failing(&place, Answer::fail(1, NOT_FOUND));
    assert_eq!(status, PaneStatus::Closed);
    assert_eq!(calls, ["pane get w4V:p9"]);
}

#[test]
fn pane_get_timeout_is_not_responding() {
    let (status, calls) = locate_failing(&w12_place(), Answer::Hang);
    assert_eq!(status, PaneStatus::NotResponding);
    assert_eq!(calls, ["pane get w4V:p9"]);
}

#[test]
fn ts9_3_other_error_is_herdr_error_with_first_line() {
    let json = "{\"error\":{\"code\":\"internal\",\"message\":\"socket closed\"}}";
    let (status, calls) = locate_failing(&w12_place(), Answer::fail(1, &format!("{json}\ntrace")));
    assert_eq!(status, PaneStatus::HerdrError(json.into()));
    assert_eq!(calls, ["pane get w4V:p9"]);
}

#[test]
fn ts9_3_plain_text_error_is_herdr_error() {
    let answer = Answer::fail(2, "cannot connect to server\n");
    let (status, calls) = locate_failing(&w12_place(), answer);
    assert_eq!(
        status,
        PaneStatus::HerdrError("cannot connect to server".into())
    );
    assert_eq!(calls, ["pane get w4V:p9"]);
}

#[test]
fn ts9_3_empty_stderr_error_names_exit_code() {
    let (status, calls) = locate_failing(&w12_place(), Answer::fail(2, ""));
    assert_eq!(status, PaneStatus::HerdrError("exit 2".into()));
    assert_eq!(calls, ["pane get w4V:p9"]);
}

#[test]
fn ts9_3_spawn_failure_is_herdr_error() {
    let msg = "No such file or directory (os error 2)";
    let (status, calls) = locate_failing(&w12_place(), Answer::SpawnFailed(msg.into()));
    assert_eq!(status, PaneStatus::HerdrError(msg.into()));
    assert_eq!(calls, ["pane get w4V:p9"]);
}

const WS_LIST: &str = include_str!("fixtures/herdr/workspace_list.json");
const PANES_W4V: &str = include_str!("fixtures/herdr/pane_list_w4V.json");
const PANES_W7Q: &str = include_str!("fixtures/herdr/pane_list_w7Q.json");
const FOUR: [&str; 4] = [
    "pane get w4V:p9",
    "workspace list",
    "pane list --workspace w4V",
    "pane list --workspace w7Q",
];

/// The moved answers: `w4V:p9` closed, its session running in `w7Q:p2`.
fn moved() -> FakeRunner {
    FakeRunner::new()
        .on("pane get w4V:p9", Answer::fail(1, NOT_FOUND))
        .on("workspace list", Answer::ok(WS_LIST))
        .on("pane list --workspace w4V", Answer::ok(PANES_W4V))
        .on("pane list --workspace w7Q", Answer::ok(PANES_W7Q))
}

/// A `pane list` fixture with its `result.panes` array edited.
fn panes_with(s: &str, edit: impl FnOnce(&mut Vec<serde_json::Value>)) -> String {
    let mut v: serde_json::Value = serde_json::from_str(s).unwrap();
    edit(v["result"]["panes"].as_array_mut().unwrap());
    v.to_string()
}

fn search(fake: &dyn Runner) -> PaneStatus {
    locate(&w12_place(), &in_herdr(), fake)
}

#[test]
fn moved_pane_found_by_session() {
    let fake = moved();
    assert_eq!(
        search(&fake),
        PaneStatus::Moved(LivePane {
            pane: "w7Q:p2".into(),
            tab: "w7Q:t1".into(),
            workspace: "w7Q".into(),
            agent: true,
        })
    );
    assert_eq!(fake.calls(), FOUR);
}

#[test]
fn ts9_3_moved_search_stops_at_first_match() {
    let w4v = panes_with(PANES_W4V, |panes| {
        let mut p = panes[1].clone();
        p["pane_id"] = "w4V:p12".into();
        p["agent_session"]["value"] = "55583127-a22a-49bc-a803-e777c377a595".into();
        panes.push(p);
    });
    let fake = moved().on("pane list --workspace w4V", Answer::ok(&w4v));
    match search(&fake) {
        PaneStatus::Moved(p) => assert_eq!(p.pane, "w4V:p12"),
        other => panic!("expected Moved, got {other:?}"),
    }
    assert_eq!(fake.calls(), FOUR[..3]);
}

#[test]
fn no_pane_with_the_session_is_closed() {
    let shell = panes_with(PANES_W7Q, |panes| {
        panes[0] = serde_json::json!({
            "agent_status": "unknown",
            "pane_id": "w7Q:p2",
            "tab_id": "w7Q:t1",
            "workspace_id": "w7Q"
        });
    });
    let fake = moved().on("pane list --workspace w7Q", Answer::ok(&shell));
    assert_eq!(search(&fake), PaneStatus::Closed);
    assert_eq!(fake.calls(), FOUR);
}

#[test]
fn live_sessions_lists_the_session_of_every_pane_of_every_workspace() {
    let fake = moved();
    assert_eq!(
        live_sessions(&fake),
        Some(vec![
            LiveSession {
                session: "9b1e04d2-5c1f-4b0e-8a57-0d3c2f6e1a90".to_string(),
                title: None,
            },
            LiveSession {
                session: "55583127-a22a-49bc-a803-e777c377a595".to_string(),
                title: None,
            },
        ])
    );
    assert_eq!(fake.calls(), FOUR[1..]);
}

#[test]
fn live_sessions_is_none_when_herdr_does_not_answer() {
    for (call, answer) in [
        ("workspace list", Answer::Hang),
        ("workspace list", Answer::fail(1, "x")),
        ("pane list --workspace w7Q", Answer::Hang),
        ("workspace list", Answer::SpawnFailed("no herdr".into())),
    ] {
        let fake = moved().on(call, answer.clone());
        assert_eq!(live_sessions(&fake), None, "{call} {answer:?}");
    }
}

#[test]
fn ts9_3_hang_in_workspace_list_is_not_responding() {
    let fake = moved().on("workspace list", Answer::Hang);
    assert_eq!(search(&fake), PaneStatus::NotResponding);
    assert_eq!(fake.calls(), FOUR[..2]);
}

#[test]
fn ts9_3_hang_in_pane_list_is_not_responding() {
    let fake = moved().on("pane list --workspace w7Q", Answer::Hang);
    assert_eq!(search(&fake), PaneStatus::NotResponding);
    assert_eq!(fake.calls(), FOUR);
}

#[test]
fn ts9_3_failed_workspace_list_ends_as_closed() {
    let fake = moved().on("workspace list", Answer::fail(1, "x"));
    assert_eq!(search(&fake), PaneStatus::Closed);
    assert_eq!(fake.calls(), FOUR[..2]);
}

#[test]
fn ts9_3_failed_pane_list_ends_search_as_closed() {
    let fake = moved().on("pane list --workspace w4V", Answer::fail(1, "x"));
    assert_eq!(search(&fake), PaneStatus::Closed);
    assert_eq!(fake.calls(), FOUR[..3]);
}

#[test]
fn ts9_3_list_readers_follow_sp4_samples() {
    let v: serde_json::Value = serde_json::from_str(WS_LIST).unwrap();
    assert_eq!(workspace_ids(&v), ["w4V", "w7Q"]);
    let v: serde_json::Value = serde_json::from_str(PANES_W7Q).unwrap();
    let panes = list_panes(&v);
    assert_eq!(panes.len(), 1);
    assert_eq!(panes[0].id(), Some("w7Q:p2"));
    assert_eq!(
        panes[0].session(),
        Some("55583127-a22a-49bc-a803-e777c377a595")
    );
}

#[test]
fn ts9_3_moved_pane_without_workspace_key_takes_listed_workspace() {
    let w7q = panes_with(PANES_W7Q, |panes| {
        panes[0].as_object_mut().unwrap().remove("workspace_id");
    });
    let fake = moved().on("pane list --workspace w7Q", Answer::ok(&w7q));
    match search(&fake) {
        PaneStatus::Moved(p) => assert_eq!(p.workspace, "w7Q"),
        other => panic!("expected Moved, got {other:?}"),
    }
    assert_eq!(fake.calls(), FOUR);
}

/// The moved answers, but `w4V:p9` is live and runs `pane` instead.
fn replaced(pane: &str) -> FakeRunner {
    moved().on("pane get w4V:p9", Answer::ok(pane))
}

#[test]
fn live_pane_running_another_session_gives_the_pane_with_the_note_session() {
    let other = agent_with(|p| {
        p["agent_session"]["value"] = "9b1e04d2-5c1f-4b0e-8a57-0d3c2f6e1a90".into();
    });
    let fake = replaced(&other);
    match search(&fake) {
        PaneStatus::Moved(p) => assert_eq!(p.pane, "w7Q:p2"),
        other => panic!("expected Moved, got {other:?}"),
    }
    assert_eq!(fake.calls(), FOUR);
}

#[test]
fn live_pane_running_another_session_and_no_pane_with_the_note_session_is_closed() {
    let other = agent_with(|p| {
        p["agent_session"]["value"] = "9b1e04d2-5c1f-4b0e-8a57-0d3c2f6e1a90".into();
    });
    let fake = replaced(&other).on(
        "pane list --workspace w7Q",
        Answer::ok(r#"{"result":{"panes":[]}}"#),
    );
    assert_eq!(search(&fake), PaneStatus::Closed);
    assert_eq!(fake.calls(), FOUR);
}

#[test]
fn live_pane_without_agent_session_counts_as_another_session() {
    for edit in [
        |p: &mut serde_json::Map<String, serde_json::Value>| {
            p.remove("agent_session");
        },
        |p: &mut serde_json::Map<String, serde_json::Value>| {
            p["agent_session"]["value"] = "".into();
        },
    ] {
        let fake = replaced(&agent_with(edit));
        assert!(matches!(search(&fake), PaneStatus::Moved(_)));
        assert_eq!(fake.calls(), FOUR);
    }
}

#[test]
fn note_without_session_trusts_the_live_pane_whatever_it_runs() {
    let other = agent_with(|p| {
        p["agent_session"]["value"] = "9b1e04d2-5c1f-4b0e-8a57-0d3c2f6e1a90".into();
    });
    let fake = FakeRunner::new().on("pane get w4V:p9", Answer::ok(&other));
    let place = Place {
        session: None,
        ..w12_place()
    };
    assert!(matches!(
        locate(&place, &in_herdr(), &fake),
        PaneStatus::Live(_)
    ));
    assert_eq!(fake.calls(), ["pane get w4V:p9"]);
}

#[test]
fn search_after_a_mismatch_shares_the_locate_budget() {
    let other = agent_with(|p| {
        p.remove("agent_session");
    });
    let fake = replaced(&other)
        .on("pane get w4V:p9", Answer::ok(&other).taking(ms(1500)))
        .on("workspace list", Answer::Hang);
    assert_eq!(search(&fake), PaneStatus::NotResponding);
    assert_eq!(fake.timeouts(), [ms(2000), ms(1500)]);
}

const WS_FOCUSED: &str = include_str!("fixtures/herdr/workspace_list_focused.json");
const PANES_FOCUSED: &str = include_str!("fixtures/herdr/pane_list_focused.json");
const SPLIT: &str = include_str!("fixtures/herdr/pane_split.json");
const TAB_CREATED: &str = include_str!("fixtures/herdr/tab_created.json");
const WS_CREATED: &str = include_str!("fixtures/herdr/workspace_created.json");
const RESUME: &str = "claude --resume 55583127-a22a-49bc-a803-e777c377a595";
const SPLIT_CALL: &str = "pane split w7E:p2 --direction right --cwd /work/w4 --focus";

/// The answers of the create flow in the focused workspace `w7E`, whose focused pane is `w7E:p2`.
fn creating() -> FakeRunner {
    FakeRunner::new()
        .on("workspace list", Answer::ok(WS_FOCUSED))
        .on("pane list --workspace w7E", Answer::ok(PANES_FOCUSED))
        .on(SPLIT_CALL, Answer::ok(SPLIT))
        .on(
            "tab create --workspace w7E --cwd /work/w4 --focus",
            Answer::ok(TAB_CREATED),
        )
        .on(
            "workspace create --label W-12 --cwd /work/w4 --focus",
            Answer::ok(WS_CREATED),
        )
        .on(&format!("pane run w7P:p3 {RESUME}"), Answer::ok(""))
        .on(&format!("pane run w7P:p2 {RESUME}"), Answer::ok(""))
        .on(&format!("pane run w7P:p1 {RESUME}"), Answer::ok(""))
}

fn start_in(target: Target, fake: &dyn Runner) -> Result<(), String> {
    start(
        target,
        std::path::Path::new("/work/w4"),
        "W-12",
        RESUME,
        fake,
    )
}

#[test]
fn new_pane_splits_the_focused_pane_of_the_focused_workspace_and_runs_there() {
    let fake = creating();
    assert_eq!(start_in(Target::Pane, &fake), Ok(()));
    assert_eq!(
        fake.calls(),
        [
            "workspace list",
            "pane list --workspace w7E",
            SPLIT_CALL,
            &format!("pane run w7P:p3 {RESUME}"),
        ]
    );
}

#[test]
fn new_tab_opens_in_the_focused_workspace_and_runs_in_its_pane() {
    let fake = creating();
    assert_eq!(start_in(Target::Tab, &fake), Ok(()));
    assert_eq!(
        fake.calls(),
        [
            "workspace list",
            "tab create --workspace w7E --cwd /work/w4 --focus",
            &format!("pane run w7P:p2 {RESUME}"),
        ]
    );
}

#[test]
fn new_workspace_is_labelled_with_the_card_id_and_runs_in_its_pane() {
    let fake = creating();
    assert_eq!(start_in(Target::Workspace, &fake), Ok(()));
    assert_eq!(
        fake.calls(),
        [
            "workspace create --label W-12 --cwd /work/w4 --focus",
            &format!("pane run w7P:p1 {RESUME}"),
        ]
    );
}

#[test]
fn run_command_is_one_argument() {
    struct Argv(std::cell::RefCell<Vec<Vec<String>>>, FakeRunner);
    impl Runner for Argv {
        fn run(&self, args: &[&str], t: Duration) -> brain_swap::adapters::runner::RunResult {
            self.0
                .borrow_mut()
                .push(args.iter().map(|a| a.to_string()).collect());
            self.1.run(args, t)
        }
    }
    let argv = Argv(Default::default(), creating());
    start_in(Target::Workspace, &argv).unwrap();
    assert_eq!(argv.0.borrow()[1], ["pane", "run", "w7P:p1", RESUME]);
}

#[test]
fn failed_create_is_not_retried_and_runs_nothing() {
    let err = r#"{"error":{"code":"pane_not_found","message":"pane w7E:p2 not found"}}"#;
    let fake = creating().on(SPLIT_CALL, Answer::fail(1, err));
    assert_eq!(
        start_in(Target::Pane, &fake),
        Err("pane split: pane_not_found".into())
    );
    assert_eq!(fake.calls().last().unwrap(), SPLIT_CALL);
    assert_eq!(fake.calls().len(), 3);
}

#[test]
fn failed_run_is_an_error() {
    let fake = creating().on(
        &format!("pane run w7P:p1 {RESUME}"),
        Answer::fail(1, "no such pane\n"),
    );
    assert_eq!(
        start_in(Target::Workspace, &fake),
        Err("pane run: no such pane".into())
    );
}

#[test]
fn no_focused_pane_creates_nothing() {
    let none = PANES_FOCUSED.replace("\"focused\":true", "\"focused\":false");
    let fake = creating().on("pane list --workspace w7E", Answer::ok(&none));
    assert_eq!(
        start_in(Target::Pane, &fake),
        Err("pane list: nothing focused".into())
    );
    assert_eq!(fake.calls().len(), 2);
}

#[test]
fn no_focused_workspace_creates_nothing() {
    let none = WS_FOCUSED.replace("\"focused\":true", "\"focused\":false");
    let fake = creating().on("workspace list", Answer::ok(&none));
    assert_eq!(
        start_in(Target::Tab, &fake),
        Err("workspace list: nothing focused".into())
    );
    assert_eq!(fake.calls(), ["workspace list"]);
}

#[test]
fn unreadable_create_answer_runs_nothing() {
    let fake = creating().on(SPLIT_CALL, Answer::ok("not json"));
    assert_eq!(
        start_in(Target::Pane, &fake),
        Err("pane split: unreadable answer".into())
    );
    assert_eq!(fake.calls().len(), 3);
}

#[test]
fn create_flow_runs_within_its_own_budget() {
    let fake = creating()
        .on("workspace list", Answer::ok(WS_FOCUSED).taking(ms(1200)))
        .on(
            "pane list --workspace w7E",
            Answer::ok(PANES_FOCUSED).taking(ms(1200)),
        )
        .on(SPLIT_CALL, Answer::Hang);
    assert_eq!(
        start_in(Target::Pane, &fake),
        Err("pane split: not responding".into())
    );
    assert_eq!(fake.timeouts(), [ms(2000), ms(1800), ms(600)]);
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn ts9_3_call_timeout_is_min_of_2s_and_rest() {
    let fake = FakeRunner::new().on("workspace list", Answer::ok(WS_LIST).taking(ms(1200)));
    let budget = Budget::new(&fake, BUDGET);
    budget.run(&["workspace", "list"], CALL_TIMEOUT);
    budget.run(&["workspace", "list"], CALL_TIMEOUT);
    assert_eq!(fake.timeouts(), [ms(2000), ms(1800)]);
    assert_eq!(budget.left(), ms(600));
}

#[test]
fn ts9_3_spent_budget_times_out_without_calling() {
    let fake = FakeRunner::new().on("workspace list", Answer::ok(WS_LIST).taking(ms(1500)));
    let budget = Budget::new(&fake, BUDGET);
    budget.run(&["workspace", "list"], CALL_TIMEOUT);
    budget.run(&["workspace", "list"], CALL_TIMEOUT);
    let third = budget.run(&["workspace", "list"], CALL_TIMEOUT);
    assert_eq!(third.outcome, RunOutcome::TimedOut);
    assert_eq!(third.took, Duration::ZERO);
    assert_eq!(fake.calls().len(), 2);
}

#[test]
fn locate_ends_the_moved_search_at_3_seconds() {
    let fake = FakeRunner::new()
        .on(
            "pane get w4V:p9",
            Answer::fail(1, NOT_FOUND).taking(ms(1200)),
        )
        .on("workspace list", Answer::ok(WS_LIST).taking(ms(1000)))
        .on(
            "pane list --workspace w4V",
            Answer::ok(PANES_W4V).taking(ms(500)),
        )
        .on(
            "pane list --workspace w7Q",
            Answer::ok(PANES_W7Q).taking(ms(500)),
        );
    let summed = Summed(&fake, Default::default());
    assert_eq!(search(&summed), PaneStatus::NotResponding);
    assert_eq!(fake.timeouts(), [ms(2000), ms(1800), ms(800), ms(300)]);
    assert_eq!(summed.1.get(), ms(3000));
}

/// Passes calls through and sums their `took`.
struct Summed<'a>(&'a FakeRunner, std::cell::Cell<Duration>);

impl Runner for Summed<'_> {
    fn run(&self, args: &[&str], timeout: Duration) -> brain_swap::adapters::runner::RunResult {
        let r = self.0.run(args, timeout);
        self.1.set(self.1.get() + r.took);
        r
    }
}

#[test]
fn ts9_3_outer_budget_shortens_locate() {
    let fake = FakeRunner::new()
        .on("workspace list", Answer::ok(WS_LIST).taking(ms(2500)))
        .on("pane get w4V:p9", Answer::ok(AGENT));
    let budget = Budget::new(&fake, BUDGET);
    budget.run(&["workspace", "list"], ms(3000));
    let status = locate(&w12_place(), &in_herdr(), &budget);
    assert!(matches!(status, PaneStatus::Live(_)), "{status:?}");
    assert_eq!(fake.timeouts()[1], ms(500));
}

#[test]
fn ts9_3_budget_constants() {
    assert_eq!(BUDGET, Duration::from_secs(3));
    assert_eq!(CALL_TIMEOUT, Duration::from_secs(2));
}

fn w4v_p9(agent: bool) -> LivePane {
    LivePane {
        pane: "w4V:p9".into(),
        tab: "w4V:t1".into(),
        workspace: "w4V".into(),
        agent,
    }
}

const AGENT_FOCUS: &str = "agent focus w4V:p9";
const WS_FOCUS: &str = "workspace focus w4V";
const TAB_FOCUS: &str = "tab focus w4V:t1";

#[test]
fn agent_pane_is_focused_with_agent_focus() {
    let fake = FakeRunner::new().on(AGENT_FOCUS, Answer::ok(""));
    assert_eq!(focus(&w4v_p9(true), &fake), Ok(Focused::Agent));
    assert_eq!(fake.calls(), [AGENT_FOCUS]);
}

#[test]
fn pane_without_agent_focuses_workspace_then_tab() {
    let fake = FakeRunner::new()
        .on(WS_FOCUS, Answer::ok(""))
        .on(TAB_FOCUS, Answer::ok(""));
    assert_eq!(focus(&w4v_p9(false), &fake), Ok(Focused::Tab));
    assert_eq!(fake.calls(), [WS_FOCUS, TAB_FOCUS]);
}

#[test]
fn failed_agent_focus_falls_back_to_tab() {
    let fake = FakeRunner::new()
        .on(AGENT_FOCUS, Answer::fail(1, "x"))
        .on(WS_FOCUS, Answer::ok(""))
        .on(TAB_FOCUS, Answer::ok(""));
    assert_eq!(focus(&w4v_p9(true), &fake), Ok(Focused::Tab));
    assert_eq!(fake.calls(), [AGENT_FOCUS, WS_FOCUS, TAB_FOCUS]);
}

#[test]
fn ts9_3_failed_workspace_focus_is_focus_failed() {
    let fake = FakeRunner::new().on(WS_FOCUS, Answer::fail(1, "x"));
    assert_eq!(focus(&w4v_p9(false), &fake), Err(FocusError::Failed));
    assert_eq!(fake.calls(), [WS_FOCUS]);
}

#[test]
fn ts9_3_failed_tab_focus_is_focus_failed() {
    let fake = FakeRunner::new()
        .on(WS_FOCUS, Answer::ok(""))
        .on(TAB_FOCUS, Answer::fail(1, "x"));
    assert_eq!(focus(&w4v_p9(false), &fake), Err(FocusError::Failed));
    assert_eq!(fake.calls(), [WS_FOCUS, TAB_FOCUS]);
}

#[test]
fn ts9_3_spawn_failure_in_focus_is_focus_failed() {
    let spawn = || Answer::SpawnFailed("x".into());
    let fake = FakeRunner::new()
        .on(AGENT_FOCUS, spawn())
        .on(WS_FOCUS, spawn())
        .on(TAB_FOCUS, spawn());
    assert_eq!(focus(&w4v_p9(true), &fake), Err(FocusError::Failed));
    assert_eq!(fake.calls(), [AGENT_FOCUS, WS_FOCUS]);
}

#[test]
fn ts9_3_agent_focus_timeout_is_not_responding() {
    let fake = FakeRunner::new().on(AGENT_FOCUS, Answer::Hang);
    assert_eq!(focus(&w4v_p9(true), &fake), Err(FocusError::NotResponding));
    assert_eq!(fake.calls(), [AGENT_FOCUS]);
}

#[test]
fn ts9_3_workspace_focus_timeout_is_not_responding() {
    let fake = FakeRunner::new().on(WS_FOCUS, Answer::Hang);
    assert_eq!(focus(&w4v_p9(false), &fake), Err(FocusError::NotResponding));
    assert_eq!(fake.calls(), [WS_FOCUS]);
}

#[test]
fn ts9_3_tab_focus_timeout_is_not_responding() {
    let fake = FakeRunner::new()
        .on(WS_FOCUS, Answer::ok(""))
        .on(TAB_FOCUS, Answer::Hang);
    assert_eq!(focus(&w4v_p9(false), &fake), Err(FocusError::NotResponding));
    assert_eq!(fake.calls(), [WS_FOCUS, TAB_FOCUS]);
}

#[test]
fn moved_pane_is_focused_by_its_new_id() {
    let fake = FakeRunner::new().on("agent focus w7Q:p2", Answer::ok(""));
    let p = LivePane {
        pane: "w7Q:p2".into(),
        tab: "w7Q:t1".into(),
        workspace: "w7Q".into(),
        agent: true,
    };
    assert_eq!(focus(&p, &fake), Ok(Focused::Agent));
    assert_eq!(fake.calls(), ["agent focus w7Q:p2"]);
}

#[test]
fn ts9_3_locate_and_focus_share_the_budget() {
    let fake = FakeRunner::new()
        .on("pane get w4V:p9", Answer::ok(AGENT).taking(ms(1500)))
        .on(AGENT_FOCUS, Answer::Hang);
    let budget = Budget::new(&fake, BUDGET);
    let PaneStatus::Live(p) = locate(&w12_place(), &in_herdr(), &budget) else {
        panic!("expected Live");
    };
    assert_eq!(focus(&p, &budget), Err(FocusError::NotResponding));
    assert_eq!(fake.calls(), ["pane get w4V:p9", AGENT_FOCUS]);
    assert_eq!(fake.timeouts()[1], ms(1500));
}
