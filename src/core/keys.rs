//! Key binding syntax, terminal-free.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Space,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Binding {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

const NAMED: [(&str, Key); 15] = [
    ("enter", Key::Enter),
    ("esc", Key::Esc),
    ("tab", Key::Tab),
    ("backtab", Key::BackTab),
    ("space", Key::Space),
    ("backspace", Key::Backspace),
    ("delete", Key::Delete),
    ("up", Key::Up),
    ("down", Key::Down),
    ("left", Key::Left),
    ("right", Key::Right),
    ("home", Key::Home),
    ("end", Key::End),
    ("pageup", Key::PageUp),
    ("pagedown", Key::PageDown),
];

pub fn parse_binding(s: &str) -> Result<Binding, String> {
    let mut parts: Vec<&str> = s.split('+').collect();
    let name = parts.pop().unwrap_or_default();
    let mut chars = name.chars();
    let key = match (chars.next(), chars.next()) {
        (None, _) => return Err("empty binding".into()),
        (Some(c), None) if !c.is_control() => Key::Char(c),
        _ => NAMED
            .iter()
            .find(|(n, _)| *n == name)
            .map(|&(_, k)| k)
            .or_else(|| (1..=12).find(|n| format!("f{n}") == name).map(Key::F))
            .ok_or(format!("unknown key '{name}'"))?,
    };
    let mut b = Binding {
        key,
        ctrl: false,
        alt: false,
        shift: false,
    };
    for m in parts {
        match m {
            "ctrl" => b.ctrl = true,
            "alt" => b.alt = true,
            "shift" => b.shift = true,
            _ => return Err(format!("unknown modifier '{m}'")),
        }
    }
    if let (Key::Char(c), true) = (b.key, b.shift) {
        // ASCII upper-casing only; use char::to_uppercase if non-ASCII shift bindings matter.
        b.key = Key::Char(c.to_ascii_uppercase());
        b.shift = false;
    }
    Ok(b)
}

impl Binding {
    /// Text a title field would insert: a character or space without ctrl or alt.
    fn printable(&self) -> bool {
        matches!(self.key, Key::Char(_) | Key::Space) && !self.ctrl && !self.alt
    }

    /// SHIFT is ignored for printable characters (crossterm reports `H` with SHIFT set).
    pub fn matches(&self, press: &KeyPress) -> bool {
        self.key == press.key
            && self.ctrl == press.ctrl
            && self.alt == press.alt
            && (matches!(self.key, Key::Char(_)) || self.shift == press.shift)
    }
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (on, m) in [
            (self.ctrl, "ctrl+"),
            (self.alt, "alt+"),
            (self.shift, "shift+"),
        ] {
            if on {
                f.write_str(m)?;
            }
        }
        match self.key {
            Key::Char(c) => write!(f, "{c}"),
            Key::F(n) => write!(f, "f{n}"),
            k => f.write_str(NAMED.iter().find(|(_, x)| *x == k).map_or("", |(n, _)| n)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    MoveLeft,
    MoveRight,
    Open,
    Resume,
    New,
    Edit,
    SwitchBoard,
    Delete,
    Trash,
    Columns,
    Preview,
    Fold,
    ColumnUp,
    ColumnDown,
    Add,
    Move,
    Toggle,
    Park,
    Promote,
    OpenUrl,
    CopyNote,
    CopyId,
    NextSection,
    PrevSection,
    ScrollDown,
    ScrollUp,
    Help,
    Quit,
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyContext {
    Board,
    Detail,
    Picker,
    TitleInput,
    Trash,
    Columns,
    /// The park form's fields: text, as in TitleInput, with `next_section` between fields.
    ParkForm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyMap(Vec<Vec<Binding>>);

use Action::*;

const ACTIONS: [(Action, &str, &[&str]); 34] = [
    (Up, "up", &["k", "up"]),
    (Down, "down", &["j", "down"]),
    (Left, "left", &["h", "left"]),
    (Right, "right", &["l", "right"]),
    (MoveLeft, "move_left", &["H"]),
    (MoveRight, "move_right", &["L"]),
    (Open, "open", &["o", "enter"]),
    (Resume, "resume", &["r"]),
    (New, "new", &["n"]),
    (Edit, "edit", &["e"]),
    (SwitchBoard, "switch_board", &["b"]),
    (Delete, "delete", &["d"]),
    (Trash, "trash", &["t"]),
    (Columns, "columns", &["c"]),
    (Preview, "preview", &["v"]),
    (Fold, "fold", &["z"]),
    (ColumnUp, "column_up", &["K"]),
    (ColumnDown, "column_down", &["J"]),
    (Add, "add", &["a"]),
    (Move, "move", &["m"]),
    (Toggle, "toggle", &["space"]),
    (Park, "park", &["p"]),
    (Promote, "promote", &["P"]),
    (OpenUrl, "open_url", &["u"]),
    (CopyNote, "copy_note", &["y"]),
    (CopyId, "copy_id", &["Y"]),
    (NextSection, "next_section", &["tab"]),
    (PrevSection, "prev_section", &["backtab"]),
    (ScrollDown, "scroll_down", &["ctrl+d"]),
    (ScrollUp, "scroll_up", &["ctrl+u"]),
    (Help, "help", &["?"]),
    (Quit, "quit", &["q", "esc"]),
    (Confirm, "confirm", &["enter"]),
    (Cancel, "cancel", &["esc"]),
];

impl Action {
    pub fn config_name(self) -> &'static str {
        ACTIONS[self as usize].1
    }

    /// Every action in default config order.
    pub fn all() -> impl Iterator<Item = Action> {
        ACTIONS.iter().map(|a| a.0)
    }
}

impl KeyContext {
    pub const ALL: [KeyContext; 7] = [
        KeyContext::Board,
        KeyContext::Detail,
        KeyContext::Picker,
        KeyContext::TitleInput,
        KeyContext::Trash,
        KeyContext::Columns,
        KeyContext::ParkForm,
    ];

    /// A text field: printable keys type there instead of acting.
    fn text(self) -> bool {
        matches!(self, KeyContext::TitleInput | KeyContext::ParkForm)
    }

    /// The actions a key can resolve to in this context.
    pub fn actions(self) -> &'static [Action] {
        match self {
            KeyContext::Board => &[
                Up,
                Down,
                Left,
                Right,
                MoveLeft,
                MoveRight,
                Open,
                Resume,
                New,
                Edit,
                SwitchBoard,
                Delete,
                Trash,
                Columns,
                Preview,
                Fold,
                Help,
                Quit,
            ],
            KeyContext::Detail => &[
                Up,
                Down,
                ScrollDown,
                ScrollUp,
                Move,
                Toggle,
                Add,
                Park,
                Promote,
                OpenUrl,
                CopyNote,
                CopyId,
                NextSection,
                PrevSection,
                Open,
                Resume,
                Edit,
                Delete,
                Help,
                Quit,
            ],
            KeyContext::Picker => &[Up, Down, Confirm, Cancel],
            KeyContext::TitleInput => &[Confirm, Cancel],
            // No cancel: esc is quit here.
            KeyContext::Trash => &[Up, Down, Confirm, Help, Quit],
            KeyContext::Columns => &[
                Up, Down, ColumnUp, ColumnDown, Add, Edit, Delete, Help, Quit,
            ],
            KeyContext::ParkForm => &[NextSection, Confirm, Cancel],
        }
    }

    /// First pair of actions sharing a binding in this context, with that binding.
    fn conflict(self, m: &KeyMap) -> Option<(Action, Action, Binding)> {
        let acts = self.actions();
        acts.iter().enumerate().find_map(|(i, &a)| {
            acts[i + 1..].iter().find_map(|&b| {
                m.keys(a)
                    .iter()
                    .find(|k| m.keys(b).contains(k))
                    .map(|&k| (a, b, k))
            })
        })
    }
}

impl KeyMap {
    pub fn defaults() -> KeyMap {
        KeyMap(
            ACTIONS
                .iter()
                .map(|(_, _, ks)| ks.iter().map(|k| parse_binding(k).unwrap()).collect())
                .collect(),
        )
    }

    pub fn build(user: &[(String, Vec<String>)]) -> (KeyMap, Vec<String>) {
        let defaults = KeyMap::defaults();
        let mut map = defaults.clone();
        let mut user_set = [false; ACTIONS.len()];
        let mut warnings = Vec::new();
        for (name, strs) in user {
            let Some(i) = ACTIONS.iter().position(|(_, n, _)| n == name) else {
                warnings.push(format!("key config: {name}: unknown action"));
                continue;
            };
            match strs.iter().map(|s| parse_binding(s)).collect() {
                Ok(bs) => (map.0[i], user_set[i]) = (bs, true),
                Err(e) => warnings.push(format!("key config: {name}: {e}")),
            }
        }
        // Defaults are conflict-free, so every conflict involves a user-set action and each round drops one.
        while let Some((a, b, k)) = KeyContext::ALL.iter().find_map(|c| c.conflict(&map)) {
            for (x, y) in [(a, b), (b, a)] {
                if user_set[x as usize] {
                    user_set[x as usize] = false;
                    map.0[x as usize] = defaults.0[x as usize].clone();
                    warnings.push(format!(
                        "key config: {}: conflicts with {} on '{k}'",
                        x.config_name(),
                        y.config_name()
                    ));
                }
            }
        }
        for (a, field) in [
            (Confirm, "title input"),
            (Cancel, "title input"),
            (NextSection, "the park form"),
        ] {
            for k in map.keys(a).iter().filter(|k| k.printable()) {
                warnings.push(format!(
                    "key config: {}: printable key '{k}' ignored in {field}",
                    a.config_name()
                ));
            }
        }
        (map, warnings)
    }

    pub fn action(&self, ctx: KeyContext, press: &KeyPress) -> Option<Action> {
        ctx.actions().iter().copied().find(|&a| {
            self.keys(a)
                .iter()
                .any(|k| k.matches(press) && !(ctx.text() && k.printable()))
        })
    }

    pub fn keys(&self, action: Action) -> &[Binding] {
        &self.0[action as usize]
    }

    /// Must run after `KeyMap::build`, so it checks the final Picker keys.
    pub fn check_template_hotkeys(
        &self,
        hotkeys: &[(String, char)],
    ) -> (Vec<(String, char)>, Vec<String>) {
        let mut warnings = Vec::new();
        let kept = hotkeys
            .iter()
            .filter(|(name, c)| {
                let press = KeyPress {
                    key: Key::Char(*c),
                    ctrl: false,
                    alt: false,
                    shift: false,
                };
                let hit = self.action(KeyContext::Picker, &press);
                if let Some(a) = hit {
                    warnings.push(format!(
                        "template {name}: hotkey '{c}' collides with {}, dropped",
                        a.config_name()
                    ));
                }
                hit.is_none()
            })
            .cloned()
            .collect();
        (kept, warnings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(key: Key, ctrl: bool, alt: bool, shift: bool) -> Binding {
        Binding {
            key,
            ctrl,
            alt,
            shift,
        }
    }

    fn press(key: Key, ctrl: bool, alt: bool, shift: bool) -> KeyPress {
        KeyPress {
            key,
            ctrl,
            alt,
            shift,
        }
    }

    #[test]
    fn ts5_3_parses_single_character() {
        assert_eq!(
            parse_binding("o"),
            Ok(b(Key::Char('o'), false, false, false))
        );
    }

    #[test]
    fn ts5_3_character_is_case_sensitive() {
        assert_eq!(parse_binding("H").unwrap().key, Key::Char('H'));
        assert_eq!(parse_binding("h").unwrap().key, Key::Char('h'));
    }

    #[test]
    fn ts5_3_shift_h_normalises_to_upper_h() {
        assert_eq!(parse_binding("shift+h"), parse_binding("H"));
    }

    #[test]
    fn ts5_3_parses_named_keys() {
        let cases = [
            ("enter", Key::Enter),
            ("esc", Key::Esc),
            ("tab", Key::Tab),
            ("backtab", Key::BackTab),
            ("space", Key::Space),
            ("backspace", Key::Backspace),
            ("delete", Key::Delete),
            ("up", Key::Up),
            ("down", Key::Down),
            ("left", Key::Left),
            ("right", Key::Right),
            ("home", Key::Home),
            ("end", Key::End),
            ("pageup", Key::PageUp),
            ("pagedown", Key::PageDown),
        ];
        for (s, key) in cases {
            assert_eq!(parse_binding(s), Ok(b(key, false, false, false)), "{s}");
        }
    }

    #[test]
    fn ts5_3_parses_function_keys_1_to_12() {
        assert_eq!(parse_binding("f1").unwrap().key, Key::F(1));
        assert_eq!(parse_binding("f12").unwrap().key, Key::F(12));
        assert!(parse_binding("f0").is_err());
        assert!(parse_binding("f13").is_err());
        assert_eq!(parse_binding("f01"), Err("unknown key 'f01'".to_string()));
    }

    #[test]
    fn ts5_3_parses_modifier_combinations() {
        assert_eq!(
            parse_binding("ctrl+d"),
            Ok(b(Key::Char('d'), true, false, false))
        );
        assert_eq!(
            parse_binding("alt+x"),
            Ok(b(Key::Char('x'), false, true, false))
        );
        assert_eq!(
            parse_binding("ctrl+alt+left"),
            Ok(b(Key::Left, true, true, false))
        );
    }

    #[test]
    fn ts5_3_rejects_malformed_bindings() {
        assert_eq!(parse_binding(""), Err("empty binding".to_string()));
        assert_eq!(parse_binding("ctrl+"), Err("empty binding".to_string()));
        assert_eq!(parse_binding("foo"), Err("unknown key 'foo'".to_string()));
        assert_eq!(
            parse_binding("hyper+x"),
            Err("unknown modifier 'hyper'".to_string())
        );
        assert_eq!(parse_binding("\t"), Err("unknown key '\t'".to_string()));
        assert_eq!(
            parse_binding("\u{7}"),
            Err("unknown key '\u{7}'".to_string())
        );
    }

    #[test]
    fn ts5_3_matches_upper_h_with_and_without_shift() {
        let h = parse_binding("H").unwrap();
        assert!(h.matches(&press(Key::Char('H'), false, false, true)));
        assert!(h.matches(&press(Key::Char('H'), false, false, false)));
    }

    #[test]
    fn ts5_3_ctrl_and_alt_must_match_exactly() {
        let ctrl_d = parse_binding("ctrl+d").unwrap();
        assert!(ctrl_d.matches(&press(Key::Char('d'), true, false, false)));
        assert!(!ctrl_d.matches(&press(Key::Char('d'), false, false, false)));
        assert!(!ctrl_d.matches(&press(Key::Char('d'), true, true, false)));
        let d = parse_binding("d").unwrap();
        assert!(!d.matches(&press(Key::Char('d'), true, false, false)));
    }

    #[test]
    fn ts5_3_display_round_trips() {
        for s in ["ctrl+d", "H", "enter", "f5"] {
            assert_eq!(parse_binding(s).unwrap().to_string(), s);
        }
    }

    fn user(entries: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        entries
            .iter()
            .map(|(a, ks)| (a.to_string(), ks.iter().map(|k| k.to_string()).collect()))
            .collect()
    }

    fn bs(keys: &[&str]) -> Vec<Binding> {
        keys.iter().map(|k| parse_binding(k).unwrap()).collect()
    }

    fn p(k: &str) -> KeyPress {
        let b = parse_binding(k).unwrap();
        press(b.key, b.ctrl, b.alt, b.shift)
    }

    #[test]
    fn ts5_3_defaults_are_conflict_free() {
        let m = KeyMap::defaults();
        for ctx in KeyContext::ALL {
            let mut seen: Vec<(Binding, Action)> = Vec::new();
            for &a in ctx.actions() {
                for &k in m.keys(a) {
                    if let Some((_, other)) = seen.iter().find(|(b, _)| *b == k) {
                        panic!("{ctx:?}: '{k}' bound to {other:?} and {a:?}");
                    }
                    seen.push((k, a));
                }
            }
        }
    }

    #[test]
    fn user_entry_replaces_defaults() {
        let (m, w) = KeyMap::build(&user(&[("open", &["x"])]));
        assert!(w.is_empty());
        assert_eq!(m.keys(Action::Open), bs(&["x"]));
        assert_eq!(m.action(KeyContext::Board, &p("o")), None);
    }

    #[test]
    fn bad_binding_warns_and_keeps_default() {
        let (m, w) = KeyMap::build(&user(&[("open", &["foo"])]));
        assert_eq!(m.keys(Action::Open), bs(&["o", "enter"]));
        assert_eq!(w, ["key config: open: unknown key 'foo'"]);
    }

    #[test]
    fn unknown_action_warns() {
        let (m, w) = KeyMap::build(&user(&[("jump", &["enter"])]));
        assert_eq!(m, KeyMap::defaults());
        assert_eq!(w, ["key config: jump: unknown action"]);
    }

    #[test]
    fn swap_of_two_keys_is_accepted() {
        let (m, w) = KeyMap::build(&user(&[("open", &["n"]), ("new", &["o"])]));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(m.action(KeyContext::Board, &p("n")), Some(Action::Open));
        assert_eq!(m.action(KeyContext::Board, &p("o")), Some(Action::New));
    }

    #[test]
    fn user_binding_colliding_with_default_reverts_only_user_action() {
        let (m, w) = KeyMap::build(&user(&[("new", &["j"])]));
        assert_eq!(m.keys(Action::New), bs(&["n"]));
        assert_eq!(m.keys(Action::Down), bs(&["j", "down"]));
        assert_eq!(w, ["key config: new: conflicts with down on 'j'"]);
    }

    #[test]
    fn both_user_set_actions_revert_on_conflict() {
        let (m, w) = KeyMap::build(&user(&[("open", &["x"]), ("edit", &["x"])]));
        assert_eq!(m.keys(Action::Open), bs(&["o", "enter"]));
        assert_eq!(m.keys(Action::Edit), bs(&["e"]));
        assert_eq!(
            w,
            [
                "key config: open: conflicts with edit on 'x'",
                "key config: edit: conflicts with open on 'x'"
            ]
        );
    }

    #[test]
    fn ts5_3_conflict_is_checked_per_context() {
        let (m, w) = KeyMap::build(&user(&[("scroll_down", &["n"])]));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(m.keys(Action::ScrollDown), bs(&["n"]));
        let (m, w) = KeyMap::build(&user(&[("scroll_down", &["e"])]));
        assert_eq!(m.keys(Action::ScrollDown), bs(&["ctrl+d"]));
        assert_eq!(w, ["key config: scroll_down: conflicts with edit on 'e'"]);
    }

    #[test]
    fn ts5_3_reverted_action_returns_to_defaults_in_every_context() {
        let (m, w) = KeyMap::build(&user(&[("up", &["o"])]));
        assert_eq!(m.keys(Action::Up), bs(&["k", "up"]));
        assert_eq!(w, ["key config: up: conflicts with open on 'o'"]);
        for ctx in [KeyContext::Detail, KeyContext::Picker] {
            assert_ne!(m.action(ctx, &p("o")), Some(Action::Up), "{ctx:?}");
            assert_eq!(m.action(ctx, &p("k")), Some(Action::Up), "{ctx:?}");
        }
    }

    #[test]
    fn ts5_3_conflict_check_repeats_until_clean() {
        let (m, w) = KeyMap::build(&user(&[
            ("new", &["o"]),
            ("open", &["x"]),
            ("edit", &["x"]),
        ]));
        assert_eq!(m, KeyMap::defaults());
        assert_eq!(
            w,
            [
                "key config: open: conflicts with edit on 'x'",
                "key config: edit: conflicts with open on 'x'",
                "key config: new: conflicts with open on 'o'"
            ]
        );
    }

    #[test]
    fn action_lookup_by_context() {
        let m = KeyMap::defaults();
        assert_eq!(m.action(KeyContext::Detail, &p("j")), Some(Action::Down));
        assert_eq!(
            m.action(KeyContext::Picker, &p("enter")),
            Some(Action::Confirm)
        );
        assert_eq!(m.action(KeyContext::Board, &p("enter")), Some(Action::Open));
        assert_eq!(m.action(KeyContext::Board, &p("r")), Some(Action::Resume));
        assert_eq!(m.action(KeyContext::Detail, &p("r")), Some(Action::Resume));
        assert_eq!(
            m.action(KeyContext::Detail, &p("enter")),
            Some(Action::Open)
        );
    }

    #[test]
    fn ts5_2_title_input_ignores_printable_confirm() {
        let (m, w) = KeyMap::build(&user(&[("confirm", &["enter", "y"])]));
        assert_eq!(m.action(KeyContext::TitleInput, &p("y")), None);
        assert_eq!(
            m.action(KeyContext::TitleInput, &p("enter")),
            Some(Action::Confirm)
        );
        assert_eq!(m.action(KeyContext::Picker, &p("y")), Some(Action::Confirm));
        assert_eq!(
            w,
            ["key config: confirm: printable key 'y' ignored in title input"]
        );
    }

    #[test]
    fn ts5_2_title_input_resolves_only_confirm_and_cancel() {
        let m = KeyMap::defaults();
        for k in ["j", "q", "?"] {
            assert_eq!(m.action(KeyContext::TitleInput, &p(k)), None, "{k}");
        }
        assert_eq!(
            m.action(KeyContext::TitleInput, &p("enter")),
            Some(Action::Confirm)
        );
        assert_eq!(
            m.action(KeyContext::TitleInput, &p("esc")),
            Some(Action::Cancel)
        );
    }

    #[test]
    fn park_form_resolves_tab_enter_and_esc_and_types_the_rest() {
        let m = KeyMap::defaults();
        let cases = [
            ("tab", Some(Action::NextSection)),
            ("enter", Some(Action::Confirm)),
            ("esc", Some(Action::Cancel)),
            ("j", None),
            ("q", None),
            ("space", None),
        ];
        for (k, want) in cases {
            assert_eq!(m.action(KeyContext::ParkForm, &p(k)), want, "{k}");
        }
    }

    #[test]
    fn printable_next_section_is_ignored_in_the_park_form() {
        let (m, w) = KeyMap::build(&user(&[("next_section", &["tab", "x"])]));
        assert_eq!(m.action(KeyContext::ParkForm, &p("x")), None);
        assert_eq!(
            m.action(KeyContext::Detail, &p("x")),
            Some(Action::NextSection)
        );
        assert_eq!(
            w,
            ["key config: next_section: printable key 'x' ignored in the park form"]
        );
    }

    #[test]
    fn detail_resolves_its_new_keys() {
        let m = KeyMap::defaults();
        for (k, want) in [
            ("m", Action::Move),
            ("space", Action::Toggle),
            ("a", Action::Add),
            ("p", Action::Park),
            ("P", Action::Promote),
            ("u", Action::OpenUrl),
            ("y", Action::CopyNote),
            ("Y", Action::CopyId),
            ("backtab", Action::PrevSection),
            ("enter", Action::Open),
            ("tab", Action::NextSection),
        ] {
            assert_eq!(m.action(KeyContext::Detail, &p(k)), Some(want), "{k}");
        }
        for k in ["H", "L", "n", "b"] {
            assert_eq!(m.action(KeyContext::Detail, &p(k)), None, "{k}");
        }
    }

    fn hk(pairs: &[(&str, char)]) -> Vec<(String, char)> {
        pairs.iter().map(|&(n, c)| (n.to_string(), c)).collect()
    }

    #[test]
    fn ts5_2_template_hotkey_colliding_with_down_is_dropped() {
        let (kept, w) =
            KeyMap::defaults().check_template_hotkeys(&hk(&[("Feature", 'f'), ("Junk", 'j')]));
        assert_eq!(kept, hk(&[("Feature", 'f')]));
        assert_eq!(w, ["template Junk: hotkey 'j' collides with down, dropped"]);
    }

    #[test]
    fn ts5_2_template_hotkey_check_uses_final_keys() {
        let (m, _) = KeyMap::build(&user(&[("down", &["x"])]));
        let (kept, w) = m.check_template_hotkeys(&hk(&[("J", 'j'), ("X", 'x')]));
        assert_eq!(kept, hk(&[("J", 'j')]));
        assert_eq!(w, ["template X: hotkey 'x' collides with down, dropped"]);
    }

    #[test]
    fn ts5_2_builtin_hotkeys_survive_defaults() {
        let all = hk(&[
            ("feature", 'f'),
            ("bug", 'b'),
            ("research", 'r'),
            ("chore", 'c'),
        ]);
        let (kept, w) = KeyMap::defaults().check_template_hotkeys(&all);
        assert_eq!(kept, all);
        assert!(w.is_empty(), "{w:?}");
    }
}
