//! Every keyboard shortcut the client has, in one table.
//!
//! The handlers ask [`Keybinds::just_pressed`] for an [`Action`] instead of
//! reading a `KeyCode` themselves, and the F1 overlay (`systems::ui`) is
//! drawn from [`BINDINGS`] and [`FIXED`]. Before this, the overlay was a
//! hand-kept list "sourced from the input handlers"; it had drifted to name
//! `P` as pass (it rolls the planar die) and to miss chat, equip, the seat
//! camera digits and the colour keys.
//!
//! A remappable binding lives in [`BINDINGS`]; [`Keybinds`] holds the key each
//! one is on now, so a remap is one write to the resource. Keys that are
//! not one action — the WASD/arrow cursor, Esc, the held modifiers, the
//! digit row, the colour letters a "choose a colour" prompt reads — are
//! [`FIXED`] rows: listed in the overlay, not remappable.

use bevy::prelude::*;
use std::collections::HashMap;

/// A remappable keyboard action.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    ToggleHelp,
    ToggleLog,
    DebugConsole,
    ExportState,
    Graveyard,
    Exile,
    LifeGraph,
    Chat,
    AnimSlower,
    AnimFaster,
    AnimReset,
    Pass,
    EndTurn,
    NextTurn,
    Attack,
    HoldPriority,
    TakeBack,
    Hint,
    Flip,
    AltCost,
    AbilityMenu,
    Cycle,
    Equip,
    Keep,
    Mulligan,
    SerumPowder,
    PlanarDie,
    RevealAgenda,
    PeekBoard,
}

/// The overlay's groups, in the order it lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    General,
    YourTurn,
    Cards,
    Choices,
    OpeningHand,
    Variants,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::General,
        Section::YourTurn,
        Section::Cards,
        Section::Choices,
        Section::OpeningHand,
        Section::Variants,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::YourTurn => "Your turn",
            Section::Cards => "Hand & cards",
            Section::Choices => "Choices",
            Section::OpeningHand => "Mulligan",
            Section::Variants => "Planechase & conspiracies",
        }
    }
}

/// One remappable binding: what it does and where it starts.
pub struct Binding {
    pub action: Action,
    pub section: Section,
    pub default: KeyCode,
    pub label: &'static str,
}

const fn b(action: Action, section: Section, default: KeyCode, label: &'static str) -> Binding {
    Binding { action, section, default, label }
}

/// Every remappable binding, once each (`tests::every_action_is_bound_once`).
pub const BINDINGS: &[Binding] = {
    use Action::*;
    use Section::*;
    &[
        b(ToggleHelp, General, KeyCode::F1, "Toggle this help (also ?)"),
        b(Chat, General, KeyCode::KeyT, "Chat"),
        b(Graveyard, General, KeyCode::KeyG, "Browse your graveyard (click a pile for others')"),
        b(Exile, General, KeyCode::KeyV, "Browse the exile zone"),
        b(LifeGraph, General, KeyCode::KeyI, "Per-turn life history graph"),
        b(ToggleLog, General, KeyCode::KeyO, "Collapse / expand the game log"),
        b(ExportState, General, KeyCode::KeyX, "Export game state"),
        b(DebugConsole, General, KeyCode::Backquote, "Debug console"),
        b(AnimSlower, General, KeyCode::BracketLeft, "Animations slower"),
        b(AnimFaster, General, KeyCode::BracketRight, "Animations faster"),
        b(AnimReset, General, KeyCode::Backslash, "Animation speed reset"),
        b(Pass, YourTurn, KeyCode::Space, "Pass priority"),
        b(EndTurn, YourTurn, KeyCode::KeyE, "End turn"),
        b(NextTurn, YourTurn, KeyCode::KeyN, "Next turn (skip to your main)"),
        b(Attack, YourTurn, KeyCode::KeyA, "Attack all · confirm attackers"),
        b(HoldPriority, YourTurn, KeyCode::KeyH, "Hold priority (auto-pass on/off)"),
        b(TakeBack, YourTurn, KeyCode::KeyZ, "Take back your last action (Shift: pick several)"),
        b(Hint, YourTurn, KeyCode::KeyQ, "Hint: what the bot would do for you"),
        b(Flip, Cards, KeyCode::KeyF, "Flip double-faced card"),
        b(AltCost, Cards, KeyCode::KeyL, "Cast for alternative cost"),
        b(AbilityMenu, Cards, KeyCode::KeyM, "Open ability menu"),
        b(Cycle, Cards, KeyCode::KeyC, "Cycle the selected card"),
        b(Equip, Cards, KeyCode::KeyE, "Equip the hovered Equipment"),
        b(Keep, OpeningHand, KeyCode::KeyK, "Keep hand"),
        b(Mulligan, OpeningHand, KeyCode::KeyM, "Mulligan"),
        b(SerumPowder, OpeningHand, KeyCode::KeyP, "Serum Powder"),
        b(PlanarDie, Variants, KeyCode::KeyP, "Roll the planar die"),
        b(RevealAgenda, Variants, KeyCode::KeyR, "Reveal your hidden agenda"),
        // Not B: a colour prompt reads W U B R G.
        b(PeekBoard, Choices, KeyCode::KeyJ, "Hold: see the board under a prompt"),
    ]
};

/// Overlay rows that are not one remappable action.
pub const FIXED: &[(Section, &str, &str)] = &[
    (Section::General, "Esc", "Cancel / close / back"),
    (Section::General, "Hover", "Preview card beside cursor"),
    (Section::General, "Ctrl (hold)", "Zoom camera to hovered card"),
    (Section::General, "Alt (hold)", "Centered card · counters & P/T"),
    (Section::General, "1 – 6", "Camera on a seat (again: back home)"),
    (Section::General, "Click phase chart", "Cycle stop / skip for that step"),
    (Section::Cards, "Click · Enter", "Play / cast / select target"),
    (Section::Cards, "Tab · arrows · WASD", "Move selection (Shift+Tab back)"),
    (Section::Cards, "Right-click", "Cancel · quick-play the card's hint"),
    (Section::Choices, "Tab · arrows", "Move between a prompt's buttons"),
    (Section::Choices, "Enter · Space", "Press the highlighted button"),
    (Section::Choices, "W U B R G", "Choose that colour"),
];

/// The letters that move the selection cursor.
pub const CURSOR_LETTERS: [KeyCode; 4] = [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD];

/// The keys behind [`FIXED`]'s rows that a shortcut can be moved onto, and
/// what they do anyway: a remap there fires both.
pub const FIXED_KEYS: &[(KeyCode, &str)] = &[
    (KeyCode::KeyW, "Move selection"),
    (KeyCode::KeyA, "Move selection"),
    (KeyCode::KeyS, "Move selection"),
    (KeyCode::KeyD, "Move selection"),
    (KeyCode::Tab, "Move selection"),
    (KeyCode::Enter, "Play / cast / select target"),
    (KeyCode::Digit1, "Camera on a seat"),
    (KeyCode::Digit2, "Camera on a seat"),
    (KeyCode::Digit3, "Camera on a seat"),
    (KeyCode::Digit4, "Camera on a seat"),
    (KeyCode::Digit5, "Camera on a seat"),
    (KeyCode::Digit6, "Camera on a seat"),
];

/// Pairs that share a default key on purpose: they never both fire, because
/// one only reads its key in a state where the other can't act.
/// `tests::default_keys_only_share_where_allowed` holds the rest apart, and
/// [`Keybinds::clashes`] doesn't report them.
pub const SHARED_DEFAULTS: &[(Action, Action, &str)] = &[
    (Action::Equip, Action::EndTurn, "E ends the turn unless it is equipping a hovered Equipment"),
    (Action::Mulligan, Action::AbilityMenu, "the mulligan prompt owns the keyboard"),
    (Action::SerumPowder, Action::PlanarDie, "the mulligan prompt owns the keyboard"),
];

/// The key each remappable action is on now.
#[derive(Resource, Clone, Debug)]
pub struct Keybinds {
    keys: HashMap<Action, KeyCode>,
}

impl Default for Keybinds {
    fn default() -> Self {
        Self { keys: BINDINGS.iter().map(|b| (b.action, b.default)).collect() }
    }
}

impl Keybinds {
    pub fn key(&self, action: Action) -> KeyCode {
        self.keys.get(&action).copied().unwrap_or_else(|| binding(action).default)
    }

    /// Whether `action`'s key went down this frame.
    pub fn just_pressed(&self, keyboard: &ButtonInput<KeyCode>, action: Action) -> bool {
        keyboard.just_pressed(self.key(action))
    }

    /// The key's name as the overlay and a button label print it.
    pub fn label(&self, action: Action) -> String {
        key_label(self.key(action))
    }

    pub fn set(&mut self, action: Action, key: KeyCode) {
        self.keys.insert(action, key);
    }

    /// Every binding back on its default key.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The bindings `config.toml` keeps: action name → key name for each one
    /// moved off its default.
    pub fn overrides(&self) -> std::collections::BTreeMap<String, String> {
        BINDINGS
            .iter()
            .filter(|b| self.key(b.action) != b.default)
            .map(|b| (format!("{:?}", b.action), key_name(self.key(b.action))))
            .collect()
    }

    /// The defaults with `overrides` applied; a name it doesn't know (a key
    /// or action from another version) is skipped, not an error.
    pub fn from_overrides(overrides: &std::collections::BTreeMap<String, String>) -> Self {
        let mut binds = Self::default();
        for (action, key) in overrides {
            let action = BINDINGS.iter().map(|b| b.action).find(|a| format!("{a:?}") == *action);
            if let (Some(action), Some(key)) = (action, key_from_name(key)) {
                binds.set(action, key);
            }
        }
        binds
    }

    /// What the client itself does with `action`'s key, if it is one of
    /// [`FIXED_KEYS`]. Attack on `A` is the default: the cursor gives the
    /// letter up while there is an attack to declare (`kb_cursor`).
    pub fn fixed_clash(&self, action: Action) -> Option<&'static str> {
        let key = self.key(action);
        FIXED_KEYS
            .iter()
            .find(|(k, _)| *k == key && !(action == Action::Attack && CURSOR_LETTERS.contains(k)))
            .map(|(_, does)| *does)
    }

    /// The other actions on `action`'s key that would fire with it — the
    /// [`SHARED_DEFAULTS`] pairs, which a state keeps apart, aside.
    pub fn clashes(&self, action: Action) -> Vec<Action> {
        let key = self.key(action);
        BINDINGS
            .iter()
            .map(|b| b.action)
            .filter(|&other| other != action && self.key(other) == key)
            .filter(|&other| {
                !SHARED_DEFAULTS.iter().any(|(a, b, _)| (*a, *b) == (action, other) || (*b, *a) == (action, other))
            })
            .collect()
    }
}

/// The keys a shortcut may be moved to: letters, digits, function keys and
/// the plain punctuation and editing keys. Not Esc (it cancels and closes
/// everything), not a modifier, not the arrows (the selection cursor's).
pub const REMAPPABLE_KEYS: &[KeyCode] = {
    use KeyCode::*;
    &[
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP,
        KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2, Digit3,
        Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11,
        F12, Space, Enter, Tab, Backspace, Backquote, BracketLeft, BracketRight, Backslash, Slash,
        Semicolon, Quote, Comma, Period, Minus, Equal, Insert, Delete, Home, End, PageUp, PageDown,
    ]
};

/// A key's name in `config.toml` (`KeyCode`'s own: "KeyG", "Space").
pub fn key_name(key: KeyCode) -> String {
    format!("{key:?}")
}

pub fn key_from_name(name: &str) -> Option<KeyCode> {
    REMAPPABLE_KEYS.iter().copied().find(|k| key_name(*k) == name)
}

pub fn binding(action: Action) -> &'static Binding {
    BINDINGS.iter().find(|b| b.action == action).expect("every Action is in BINDINGS")
}

/// A key's printed name: `KeyG` → "G", `Digit1` → "1", `BracketLeft` → "[".
pub fn key_label(key: KeyCode) -> String {
    let named = match key {
        KeyCode::Space => "Space",
        KeyCode::Enter => "Enter",
        KeyCode::Tab => "Tab",
        KeyCode::Backspace => "Backspace",
        KeyCode::Backquote => "`",
        KeyCode::BracketLeft => "[",
        KeyCode::BracketRight => "]",
        KeyCode::Backslash => "\\",
        KeyCode::Slash => "/",
        KeyCode::Semicolon => ";",
        KeyCode::Quote => "'",
        KeyCode::Comma => ",",
        KeyCode::Period => ".",
        KeyCode::Minus => "-",
        KeyCode::Equal => "=",
        KeyCode::ArrowUp => "↑",
        KeyCode::ArrowDown => "↓",
        KeyCode::ArrowLeft => "←",
        KeyCode::ArrowRight => "→",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    let debug = format!("{key:?}");
    debug
        .strip_prefix("Key")
        .or_else(|| debug.strip_prefix("Digit"))
        .unwrap_or(&debug)
        .to_string()
}

/// The overlay's rows for `section`: the remappable bindings at their current
/// keys, then the fixed rows.
pub fn help_rows(binds: &Keybinds, section: Section) -> Vec<(String, String)> {
    BINDINGS
        .iter()
        .filter(|b| b.section == section)
        .map(|b| (binds.label(b.action), b.label.to_string()))
        .chain(
            FIXED
                .iter()
                .filter(|(s, ..)| *s == section)
                .map(|(_, k, l)| (k.to_string(), l.to_string())),
        )
        .collect()
}

/// A label that names the key its action is on: `{key}` in the text, filled
/// in by [`sync_key_hints`] and again after a remap.
#[derive(Component)]
#[require(Text)]
pub struct KeyHint(pub Action, pub &'static str);

pub fn sync_key_hints(binds: Res<Keybinds>, mut hints: Query<(Ref<KeyHint>, &mut Text)>) {
    for (hint, mut text) in &mut hints {
        if hint.is_added() || binds.is_changed() {
            text.0 = hint.1.replace("{key}", &binds.label(hint.0));
        }
    }
}

#[cfg(test)]
mod tests {
    /// A button's label follows its key when it is remapped.
    #[test]
    fn a_key_hint_names_the_live_key() {
        let mut app = App::new();
        app.init_resource::<Keybinds>().add_systems(Update, sync_key_hints);
        let hint = app.world_mut().spawn(KeyHint(Action::Keep, "Keep ({key})")).id();
        app.update();
        assert_eq!(app.world().get::<Text>(hint).unwrap().0, "Keep (K)");
        app.world_mut().resource_mut::<Keybinds>().set(Action::Keep, KeyCode::KeyY);
        app.update();
        assert_eq!(app.world().get::<Text>(hint).unwrap().0, "Keep (Y)");
    }

    use super::*;


    /// Exhaustive over `Action`, so a new variant fails to compile until it is
    /// listed here — and then fails the test until it is in `BINDINGS`.
    fn all_actions() -> Vec<Action> {
        use Action::*;
        let all = [
            ToggleHelp, ToggleLog, DebugConsole, ExportState, Graveyard, Exile, LifeGraph, Chat, AnimSlower,
            AnimFaster, AnimReset, Pass, EndTurn, NextTurn, Attack, HoldPriority, TakeBack, Hint, Flip,
            AltCost, AbilityMenu, Cycle, Equip, Keep, Mulligan, SerumPowder, PlanarDie,
            RevealAgenda, PeekBoard,
        ];
        for a in all {
            match a {
                ToggleHelp | ToggleLog | DebugConsole | ExportState | Graveyard | Exile | LifeGraph | Chat
                | AnimSlower | AnimFaster | AnimReset | Pass | EndTurn | NextTurn | Attack
                | HoldPriority | TakeBack | Hint | Flip | AltCost | AbilityMenu | Cycle | Equip | Keep
                | Mulligan | SerumPowder | PlanarDie | RevealAgenda | PeekBoard => {}
            }
        }
        all.to_vec()
    }

    #[test]
    fn every_action_is_bound_once() {
        for a in all_actions() {
            let n = BINDINGS.iter().filter(|b| b.action == a).count();
            assert_eq!(n, 1, "{a:?} is in BINDINGS {n} times");
        }
    }

    /// Two actions on one default key both fire on one press unless a state
    /// keeps them apart — which is how `G` revealed a hidden agenda *and*
    /// opened the graveyard, and `E` on a hovered Equipment ended the turn.
    #[test]
    fn default_keys_only_share_where_allowed() {
        for (i, x) in BINDINGS.iter().enumerate() {
            for y in &BINDINGS[i + 1..] {
                if x.default != y.default {
                    continue;
                }
                let allowed = SHARED_DEFAULTS.iter().any(|(a, b, _)| {
                    (*a, *b) == (x.action, y.action) || (*b, *a) == (x.action, y.action)
                });
                assert!(allowed, "{:?} and {:?} both default to {:?}", x.action, y.action, x.default);
            }
        }
    }

    /// No default is on a key the client uses anyway, and a remap onto one
    /// says so.
    #[test]
    fn a_remap_onto_a_fixed_key_is_a_clash() {
        let mut binds = Keybinds::default();
        for b in BINDINGS {
            assert_eq!(binds.fixed_clash(b.action), None, "{:?} by default", b.action);
        }
        binds.set(Action::Hint, KeyCode::KeyD);
        assert_eq!(binds.fixed_clash(Action::Hint), Some("Move selection"));
        binds.set(Action::Hint, KeyCode::Digit2);
        assert_eq!(binds.fixed_clash(Action::Hint), Some("Camera on a seat"));
    }

    #[test]
    fn every_section_has_rows_and_the_overlay_follows_a_remap() {
        let mut binds = Keybinds::default();
        for s in Section::ALL {
            assert!(!help_rows(&binds, s).is_empty(), "{s:?} is empty");
        }
        assert!(help_rows(&binds, Section::General).contains(&("T".into(), "Chat".into())));
        binds.set(Action::Chat, KeyCode::Enter);
        assert!(help_rows(&binds, Section::General).contains(&("Enter".into(), "Chat".into())));
    }

    /// A remap round-trips through the config's names, keeps only what
    /// moved, and reports the action it now collides with.
    #[test]
    fn remaps_persist_and_report_clashes() {
        let mut binds = Keybinds::default();
        assert!(binds.overrides().is_empty(), "defaults write nothing");
        binds.set(Action::Chat, KeyCode::KeyG);
        let saved = binds.overrides();
        assert_eq!(saved.get("Chat").map(String::as_str), Some("KeyG"));
        assert_eq!(saved.len(), 1);
        assert_eq!(Keybinds::from_overrides(&saved).key(Action::Chat), KeyCode::KeyG);
        assert_eq!(binds.clashes(Action::Chat), vec![Action::Graveyard]);
        assert!(binds.clashes(Action::EndTurn).is_empty(), "Equip shares E on purpose");
        let junk = [("Chat".to_string(), "NoSuchKey".to_string()), ("NoSuchAction".into(), "KeyQ".into())];
        assert_eq!(Keybinds::from_overrides(&junk.into_iter().collect()).key(Action::Chat), KeyCode::KeyT);
    }

    #[test]
    fn key_labels_read_as_printed() {
        assert_eq!(key_label(KeyCode::KeyG), "G");
        assert_eq!(key_label(KeyCode::Digit3), "3");
        assert_eq!(key_label(KeyCode::F1), "F1");
        assert_eq!(key_label(KeyCode::Backquote), "`");
    }
}
