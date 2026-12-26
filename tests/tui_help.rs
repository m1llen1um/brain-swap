//! The cheatsheet of each view, the key hint row and the Message screen.

mod common;

use brain_swap::tui::app::{App, Mode, context};
use brain_swap::tui::view_help::label;
use common::tui::{
    TuiFixture, assert_box_no_colour, detail, edit_config, modal, press, render, rows,
};
use ratatui::style::Modifier;

fn work_example() -> App {
    TuiFixture::new(Some("work_example")).app()
}

fn help() -> App {
    let mut app = work_example();
    app.mode = Mode::Help {
        back: Box::new(Mode::Board),
    };
    app
}

fn message() -> App {
    let mut app = work_example();
    app.mode = Mode::Message {
        text: "pane closed\n/w".into(),
        back: Box::new(Mode::Board),
    };
    app
}

#[test]
fn help_key_opens_help() {
    let mut app = work_example();
    assert!(press(&mut app, &["?"]).is_empty());
    assert_eq!(
        app.mode,
        Mode::Help {
            back: Box::new(Mode::Board)
        }
    );
}

#[test]
fn ts7_1_any_key_in_help_returns() {
    for k in ["x", "q", "esc"] {
        let mut app = help();
        assert!(press(&mut app, &[k]).is_empty(), "{k}");
        assert_eq!(app.mode, Mode::Board, "{k}");
    }
}

/// The views with a cheatsheet, each on the `work_example` board.
fn views() -> Vec<Mode> {
    vec![
        Mode::Board,
        detail(&TuiFixture::new(Some("work_example")), "W-12"),
        Mode::Trash { sel: 0 },
        Mode::Columns { sel: 0 },
    ]
}

/// The cheatsheet's first row: its name and the running version.
fn title() -> String {
    format!(" help  brain-swap {}", env!("CARGO_PKG_VERSION"))
}

#[test]
fn every_cheatsheet_names_the_version_on_its_first_row() {
    for mode in views() {
        assert_eq!(
            cheatsheet(work_example(), mode.clone())[0],
            title(),
            "{mode:?}"
        );
    }
}

/// The rows of the cheatsheet box `?` opens over `mode`, at 80x24.
fn cheatsheet(app: App, mode: Mode) -> Vec<String> {
    cheatsheet_at(app, mode, 80, 24)
}

fn cheatsheet_at(mut app: App, mode: Mode, width: u16, height: u16) -> Vec<String> {
    app.mode = mode;
    press(&mut app, &["?"]);
    assert!(matches!(app.mode, Mode::Help { .. }), "{:?}", app.mode);
    modal(&render(&app, width, height))
}

#[test]
fn board_cheatsheet_lists_board_actions_then_help_and_quit() {
    let rows = cheatsheet(work_example(), Mode::Board);
    assert_eq!(rows[0], title());
    assert_eq!(
        rows[1..],
        [
            " k, up     select card above          up",
            " j, down   select card below          down",
            " h, left   focus column left          left",
            " l, right  focus column right         right",
            " H         move card left             move_left",
            " L         move card right            move_right",
            " o, enter  open card detail           open",
            " r         jump to or resume session  resume",
            " n         new card                   new",
            " e         edit card in editor        edit",
            " b         switch board               switch_board",
            " d         delete card                delete",
            " t         open trash                 trash",
            " c         edit columns               columns",
            " v         show or hide the preview   preview",
            " z         fold or unfold the column  fold",
            " ?         this help                  help",
            " q, esc    quit                       quit",
        ]
    );
}

#[test]
fn detail_cheatsheet_lists_detail_actions_not_board_ones() {
    let rows = cheatsheet(work_example(), views()[1].clone());
    assert_eq!(
        rows[1..],
        [
            " k, up     up in section               up",
            " j, down   down in section             down",
            " o, enter  go to the selected session  open",
            " r         jump to or resume session   resume",
            " e         edit card in editor         edit",
            " d         delete card                 delete",
            " a         add todo item               add",
            " m         move card to column         move",
            " space     toggle todo item            toggle",
            " p         park a note                 park",
            " P         promote note to latest      promote",
            " u         open URL                    open_url",
            " y         copy note                   copy_note",
            " Y         copy card ID                copy_id",
            " tab       next section                next_section",
            " backtab   previous section            prev_section",
            " ctrl+d    scroll down                 scroll_down",
            " ctrl+u    scroll up                   scroll_up",
            " ?         this help                   help",
            " q, esc    back to board               quit",
        ]
    );
    for name in [
        "move_left",
        "move_right",
        "new",
        "switch_board",
        "left",
        "right",
    ] {
        let tail = format!("  {name}");
        assert!(!rows.iter().any(|r| r.ends_with(&tail)), "{name}");
    }
}

#[test]
fn trash_cheatsheet_lists_trash_actions() {
    let rows = cheatsheet(work_example(), Mode::Trash { sel: 0 });
    assert_eq!(
        rows[1..],
        [
            " k, up    select card above  up",
            " j, down  select card below  down",
            " enter    restore card       confirm",
            " ?        this help          help",
            " q, esc   back to board      quit",
        ]
    );
}

#[test]
fn column_editor_cheatsheet_lists_the_editor_actions() {
    let rows = cheatsheet(work_example(), Mode::Columns { sel: 1 });
    assert_eq!(
        rows[1..],
        [
            " k, up    select column above  up",
            " j, down  select column below  down",
            " e        rename column        edit",
            " d        remove column        delete",
            " K        move column up       column_up",
            " J        move column down     column_down",
            " a        add column after     add",
            " ?        this help            help",
            " q, esc   back to board        quit",
        ]
    );
}

#[test]
fn board_cheatsheet_shows_a_key_rebound_in_the_config() {
    let fx = TuiFixture::new(Some("work_example"));
    edit_config(&fx, "move_left = \"H\"", "move_left = \"ctrl+h\"");
    let rows = cheatsheet(fx.prepared_app(), Mode::Board);
    let row = rows.iter().find(|r| r.ends_with(" move_left")).unwrap();
    assert_eq!(row, " ctrl+h    move card left             move_left");
}

#[test]
fn board_cheatsheet_shows_unbound_for_an_action_without_keys() {
    let fx = TuiFixture::new(Some("work_example"));
    edit_config(&fx, "new = \"n\"", "new = []");
    let app = fx.prepared_app();
    assert!(app.warnings.is_empty(), "{:?}", app.warnings);
    let rows = cheatsheet(app, Mode::Board);
    let row = rows.iter().find(|r| r.ends_with(" new")).unwrap();
    assert_eq!(row, " unbound   new card                   new");
}

#[test]
fn every_cheatsheet_shows_the_warnings_after_the_key_rows() {
    let mut app = work_example();
    app.warnings = vec!["config: unknown key 'colour'".into()];
    app.board.warnings = vec!["W-13: unknown column 'Doign'".into()];
    for mode in views() {
        // Card detail has the most rows: at 80x24 its warnings are cut.
        let rows = cheatsheet_at(app.clone(), mode.clone(), 120, 40);
        let quit = rows.iter().position(|r| r.ends_with(" quit")).unwrap();
        assert_eq!(
            rows[quit + 1..],
            [
                "",
                " warnings:",
                " config: unknown key 'colour'",
                " W-13: unknown column 'Doign'",
            ],
            "{mode:?}"
        );
    }
}

#[test]
fn every_view_action_has_a_cheatsheet_row_and_a_hint_word() {
    for mode in views() {
        let ctx = context(&mode).unwrap();
        let rows = cheatsheet(work_example(), mode);
        for &a in ctx.actions() {
            let (word, description) = label(ctx, a).unwrap_or_default();
            assert!(!word.is_empty(), "{ctx:?} {a:?}");
            assert!(!description.is_empty(), "{ctx:?} {a:?}");
            // Uncut and above the status line at 80x24.
            let (description, name) =
                (format!("  {description}"), format!("  {}", a.config_name()));
            assert!(
                rows[1..]
                    .iter()
                    .any(|r| r.contains(&description) && r.ends_with(&name)),
                "{ctx:?} {a:?}: {rows:#?}"
            );
        }
    }
}

#[test]
fn hint_row_shows_the_most_used_keys_first_with_help_at_the_right() {
    let mut app = work_example();
    for (mode, w, h, want) in [
        (
            Mode::Board,
            80,
            24,
            " o open  r resume  n new  e edit  d delete  t trash  b board  q quit     ? help",
        ),
        (
            Mode::Board,
            120,
            40,
            " o open  r resume  n new  e edit  d delete  t trash  b board  q quit  c columns  v preview  z fold  k up         ? help",
        ),
        (
            views()[1].clone(),
            80,
            24,
            " r resume  p park  tab section  space toggle  a add  e edit  m move      ? help",
        ),
        (
            views()[1].clone(),
            120,
            40,
            " r resume  p park  tab section  space toggle  a add  e edit  m move  d delete  q back  k up  j down  o open      ? help",
        ),
        (
            Mode::Trash { sel: 0 },
            80,
            24,
            " enter restore  q back  k up  j down                                     ? help",
        ),
        (
            Mode::Columns { sel: 0 },
            80,
            24,
            " a add  e rename  d remove  K move up  J move down  q back  k up         ? help",
        ),
        (
            Mode::Columns { sel: 0 },
            120,
            40,
            " a add  e rename  d remove  K move up  J move down  q back  k up  j down                                         ? help",
        ),
    ] {
        app.mode = mode;
        let rows = rows(&render(&app, w, h));
        assert_eq!(rows[usize::from(h) - 2], want, "{w}x{h}");
    }
}

#[test]
fn detail_cheatsheet_at_80x24_keeps_every_key_and_cuts_the_warnings() {
    let mut app = work_example();
    app.warnings = vec!["config: unknown key 'colour'".into()];
    app.board.warnings = vec!["W-13: unknown column 'Doign'".into()];
    let rows = cheatsheet(app, views()[1].clone());
    assert_eq!(rows.len(), 21);
    assert_eq!(
        rows[19..],
        [
            " ?         this help                   help",
            " q, esc    back to board               quit"
        ]
    );
}

#[test]
fn hint_row_is_cut_to_fit_and_keeps_help() {
    let mut app = work_example();
    app.mode = Mode::Trash { sel: 0 };
    assert_eq!(
        rows(&render(&app, 40, 24))[22],
        " enter restore  q back  k up     ? help"
    );
    assert_eq!(rows(&render(&app, 10, 24))[22], "   ? help");
}

#[test]
fn hint_row_follows_the_config_keys() {
    let fx = TuiFixture::new(Some("work_example"));
    edit_config(&fx, "quit = [\"q\", \"esc\"]", "quit = [\"esc\", \"q\"]");
    edit_config(&fx, "help = \"?\"", "help = \"f1\"");
    let mut app = fx.prepared_app();
    app.mode = Mode::Trash { sel: 0 };
    assert_eq!(
        rows(&render(&app, 80, 24))[22],
        " enter restore  esc back  k up  j down                                  f1 help"
    );
}

#[test]
fn hint_line_false_hides_the_row_in_every_view() {
    let fx = TuiFixture::new(Some("work_example"));
    let shown = fx.prepared_app();
    edit_config(&fx, "hint_line = true", "hint_line = false");
    let hidden = fx.prepared_app();
    for mode in views() {
        for (mut app, rows_with_help) in [(shown.clone(), 1), (hidden.clone(), 0)] {
            app.mode = mode.clone();
            let rows = rows(&render(&app, 80, 24));
            let n = rows.iter().filter(|r| r.ends_with("? help")).count();
            assert_eq!(n, rows_with_help, "{mode:?}: {rows:#?}");
        }
    }
}

#[test]
fn menus_prompts_and_help_have_no_hint_row_and_dim_the_one_behind() {
    let mut app = work_example();
    for keys in [
        &["n"][..],
        &["n", "enter"],
        &["b"],
        &["d"],
        &["?"],
        &["c", "a"],
        &["o", "m"],
        &["o", "a"],
        &["o", "p"],
        &["o", "?"],
    ] {
        app.mode = Mode::Board;
        press(&mut app, keys);
        let buf = render(&app, 80, 24);
        assert!(
            !modal(&buf).iter().any(|r| r.ends_with("? help")),
            "{keys:?}"
        );
        let hint = rows(&buf).iter().position(|r| r.ends_with("? help"));
        if let Some(y) = hint {
            assert!(
                buf[(1, y as u16)].modifier.contains(Modifier::DIM),
                "{keys:?}"
            );
        }
    }
}

#[test]
fn ts7_1_any_key_in_message_returns() {
    let mut app = message();
    assert!(press(&mut app, &["q"]).is_empty());
    assert_eq!(app.mode, Mode::Board);
}

#[test]
fn ts7_2_message_shows_each_line() {
    let rows = modal(&render(&message(), 80, 24));
    assert_eq!(rows, [" pane closed", " /w"]);
}

#[test]
fn ts7_2_help_and_message_snapshots() {
    let mut with_warning = help();
    with_warning.warnings = vec!["config: unknown key 'colour'".into()];
    for (name, app) in [("help", with_warning), ("message", message())] {
        for (w, h) in [(80, 24), (120, 40)] {
            let buf = render(&app, w, h);
            assert_box_no_colour(&buf);
            // The version changes with each release, the layout does not: the placeholder takes
            // its width, so the box border stays in place.
            let version = env!("CARGO_PKG_VERSION");
            let text = rows(&buf).join("\n");
            let text = text.replace(version, &format!("{:<1$}", "<v>", version.len()));
            insta::assert_snapshot!(format!("{name}_{w}x{h}"), text);
        }
    }
}
