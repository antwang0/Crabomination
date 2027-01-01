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
use std::borrow::Cow;
use std::collections::HashMap;

/// A remappable keyboard action.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    ToggleHelp,
    ToggleLog,
    DebugConsole,
    /// Report a problem. Under its old name: players' own keys are saved by it.
    ExportState,
    Graveyard,
    Exile,
    LifeGraph,
    Chat,
    React,
    Point,
    Deal,
    Recap,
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
    Replay,
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::General,
        Section::YourTurn,
        Section::Cards,
        Section::Choices,
        Section::OpeningHand,
        Section::Variants,
        Section::Replay,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::YourTurn => "Your turn",
            Section::Cards => "Hand & cards",
            Section::Choices => "Choices",
            Section::OpeningHand => "Mulligan",
            Section::Variants => "Planechase & conspiracies",
            Section::Replay => "Replays",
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
        b(React, General, KeyCode::KeyY, "Say something quick (1 – 8), or mute a player"),
        b(Point, General, KeyCode::Period, "Point at the card or player under the cursor (also middle click)"),
        b(Deal, General, KeyCode::Comma, "Offer another player a deal (three players or more)"),
        b(Graveyard, General, KeyCode::KeyG, "Browse your graveyard (click a pile for others')"),
        b(Exile, General, KeyCode::KeyV, "Browse the exile zone"),
        b(LifeGraph, General, KeyCode::KeyI, "Per-turn life history graph"),
        b(Recap, General, KeyCode::KeyB, "What the others did since your last turn"),
        b(ToggleLog, General, KeyCode::KeyO, "Collapse / expand the game log"),
        b(ExportState, General, KeyCode::KeyX, "Report a problem"),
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
    (Section::General, "Alt (hold)", "Large card · counters, P/T, rulings"),
    (Section::General, "1 – 6", "Camera on a seat (again: back home)"),
    (Section::General, "Click a step", "Cycle stop / skip for that step"),
    (Section::Cards, "Click · Enter", "Play / cast / select target"),
    (Section::Cards, "Tab · arrows · WASD", "Move selection (Shift+Tab back)"),
    (Section::Cards, "Right-click", "Cancel · quick-play the card's hint"),
    (Section::Choices, "Tab · arrows", "Move between a prompt's buttons"),
    (Section::Choices, "Enter · Space", "Press the highlighted button"),
    (Section::Choices, "W U B R G", "Choose that colour"),
    (Section::Replay, "Space", "Play / pause (also a game you watch)"),
    (Section::Replay, "← →", "A step back / on (Shift: a turn)"),
    (Section::Replay, "Home · End", "To the start / the end"),
    (Section::Replay, "H", "Show every hand"),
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

/// The key each remappable action is on now, and what the player holds.
#[derive(Resource, Clone, Debug)]
pub struct Keybinds {
    keys: HashMap<Action, KeyCode>,
    /// A controller is in the player's hands: what is said names its buttons.
    pad: Option<PadMake>,
    /// They play with their fingers (`systems::touch`): what is said names what is on the
    /// screen, and no key.
    fingers: bool,
}

impl Default for Keybinds {
    fn default() -> Self {
        Self { keys: BINDINGS.iter().map(|b| (b.action, b.default)).collect(), pad: None, fingers: false }
    }
}

/// Whose names a controller's buttons have. The buttons themselves are told
/// apart by where they are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PadMake {
    /// Xbox, and every one that copies it.
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

impl PadMake {
    pub fn of(vendor: Option<u16>) -> Self {
        match vendor {
            Some(0x054c) => PadMake::PlayStation,
            Some(0x057e) => PadMake::Nintendo,
            _ => PadMake::Xbox,
        }
    }

    pub fn name(self, button: GamepadButton) -> &'static str {
        use GamepadButton as B;
        let names = match button {
            B::South => ["A", "Cross", "B"],
            B::East => ["B", "Circle", "A"],
            B::West => ["X", "Square", "Y"],
            B::North => ["Y", "Triangle", "X"],
            B::LeftTrigger => ["LB", "L1", "L"],
            B::RightTrigger => ["RB", "R1", "R"],
            B::LeftTrigger2 => ["LT", "L2", "ZL"],
            B::RightTrigger2 => ["RT", "R2", "ZR"],
            B::LeftThumb => ["Left stick, pressed", "L3", "Left stick, pressed"],
            B::RightThumb => ["Right stick, pressed", "R3", "Right stick, pressed"],
            B::Select => ["Select", "Share", "−"],
            B::Start => ["Start", "Options", "+"],
            _ => return "",
        };
        names[self as usize]
    }
}

/// The controller's button for `action`. What has none is on the table to be
/// clicked.
pub fn pad_button(action: Action) -> Option<GamepadButton> {
    Some(match action {
        Action::Pass => GamepadButton::West,
        Action::Hint => GamepadButton::North,
        Action::Attack => GamepadButton::RightTrigger,
        Action::EndTurn => GamepadButton::LeftTrigger,
        Action::AbilityMenu => GamepadButton::Select,
        Action::React => GamepadButton::RightThumb,
        Action::Point => GamepadButton::LeftThumb,
        Action::ToggleHelp => GamepadButton::Start,
        _ => return None,
    })
}

/// The button on the screen for `action`, for those whom a sentence names.
fn on_screen(action: Action) -> &'static str {
    match action {
        Action::Pass => "Pass",
        Action::Attack => "Attack",
        Action::EndTurn => "End Turn",
        Action::NextTurn => "Next Turn",
        Action::Hint => "Hint",
        Action::TakeBack => "Undo",
        Action::HoldPriority => "Auto-pass",
        Action::ToggleHelp => "?",
        _ => "Tap",
    }
}

/// What is said of the mouse and of Esc, said of a finger. In this order.
const ON_TOUCH: &[(&str, &str)] = &[
    (" (Esc)", ""),
    (" (Esc cancels)", ""),
    (" or Esc, or click outside", " outside"),
    (" · Esc closes", ""),
    (" Esc closes.", ""),
    ("Esc closes", ""),
    ("Esc to close", ""),
    ("Press Esc", "Tap Cancel"),
    ("Point at one to read it, and hold Alt", "Tap one to read it, and hold a finger on it"),
    ("hold Alt", "hold a finger on it"),
    (" · middle-click for its art", ""),
    ("ight-click a card", "ap a card with two fingers"),
    ("Rap ", "Tap "),
    ("right-click", "two fingers"),
    ("Right-click", "Two fingers"),
    ("Click", "Tap"),
    ("click", "tap"),
];

/// The help panel's rows for fingers.
pub const TOUCH_ROWS: &[(&str, &str)] = &[
    ("Tap", "Play, select, press. A card in your hand: once to read it, again to play it"),
    ("Drag", "A card onto the table, an attacker to whom it attacks, a list to scroll it"),
    ("Hold a finger", "The card, large, with its rulings"),
    ("Two fingers", "A card's other uses"),
];

/// The help panel's rows for a controller.
const PAD_ROWS: &[(&[GamepadButton], &str)] = &[
    (&[GamepadButton::South], "Click · play / select / press what is lit"),
    (&[GamepadButton::East], "Cancel / back · the menu"),
    (&[GamepadButton::West], "Pass"),
    (&[GamepadButton::North], "Hint"),
    (&[GamepadButton::RightTrigger], "Attack / confirm the attack"),
    (&[GamepadButton::LeftTrigger], "End your turn"),
    (&[GamepadButton::LeftTrigger2], "Hold: the card, large, with its rulings"),
    (&[GamepadButton::RightTrigger2], "A card's other uses (a right click)"),
    (&[GamepadButton::Select], "A permanent's abilities"),
    (&[GamepadButton::LeftThumb], "Point at a card or player"),
    (&[GamepadButton::RightThumb], "Reactions"),
    (&[GamepadButton::Start], "This list"),
];

impl Keybinds {
    pub fn key(&self, action: Action) -> KeyCode {
        self.keys.get(&action).copied().unwrap_or_else(|| binding(action).default)
    }

    /// Whether `action`'s key went down this frame.
    pub fn just_pressed(&self, keyboard: &ButtonInput<KeyCode>, action: Action) -> bool {
        keyboard.just_pressed(self.key(action))
    }

    /// What the player presses for `action`, as the overlay and a button's
    /// label print it: a key, or a button of the controller they hold, or the one on the
    /// screen for a finger.
    pub fn label(&self, action: Action) -> String {
        if self.fingers {
            return on_screen(action).into();
        }
        self.on_pad(action).map_or_else(|| key_label(self.key(action)), str::to_string)
    }

    fn on_pad(&self, action: Action) -> Option<&'static str> {
        Some(self.pad?.name(pad_button(action)?))
    }

    /// [`Self::label`] behind a button's name, " (E)". Nothing for one that
    /// the controller in hand has no button for, and for fingers: it is clicked.
    pub fn tag(&self, action: Action) -> String {
        match self.fingers || self.pad.is_some() && pad_button(action).is_none() {
            true => String::new(),
            false => format!(" ({})", self.label(action)),
        }
    }

    /// The player picks up a controller, or goes back to the keyboard.
    pub fn hold(&mut self, pad: Option<PadMake>) {
        self.pad = pad;
    }

    pub fn pad(&self) -> Option<PadMake> {
        self.pad
    }

    /// The player touches the screen, or goes back to the mouse.
    pub fn touch(&mut self, fingers: bool) {
        self.fingers = fingers;
    }

    pub fn fingers(&self) -> bool {
        self.fingers
    }

    /// What cancels and closes.
    pub fn esc(&self) -> &'static str {
        if self.fingers {
            return "Cancel";
        }
        self.pad.map_or("Esc", |make| make.name(GamepadButton::East))
    }

    /// What is held to see a card large.
    pub fn large_view(&self) -> &'static str {
        if self.fingers {
            return "a finger on it";
        }
        self.pad.map_or("Alt", |make| make.name(GamepadButton::LeftTrigger2))
    }

    /// What acts on the card or button that is lit.
    pub fn choose(&self) -> &'static str {
        if self.fingers {
            return "Tap";
        }
        self.pad.map_or("Click / Enter", |make| make.name(GamepadButton::South))
    }

    /// What goes from one card to the next.
    pub fn steps(&self) -> &'static str {
        if self.pad.is_some() { "D-pad" } else { "Tab / ← →" }
    }

    /// `words` with the key for `action` in place of `{}`, and the one that
    /// closes in place of `Esc`. " ({})" goes where the controller has no
    /// button for it.
    fn fill(&self, action: Option<Action>, words: &str) -> String {
        let said = match action {
            Some(action) if self.tag(action).is_empty() => words.replace(" ({})", "").replace("{} or ", ""),
            Some(action) => words.replace("{}", &self.label(action)),
            None => words.to_string(),
        };
        self.on_this(said)
    }

    /// What `words` say of the mouse and of two keys, said of the controller
    /// while one is in hand.
    pub fn on_this(&self, words: String) -> String {
        use GamepadButton as B;
        if self.fingers {
            return ON_TOUCH.iter().fold(words, |words, (mouse, finger)| words.replace(mouse, finger));
        }
        let Some(make) = self.pad else { return words };
        let said = [
            ("Esc", B::East),
            ("hold Alt", B::LeftTrigger2),
            ("Click to add", B::South),
            ("ight-click", B::RightTrigger2),
            ("middle-click", B::LeftThumb),
        ];
        said.into_iter().fold(words, |words, (mouse, button)| {
            let name = make.name(button);
            match mouse {
                "hold Alt" => words.replace(mouse, &format!("hold {name}")),
                "Click to add" => words.replace(mouse, &format!("{name} to add")),
                "ight-click" => words.replace("right-click", name).replace("Right-click a card", &format!("{name} on a card")),
                _ => words.replace(mouse, name),
            }
        })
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

    /// Every action on `key`.
    pub fn on_key(&self, key: KeyCode) -> impl Iterator<Item = Action> + '_ {
        BINDINGS.iter().map(|b| b.action).filter(move |a| self.key(*a) == key)
    }

    /// The other actions on `action`'s key that would fire with it — the
    /// [`SHARED_DEFAULTS`] pairs, which a state keeps apart, aside.
    pub fn clashes(&self, action: Action) -> Vec<Action> {
        self.on_key(self.key(action))
            .filter(|&other| other != action)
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

/// What `key` does whatever is bound to it. (The cursor's W A S D and the
/// camera's digits step aside for a shortcut moved onto them.)
pub fn fixed_use(key: KeyCode) -> Option<&'static str> {
    match key {
        KeyCode::Enter => Some("Play / cast / select target"),
        KeyCode::Tab => Some("Move selection"),
        _ => None,
    }
}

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

/// A label that names a shortcut's key: `{}` in it is the key it is on now
/// ([`update_key_labels`]).
#[derive(Component, Clone)]
pub struct KeyLabel(Option<Action>, Cow<'static, str>);

/// The text of a [`KeyLabel`]: on its default key until the next update.
pub fn key_text(action: Action, words: &'static str) -> (Text, KeyLabel) {
    (Text::new(words.replace("{}", &key_label(binding(action).default))), KeyLabel(Some(action), words.into()))
}

/// The text of a label that names Esc: the controller's button for it while
/// one is in hand.
pub fn esc_text(words: impl Into<Cow<'static, str>>) -> (Text, KeyLabel) {
    let words = words.into();
    (Text::new(words.clone()), KeyLabel(None, words))
}

/// For a text that is there already, with Esc in it.
pub fn names_esc(words: impl Into<Cow<'static, str>>) -> KeyLabel {
    KeyLabel(None, words.into())
}

/// For a text that is there already, which `words` fill.
pub fn names_key(action: Action, words: &'static str) -> KeyLabel {
    KeyLabel(Some(action), words.into())
}

/// Keep every [`KeyLabel`] on its shortcut's live key.
pub fn update_key_labels(binds: Res<Keybinds>, mut labels: Query<(&mut Text, Ref<KeyLabel>)>) {
    for (mut text, label) in &mut labels {
        if binds.is_changed() || label.is_added() {
            let want = binds.fill(label.0, &label.1);
            if text.0 != want {
                text.0 = want;
            }
        }
    }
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

/// The overlay's rows for the controller in hand.
pub fn pad_rows(make: PadMake) -> Vec<(String, String)> {
    let sticks = [("Left stick", "Move the pointer"), ("Right stick", "Scroll"), ("D-pad", "Next card, or next button")];
    let sticks = sticks.map(|(keys, does)| (keys.to_string(), does.to_string()));
    let named = |buttons: &[GamepadButton]| buttons.iter().map(|b| make.name(*b)).collect::<Vec<_>>().join(" · ");
    sticks.into_iter().chain(PAD_ROWS.iter().map(|(buttons, does)| (named(buttons), does.to_string()))).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A button's label follows its key when it is remapped.
    #[test]
    fn a_key_label_names_the_live_key() {
        let mut app = App::new();
        app.init_resource::<Keybinds>().add_systems(Update, update_key_labels);
        let label = app.world_mut().spawn(key_text(Action::Keep, "Keep ({})")).id();
        app.update();
        assert_eq!(app.world().get::<Text>(label).unwrap().0, "Keep (K)");
        app.world_mut().resource_mut::<Keybinds>().set(Action::Keep, KeyCode::KeyY);
        app.update();
        assert_eq!(app.world().get::<Text>(label).unwrap().0, "Keep (Y)");
    }

    /// Exhaustive over `Action`, so a new variant fails to compile until it is
    /// listed here — and then fails the test until it is in `BINDINGS`.
    fn all_actions() -> Vec<Action> {
        use Action::*;
        let all = [
            ToggleHelp, ToggleLog, DebugConsole, ExportState, Graveyard, Exile, LifeGraph, Chat, React, AnimSlower,
            AnimFaster, AnimReset, Pass, EndTurn, NextTurn, Attack, HoldPriority, TakeBack, Hint, Flip,
            AltCost, AbilityMenu, Cycle, Equip, Keep, Mulligan, SerumPowder, PlanarDie,
            RevealAgenda, PeekBoard, Recap, Point, Deal,
        ];
        for a in all {
            match a {
                ToggleHelp | ToggleLog | DebugConsole | ExportState | Graveyard | Exile | LifeGraph | Chat
                | React | AnimSlower | AnimFaster | AnimReset | Pass | EndTurn | NextTurn | Attack
                | HoldPriority | TakeBack | Hint | Flip | AltCost | AbilityMenu | Cycle | Equip | Keep
                | Mulligan | SerumPowder | PlanarDie | RevealAgenda | PeekBoard | Recap | Point
                | Deal => {}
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
    /// says so. The cursor's letters and the camera's digits step aside
    /// instead: they ask [`Keybinds::on_key`] who else has the key.
    #[test]
    fn a_remap_onto_a_fixed_key_is_a_clash() {
        let mut binds = Keybinds::default();
        for b in BINDINGS {
            assert_eq!(fixed_use(binds.key(b.action)), None, "{:?} by default", b.action);
        }
        binds.set(Action::Hint, KeyCode::Tab);
        assert_eq!(fixed_use(binds.key(Action::Hint)), Some("Move selection"));
        binds.set(Action::Hint, KeyCode::KeyD);
        assert_eq!(fixed_use(binds.key(Action::Hint)), None);
        assert_eq!(binds.on_key(KeyCode::KeyD).collect::<Vec<_>>(), [Action::Hint]);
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

    /// Words about the mouse and Alt are about the controller while one is in
    /// hand, and else as they were written.
    #[test]
    fn what_a_hint_says_of_the_mouse_it_says_of_the_controller() {
        let words = "Click to add · right-click to take out · middle-click for its art · hold Alt to read";
        let mut binds = Keybinds::default();
        assert_eq!(binds.on_this(words.into()), words);
        binds.hold(Some(PadMake::PlayStation));
        assert_eq!(binds.on_this(words.into()), "Cross to add · R2 to take out · L3 for its art · hold L2 to read");
        assert_eq!(binds.on_this("Right-click a card. Press Esc.".into()), "R2 on a card. Press Circle.");
        // Fingers have no keys: what is on the screen is named.
        binds.hold(None);
        binds.touch(true);
        assert_eq!(binds.on_this(words.into()), "Tap to add · two fingers to take out · hold a finger on it to read");
        assert_eq!(binds.on_this("Right-click a card. Press Esc.".into()), "Tap a card with two fingers. Tap Cancel.");
        assert_eq!(binds.on_this("Done (Esc)".into()), "Done");
        assert_eq!((binds.tag(Action::Pass).as_str(), binds.label(Action::EndTurn).as_str()), ("", "End Turn"));
    }
}
