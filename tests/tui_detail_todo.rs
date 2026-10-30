//! The todo list of card detail: the cursor, the toggle and the add prompt.

mod common;

use brain_swap::core::config::load;
use brain_swap::core::model::CardId;
use brain_swap::tui::Prepared;
use brain_swap::tui::app::{App, Effect, Input, Mode, Selection};
use brain_swap::tui::runtime::Runtime;
use common::tui::{
    TuiFixture, assert_no_colour, fake_runtime, key, modal, modal_area, press, render, rows,
};
use ratatui::backend::TestBackend;
use std::fs;

const W4: CardId = CardId {
    letter: 'W',
    number: 4,
};
const PLAN: &str = "---\ncolumn: Todo\ntemplate: Chore\ncreated: 2026-10-06T10:00:00+03:00\n---\n# tidy notes\n\n## Plan\n- [ ] write spec\n- [x] ask the owner\n\n## History\n\n- 2026-10-06T10:00:00+03:00 created in Todo\n\n## Timeline\n";
const EDITED: &str = "- 2026-10-08T11:52:00+03:00 edited";

/// The `detail` fixture with W-4 written as `text`.
fn fixture(text: &str) -> TuiFixture {
    let fx = TuiFixture::new(Some("detail"));
    fs::write(fx.board_dir.join("W-4.md"), text).unwrap();
    fx
}

/// The app of `fx` in card detail of W-4.
fn detail(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(W4),
    };
    press(&mut app, &["o"]);
    app
}

/// A runtime on `fx` with W-4 selected on the board.
fn runtime(fx: &TuiFixture) -> Runtime<TestBackend> {
    let mut app = fx.app();
    app.sel = Selection {
        column: 0,
        card: Some(W4),
    };
    let prepared = Prepared {
        app,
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
    fs::read_to_string(fx.board_dir.join("W-4.md")).unwrap()
}

/// `text` with the `edited` line after its `created` line.
fn edited(text: &str) -> String {
    text.replacen(
        "created in Todo\n",
        &format!("created in Todo\n{EDITED}\n"),
        1,
    )
}

#[test]
fn todo_list_shows_each_item_with_a_cursor_when_focused() {
    let fx = fixture(PLAN);
    let mut app = detail(&fx);
    let todo_rows = |app: &App| {
        let rows = rows(&render(app, 80, 24));
        let at = rows.iter().position(|r| r.contains("- todo ")).unwrap();
        rows[at..at + 3].to_vec()
    };
    assert_eq!(
        todo_rows(&app)[1..],
        [" - [ ] write spec", " - [x] ask the owner"]
    );
    press(&mut app, &["tab"]);
    assert_eq!(
        todo_rows(&app)[1..],
        [">- [ ] write spec", " - [x] ask the owner"]
    );
    press(&mut app, &["j", "j"]);
    assert_eq!(
        todo_rows(&app)[1..],
        [" - [ ] write spec", ">- [x] ask the owner"]
    );
    press(&mut app, &["k"]);
    assert!(todo_rows(&app)[1].starts_with('>'));
    assert_no_colour(&render(&app, 80, 24));
}

#[test]
fn space_on_the_todo_cursor_toggles_that_item() {
    let fx = fixture(PLAN);
    let mut app = detail(&fx);
    press(&mut app, &["tab"]);
    assert_eq!(
        press(&mut app, &["space"]),
        [Effect::Toggle(W4, 0, "write spec".into())]
    );
    press(&mut app, &["j"]);
    assert_eq!(
        press(&mut app, &["space"]),
        [Effect::Toggle(W4, 1, "ask the owner".into())]
    );
}

#[test]
fn space_does_nothing_outside_the_expanded_todo_list() {
    let fx = fixture(PLAN);
    let mut app = detail(&fx);
    assert!(press(&mut app, &["space"]).is_empty());
    press(&mut app, &["tab", "z"]);
    assert!(press(&mut app, &["space"]).is_empty());
    press(&mut app, &["tab"]);
    assert!(press(&mut app, &["space"]).is_empty());
    let empty = TuiFixture::new(Some("detail"));
    let mut app = detail(&empty);
    press(&mut app, &["tab"]);
    assert!(press(&mut app, &["space"]).is_empty());
}

#[test]
fn space_writes_the_ticked_box_and_records_edited() {
    let fx = fixture(PLAN);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o", "tab", "space"]);
    assert_eq!(
        file(&fx),
        edited(&PLAN.replacen("- [ ] write spec", "- [x] write spec", 1))
    );
    assert!(matches!(rt.app().mode, Mode::Detail(_)));
    rt.draw().unwrap();
    let frame = rows(rt.terminal.backend().buffer());
    assert!(
        frame.contains(&">- [x] write spec".to_string()),
        "{frame:#?}"
    );
}

#[test]
fn space_on_a_ticked_item_unticks_it() {
    let ticked = PLAN.replacen("- [ ] write spec", "- [x] write spec", 1);
    let fx = fixture(&ticked);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o", "tab", "space"]);
    assert_eq!(file(&fx), edited(PLAN));
}

#[test]
fn a_opens_the_todo_prompt_from_any_section() {
    let fx = fixture(PLAN);
    for tabs in 0..3 {
        let mut app = detail(&fx);
        press(&mut app, &vec!["tab"; tabs]);
        let back = app.mode.clone();
        assert!(press(&mut app, &["a"]).is_empty());
        assert_eq!(
            app.mode,
            Mode::TodoInput {
                card: W4,
                buf: String::new(),
                back: Box::new(back)
            }
        );
    }
}

#[test]
fn todo_prompt_types_and_enter_adds_the_trimmed_item() {
    let fx = fixture(PLAN);
    let mut app = detail(&fx);
    let back = app.mode.clone();
    press(
        &mut app,
        &["a", "space", "r", "u", "n", "x", "backspace", "space"],
    );
    press(&mut app, &["g", "a", "t", "e", "q", "j", "?"]);
    let rows = modal(&render(&app, 80, 24));
    assert_eq!(
        rows,
        [" add a todo item to W-4 tidy notes", " todo:  run gateqj?"]
    );
    press(&mut app, &["backspace", "backspace", "backspace"]);
    assert_eq!(
        press(&mut app, &["enter"]),
        [Effect::AddTodo(W4, "run gate".into())]
    );
    assert_eq!(app.mode, back);
}

#[test]
fn enter_in_an_empty_todo_prompt_does_nothing() {
    let fx = fixture(PLAN);
    let mut app = detail(&fx);
    press(&mut app, &["a", "space"]);
    let prompt = app.mode.clone();
    assert!(press(&mut app, &["enter"]).is_empty());
    assert_eq!(app.mode, prompt);
}

#[test]
fn todo_prompt_has_the_cursor_after_the_text() {
    let fx = fixture(PLAN);
    let mut app = detail(&fx);
    press(&mut app, &["a", "x"]);
    let mut t = ratatui::Terminal::new(TestBackend::new(80, 24)).unwrap();
    t.draw(|f| brain_swap::tui::view_frame::draw(f, &app))
        .unwrap();
    let area = modal_area(t.backend().buffer()).unwrap();
    let at = (area.x + 8, area.y + 1);
    assert_eq!(t.get_cursor_position().unwrap(), at.into());
}

#[test]
fn added_item_follows_the_last_item_in_the_file() {
    let fx = fixture(PLAN);
    let mut rt = runtime(&fx);
    keys(
        &mut rt,
        &[
            "o", "a", "r", "u", "n", "space", "g", "a", "t", "e", "enter",
        ],
    );
    assert_eq!(
        file(&fx),
        edited(&PLAN.replacen(
            "- [x] ask the owner\n",
            "- [x] ask the owner\n- [ ] run gate\n",
            1
        ))
    );
    assert!(matches!(rt.app().mode, Mode::Detail(_)));
}

#[test]
fn first_item_ends_the_body_under_a_new_todo_heading() {
    let plain = PLAN.replace(
        "- [ ] write spec\n- [x] ask the owner\n",
        "tidy the notes folder\n",
    );
    let fx = fixture(&plain);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o", "a", "x", "enter"]);
    let text = file(&fx);
    assert_eq!(
        text,
        edited(&plain.replacen(
            "tidy the notes folder\n",
            "tidy the notes folder\n\n## Todo\n\n- [ ] x\n",
            1
        ))
    );
    let card = fx.board().card(W4).unwrap().clone();
    assert!(
        card.body.trim_end().ends_with("## Todo\n\n- [ ] x"),
        "{:?}",
        card.body
    );
}

#[test]
fn esc_in_the_todo_prompt_writes_nothing() {
    let fx = fixture(PLAN);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o"]);
    let detail = rt.app().mode.clone();
    keys(&mut rt, &["a", "x", "esc"]);
    assert_eq!(rt.app().mode, detail);
    assert_eq!(file(&fx), PLAN);
}

#[test]
fn a_failed_todo_write_shows_why() {
    let fx = fixture(PLAN);
    let mut rt = runtime(&fx);
    keys(&mut rt, &["o", "tab"]);
    fs::write(
        fx.board_dir.join("W-4.md"),
        PLAN.replacen("write spec", "write the spec", 1),
    )
    .unwrap();
    keys(&mut rt, &["space"]);
    assert_eq!(
        rt.app().status.as_deref(),
        Some("W-4.md: todo item changed, try again")
    );
}
