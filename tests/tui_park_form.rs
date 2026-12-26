//! The park form of card detail: filled from the latest note, saved as a new note in its place.

mod common;

use brain_swap::adapters::runner::{Answer, FakeRunner};
use brain_swap::core::config::load;
use brain_swap::core::env::Env;
use brain_swap::core::model::{CardId, HerdrPlace, Place};
use brain_swap::core::session::read_reference;
use brain_swap::tui::Prepared;
use brain_swap::tui::app::{App, Draft, Effect, Input, Mode, ParkForm, Selection};
use brain_swap::tui::runtime::Runtime;
use common::tui::{
    Desk, FakeGuard, NoLauncher, TuiFixture, assert_modal_no_colour, fake_runtime,
    fake_runtime_desk, key, modal, modal_area, press, render, rows,
};
use ratatui::backend::TestBackend;
use std::fs;

const W15: CardId = CardId {
    letter: 'W',
    number: 15,
};
const SESSION: &str = "55583127-a22a-49bc-a803-e777c377a595";
const WHERE: &str = "<!-- where: cwd=/w/p pane=w4V:p9 tab=w4V:t1 workspace=w4V session=55583127-a22a-49bc-a803-e777c377a595 -->";

/// W-15 in Doing with one note per `(heading suffix, doing, next, watch out, where line)`.
fn card(notes: &[(&str, &str, &str, &str, &str)]) -> String {
    let mut text = "---\ncolumn: Doing\ntemplate: Feature\ncreated: 2026-10-08T08:00:00+03:00\n---\n# park from detail\n\n## Timeline\n".to_string();
    for (i, (auto, doing, next, watch, place)) in notes.iter().enumerate() {
        text += &format!(
            "\n### 2026-10-08T1{i}:00:00+03:00{auto}\n- Doing: {doing}\n- Next: {next}\n- Watch out: {watch}\n"
        );
        if !place.is_empty() {
            text += &format!("{place}\n");
        }
    }
    text
}

/// The note "Doing: a / Next: b / Watch out: c" in place P (`WHERE`).
fn abc() -> String {
    card(&[("", "a", "b", "c", WHERE)])
}

fn fixture(text: &str) -> TuiFixture {
    let fx = TuiFixture::new(Some("work_example"));
    fs::write(fx.board_dir.join("W-15.md"), text).unwrap();
    fx
}

fn on_w15(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(W15),
    };
    app
}

/// The park form over card detail of W-15.
fn form(fx: &TuiFixture) -> App {
    let mut app = on_w15(fx);
    press(&mut app, &["o", "p"]);
    app
}

fn parts(app: &App) -> [String; 3] {
    match &app.mode {
        Mode::ParkForm { form, .. } => form.parts.clone(),
        m => panic!("no park form: {m:?}"),
    }
}

fn runtime_in(fx: &TuiFixture, env: &Env, runner: FakeRunner) -> Runtime<TestBackend> {
    let prepared = Prepared {
        app: on_w15(fx),
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    let desk = Desk {
        opener: Default::default(),
        clipboard: Default::default(),
    };
    let (launcher, guard) = (Box::new(NoLauncher), FakeGuard::default());
    fake_runtime_desk(
        env,
        prepared,
        80,
        24,
        launcher,
        guard,
        Box::new(runner),
        desk,
    )
    .0
}

fn runtime(fx: &TuiFixture) -> Runtime<TestBackend> {
    let prepared = Prepared {
        app: on_w15(fx),
        config: Some(load(&fx.env).unwrap().config),
        templates: Vec::new(),
    };
    fake_runtime(&fx.env, prepared, 80, 24).0
}

fn keys(rt: &mut Runtime<TestBackend>, keys: &[&str]) {
    for k in keys {
        assert_eq!(rt.dispatch(Input::Key(key(k))), None, "{k}");
    }
}

fn file(fx: &TuiFixture) -> String {
    fs::read_to_string(fx.board_dir.join("W-15.md")).unwrap()
}

#[test]
fn the_form_holds_the_latest_note_parts() {
    let fx = fixture(&card(&[
        ("", "x", "y", "z", ""),
        ("", "a", "b", "c", WHERE),
    ]));
    let app = form(&fx);
    assert_eq!(parts(&app), ["a", "b", "c"]);
    let buf = render(&app, 80, 24);
    assert_modal_no_colour(&buf);
    assert_eq!(
        modal(&buf)[..4],
        [
            " park a note on W-15 park from detail",
            ">Doing:      a",
            " Next:       b",
            " Watch out:  c",
        ]
    );
}

#[test]
fn tab_moves_between_fields_and_typing_edits_the_end_of_the_focused_one() {
    let fx = fixture(&abc());
    let mut app = form(&fx);
    press(&mut app, &["tab", "backspace", "space", "n", "e", "w"]);
    assert_eq!(parts(&app), ["a", " new", "c"]);
    press(&mut app, &["tab", "tab", "x"]);
    assert_eq!(parts(&app), ["ax", " new", "c"]);
    let rows = modal(&render(&app, 80, 24));
    assert_eq!(rows[1..3], [">Doing:      ax", " Next:        new"]);
}

#[test]
fn letters_of_detail_and_board_keys_type_in_the_form() {
    let fx = fixture(&abc());
    let mut app = form(&fx);
    press(&mut app, &["q", "j", "?", "m", "p", "space", "d"]);
    assert_eq!(parts(&app)[0], "aqj?mp d");
    assert!(matches!(app.mode, Mode::ParkForm { .. }));
}

#[test]
fn the_cursor_is_at_the_end_of_the_focused_field() {
    let fx = fixture(&abc());
    let mut app = form(&fx);
    press(&mut app, &["tab", "tab"]);
    let mut t = ratatui::Terminal::new(TestBackend::new(80, 24)).unwrap();
    t.draw(|f| brain_swap::tui::view_frame::draw(f, &app))
        .unwrap();
    let area = modal_area(t.backend().buffer()).unwrap();
    let at = (area.x + 14, area.y + 3);
    assert_eq!(t.get_cursor_position().unwrap(), at.into());
}

#[test]
fn enter_saves_a_draft_with_the_latest_note_place() {
    let fx = fixture(&abc());
    let mut app = form(&fx);
    let back = match &app.mode {
        Mode::ParkForm { back, .. } => (**back).clone(),
        _ => unreachable!(),
    };
    let place = fx.board().card(W15).unwrap().notes[0].place.clone();
    assert_eq!(
        press(&mut app, &["tab", "backspace", "x", "enter"]),
        [Effect::Park(
            W15,
            Draft {
                parts: ["a".into(), "x".into(), "c".into()],
                auto: false,
                place,
            }
        )]
    );
    assert_eq!(app.mode, back);
}

#[test]
fn saving_appends_a_note_with_the_changed_next() {
    let fx = fixture(&abc());
    let before = file(&fx);
    let mut rt = runtime(&fx);
    keys(
        &mut rt,
        &["o", "p", "tab", "backspace", "n", "e", "w", "enter"],
    );
    let note = format!(
        "\n### 2026-10-08T11:52:00+03:00\n- Doing: a\n- Next: new\n- Watch out: c\n{WHERE}\n"
    );
    assert_eq!(file(&fx), format!("{before}{note}"));
    assert!(matches!(rt.app().mode, Mode::Detail(_)));
    let card = rt.app().board.card(W15).unwrap();
    assert_eq!(card.notes.len(), 2);
}

#[test]
fn cancelling_the_form_appends_no_note() {
    let fx = fixture(&abc());
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o"]);
    let detail = rt.app().mode.clone();
    keys(&mut rt, &["p", "x", "esc"]);
    assert_eq!(rt.app().mode, detail);
    assert_eq!(file(&fx), abc());
}

#[test]
fn enter_with_every_field_blank_keeps_the_form_open() {
    let fx = fixture(&card(&[("", "a", "", " ", WHERE)]));
    let mut app = form(&fx);
    press(&mut app, &["backspace"]);
    let open = app.mode.clone();
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, open);
}

#[test]
fn a_card_without_notes_gets_an_empty_form_and_a_note_without_a_where_line() {
    let fx = TuiFixture::new(Some("detail"));
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(CardId::parse("W-4").unwrap()),
    };
    press(&mut app, &["o", "p"]);
    assert_eq!(parts(&app), ["", "", ""]);
    let effects = press(&mut app, &["x", "enter"]);
    let want = Draft {
        parts: ["x".into(), String::new(), String::new()],
        auto: false,
        place: Place::default(),
    };
    assert_eq!(effects, [Effect::Park(CardId::parse("W-4").unwrap(), want)]);
}

#[test]
fn a_latest_note_without_a_place_gives_a_note_without_a_where_line() {
    let fx = fixture(&card(&[("", "a", "b", "c", "")]));
    let before = file(&fx);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o", "p", "enter"]);
    let note = "\n### 2026-10-08T11:52:00+03:00\n- Doing: a\n- Next: b\n- Watch out: c\n";
    assert_eq!(file(&fx), format!("{before}{note}"));
}

#[test]
fn a_multi_line_part_shows_its_lines_and_saves_back_unchanged() {
    let fx = fixture(&card(&[(
        "",
        "two runs done\n  third run pending",
        "b",
        "c",
        WHERE,
    )]));
    let mut app = form(&fx);
    assert_eq!(
        modal(&render(&app, 80, 24))[1..3],
        [
            ">Doing:      two runs done",
            "             third run pending"
        ]
    );
    let before = file(&fx);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o", "p", "enter"]);
    let added = &file(&fx)[before.len()..];
    assert!(
        added.contains("\n- Doing: two runs done\n  third run pending\n- Next: b\n"),
        "{added}"
    );
    // Backspace deletes into the earlier line.
    press(&mut app, &["backspace"; 19]);
    assert_eq!(parts(&app)[0], "two runs don");
}

#[test]
fn a_form_note_stays_auto_while_one_part_of_an_auto_note_is_kept() {
    let fx = fixture(&card(&[(" auto", "a", "b", "c", WHERE)]));
    let draft = |keys: &[&str]| {
        let mut app = form(&fx);
        match press(&mut app, keys).pop() {
            Some(Effect::Park(_, d)) => d.auto,
            e => panic!("{e:?}"),
        }
    };
    assert!(draft(&["enter"]));
    assert!(draft(&["x", "tab", "x", "enter"]));
    assert!(!draft(&["x", "tab", "x", "tab", "x", "enter"]));
    let plain = fixture(&abc());
    let mut app = form(&plain);
    assert!(matches!(
        press(&mut app, &["enter"]).pop(),
        Some(Effect::Park(_, Draft { auto: false, .. }))
    ));
}

#[test]
fn the_form_note_records_the_latest_note_place_not_the_popup_pane() {
    let fx = fixture(&abc());
    let mut env = fx.env.clone();
    env.herdr_env = Some("1".into());
    env.herdr_pane_id = Some("w7Q:p8".into());
    env.herdr_tab_id = Some("w7Q:t3".into());
    env.herdr_workspace_id = Some("w7Q".into());
    let probe = FakeRunner::new().on(
        "workspace list",
        Answer::ok(r#"{"result":{"workspaces":[]}}"#),
    );
    let mut rt = runtime_in(&fx, &env, probe);
    keys(&mut rt, &["o", "p", "tab", "x", "enter"]);
    let card = rt.app().board.card(W15).unwrap();
    let note = card.latest_note().unwrap();
    assert_eq!(note.next, "bx");
    assert_eq!(
        note.place,
        Place {
            cwd: Some("/w/p".into()),
            herdr: Some(HerdrPlace {
                pane: "w4V:p9".into(),
                tab: Some("w4V:t1".into()),
                workspace: Some("w4V".into()),
            }),
            session: Some(SESSION.into()),
        }
    );
    // The TUI never links a session to the card.
    assert_eq!(read_reference(&env, SESSION), None);
}

#[test]
fn park_form_snapshot() {
    let fx = fixture(&card(&[(
        " auto",
        "two runs done\n  third run pending",
        "b",
        "",
        WHERE,
    )]));
    let mut app = form(&fx);
    press(&mut app, &["tab"]);
    let buf = render(&app, 80, 24);
    assert_modal_no_colour(&buf);
    insta::assert_snapshot!("park_form_80x24", rows(&buf).join("\n"));
}

#[test]
fn park_form_draft_of_an_unchanged_form_is_the_latest_note() {
    let fx = fixture(&abc());
    let card = fx.board().card(W15).unwrap().clone();
    let form = ParkForm::open(&card);
    assert_eq!(form.draft(), Draft::of(&card.notes[0]));
}
