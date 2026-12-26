//! A paste types into a text field as one line, so its line breaks never confirm.

mod common;

use brain_swap::core::model::CardId;
use brain_swap::tui::app::{App, Input, Mode, Selection, update};
use common::tui::{Ev, TuiFixture, press};

const W12: CardId = CardId {
    letter: 'W',
    number: 12,
};

/// Card detail of W-12 (Doing) on `work_example`.
fn detail_on_w12(fx: &TuiFixture) -> App {
    let mut app = fx.app();
    app.sel = Selection {
        column: 1,
        card: Some(W12),
    };
    press(&mut app, &["o"]);
    app
}

fn paste(app: &mut App, text: &str) {
    assert!(update(app, Input::Paste(text.into())).is_empty());
}

#[test]
fn paste_into_the_park_form_joins_the_lines_and_keeps_the_form_open() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = detail_on_w12(&fx);
    press(&mut app, &["p", "tab"]);
    let Mode::ParkForm { form, .. } = &mut app.mode else {
        panic!("{:?}", app.mode);
    };
    form.parts[1].clear();
    paste(&mut app, "Doing: x\r\nNext: y\n\nWatch out:\tz\n");
    let Mode::ParkForm { form, .. } = &app.mode else {
        panic!("{:?}", app.mode);
    };
    assert_eq!(form.parts[1], "Doing: x Next: y Watch out: z");
    assert_eq!(form.field, 1);
}

#[test]
fn paste_into_the_todo_and_title_prompts_types_one_line() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = detail_on_w12(&fx);
    press(&mut app, &["a"]);
    paste(&mut app, "run\nthe gate");
    assert!(matches!(&app.mode, Mode::TodoInput { buf, .. } if buf == "run the gate"));

    let mut app = fx.app();
    press(&mut app, &["n", "enter"]);
    paste(&mut app, "fix\rlogin");
    assert!(matches!(&app.mode, Mode::TitleInput { buf, .. } if buf == "fix login"));
}

#[test]
fn paste_outside_a_text_field_does_nothing() {
    let fx = TuiFixture::new(Some("work_example"));
    let mut app = detail_on_w12(&fx);
    let before = app.mode.clone();
    paste(&mut app, "d\ry\r");
    assert_eq!(app.mode, before);
    let mut app = fx.app();
    paste(&mut app, "q\r");
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn runtime_hands_a_paste_to_the_app() {
    let fx = TuiFixture::new(Some("work_example"));
    let (mut rt, _guard, events) = fx.runtime(80, 24);
    events.push([
        Ev::Key("n"),
        Ev::Key("enter"),
        Ev::Paste("two\nlines"),
        Ev::Error,
    ]);
    assert_eq!(rt.run(), 1);
    assert!(matches!(&rt.app().mode, Mode::TitleInput { buf, .. } if buf == "two lines"));
}
