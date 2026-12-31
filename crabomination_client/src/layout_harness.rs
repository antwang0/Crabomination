//! Layout harness: boot a fixed busy board and screenshot it.
//!
//! `--layout-fixture <seats>` starts a local match from [`fixture_state`] — a
//! mid-game board with full hands, land and creature rows, graveyards and
//! exile, paused in the viewer's main phase — instead of a fresh deal, so two
//! builds can be compared on the same table. `--screenshot <path>` saves the
//! primary window once the view has been up for `--screenshot-delay` seconds
//! (default 8, for card art to stream in) and then exits. `--window <WxH>`
//! opens the window at that size instead of maximized, so one machine can
//! render several aspect ratios. `--settings-open` opens the Esc menu;
//! `--menu` (or `--menu-format FORMAT`, or `--online`) screenshots the main menu instead,
//! `--host-lobby` the lobby of a game hosted from it, and `--join INVITE` what
//! joining there leads to;
//! `--ui-size PERCENT` draws the UI at that size (0 = Auto); `--zoom-card
//! NAME` holds the camera close over that card on the viewer's board, for a
//! look at what sits on it (counter chips, badges); `--demo-damage` feeds the
//! client a batch of combat damage just before the screenshot, so it catches
//! the damage numerals in flight; `--stack` starts with two spells on the
//! stack, `--stack-depth N` with N (up to six); `--mana-gallery` lays every
//! kind of mana symbol over the board; `--hover-card NAME` hovers one of the
//! viewer's battlefield or hand cards (a screenshot run ignores the real
//! mouse), and `--alt` holds Alt over it; `--take-back play|undo|list|asked`
//! plays a Forest through the live match and, with `undo`, takes it back —
//! with `list` taps it too and opens the take-back list, and `asked` puts up
//! an opponent's take-back request instead;
//! `--combat SCENE` stages a combat
//! or a targeting pick ([`CombatScene`]); `--tokens` adds piles of tokens
//! ([`add_token_piles`]); `--impacts AGE` fires deaths, damage, a dig and
//! mana AGE seconds before the shot ([`fire_impacts_for_screenshot`]);
//! `--life-change` swings every seat's life total a
//! moment before the screenshot, catching the life feedback in flight;
//! `--recap` shows the recap of a made-up round of the others' turns;
//! `--game-over` ends the fixture game, client-side, with a win-chance
//! series behind it;
//! `--hand N` gives the viewer N cards in hand; `--decision scry|search|
//! discard|bottom|choose|color|triggers|mulligan` opens that decision's modal over the
//! board, client-side (`bottom` is the put-back after a mulligan, `choose` a
//! pick from the graveyard), and
//! `--hover-card NAME` then hovers the modal's card of that name;
//! `--partners` makes it a Commander game whose first seats each have two
//! commanders; `--heads` makes four seats a Two-Headed Giant; `--show
//! report|deals|offers|pointing` opens that over the board, `--history
//! matches|decks|files` that page of History over the menu, and
//! `--watch-bots` watches a game of bots, in the `--menu-format`.
//!
//!     cargo run --profile play -p crabomination_client -- \
//!         --layout-fixture 4 --window 1920x1080 --screenshot /tmp/pod.png

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use crabomination::card::CounterType;
use crabomination::game::{GameState, TurnStep};

/// Command-line options for the harness, parsed once in `main`.
#[derive(Resource, Clone, Debug, Default)]
pub struct HarnessArgs {
    /// Seats of the fixture board to boot into, if any.
    pub fixture_seats: Option<usize>,
    pub screenshot: Option<std::path::PathBuf>,
    pub screenshot_delay: f32,
    /// Forced window size (logical px); skips `maximize_window`.
    pub window: Option<(u32, u32)>,
    /// `--settings-open`: open the Esc menu once the view is up, so a
    /// screenshot can show it; with `--menu`, the menu's Settings.
    pub settings_open: bool,
    /// `--shortcut-help`: open the F1 shortcut overlay once the view is up.
    pub shortcut_help: bool,
    /// `--log-collapsed`: start with the game log folded to its stub.
    pub log_collapsed: bool,
    /// `--viewer-out`: the viewer starts the fixture already knocked out
    /// (21 commander damage), for the "You're out" panel and the standings.
    pub viewer_out: bool,
    /// `--hold-seat N`: seat N is a connected player who never acts, so the
    /// game waits on them — a network pod that goes on without the viewer.
    pub hold_seat: Option<usize>,
    /// `--deck-picker`: stay on the menu with Commander selected and the deck
    /// picker open; the screenshot is of the menu, not a match.
    pub deck_picker: bool,
    /// `--saved-decks`: stay on the menu with "Your Decks" open.
    pub saved_decks: bool,
    /// `--deck-builder [PATH]`: go straight to the deck builder, on the
    /// decklist at PATH if there is one, in the `--menu-format` if given.
    pub deck_builder: Option<Option<std::path::PathBuf>>,
    /// `--import-report PATH`: import the decklist at PATH from the menu, as
    /// "Open File" would, so a screenshot shows the problems it finds.
    pub import_report: Option<std::path::PathBuf>,
    /// `--menu`: stay on the main menu; the screenshot is of it.
    /// `--menu-format FORMAT` does too, with that format selected
    /// (`commander` shows the pod options).
    pub menu: bool,
    /// `--online`: stay on the main menu, at its Online page.
    pub online: bool,
    /// `--keymap`: stay on the menu with Settings → Keyboard shortcuts open.
    pub keymap: bool,
    /// `--puzzle N`: start puzzle N (0-based, `server::blunder::items`).
    pub puzzle: Option<usize>,
    /// `--lesson [first|answers|combat|commander]`: start that lesson.
    pub lesson: Option<crate::lesson::Kind>,
    /// `--draft`: go straight into a Cube draft's first pack.
    pub draft: bool,
    /// `--draft N`: with N cards picked already, as a bot would (45: all).
    pub draft_picks: usize,
    /// `--intro`: show the first-game welcome even in a screenshot run.
    pub intro: bool,
    pub menu_format: Option<crate::menu::MatchFormat>,
    /// `--host-lobby`: press "Host Game", in the `--menu-format` if given.
    pub host_lobby: bool,
    /// `--join INVITE`: join by that invite or server address, as the menu's
    /// field would.
    pub join: Option<String>,
    /// `--ui-size PERCENT` (0 = Auto): the UI size for this run.
    pub ui_size: Option<u16>,
    /// `--color-blind`, `--high-contrast`: those colors for this run
    /// (`crate::colors`).
    pub color_blind: bool,
    pub high_contrast: bool,
    /// `--your-look`: "Your Look" is open on the menu.
    pub your_look: bool,
    /// `--looks`: every seat has a portrait, a playmat and card backs of its
    /// own, for this run ([`sample_look`]).
    pub looks: bool,
    /// `--own-menu NAME`: the viewer has this permanent too, and its ability menu is open.
    pub own_menu: Option<String>,
    /// `--zoom-card NAME`: the camera looks down on this card of the
    /// viewer's from close by.
    pub zoom_card: Option<String>,
    /// `--demo-damage`: a batch of damage events, client-side only, a moment
    /// before the screenshot.
    pub demo_damage: bool,
    /// `--recap`: what the others did since our last turn.
    pub recap: bool,
    /// `--stack`: the viewer has cast two spells and holds priority;
    /// `--stack-depth N`, N of them.
    pub stack: Option<usize>,
    /// `--mana-gallery`: a panel of sample costs over the board.
    pub mana_gallery: bool,
    /// `--hover-card NAME`: that card of the viewer's is hovered.
    pub hover_card: Option<String>,
    /// `--hover-tip TEXT`: the pointer rests on the HUD chip whose tip
    /// (`systems::hover_tip`) contains TEXT.
    pub hover_tip: Option<String>,
    /// `--pad FILE`: a controller that does what is written into the file, a
    /// line at a time ([`play_pad_file`]).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub pad: Option<std::path::PathBuf>,
    /// `--alt`: Alt is held, for the large peek and its notes.
    pub alt: bool,
    /// `--take-back play|undo`: the viewer plays a Forest from hand through
    /// the live match (an undo point), and with `undo` then takes it back.
    pub take_back: Option<TakeBackScene>,
    /// `--combat SCENE`: a combat or a targeting pick, staged client-side.
    pub combat: Option<CombatScene>,
    /// `--tokens`: piles of identical tokens on two seats.
    pub tokens: bool,
    /// `--life-change`: every seat's life total swings, client-side, a
    /// moment before the screenshot.
    pub life_change: bool,
    /// `--game-over`: the game is over, lost, after a made-up win-chance
    /// series ([`end_game_for_screenshot`]).
    pub game_over: bool,
    /// `--impacts AGE`: deaths, damage, a dig and mana, fired client-side
    /// AGE seconds before the screenshot ([`fire_impacts_for_screenshot`]).
    pub impacts: Option<f32>,
    /// `--partners`: the fixture is a Commander game (a 1v1 one at two
    /// seats) whose first seats have two commanders each ([`fixture_state`]).
    pub partners: bool,
    /// `--heads`: four seats play as two teams of two.
    pub heads: bool,
    /// `--show THING`: over the board ([`show_for_screenshot`]).
    pub show: Option<String>,
    /// `--history PAGE`: over the menu.
    pub history: Option<String>,
    /// `--watch-bots`: watch a game of bots.
    pub watch_bots: bool,
    /// `--hand N`: the viewer holds N cards ([`fixture_state`]).
    pub hand: Option<usize>,
    /// `--decision KIND`: a decision of that kind is up for the viewer
    /// ([`stage_decision_for_screenshot`]).
    pub decision: Option<HarnessDecision>,
}

/// The decision modals `--decision` can open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HarnessDecision {
    Scry,
    Search,
    Discard,
    Bottom,
    Choose,
    Color,
    Triggers,
    Mulligan,
}

impl HarnessDecision {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "scry" => Some(HarnessDecision::Scry),
            "search" => Some(HarnessDecision::Search),
            "discard" => Some(HarnessDecision::Discard),
            "bottom" => Some(HarnessDecision::Bottom),
            "choose" => Some(HarnessDecision::Choose),
            "color" => Some(HarnessDecision::Color),
            "triggers" => Some(HarnessDecision::Triggers),
            "mulligan" => Some(HarnessDecision::Mulligan),
            _ => None,
        }
    }
}

impl HarnessArgs {
    pub fn parse(args: &[String]) -> Self {
        let value = |flag: &str| {
            args.windows(2).find_map(|w| (w[0] == flag).then(|| w[1].clone()))
        };
        HarnessArgs {
            fixture_seats: value("--layout-fixture")
                .and_then(|v| v.parse().ok())
                .map(|n: usize| n.clamp(2, 4)),
            screenshot: value("--screenshot").map(std::path::PathBuf::from),
            screenshot_delay: value("--screenshot-delay")
                .and_then(|v| v.parse().ok())
                .unwrap_or(8.0),
            window: value("--window").and_then(|v| {
                let (w, h) = v.split_once('x')?;
                Some((w.parse().ok()?, h.parse().ok()?))
            }),
            settings_open: args.iter().any(|a| a == "--settings-open"),
            shortcut_help: args.iter().any(|a| a == "--shortcut-help"),
            log_collapsed: args.iter().any(|a| a == "--log-collapsed"),
            viewer_out: args.iter().any(|a| a == "--viewer-out"),
            hold_seat: value("--hold-seat").and_then(|v| v.parse().ok()),
            deck_picker: args.iter().any(|a| a == "--deck-picker"),
            saved_decks: args.iter().any(|a| a == "--saved-decks"),
            your_look: args.iter().any(|a| a == "--your-look"),
            looks: args.iter().any(|a| a == "--looks"),
            deck_builder: args
                .iter()
                .any(|a| a == "--deck-builder")
                .then(|| value("--deck-builder").filter(|v| !v.starts_with("--")).map(Into::into)),
            import_report: value("--import-report").map(std::path::PathBuf::from),
            menu: args.iter().any(|a| a == "--menu"),
            keymap: args.iter().any(|a| a == "--keymap"),
            puzzle: value("--puzzle").and_then(|v| v.parse().ok()),
            lesson: args.iter().position(|a| a == "--lesson").map(|at| {
                args.get(at + 1).and_then(|name| crate::lesson::Kind::by_name(name)).unwrap_or_default()
            }),
            draft: args.iter().any(|a| a == "--draft"),
            draft_picks: value("--draft").and_then(|v| v.parse().ok()).unwrap_or(0),
            intro: args.iter().any(|a| a == "--intro"),
            menu_format: value("--menu-format").and_then(|f| crate::menu::MatchFormat::from_cli(&f)),
            host_lobby: args.iter().any(|a| a == "--host-lobby"),
            online: args.iter().any(|a| a == "--online"),
            join: value("--join"),
            ui_size: value("--ui-size").and_then(|v| v.parse().ok()),
            color_blind: args.iter().any(|a| a == "--color-blind"),
            high_contrast: args.iter().any(|a| a == "--high-contrast"),
            own_menu: value("--own-menu"),
            zoom_card: value("--zoom-card"),
            demo_damage: args.iter().any(|a| a == "--demo-damage"),
            recap: args.iter().any(|a| a == "--recap"),
            stack: value("--stack-depth")
                .and_then(|v| v.parse().ok())
                .or(args.iter().any(|a| a == "--stack").then_some(2)),
            mana_gallery: args.iter().any(|a| a == "--mana-gallery"),
            hover_card: value("--hover-card"),
            hover_tip: value("--hover-tip"),
            pad: value("--pad").map(std::path::PathBuf::from),
            alt: args.iter().any(|a| a == "--alt"),
            take_back: value("--take-back").and_then(|v| match v.as_str() {
                "play" => Some(TakeBackScene::Play),
                "undo" => Some(TakeBackScene::Undo),
                "list" => Some(TakeBackScene::List),
                "asked" => Some(TakeBackScene::Asked),
                _ => None,
            }),
            combat: value("--combat").and_then(|v| CombatScene::parse(&v)),
            tokens: args.iter().any(|a| a == "--tokens"),
            life_change: args.iter().any(|a| a == "--life-change"),
            game_over: args.iter().any(|a| a == "--game-over"),
            impacts: value("--impacts").and_then(|v| v.parse().ok()),
            partners: args.iter().any(|a| a == "--partners"),
            heads: args.iter().any(|a| a == "--heads"),
            show: value("--show"),
            history: value("--history"),
            watch_bots: args.iter().any(|a| a == "--watch-bots"),
            hand: value("--hand").and_then(|v| v.parse().ok()),
            decision: value("--decision").and_then(|v| HarnessDecision::parse(&v)),
        }
    }

    /// The screenshot is of the menu, not a match.
    fn menu_shot(&self) -> bool {
        self.deck_picker
            || self.saved_decks
            || self.deck_builder.is_some()
            || self.import_report.is_some()
            || self.menu
            || self.online
            || self.keymap
            || self.draft
            || self.menu_format.is_some()
            || self.host_lobby
            || self.join.is_some()
            || self.history.is_some()
    }
}

/// Card names a fixture seat plays, by row. Looked up by name so a rename in
/// the catalog drops a card rather than breaking the harness.
const LANDS: &[&str] = &[
    "Forest", "Forest", "Forest", "Mountain", "Mountain", "Stomping Ground",
    "Wooded Foothills", "Island",
];
const CREATURES: &[&str] = &[
    "Llanowar Elves", "Grizzly Bears", "Tarmogoyf", "Serra Angel", "Shivan Dragon",
    "Birds of Paradise",
];
const OTHER_PERMANENTS: &[&str] = &["Sol Ring", "Oblivion Ring"];
/// Permanents that carry counters, and the counters they carry — every
/// counter surface (coins, their labels, the P/T and loyalty badges) on one
/// board. Two kinds on one card, and a stack past the coin cap.
const COUNTERED: &[(&str, &[(CounterType, u32)])] = &[
    ("Walking Ballista", &[(CounterType::PlusOnePlusOne, 11)]),
    ("Luminarch Aspirant", &[(CounterType::PlusOnePlusOne, 2), (CounterType::Stun, 1)]),
    ("Hangarback Walker", &[(CounterType::PlusOnePlusOne, 3)]),
    ("Jace, the Mind Sculptor", &[(CounterType::Loyalty, 5)]),
    ("History of Benalia", &[(CounterType::Lore, 2)]),
    ("Everflowing Chalice", &[(CounterType::Charge, 2)]),
];
/// A kicker card and an MDFC among them, so the right-click chips
/// (`hand_chips`) show.
const HAND: &[&str] = &[
    "Lightning Bolt", "Counterspell", "Burst Lightning", "Shatterskull Smashing", "Forest",
    "Serra Angel", "Shivan Dragon",
];
const GRAVEYARD: &[&str] = &["Lightning Bolt", "Grizzly Bears", "Counterspell", "Forest"];

fn defs(names: &[&str]) -> Vec<crabomination::card::CardDefinition> {
    names.iter().filter_map(|n| crabomination::catalog::lookup_by_name(n)).collect()
}

/// A mid-game board for `seats` players (2 = a Modern 1v1, 3-4 = a Commander
/// pod), every seat with a full board, paused in seat 0's precombat main
/// phase with seat 0 holding priority — the match waits on the human, so the
/// table holds still for a screenshot.
///
/// With `partners` it is a Commander game at any size, and its first seats
/// play the pod's two-commander decks (a Partner pair, a commander and its
/// Background), so both of a seat's commanders sit in its command zone.
/// `viewer_hand` sets how many cards the viewer holds (the [`HAND`] list,
/// repeated), `HAND.len()` by default.
pub fn fixture_state(seats: usize, partners: bool, viewer_hand: Option<usize>) -> GameState {
    let mut g = if seats <= 2 && !partners {
        crabomination::demo::build_demo_state_seeded(7)
    } else {
        let mut decks = crabomination::pod::pod_field(seats);
        if partners {
            let pairs = crabomination::pod::target_decks().into_iter().filter(|d| d.commanders.len() == 2);
            for (seat, deck) in decks.iter_mut().zip(pairs) {
                *seat = deck;
            }
        }
        let stock: Vec<crabomination::pod::SeatDeck<'_>> = decks
            .iter()
            .map(|d| crabomination::pod::SeatDeck { commanders: d.commanders, main: d.main })
            .collect();
        crabomination::demo::build_commander_pod_seeded(&stock, crabomination::format::CommanderKind::Commander, 7)
    };
    for seat in 0..g.players.len() {
        g.players[seat].name = if seat == 0 { "You".into() } else { format!("Bot {seat}") };
        for def in defs(LANDS) {
            g.add_card_to_battlefield(seat, def);
        }
        for (i, def) in defs(CREATURES).into_iter().enumerate() {
            let name = def.name;
            let id = g.add_card_to_battlefield(seat, def);
            g.clear_sickness(id);
            let Some(c) = g.battlefield_find_mut(id) else { continue };
            // A couple tapped, so the rotated-card spacing shows.
            c.tapped = i % 3 == 1;
            // A -1/-1 counter and some marked damage on the plain creatures.
            match name {
                "Grizzly Bears" => _ = c.counters.insert(CounterType::MinusOneMinusOne, 1),
                "Serra Angel" => c.damage = 2,
                _ => {}
            }
        }
        for def in defs(OTHER_PERMANENTS) {
            g.add_card_to_battlefield(seat, def);
        }
        for &(name, counters) in COUNTERED {
            let Some(def) = crabomination::catalog::lookup_by_name(name) else { continue };
            let id = g.add_card_to_battlefield(seat, def);
            g.clear_sickness(id);
            if let Some(c) = g.battlefield_find_mut(id) {
                for &(kind, n) in counters {
                    c.counters.insert(kind, n);
                }
            }
        }
        let hand = if seat == 0 { viewer_hand.unwrap_or(HAND.len()) } else { 5 };
        let names: Vec<&str> = HAND.iter().copied().cycle().take(hand).collect();
        for def in defs(&names) {
            g.add_card_to_hand(seat, def);
        }
        for def in defs(GRAVEYARD) {
            g.add_card_to_graveyard(seat, def);
        }
    }
    for def in defs(&["Lightning Bolt", "Grizzly Bears"]) {
        g.add_card_to_exile(1, def);
    }
    g.players[1].poison_counters = 3;
    // An opposing monarch: the crown chip is a lone emoji on its row and
    // leads the viewer's "👑 <name>", so both of the symbol fallback's
    // lookups (Common and Latin runs) show up in a screenshot.
    if seats > 2 {
        g.monarch = Some(2);
    }
    g.turn_number = 6;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

/// The look `seat` has with `--looks`.
pub fn sample_look(seat: usize) -> crabomination::look::Look {
    let [portrait, mat, back] = [
        ["Ruin Crab", "Misty Rainforest", "Brainstorm"],
        ["Goblin Guide", "Mountain", "Lightning Bolt"],
        ["Serra Angel", "Plains", "Swords to Plowshares"],
        ["Dark Confidant", "Swamp", "Damnation"],
    ][seat % 4]
        .map(String::from);
    crabomination::look::Look { portrait, mat, back }
}

/// `--stack`: seat 0 casts Lightning Bolt at seat 1's Serra Angel and, holding
/// priority, Giant Growth on its own Luminarch Aspirant — two items on the
/// stack, the pump on top, with the match waiting on the viewer.
/// `--stack-depth N` casts the first N of those and four more (a deep stack
/// tightens the 3-D pile, `framing::StackLane::card`), within the viewer's
/// red and green mana.
pub fn put_spells_on_stack(g: &mut GameState, depth: usize) {
    use crabomination::game::{GameAction, Target};
    let find = |g: &GameState, seat: usize, name: &str| {
        g.battlefield.iter().find(|c| c.controller == seat && c.definition.name == name).map(|c| Target::Permanent(c.id))
    };
    let casts = [
        ("Lightning Bolt", find(g, 1, "Serra Angel")),
        ("Giant Growth", find(g, 0, "Luminarch Aspirant")),
        ("Shock", Some(Target::Player(1))),
        ("Giant Growth", find(g, 0, "Grizzly Bears")),
        ("Lightning Bolt", Some(Target::Player(1))),
        ("Giant Growth", find(g, 0, "Llanowar Elves")),
    ];
    for (spell, target) in casts.into_iter().take(depth) {
        let Some(def) = crabomination::catalog::lookup_by_name(spell) else { continue };
        let card_id = g.add_card_to_hand(0, def);
        let cast = GameAction::CastSpell {
            card_id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        if let Err(e) = g.perform_action(cast) {
            eprintln!("--stack: casting {spell}: {e:?}");
        }
    }
}

/// `--tokens`: seven Goblins and three tapped ones, two Soldiers and four
/// Treasures for seat 0, five Spirits for seat 1 — piles of each size a
/// token-making deck leaves, in both rows.
pub fn add_token_piles(g: &mut GameState) {
    use crabomination::card::{CardType, Keyword, TokenDefinition};
    let creature = |name: &str, keywords: Vec<Keyword>| TokenDefinition {
        name: name.into(),
        power: 1,
        toughness: 1,
        keywords,
        card_types: vec![CardType::Creature],
        ..Default::default()
    };
    let treasure = TokenDefinition { name: "Treasure".into(), card_types: vec![CardType::Artifact], ..Default::default() };
    let piles = [
        (0, creature("Goblin", vec![]), 10),
        (0, creature("Soldier", vec![]), 2),
        (0, treasure, 4),
        (1, creature("Spirit", vec![Keyword::Flying]), 5),
    ];
    for (seat, token, n) in piles {
        for i in 0..n {
            let id = g.add_token_to_battlefield(seat, &token);
            g.clear_sickness(id);
            // Three of the Goblins have attacked: a tapped pile beside the
            // untapped one.
            if token.name == "Goblin" && i >= 7 && let Some(c) = g.battlefield_find_mut(id) {
                c.tapped = true;
            }
        }
    }
}

/// `--viewer-out`: knock seat 0 out of the fixture with 21 damage from
/// seat 1's commander, and hand the turn to seat 1.
pub fn knock_out_viewer(g: &mut GameState) {
    let Some(&commander) = g.players.get(1).and_then(|p| p.commanders.first()) else { return };
    g.commander_damage.insert((0, commander), 21);
    g.check_state_based_actions();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
}

/// `--deck-picker`: select Commander and open the deck picker, once.
/// `--saved-decks`: open "Your Decks" (over the `--menu-format` if given).
/// `--menu-format FORMAT`: select that format, once. `--online`: turn to that page.
pub fn open_deck_picker_for_screenshot(
    args: Res<HarnessArgs>,
    mut fields: ResMut<crate::menu::MenuFields>,
    mut page: ResMut<crate::menu::MenuPage>,
    mut picker: ResMut<crate::deck_picker::DeckPicker>,
    mut saved: ResMut<crate::saved_decks::SavedDecksPanel>,
    mut look: ResMut<crate::looks::page::LookPage>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    *done = true;
    if args.deck_picker {
        fields.format = crate::menu::MatchFormat::COMMANDER;
        picker.open(crate::dealing::DeckKind::Pod(Default::default()));
        return;
    }
    if let Some(format) = args.menu_format {
        fields.format = format;
    }
    if args.online {
        *page = crate::menu::MenuPage::Online;
    }
    if args.saved_decks {
        saved.open();
    }
    if args.your_look {
        look.open();
    }
}

/// `--deck-builder [PATH]`: open the deck builder, once.
pub fn open_deck_builder_for_screenshot(
    args: Res<HarnessArgs>,
    mut build: ResMut<crate::deck_builder::ToBuild>,
    mut next_state: ResMut<NextState<crate::menu::AppState>>,
    mut done: Local<bool>,
) {
    let Some(list) = args.deck_builder.as_ref().filter(|_| !*done) else { return };
    *done = true;
    if let Some(text) = list.as_ref().and_then(|path| std::fs::read_to_string(path).ok()) {
        *build = crate::deck_builder::ToBuild::List { name: None, text };
    }
    next_state.set(crate::menu::AppState::DeckBuilder);
}

/// `--import-report PATH`: import that list from the menu, once.
pub fn import_for_screenshot(
    args: Res<HarnessArgs>,
    fields: Res<crate::menu::MenuFields>,
    mut status: ResMut<crate::menu::MenuStatus>,
    mut report: ResMut<crate::deck_import::ImportReport>,
    mut done: Local<bool>,
) {
    let Some(path) = args.import_report.as_ref().filter(|_| !*done) else { return };
    *done = true;
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if let Err(problems) = crate::deck_import::import_deck(&text, fields.format) {
        status.0 = problems.summary.clone();
        report.show(problems, crate::deck_builder::ToBuild::List { name: None, text });
    }
}

/// `--settings-open`: open the Esc menu the first frame a view is up.
pub fn open_settings_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    mut settings: ResMut<crate::systems::quality::SettingsOpen>,
    mut done: Local<bool>,
) {
    if args.settings_open && !*done && view.0.is_some() {
        settings.0 = true;
        *done = true;
    }
}

/// `--shortcut-help`: open the F1 overlay the first frame a view is up.
pub fn open_shortcut_help_for_screenshot(
    mut commands: Commands,
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    ui_fonts: Res<crate::theme::UiFonts>,
    binds: Res<crate::keybinds::Keybinds>,
    mut done: Local<bool>,
) {
    if args.shortcut_help && !*done && view.0.is_some() {
        crate::systems::ui::spawn_shortcut_help(&mut commands, &ui_fonts, &binds, false);
        *done = true;
    }
}

/// `--draft`: start a Cube draft from the menu.
pub fn start_draft_for_screenshot(
    args: Res<HarnessArgs>,
    mut draft: ResMut<crate::menu::PendingDraft>,
    mut next_state: ResMut<NextState<crate::menu::AppState>>,
    mut done: Local<bool>,
) {
    if args.draft && !*done {
        *draft = default();
        next_state.set(crate::menu::AppState::Drafting);
        *done = true;
    }
}

/// `--draft N`: make its first N picks.
pub fn draft_picks_for_screenshot(mut args: ResMut<HarnessArgs>, mut session: ResMut<crate::systems::draft::DraftSession>) {
    for _ in 0..std::mem::take(&mut args.draft_picks) {
        let pick = crabomination::draft::bot_pick(session.user_pack(), session.user_picks()).unwrap_or(0);
        session.process_user_pick(pick);
    }
}

/// `--host-lobby` / `--join INVITE`: go online from the menu, once.
pub fn go_online_for_screenshot(
    args: Res<HarnessArgs>,
    fields: Res<crate::menu::MenuFields>,
    mut online: crate::menu::GoOnline,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    if args.host_lobby {
        online.host(&fields, None);
    } else if let Some(typed) = &args.join {
        online.join(&fields, typed);
    }
    *done = true;
}

/// `--watch-bots` and `--history PAGE`, from the menu, once.
pub fn watch_or_look_back_for_screenshot(
    args: Res<HarnessArgs>,
    fields: Res<crate::menu::MenuFields>,
    mut pending: ResMut<crate::menu::PendingNetMode>,
    mut next: ResMut<NextState<crate::menu::AppState>>,
    mut open: ResMut<crate::systems::match_history::HistoryOpen>,
    mut page: ResMut<crate::systems::match_history::HistoryPage>,
    mut done: Local<bool>,
) {
    use crate::systems::match_history::HistoryPage;
    if std::mem::replace(&mut *done, true) {
        return;
    }
    if args.watch_bots {
        pending.0 = Some((crate::menu::NetMode::SpectateBots, args.menu_format.unwrap_or(fields.format)));
        next.set(crate::menu::AppState::InGame);
    }
    if let Some(shown) = &args.history {
        open.0 = true;
        *page = match shown.as_str() {
            "decks" => HistoryPage::Decks,
            "files" => HistoryPage::Files,
            _ => HistoryPage::Matches,
        };
    }
}

/// `--show THING`: the report, the deals of a pod or an offer to answer, once;
/// and what players point at, which only lasts a moment, over and over.
pub fn show_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    mut report: ResMut<crate::systems::report::ReportState>,
    mut menu: ResMut<crate::systems::deals::DealMenu>,
    mut link: ResMut<crate::net_plugin::ServerLink>,
    mut pointed: ResMut<crate::systems::pointing::Pointed>,
    time: Res<Time>,
    mut last: Local<Option<f32>>,
) {
    use crabomination::net::{Deal, DealStands, DealView, Mark, Promise};
    let (Some(cv), Some(show)) = (&view.0, &args.show) else { return };
    let now = time.elapsed_secs();
    let again = last.is_some_and(|then| show == "pointing" && now - then > 1.0);
    if last.is_some() && !again {
        return;
    }
    *last = Some(now);
    let deal = |id, by, to, ask, give, stands| DealView { id, by, to, deal: Deal { ask, give }, stands };
    match show.as_str() {
        "report" => {
            crate::systems::report::open(&mut report);
            report.message = "Lightning Bolt did nothing to Serra Angel. It should deal 3 damage.".into();
        }
        "deals" => {
            menu.open = true;
            link.deals = vec![
                deal(1, 1, 0, Promise::NoAttack, Promise::NoAttack, DealStands::Agreed),
                deal(2, 0, 2, Promise::LeaveAlone, Promise::Attack(1), DealStands::Broken { by: 2 }),
            ];
        }
        "offers" => {
            link.deals = vec![
                deal(1, 1, 0, Promise::NoAttack, Promise::NoAttack, DealStands::Offered),
                deal(2, 0, 2, Promise::LeaveAlone, Promise::LeaveAlone, DealStands::Offered),
            ];
        }
        "pointing" => {
            let card = cv.battlefield.iter().find(|p| p.name == "Serra Angel" && p.controller != cv.your_seat);
            pointed.0.extend(card.map(|p| (0, Mark::Card(p.id))));
            pointed.0.push((1, Mark::Player(cv.players.len() - 1)));
        }
        other => eprintln!("--show {other}: nothing is called that"),
    }
}

/// `--puzzle N`: start that puzzle from the menu.
pub fn start_puzzle_for_screenshot(
    args: Res<HarnessArgs>,
    mut picked: ResMut<crate::systems::puzzles::PickedPuzzle>,
    mut done: Local<bool>,
) {
    if let Some(n) = args.puzzle
        && !*done
    {
        picked.0 = Some(n);
        *done = true;
    }
}

/// `--keymap`: open Settings and its Keyboard shortcuts panel on the menu.
pub fn open_keymap_for_screenshot(
    args: Res<HarnessArgs>,
    mut settings: ResMut<crate::systems::settings_menu::MenuSettingsOpen>,
    mut keymap: ResMut<crate::systems::keymap_panel::KeymapPanel>,
    mut done: Local<bool>,
) {
    if (args.keymap || args.menu && args.settings_open) && !*done {
        settings.0 = true;
        keymap.open = args.keymap;
        *done = true;
    }
}

/// `--log-collapsed`: fold the game log the first frame a view is up.
pub fn collapse_log_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    mut collapsed: ResMut<crate::systems::game_ui::GameLogCollapsed>,
    mut done: Local<bool>,
) {
    if args.log_collapsed && !*done && view.0.is_some() {
        collapsed.0 = true;
        *done = true;
    }
}

/// `--own-menu NAME`: open that permanent's ability menu, once.
pub fn open_ability_menu_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    mut menu: ResMut<crate::game::AbilityMenuState>,
    mut done: Local<bool>,
) {
    let (Some(name), Some(cv), false) = (args.own_menu.as_deref(), view.0.as_ref(), *done) else { return };
    if let Some(p) = cv.battlefield.iter().find(|p| p.controller == cv.your_seat && p.name == name) {
        menu.card_id = Some(p.id);
        menu.spawn_pos = Vec2::new(700.0, 420.0);
        *done = true;
    }
}

/// `--zoom-card NAME`: put the camera close over that card, at the home
/// pose's angle. Runs after `camera_zoom`, which would ease it home.
pub fn zoom_on_card_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    home: Res<crate::systems::camera_zoom::CameraHome>,
    cards: Query<(&crate::card::GameCardId, &GlobalTransform), With<crate::card::BattlefieldCard>>,
    mut camera: Query<&mut Transform, With<crate::MainCamera>>,
) {
    let (Some(name), Some(cv)) = (args.zoom_card.as_deref(), view.0.as_ref()) else { return };
    let Some(id) = cv.battlefield.iter().find(|p| p.controller == cv.your_seat && p.name == name).map(|p| p.id)
    else {
        return;
    };
    let Some((_, card)) = cards.iter().find(|(g, _)| g.0 == id) else { return };
    let Ok(mut transform) = camera.single_mut() else { return };
    let focus = card.translation();
    *transform = Transform::from_translation(focus + (home.pose.translation - home.target) * 0.16)
        .looking_at(focus, Vec3::Y);
}

/// Hits `--demo-damage` deals: (seat, card, damage). Luminarch Aspirant is
/// hit twice in one batch, as by two blockers.
const DEMO_HITS: &[(usize, &str, u32)] = &[
    (1, "Serra Angel", 3),
    (1, "Walking Ballista", 5),
    (0, "Luminarch Aspirant", 2),
    (0, "Luminarch Aspirant", 1),
    (0, "Hangarback Walker", 4),
];

/// `--recap`: a round of the others' turns before ours, once.
pub fn inject_recap_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    names: Res<crate::game::CardNames>,
    mut events: ResMut<crate::net_plugin::LatestServerEvents>,
    mut done: Local<bool>,
) {
    use crabomination::net::GameEventWire as E;
    let Some(cv) = view.0.as_ref().filter(|_| args.recap && !*done && !names.by_id.is_empty()) else { return };
    *done = true;
    let theirs = |seat: usize, name: &str| {
        cv.battlefield.iter().find(|p| p.controller == seat && p.name == name).map(|p| p.id).expect("on the fixture's board")
    };
    for seat in 1..cv.players.len() {
        events.0.push(E::TurnStarted { player: seat, turn: 1 + seat as u32 });
        events.0.push(E::LandPlayed { player: seat, card_id: theirs(seat, "Island"), played: true });
        for name in ["Serra Angel", "Oblivion Ring"] {
            events.0.push(E::SpellCast { player: seat, card_id: theirs(seat, name), face: Default::default() });
        }
        events.0.push(E::AttackerDeclared(theirs(seat, "Tarmogoyf")));
    }
    events.0.push(E::TurnStarted { player: cv.your_seat, turn: cv.turn });
}

/// `--demo-damage`: add [`DEMO_HITS`] to the event batch once, a third of a
/// second before the screenshot — the view itself is untouched, so only the
/// transient effects (numerals, sparks) show. Runs after `poll_net`, which
/// clears the batch each frame.
pub fn inject_damage_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    time: Res<Time>,
    mut events: ResMut<crate::net_plugin::LatestServerEvents>,
    mut since_view: Local<f32>,
    mut done: Local<bool>,
) {
    let Some(cv) = view.0.as_ref().filter(|_| args.demo_damage && !*done) else { return };
    *since_view += time.delta_secs();
    if *since_view < args.screenshot_delay - 0.3 {
        return;
    }
    *done = true;
    for &(seat, name, amount) in DEMO_HITS {
        if let Some(p) = cv.battlefield.iter().find(|p| p.controller == seat && p.name == name) {
            events.0.push(crabomination::net::GameEventWire::DamageDealt {
                amount,
                to_player: None,
                to_card: Some(p.id),
                from: None,
            });
        }
    }
}

/// What `--mana-gallery` shows: each kind of symbol the engine writes, in
/// the shapes the client prints them.
const MANA_GALLERY: &[&str] = &[
    "{3}{W}{W}   {X}{R}{R}   {1}{U}{B}{G}   {10}",
    "{2}{T}: Draw a card.   {Q}: Untap target land.",
    "Hybrid {W/U}{W/U}   {2/G}   {C/W}   Phyrexian {B/P}   {R/G/P}",
    "{C}{C}   Snow {S}   Energy {E}{E}",
    "{4}{G} (+2 tax)",
    "Ward {2}   Kicker {1}{R}   {1}{U} to go · tap mana sources",
];

/// `--mana-gallery`: spawn [`MANA_GALLERY`] once, at 13 and 18 px, over the
/// top of the board.
pub fn spawn_mana_gallery(
    mut commands: Commands,
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    ui_fonts: Res<crate::theme::UiFonts>,
    mut done: Local<bool>,
) {
    if !args.mana_gallery || *done || view.0.is_none() {
        return;
    }
    *done = true;
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(30.0),
                top: Val::Px(120.0),
                max_width: Val::Px(620.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(12.0)),
                ..default()
            },
            BackgroundColor(crate::theme::panel_bg()),
            GlobalZIndex(crate::theme::layer::MODAL),
            crate::systems::game_ui::InGameRoot,
        ))
        .with_children(|panel| {
            for size in [13.0, 18.0] {
                for line in MANA_GALLERY {
                    panel.spawn(crate::mana_text::mana_text(*line, size, crate::theme::TEXT_PRIMARY));
                }
            }
        });
    // A real decision modal with costs in its title and options, to see
    // them lay out (and wrap) where a game shows them.
    let ballot = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(30.0),
                top: Val::Px(560.0),
                // As `decision_ui::spawn_modal_panel`: a floor, not a cap.
                min_width: Val::Px(380.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(12.0),
                padding: UiRect::all(Val::Px(20.0)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(crate::theme::panel_bg()),
            GlobalZIndex(crate::theme::layer::MODAL),
            crate::systems::game_ui::InGameRoot,
        ))
        .id();
    let options = [
        "Pay {2}".to_string(),
        "Pay {1}{U} and sacrifice a creature, then draw a card and scry {E}{E}".to_string(),
        "Decline".to_string(),
    ];
    // No decision is pending, so the key answers nothing.
    let key = crate::systems::decision_ui::DecisionKey::ChooseOption(crabomination::card::CardId(0), options.to_vec());
    crate::systems::decision_ui::fill_option_ballot(
        &mut commands,
        ballot,
        &ui_fonts,
        &key,
        "Kitesail Freebooter — pay {2} for ward, or the spell is countered",
        &options,
    );
}

/// `--pad FILE`: play with a controller that isn't there. The file is read as
/// it grows: `make 054c` plugs one in by that maker, `down South` and `up
/// South` hold and let go of a button by its name in [`GamepadButton`], and
/// `left 0.5 -1` and `right 0 0` put a stick somewhere (up is 1).
#[cfg(not(target_arch = "wasm32"))]
pub fn play_pad_file(
    args: Res<HarnessArgs>,
    mut commands: Commands,
    mut raw: MessageWriter<bevy::input::gamepad::RawGamepadEvent>,
    mut plug: MessageWriter<bevy::input::gamepad::GamepadConnectionEvent>,
    mut plugged: Local<Option<Entity>>,
    mut read: Local<usize>,
) {
    use bevy::input::gamepad::*;
    let Some(text) = args.pad.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    let whole = &text[..text.rfind('\n').map_or(0, |end| end + 1)];
    for line in whole.get(*read..).unwrap_or_default().lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let gamepad = *plugged.get_or_insert_with(|| commands.spawn_empty().id());
        let button = |name: &str| {
            use GamepadButton::*;
            let all = [South, East, West, North, LeftTrigger, RightTrigger, LeftTrigger2, RightTrigger2, Select, Start];
            let all = all.into_iter().chain([LeftThumb, RightThumb, DPadUp, DPadDown, DPadLeft, DPadRight]);
            all.into_iter().find(|b| format!("{b:?}") == name)
        };
        match words[..] {
            ["make", vendor] => {
                let vendor_id = u16::from_str_radix(vendor, 16).ok();
                let connection = GamepadConnection::Connected { name: "Harness".into(), vendor_id, product_id: None };
                plug.write(GamepadConnectionEvent { gamepad, connection });
            }
            [way @ ("down" | "up"), name] if let Some(button) = button(name) => {
                let value = if way == "down" { 1.0 } else { 0.0 };
                raw.write(RawGamepadButtonChangedEvent { gamepad, button, value }.into());
            }
            [stick @ ("left" | "right"), x, y] => {
                use GamepadAxis::*;
                let axes = if stick == "left" { [LeftStickX, LeftStickY] } else { [RightStickX, RightStickY] };
                for (axis, value) in axes.into_iter().zip([x, y]) {
                    let value = value.parse().unwrap_or(0.0);
                    raw.write(RawGamepadAxisChangedEvent { gamepad, axis, value }.into());
                }
            }
            _ => eprintln!("--pad: {line:?} means nothing"),
        }
    }
    *read = whole.len();
}

/// `--hover-tip TEXT`: put the window's cursor on the chip whose tip
/// contains TEXT, every frame (the chip rows are rebuilt on each view).
pub fn hover_tip_for_screenshot(
    args: Res<HarnessArgs>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    tips: Query<(&crate::systems::hover_tip::HoverTip, &bevy::ui::UiGlobalTransform, &bevy::ui::ComputedNode)>,
) {
    let Some(text) = args.hover_tip.as_deref() else { return };
    let Some((_, at, _)) = tips.iter().find(|(tip, _, node)| tip.0.contains(text) && node.size().x > 0.0) else { return };
    let Ok(mut window) = windows.single_mut() else { return };
    let pos = at.translation / window.scale_factor();
    if window.cursor_position() != Some(pos) {
        window.bypass_change_detection().set_cursor_position(Some(pos));
    }
}

/// `--hover-card NAME`: hover that card as the pointer would
/// (`card::observers::on_card_over`), once its entity is up and settled, and
/// put the window's cursor on it for the hover preview beside it.
#[allow(clippy::type_complexity)]
pub fn hover_card_for_screenshot(
    mut commands: Commands,
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    mut cards: Query<
        (Entity, &crate::card::GameCardId, &Transform, &mut crate::card::CardHoverLift, Has<crate::card::HandCard>),
        (Or<(With<crate::card::BattlefieldCard>, With<crate::card::HandCard>)>, Without<crate::card::Animating>),
    >,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    ui_cards: Query<(&crate::systems::ui_card_hover::UiCardHover, &bevy::ui::UiGlobalTransform, &bevy::ui::ComputedNode)>,
    mut done: Local<bool>,
) {
    let (Some(name), Some(cv)) = (args.hover_card.as_deref(), view.0.as_ref()) else { return };
    if *done {
        return;
    }
    // A decision modal naming the card: the pointer goes over its tile.
    if args.decision.is_some() {
        if let (Some((_, at, _)), Ok(mut window)) =
            (ui_cards.iter().find(|(card, ..)| card.name == name), windows.single_mut())
        {
            let pos = at.translation / window.scale_factor();
            window.bypass_change_detection().set_cursor_position(Some(pos));
            *done = true;
        }
        return;
    }
    let in_hand = || {
        cv.players.get(cv.your_seat)?.hand.iter().find_map(|h| match h {
            crabomination::net::HandCardView::Known(k) if k.name == name => Some(k.id),
            _ => None,
        })
    };
    let Some(id) =
        cv.battlefield.iter().find(|p| p.controller == cv.your_seat && p.name == name).map(|p| p.id).or_else(in_hand)
    else {
        return;
    };
    let Some((entity, _, transform, mut lift, hand)) = cards.iter_mut().find(|(_, g, ..)| g.0 == id) else { return };
    lift.base_translation = transform.translation - Vec3::Y * lift.current_lift;
    lift.target_lift = if hand { crate::card::HOVER_LIFT_AMOUNT } else { crate::card::BF_HOVER_LIFT };
    commands.entity(entity).insert(crate::card::CardHovered);
    // Only the window's own record of the cursor, unseen by the winit
    // sync: the desktop's pointer stays put (Wayland refuses to move it).
    if let (Ok(mut window), Ok((camera, at))) = (windows.single_mut(), camera.single())
        && let Ok(pos) = camera.world_to_viewport(at, lift.base_translation)
    {
        window.bypass_change_detection().set_cursor_position(Some(pos));
    }
    *done = true;
}

/// `--take-back`: how far the harness takes its take-back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeBackScene {
    /// Play a Forest: the Undo button names it.
    Play,
    /// Play it, then take it back.
    Undo,
    /// Play it, tap it for mana, and open the take-back list.
    List,
    /// An opponent asks to take something back: the request banner, with
    /// Allow and Decline. Client-side only — a bot never asks.
    Asked,
}

/// `--take-back`: play a Forest from the viewer's hand as the player would
/// (a deliberate action, so the server keeps an undo point), then — for
/// `undo` — take it back once the point is in.
pub fn take_back_for_screenshot(
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    outbox: Option<Res<crate::net_plugin::NetOutbox>>,
    mut takeback: ResMut<crate::systems::takeback::Takeback>,
    mut list: ResMut<crate::systems::takeback::UndoHistoryOpen>,
    time: Res<Time>,
    mut step: Local<u8>,
) {
    let (Some(scene), Some(cv), Some(outbox)) = (args.take_back, view.0.as_ref(), outbox) else { return };
    if scene == TakeBackScene::Asked {
        if *step == 0 && cv.priority == cv.your_seat && cv.pending_decision.is_none() {
            let them = cv.players.iter().map(|p| p.seat).find(|s| *s != cv.your_seat).unwrap_or(1);
            takeback.asked = Some(crate::systems::takeback::Asked {
                by: them,
                label: "cast Lightning Bolt".into(),
                saw: vec!["1 draw".into()],
                waiting: vec![cv.your_seat],
                deadline: time.elapsed_secs_f64() + 30.0,
                answered: false,
            });
            *step = 1;
        }
        return;
    }
    match *step {
        0 if cv.priority == cv.your_seat && cv.pending_decision.is_none() => {
            let forest = cv.players[cv.your_seat].hand.iter().find_map(|h| match h {
                crabomination::net::HandCardView::Known(k) if k.name == "Forest" => Some(k.id),
                _ => None,
            });
            if let Some(id) = forest {
                outbox.submit(crabomination::game::GameAction::PlayLand(id));
                *step = 1;
            }
        }
        1 if !takeback.points.is_empty() => {
            match scene {
                TakeBackScene::Undo => outbox.submit_msg(crabomination::net::ClientMsg::RequestUndo { to: None }),
                // A second point: tap the Forest for mana.
                TakeBackScene::List => {
                    let forest = cv.battlefield.iter().find(|p| p.name == "Forest" && !p.tapped && p.controller == cv.your_seat);
                    if let Some(f) = forest {
                        outbox.submit(crabomination::game::GameAction::ActivateAbility {
                            card_id: f.id,
                            ability_index: 0,
                            target: None,
                            additional_targets: vec![],
                            x_value: None,
                            mode: None,
                        });
                    }
                }
                _ => {}
            }
            *step = 2;
        }
        2 if scene == TakeBackScene::List && takeback.points.len() >= 2 => {
            list.0 = true;
            *step = 3;
        }
        _ => {}
    }
}

/// `--alt`: hold Alt, as a reader holding it over the hovered card would —
/// the large peek and its notes (`ui::peek_popup`) instead of the preview.
pub fn hold_alt_for_screenshot(args: Res<HarnessArgs>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    if args.alt && !keys.pressed(KeyCode::AltLeft) {
        keys.press(KeyCode::AltLeft);
    }
}

/// How each seat's life swings under `--life-change`: the viewer loses 3,
/// seat 1 loses 5, seat 2 gains 4 and seat 3 loses 12.
const LIFE_SWINGS: [i32; 4] = [-3, -5, 4, -12];

/// `--life-change`: swing each seat's life by [`LIFE_SWINGS`] once, in the
/// view only, most of a second before the screenshot — the count and the
/// floating numerals are caught part-way. Runs after `poll_net`.
pub fn swing_life_for_screenshot(
    args: Res<HarnessArgs>,
    time: Res<Time>,
    mut view: ResMut<crate::net_plugin::CurrentView>,
    mut since_view: Local<f32>,
    mut done: Local<bool>,
) {
    if !args.life_change || *done || view.0.is_none() {
        return;
    }
    *since_view += time.delta_secs();
    if *since_view < args.screenshot_delay - 0.35 {
        return;
    }
    *done = true;
    if let Some(cv) = view.0.as_mut() {
        for (p, swing) in cv.players.iter_mut().zip(LIFE_SWINGS) {
            p.life += swing;
        }
    }
}

/// `--game-over`: the view says seat 1 won, and the review has a series to
/// draw. Runs after `poll_net`.
pub fn end_game_for_screenshot(
    args: Res<HarnessArgs>,
    mut view: ResMut<crate::net_plugin::CurrentView>,
    mut swings: ResMut<crate::systems::win_swings::WinSwings>,
) {
    if !args.game_over || view.0.as_ref().is_none_or(|cv| cv.game_over.is_some()) {
        return;
    }
    let read = |turn: u32, percent: u32, after: &str| crate::systems::win_swings::Reading {
        turn,
        estimate: percent as f32 / 100.0,
        after: after.into(),
    };
    swings.0 = vec![
        read(1, 50, ""),
        read(2, 54, "You cast Llanowar Elves"),
        read(3, 48, "Bot cast Grizzly Bears"),
        read(4, 66, "You cast Serra Angel"),
        read(6, 71, "You attack with Serra Angel"),
        read(7, 38, "Bot cast Wrath of God"),
        read(8, 45, "You cast Grizzly Bears"),
        read(9, 41, "Bot cast Shivan Dragon"),
        read(10, 12, "Bot attacks with Shivan Dragon"),
        read(11, 4, "Bot attacks with Shivan Dragon"),
    ];
    if let Some(cv) = view.0.as_mut() {
        cv.turn = 11;
        cv.game_over = Some(Some(1));
    }
}

/// `--impacts AGE`: the table's effects, fired client-side AGE seconds
/// before the screenshot so they're caught part-way. Seat 1's Serra Angel
/// dies — it leaves the view for its graveyard — and so does one of seat
/// 1's tokens (with `--tokens`); damage lands on two creatures and on seat
/// 1; the viewer's Tarmogoyf explores; and, with a spell on the stack
/// (`--stack`), three of the viewer's lands pay mana toward it. Every view
/// also has the viewer's Sol Ring attached to their Shivan Dragon, for the
/// cord between them. Runs after `poll_net`.
pub fn fire_impacts_for_screenshot(
    args: Res<HarnessArgs>,
    time: Res<Time>,
    mut view: ResMut<crate::net_plugin::CurrentView>,
    mut events: ResMut<crate::net_plugin::LatestServerEvents>,
    mut since_view: Local<f32>,
    mut done: Local<bool>,
) {
    use crabomination::net::GameEventWire as E;
    let Some(age) = args.impacts else { return };
    let Some(viewer) = view.0.as_ref().map(|cv| cv.your_seat) else { return };
    let find = |cv: &crabomination::net::ClientView, seat: usize, name: &str| {
        cv.battlefield.iter().find(|p| p.controller == seat && p.name == name).map(|p| p.id)
    };
    let cord = view.0.as_ref().and_then(|cv| {
        let (ring, host) = (find(cv, viewer, "Sol Ring")?, find(cv, viewer, "Shivan Dragon")?);
        let attached = cv.battlefield.iter().any(|p| p.id == ring && p.attached_to == Some(host));
        (!attached).then_some((ring, host))
    });
    if let Some((ring, host)) = cord
        && let Some(p) = view.0.as_mut().and_then(|cv| cv.battlefield.iter_mut().find(|p| p.id == ring))
    {
        p.attached_to = Some(host);
    }
    *since_view += time.delta_secs();
    if *done || *since_view < args.screenshot_delay - age {
        return;
    }
    *done = true;
    let Some(cv) = view.0.as_mut() else { return };
    let opponent = (viewer + 1) % cv.players.len();

    // Move two counters and spend one charge. The network reports a
    // transfer as consecutive removal and placement events.
    for (name, kind, delta) in [
        ("Walking Ballista", CounterType::PlusOnePlusOne, -2i32),
        ("Hangarback Walker", CounterType::PlusOnePlusOne, 2),
        ("Everflowing Chalice", CounterType::Charge, -1),
    ] {
        let Some(p) = cv.battlefield.iter_mut().find(|p| p.controller == viewer && p.name == name) else { continue };
        let Some((_, n)) = p.counters.iter_mut().find(|(k, _)| *k == kind) else { continue };
        *n = n.saturating_add_signed(delta);
        if kind == CounterType::PlusOnePlusOne {
            p.power += delta;
            p.toughness += delta;
        }
        let count = delta.unsigned_abs();
        events.0.push(if delta < 0 {
            E::CounterRemoved { card_id: p.id, counter_type: kind, count }
        } else {
            E::CounterAdded { card_id: p.id, counter_type: kind, count }
        });
    }
    // With three items, pop Shock so the stack spotlight runs while
    // the mana demo below still has a destination.
    if cv.stack.len() == 3 { cv.stack.pop(); }

    // The deaths: gone from the board, the Angel to its graveyard.
    let token = cv.battlefield.iter().find(|p| p.controller == opponent && p.is_token).map(|p| p.id);
    for id in find(cv, opponent, "Serra Angel").into_iter().chain(token) {
        let Some(at) = cv.battlefield.iter().position(|p| p.id == id) else { continue };
        let gone = cv.battlefield.remove(at);
        if !gone.is_token
            && let Some(player) = cv.players.iter_mut().find(|p| p.seat == gone.owner)
        {
            player.graveyard.push(crabomination::net::GraveyardCardView {
                id: gone.id,
                name: gone.name.clone(),
                card_types: gone.card_types.clone(),
                mana_cost: Default::default(),
                power: gone.base_power,
                toughness: gone.base_toughness,
                flashback_cost: None,
                needs_target: false,
                retrace: false,
                escape: None,
                bestow_cost: None,
                buyback_cost: None,
                disturb_cost: None,
                mayhem_cost: None,
                harmonize_cost: None,
                scavenge_cost: None,
                abilities: vec![],
            });
        }
        events.0.push(E::CreatureDied { card_id: id });
        events.0.push(E::PermanentDied { card_id: id, is_creature: true });
    }
    for (seat, name, amount) in [(opponent, "Walking Ballista", 5), (viewer, "Luminarch Aspirant", 2)] {
        if let Some(id) = find(cv, seat, name) {
            events.0.push(E::DamageDealt { amount, to_player: None, to_card: Some(id), from: None });
        }
    }
    events.0.push(E::DamageDealt { amount: 3, to_player: Some(opponent), to_card: None, from: None });
    if let Some(id) = find(cv, viewer, "Tarmogoyf") {
        events.0.push(E::Explored { card_id: id, controller: viewer });
    }
    if !cv.stack.is_empty() {
        let lands = ["Mountain", "Forest", "Stomping Ground"];
        let colours = [crabomination::mana::Color::Red, crabomination::mana::Color::Green, crabomination::mana::Color::Red];
        for (land, color) in lands.into_iter().zip(colours) {
            if let Some(id) = find(cv, viewer, land) {
                events.0.push(E::ManaAdded { player: viewer, color, source: Some(id) });
            }
        }
    }
}

/// What `--combat` stages. The match itself stays paused in the viewer's
/// main phase: each view that arrives is patched, the viewer's plans are
/// set, and auto-pass is held, so nothing moves on before the screenshot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CombatScene {
    /// `blocks`: seat 1 attacks the viewer, who is picking blocks — one
    /// block planned, another blocker picked up.
    Blocks,
    /// `declared`: the viewer has attacked (in a pod, three seats at once)
    /// and the defenders have blocked two of the attackers.
    Declared,
    /// `plan`: the viewer is picking attackers.
    Plan,
    /// `target`: the viewer is casting Lightning Bolt and pointing it at
    /// seat 1's Serra Angel.
    Target,
    /// `drag`: as `blocks`, with the picked-up blocker being dragged onto
    /// seat 1's Shivan Dragon.
    Drag,
}

impl CombatScene {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "blocks" => Some(Self::Blocks),
            "declared" => Some(Self::Declared),
            "plan" => Some(Self::Plan),
            "target" => Some(Self::Target),
            "drag" => Some(Self::Drag),
            _ => None,
        }
    }
}

/// The creatures that attack in a `--combat` scene; Serra Angel has
/// vigilance, so it attacks untapped.
const ATTACKERS: [&str; 3] = ["Tarmogoyf", "Shivan Dragon", "Serra Angel"];

/// Who the `i`th attacker attacks in a `--combat declared` scene: seat 1 in
/// a duel, a different opponent each in a pod.
fn defender_for(i: usize, seats: usize) -> usize {
    if seats <= 2 { 1 } else { 1 + i % (seats - 1) }
}

fn permanent_id(cv: &crabomination::net::ClientView, seat: usize, name: &str) -> Option<crabomination::card::CardId> {
    cv.battlefield.iter().find(|p| p.controller == seat && p.name == name).map(|p| p.id)
}

/// Patch a view into `scene`'s step and attacks.
fn stage_view(cv: &mut crabomination::net::ClientView, scene: CombatScene) {
    use crabomination::game::AttackTarget;
    let (viewer, seats) = (cv.your_seat, cv.players.len());
    // Priority sits with a bot wherever the scene allows, which holds the
    // client's auto-pass on its own.
    let (step, active, priority) = match scene {
        CombatScene::Blocks => (TurnStep::DeclareBlockers, 1, 1),
        // Priority with the viewer, as for a real drag; auto-pass is held.
        CombatScene::Drag => (TurnStep::DeclareBlockers, 1, 0),
        CombatScene::Declared => (TurnStep::DeclareBlockers, viewer, 1),
        CombatScene::Plan => (TurnStep::DeclareAttackers, viewer, viewer),
        CombatScene::Target => (TurnStep::PreCombatMain, viewer, viewer),
    };
    cv.step = step;
    cv.active_player = active;
    cv.priority = priority;
    // What the viewer may choose from, as the server would say: their
    // untapped creatures, as attackers or as blockers.
    let untapped: Vec<_> = cv
        .battlefield
        .iter()
        .filter(|p| p.controller == viewer && p.is_creature() && !p.tapped)
        .map(|p| p.id)
        .collect();
    match scene {
        CombatScene::Plan => cv.legal_attackers = untapped,
        CombatScene::Blocks | CombatScene::Drag => cv.legal_blockers = untapped,
        _ => {}
    }
    let (attacker_seat, defender): (usize, fn(usize, usize) -> usize) = match scene {
        CombatScene::Blocks | CombatScene::Drag => (1, |_, _| 0),
        CombatScene::Declared => (viewer, defender_for),
        CombatScene::Plan | CombatScene::Target => return,
    };
    for (i, name) in ATTACKERS.iter().enumerate() {
        let seat = defender(i, seats);
        let Some(p) = cv.battlefield.iter_mut().find(|p| p.controller == attacker_seat && p.name == *name) else {
            continue;
        };
        p.attacking = true;
        p.tapped = *name != "Serra Angel";
        p.attack_target = Some(AttackTarget::Player(seat));
        p.defending_player = Some(seat);
    }
    if scene == CombatScene::Declared {
        // Supply the same incoming damage fields a real declaration gets
        // from the server. These two fixture fights are single blocks.
        let mut preview = crabomination::net::CombatPreview::default();
        // Each of the first two attackers' defenders blocks it.
        for (i, blocker) in [(0, "Tarmogoyf"), (1, "Serra Angel")] {
            let Some(attacker) = permanent_id(cv, viewer, ATTACKERS[i]) else { continue };
            let seat = defender_for(i, seats);
            if let Some(b) = cv.battlefield.iter_mut().find(|p| p.controller == seat && p.name == blocker) {
                b.blocking_attackers = vec![attacker];
                let blocker = b.id;
                let Some(a) = cv.battlefield.iter().find(|p| p.id == attacker) else { continue };
                let b = cv.battlefield.iter().find(|p| p.id == blocker).unwrap();
                for (card, damage) in [(a, b.power), (b, a.power)] {
                    if damage > 0 {
                        preview.damage_to_creatures.push((card.id, damage));
                        if damage + card.damage as i32 >= card.toughness {
                            preview.dying_creatures.push(card.id);
                        }
                    }
                }
            }
        }
        cv.combat_preview = Some(preview);
    }
}

/// `--combat SCENE`: stage [`CombatScene`] — patch each view that arrives,
/// set the viewer's attack, block or targeting plan, and hold auto-pass.
/// Runs after `poll_net`.
#[allow(clippy::too_many_arguments)]
pub fn stage_combat_for_screenshot(
    mut commands: Commands,
    args: Res<HarnessArgs>,
    mut view: ResMut<crate::net_plugin::CurrentView>,
    (mut blocking, mut attacking): (ResMut<crate::game::BlockingState>, ResMut<crate::game::AttackingState>),
    (mut targeting, mut legal): (ResMut<crate::game::TargetingState>, ResMut<crate::game::LegalTargets>),
    (mut ff, mut drag): (ResMut<crate::systems::game_ui::FastForward>, ResMut<crate::systems::drag_act::DragAct>),
    cards: Query<(Entity, &crate::card::GameCardId), With<crate::card::BattlefieldCard>>,
    mut hovered: Local<bool>,
) {
    use crabomination::game::AttackTarget;
    let Some(scene) = args.combat else { return };
    if view.is_changed()
        && let Some(cv) = view.bypass_change_detection().0.as_mut()
    {
        stage_view(cv, scene);
    }
    let Some(cv) = view.0.as_ref() else { return };
    if !ff.manual_priority {
        ff.manual_priority = true;
    }
    let (viewer, seats) = (cv.your_seat, cv.players.len());
    let mine = |name: &str| permanent_id(cv, viewer, name);
    match scene {
        CombatScene::Drag => {
            let selected = mine("Serra Angel");
            if blocking.selected_blocker != selected {
                blocking.selected_blocker = selected;
            }
            if let Some(angel) = selected
                && drag.dragged() != Some(angel)
            {
                drag.stage(angel);
            }
            // The pointer over the attacker the release would block.
            if !*hovered
                && let Some(dragon) = permanent_id(cv, 1, "Shivan Dragon")
                && let Some((e, _)) = cards.iter().find(|(_, g)| g.0 == dragon)
            {
                commands.entity(e).insert(crate::card::CardHovered);
                *hovered = true;
            }
        }
        CombatScene::Blocks => {
            let theirs = |name: &str| permanent_id(cv, 1, name);
            let assignments: Vec<_> = mine("Tarmogoyf").zip(theirs("Tarmogoyf")).into_iter().collect();
            let selected = mine("Serra Angel");
            if blocking.assignments != assignments || blocking.selected_blocker != selected {
                blocking.assignments = assignments;
                blocking.selected_blocker = selected;
            }
        }
        CombatScene::Plan => {
            let plan: Vec<_> = ATTACKERS
                .iter()
                .enumerate()
                .filter_map(|(i, name)| Some((mine(name)?, AttackTarget::Player(defender_for(i + 1, seats)))))
                .collect();
            if attacking.plan != plan {
                attacking.last_added = plan.last().map(|(a, _)| *a);
                attacking.plan = plan;
            }
        }
        CombatScene::Target => {
            let bolt = cv.players.get(viewer).and_then(|p| {
                p.hand.iter().find_map(|h| match h {
                    crabomination::net::HandCardView::Known(k) if k.name == "Lightning Bolt" => Some(k.id),
                    _ => None,
                })
            });
            if !targeting.active || targeting.pending_card_id != bolt {
                targeting.active = true;
                targeting.pending_card_id = bolt;
            }
            if legal.permanents.is_empty() {
                legal.permanents = cv
                    .battlefield
                    .iter()
                    .filter(|p| p.controller != viewer && p.power > 0)
                    .map(|p| p.id)
                    .collect();
                legal.enumerated = true;
            }
            // Point at the target as the pointer would, once its card is up.
            if !*hovered
                && let Some(angel) = permanent_id(cv, 1, "Serra Angel")
                && let Some((e, _)) = cards.iter().find(|(_, g)| g.0 == angel)
            {
                commands.entity(e).insert(crate::card::CardHovered);
                *hovered = true;
            }
        }
        CombatScene::Declared => {}
    }
}

/// `--decision`: put a decision of that kind up for the viewer, in the view
/// only (the paused match asks nothing), over the cards in their hand — a
/// scry of three, a search of them and the table's with the Islands ineligible,
/// or a discard of one. Re-staged whenever a fresh view replaces it.
pub fn stage_decision_for_screenshot(
    args: Res<HarnessArgs>,
    mut view: ResMut<crate::net_plugin::CurrentView>,
) {
    use crabomination::net::{DecisionWire, HandCardView, PendingDecisionView};
    let Some(kind) = args.decision else { return };
    if !view.is_changed() {
        return;
    }
    let Some(cv) = view.bypass_change_detection().0.as_mut() else { return };
    if cv.pending_decision.is_some() {
        return;
    }
    let player = cv.your_seat;
    let cards: Vec<_> = cv.players[player]
        .hand
        .iter()
        .filter_map(|h| match h {
            HandCardView::Known(k) => Some((k.id, k.name.clone())),
            _ => None,
        })
        .collect();
    // The header's "asked by" card (`decision_ui::add_decision_source_header`):
    // a stand-in from the graveyard, whose art is on disk.
    let source_name = cv.players[player].graveyard.first().map(|c| c.name.clone());
    let decision = match kind {
        HarnessDecision::Scry => DecisionWire::Scry { player, cards: cards.into_iter().take(3).collect(), mode: Default::default() },
        HarnessDecision::Search => {
            // A library's worth: what is on the table too.
            let board = cv.battlefield.iter().filter(|p| p.controller == player).map(|p| (p.id, p.name.clone()));
            let candidates: Vec<_> = cards.into_iter().chain(board).collect();
            let eligible = candidates.iter().filter(|(_, name)| name != "Island").map(|(id, _)| *id).collect();
            DecisionWire::SearchLibrary { player, eligible: Some(eligible), candidates, library_of: Some(player), from_top: false }
        }
        HarnessDecision::Discard => DecisionWire::Discard { player, count: 1, hand: cards },
        HarnessDecision::Bottom => DecisionWire::PutOnLibrary { player, count: 2, hand: cards, bottom: true },
        HarnessDecision::Mulligan => DecisionWire::Mulligan {
            player,
            hand: cards,
            mulligans_taken: 1,
            serum_powders: vec![],
            owed: if cv.players.len() > 2 { [0, 1] } else { [1, 2] },
            first_draw_skipped: cv.players.len() <= 2,
        },
        HarnessDecision::Color => {
            use crabomination::mana::Color;
            let legal = vec![Color::White, Color::Blue, Color::Black, Color::Red, Color::Green];
            DecisionWire::ChooseColor { source: cards[0].0, legal }
        }
        HarnessDecision::Triggers => DecisionWire::OrderTriggers {
            player,
            triggers: cards.into_iter().take(3).collect(),
            kinds: vec![1, 2, 3],
        },
        // Exile two from your graveyard, a land not among the choices.
        HarnessDecision::Choose => {
            let graveyard: Vec<_> = cv.players[player].graveyard.iter().map(|c| (c.id, c.name.clone())).collect();
            DecisionWire::ChooseCards {
                source: graveyard[0].0,
                prompt: "Exile two cards from your graveyard".into(),
                eligible: Some(graveyard.iter().filter(|(_, n)| n != "Forest").map(|(id, _)| *id).collect()),
                candidates: graveyard,
                min: 2,
                max: 2,
            }
        }
    };
    cv.pending_decision = Some(PendingDecisionView { acting_player: player, decision: Some(decision), cancellable: false, source_name });
    view.set_changed();
}

/// A screenshot run ignores the mouse: the desktop's cursor, wherever it
/// happens to sit over the window, hovered a card and popped its preview
/// into the shot.
pub fn ignore_mouse_for_screenshot(
    args: Res<HarnessArgs>,
    mut pointer: ResMut<bevy::picking::input::PointerInputSettings>,
) {
    if args.screenshot.is_some() {
        pointer.is_mouse_enabled = false;
    }
}

/// Seconds since the first view arrived; `None` until then.
#[derive(Resource, Default)]
pub struct ScreenshotClock {
    since_view: Option<f32>,
    taken_at: Option<f32>,
    saved: bool,
    /// Frames since the first view, for the log.
    frames: u32,
}

/// Save the primary window to `--screenshot` once the view has been up for
/// the delay, then exit when the file is there: a few frames after the
/// request, which take their time without a graphics card (Windows' own
/// software renderer, 2026-12-24, needed more than the two seconds this used
/// to wait).
pub fn capture_screenshot(
    mut commands: Commands,
    args: Res<HarnessArgs>,
    view: Res<crate::net_plugin::CurrentView>,
    time: Res<Time>,
    mut clock: ResMut<ScreenshotClock>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(path) = &args.screenshot else { return };
    // A match screenshot waits for the first view; a menu one does not.
    if view.0.is_none() && !args.menu_shot() {
        return;
    }
    let t = clock.since_view.get_or_insert(0.0);
    *t += time.delta_secs();
    let now = *t;
    clock.frames += 1;
    match clock.taken_at {
        None if now >= args.screenshot_delay => {
            let mut save = save_to_disk(path.clone());
            commands.spawn(Screenshot::primary_window()).observe(
                move |shot: On<ScreenshotCaptured>, mut clock: ResMut<ScreenshotClock>| {
                    save(shot);
                    clock.saved = true;
                },
            );
            clock.taken_at = Some(now);
            println!("asked for the picture in frame {}", clock.frames);
        }
        Some(_) if clock.saved => {
            println!("the picture was there by frame {}", clock.frames);
            exit.write(AppExit::Success);
        }
        Some(at) if now - at > 60.0 => {
            eprintln!("no picture of the window after a minute");
            exit.write(AppExit::error());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness_flags_parse() {
        let args: Vec<String> = ["--layout-fixture", "4", "--window", "2560x1080", "--screenshot", "/tmp/a.png"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let h = HarnessArgs::parse(&args);
        assert_eq!(h.fixture_seats, Some(4));
        assert_eq!(h.window, Some((2560, 1080)));
        assert_eq!(h.screenshot.as_deref(), Some(std::path::Path::new("/tmp/a.png")));
        assert_eq!(h.screenshot_delay, 8.0);
        assert!(HarnessArgs::parse(&[]).fixture_seats.is_none());
        let out: Vec<String> = ["--viewer-out", "--hold-seat", "1"].iter().map(|s| s.to_string()).collect();
        let h = HarnessArgs::parse(&out);
        assert!(h.viewer_out);
        assert_eq!(h.hold_seat, Some(1));
        let staged: Vec<String> = ["--hand", "15", "--decision", "search"].iter().map(|s| s.to_string()).collect();
        let h = HarnessArgs::parse(&staged);
        assert_eq!((h.hand, h.decision), (Some(15), Some(HarnessDecision::Search)));
    }

    #[test]
    fn direct_effects_label_their_targets() {
        let mut game = fixture_state(2, false, None);
        put_spells_on_stack(&mut game, 3);
        let cv = crabomination::server::view::project(&game, 0);
        let labels: Vec<_> = cv.stack.iter().filter_map(|item| match item {
            crabomination::net::StackItemView::Known(k) => k.target_label.as_deref(),
            _ => None,
        }).collect();
        assert_eq!(labels, ["3 damage", "+3/+3", "2 damage"]);
    }

    #[test]
    fn fixture_boards_are_full_and_paused_on_the_viewer() {
        for seats in [2, 4] {
            let g = fixture_state(seats, false, None);
            assert_eq!(g.players.len(), seats);
            for p in 0..seats {
                let on_board = g.battlefield.iter().filter(|c| c.controller == p).count();
                assert!(on_board >= 14, "seat {p} of {seats}: {on_board} permanents");
                assert!(!g.players[p].hand.is_empty());
            }
            assert_eq!((g.step, g.active_player_idx), (TurnStep::PreCombatMain, 0));
        }
    }
}
