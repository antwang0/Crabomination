//! 2-D HUD chip strips that mirror each player's life / hand / deck /
//! graveyard counts plus the viewer's mana pool. Sibling to
//! [`crate::systems::game_ui::crest`] which owns the 3-D anchor; the
//! chips remain as a compact corner roster that stays readable even
//! when the table is busy.

use bevy::prelude::*;
use crate::ui_button::Button;
use crabomination::net::ClientView;

use crate::colors::Tone;
use crate::game::TargetingState;
use crate::net_plugin::{CurrentView, ServerLink};
use crate::systems::kb_cursor::{KbSelection, KeyboardCursor};
use crate::theme::{self, UiFonts};

use super::{
    ManaPipRow, OpponentStatsContainer, OpponentStatusPanel, PlayerHudPanel,
    PlayerStatsRow, ViewerNameRow,
};

// ── Stat chips ───────────────────────────────────────────────────────────────

/// How many revealed hand cards the chip names before collapsing the tail
/// into a "+N more" — a seven-card hand of long names would otherwise push
/// the rest of the stat row off screen.
const REVEALED_HAND_NAMES: usize = 4;

/// Format the revealed-hand chip body. `always` is
/// `PlayerView::hand_revealed_to_viewer`: with it set the chip shows even for
/// an empty hand, so "Telepathy is on and they're hellbent" reads as such
/// rather than as "no chip, who knows".
fn revealed_hand_body(names: &[&str], always: bool) -> Option<String> {
    if names.is_empty() {
        return always.then(|| "\u{1f441} (empty)".to_string());
    }
    if names.len() <= REVEALED_HAND_NAMES {
        return Some(format!("\u{1f441} {}", names.join(", ")));
    }
    let shown = names[..REVEALED_HAND_NAMES].join(", ");
    Some(format!("\u{1f441} {shown} +{} more", names.len() - REVEALED_HAND_NAMES))
}

/// CR 701.19 — the chip listing a hand the viewer can see, either because
/// they looked at it (Thought Prison) or because a static reveals it
/// (Telepathy).
fn revealed_hand_label(
    hand: &[crabomination::net::HandCardView],
    always: bool,
) -> Option<String> {
    let names: Vec<&str> = hand
        .iter()
        .filter_map(|c| match c {
            crabomination::net::HandCardView::Known(k) => Some(k.name.as_str()),
            crabomination::net::HandCardView::Hidden { .. } => None,
        })
        .collect();
    revealed_hand_body(&names, always)
}

/// The six families every stat chip belongs to. Each kind had its own
/// hand-picked tint (48 of them — Monarch gold, Initiative amber, Ring gold,
/// Day amber, …) that no player could learn; a family is one colour with
/// one meaning, listed in the F1 overlay's legend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipFamily {
    /// Zones and public information: hand, library, graveyard, devotion.
    Info,
    /// Something this seat builds up and spends: energy, storm, speed.
    Resource,
    /// Danger to this seat: a low library, rad, a curse, being controlled.
    Threat,
    /// A rule stopping something: a draw cap, a spell lock, a fog.
    Lock,
    /// A ward on this seat: hexproof, damage shields, can't be countered.
    Ward,
    /// A designation or a turn-wide effect: monarch, initiative, day/night,
    /// emblems.
    Status,
}

impl ChipFamily {
    pub const ALL: [ChipFamily; 6] =
        [ChipFamily::Info, ChipFamily::Resource, ChipFamily::Threat, ChipFamily::Lock, ChipFamily::Ward, ChipFamily::Status];

    pub fn background(self) -> Color {
        match self {
            ChipFamily::Info => theme::chip_info(),
            ChipFamily::Resource => theme::chip_resource(),
            ChipFamily::Threat => theme::chip_threat(),
            ChipFamily::Lock => theme::chip_lock(),
            ChipFamily::Ward => theme::chip_ward(),
            ChipFamily::Status => theme::chip_status(),
        }
    }

    /// The legend's word for it.
    pub fn label(self) -> &'static str {
        match self {
            ChipFamily::Info => "Zones & info",
            ChipFamily::Resource => "Resource",
            ChipFamily::Threat => "Danger",
            ChipFamily::Lock => "Restriction",
            ChipFamily::Ward => "Protection",
            ChipFamily::Status => "Designation / turn effect",
        }
    }
}

impl StatChipKind {
    pub(super) fn family(self) -> ChipFamily {
        use ChipFamily as F;
        use StatChipKind as K;
        match self {
            K::Name | K::Team | K::PlayOrder | K::Priority | K::WinChance | K::Ping | K::Hand | K::Deck | K::Grave | K::Devotion | K::TopCard | K::RevealedHand
            | K::PhasedOut | K::Ante | K::Planar | K::Dungeon | K::AbilityWord | K::SideDecks => F::Info,
            K::Energy | K::Experience | K::Tickets | K::Storm | K::Speed | K::Coven | K::Void | K::Descend
            | K::MazesEnd | K::LandDrop | K::Loyalty | K::AnyColorMana | K::Summon | K::Ring | K::OpenMana => F::Resource,
            K::DeckLow | K::Rad | K::Controlled | K::Cursed | K::Crime | K::PingSlow | K::Away | K::Idle | K::DealBroken => F::Threat,
            K::DrawCap | K::CombatCap | K::SpellLock | K::SkipCombat | K::Fog | K::NoLifegain | K::LifeLocked | K::Unpreventable => F::Lock,
            K::Shield | K::PlayerHexproof | K::Uncounterable | K::Redirect | K::Deal => F::Ward,
            K::Emblem | K::Monarch | K::Initiative | K::Blessing | K::Day | K::Night | K::TurnEffect
            | K::DamageBonus | K::Cheats | K::StandIn | K::Muted => F::Status,
        }
    }
}

/// Per-stat visual style for a player stat chip: (background, text colour) —
/// its [`ChipFamily`]'s colour. The player's own name keeps the info-blue
/// text that marks it as a name; a phased-out count reads dimmer, since the
/// permanents it counts are treated as though they don't exist.
fn stat_chip_style(kind: StatChipKind) -> (Color, Color) {
    let text = match kind {
        StatChipKind::Name => theme::TEXT_INFO,
        StatChipKind::Deck | StatChipKind::RevealedHand | StatChipKind::Team => theme::text_body(),
        StatChipKind::Grave | StatChipKind::PhasedOut => theme::text_secondary(),
        _ => theme::TEXT_PRIMARY,
    };
    (kind.family().background(), text)
}

#[derive(Clone, Copy)]
pub(super) enum StatChipKind {
    Name,
    /// The seat's team in a team format (`table_awareness::team_label`).
    Team,
    /// On the play or on the draw.
    PlayOrder,
    /// The game waits on this seat (CR 117.1).
    Priority,
    /// The value net's read of the viewer's win chance (a duel).
    WinChance,
    /// How long a player's messages take to the server and back.
    Ping,
    /// A ping slow enough to feel ([`SLOW_PING_MS`]).
    PingSlow,
    /// This player lost the connection.
    Away,
    /// They are connected, and do nothing.
    Idle,
    /// A deal with another player that holds (`systems::deals`).
    Deal,
    /// ... or that this one broke.
    DealBroken,
    /// A bot plays for them until they are back.
    StandIn,
    /// We don't want to hear them (`systems::reactions::Muted`).
    Muted,
    /// The table's host allows the debug console.
    Cheats,
    Hand,
    Deck,
    DeckLow,
    Grave,
    Emblem,
    Devotion,
    Energy,
    Experience,
    Tickets,
    Rad,
    /// Taii Wakeen's {X} — this seat's noncombat damage is running hot for the
    /// rest of the turn.
    DamageBonus,
    DrawCap,
    Storm,
    Monarch,
    Initiative,
    Blessing,
    Day,
    Night,
    NoLifegain,
    Fog,
    /// CR 506.2 / 509.1b — "no more than N creatures can attack/block each
    /// combat" (Silent Arbiter).
    CombatCap,
    /// CR 901 / 904 — the plane that a Planechase game is on, or a scheme.
    Planar,
    TopCard,
    RevealedHand,
    Controlled,
    Speed,
    Coven,
    Dungeon,
    SpellLock,
    /// Insist / Overmaster — the player's next spell of a class can't be
    /// countered.
    Uncounterable,
    Ring,
    Crime,
    Void,
    Descend,
    SkipCombat,
    /// CR 119.8 — a life total that can't change.
    LifeLocked,
    /// CR 615.12 — damage can't be prevented this turn.
    Unpreventable,
    /// The Attraction and Contraption decks.
    SideDecks,
    Shield,
    PlayerHexproof,
    AbilityWord,
    /// A turn-scoped continuous effect with no board trace — a land-tap mana
    /// replacement or a floating "this turn, whenever …" watcher.
    TurnEffect,
    /// CR 603.7e — a pending "your next creature spell enters with +1/+1 /
    /// haste" rider (the FIN "Summon" saga chapters).
    Summon,
    /// CR 702.26 — phased-out permanents (Out of Time, Teferi's Veil). They
    /// occupy no visible zone, so the chip is the only sign they still exist.
    PhasedOut,
    /// Maze's End win progress (DGM) — differently-named Gates controlled,
    /// win at 10. Shown only for a seat that controls a Maze's End.
    MazesEnd,
    /// CR 303.4a — Auras enchanting this *player* (the Curse cycle, Psychic
    /// Possession). They sit on no permanent, so the chip is the only place
    /// they show up.
    Cursed,
    /// CR 305.2 — the land drop, shown only when it's off-baseline: locked
    /// out (Aggressive Mining) or extended (Exploration, Azusa).
    LandDrop,
    /// CR 606.3 — loyalty activations banked past the per-turn limit
    /// (The Chain Veil).
    Loyalty,
    /// CR 614.9 — this seat's incoming damage lands on a permanent instead
    /// (Palisade Giant, Turn the Tables).
    Redirect,
    /// CR 609.4b — mana is spendable as any colour (Mycosynth Lattice,
    /// North Star).
    AnyColorMana,
    /// CR 407 — cards this seat owns in the ante zone. Open information, and
    /// the only place the zone shows up.
    Ante,
    /// The untapped mana sources a seat controls, and the colours they make
    /// ([`open_mana_label`]): what an opponent holds up for a trick.
    OpenMana,
}

/// What a chip of `kind` means, for its hover tip (`systems::hover_tip`).
/// The row reads "✋7/7 ▤60 ✟4 ☠3/10" and nothing said what the glyphs
/// were (2026-11-27 backlog read). `None` where the chip names itself.
pub(super) fn stat_chip_tip(kind: StatChipKind) -> Option<&'static str> {
    use StatChipKind as K;
    Some(match kind {
        K::Name => return None,
        K::Team => "Whose side this player is on. Emperor: their team is out when they are. Archenemy: alone against all the others, who share their life",
        K::PlayOrder => "On the play: took the game's first turn, without its draw. On the draw: went after",
        K::Priority => "The game is waiting for this player to act or pass",
        K::WinChance => "The value net's estimate of your chance to win (Settings: Win-chance meter)",
        K::Ping => "This player's ping: the round trip to the server",
        K::PingSlow => "This player's ping, the round trip to the server, is high: expect their moves to lag",
        K::Away => "This player lost the connection and can still come back",
        K::Idle => "The game has been waiting for this player for a while",
        K::Deal => "What these two have promised each other. Nothing in the rules holds them to it",
        K::DealBroken => "This player broke a deal, which leaves the other free of it too",
        K::StandIn => "A bot plays for this player until they're back",
        K::Muted => "You don't see what this player says. They aren't told",
        K::Cheats => "The host allows cheats at this table: any player can use the debug console",
        K::Hand => "Cards in hand / maximum hand size",
        K::Deck => "Cards left in library",
        K::DeckLow => "Cards left in library: running low (drawing from an empty library loses)",
        K::Grave => "Cards in graveyard",
        K::Emblem => "Emblems this player has",
        K::Devotion => "Devotion: coloured mana symbols among the mana costs of this player's permanents",
        K::Energy => "Energy counters",
        K::Experience => "Experience counters",
        K::Tickets => "Tickets — they pay for stickers",
        K::Rad => "Rad counters: at their precombat main phase, mill that many; each nonland card milled costs 1 life and a rad counter",
        K::DamageBonus => "Noncombat damage this player deals is increased this turn",
        K::DrawCap => "A limit on the cards this player can draw this turn",
        K::Storm => "Spells cast this turn (the storm count)",
        K::Monarch => "The monarch draws a card at the end of their turn; combat damage to them takes it",
        K::Initiative => "The initiative: venture into the Undercity at upkeep; combat damage to its holder takes it",
        K::Blessing => "The city's blessing (ascend): kept for the rest of the game",
        K::Day => "Day: becomes night after a turn whose player cast no spells",
        K::Night => "Night: becomes day after a turn whose player cast two or more spells",
        K::NoLifegain => "This player can't gain life",
        K::Fog => "Combat damage is prevented this turn",
        K::CombatCap => "A limit on how many creatures can attack or block each combat",
        K::Planar => "Archenemy: one is set in motion each turn",
        K::TopCard => "The top card of this library is revealed",
        K::RevealedHand => "This player's hand is revealed",
        K::Controlled => "Another player controls this player's turn",
        K::Speed => "Speed: rises by 1, once each turn, when an opponent loses life during this player's turn (max 4)",
        K::Coven => "Coven: three or more creatures with different powers",
        K::Dungeon => "The dungeon room this player's venture marker is in",
        K::SpellLock => "A restriction on the spells or abilities this player can use",
        K::Uncounterable => "This player's next spells of this kind can't be countered",
        K::Ring => "The Ring has tempted this player: their Ring-bearer's abilities so far",
        K::Crime => "This player committed a crime this turn (targeted an opponent or something of theirs)",
        K::Void => "Void: a nonland permanent left the battlefield or a spell was warp-cast this turn",
        K::Descend => "Descend: permanent cards in this player's graveyard",
        K::SkipCombat => "This player skips a combat, step or turn",
        K::LifeLocked => "This player's life total can't change this turn",
        K::Unpreventable => "Damage can't be prevented this turn",
        K::SideDecks => "Cards left in this player's Attraction and Contraption decks, and the sprocket their CRANK! counter is on",
        K::Shield => "Damage to this player is prevented",
        K::PlayerHexproof => "This player can't be the target of opponents' spells or abilities",
        K::AbilityWord => "An ability-word condition this player meets",
        K::TurnEffect => "An effect that lasts for this turn",
        K::Summon => "This player's next creature spell gets a bonus",
        K::PhasedOut => "This player's phased-out permanents: treated as though they don't exist until they phase in",
        K::MazesEnd => "Maze's End: differently named Gates controlled; ten wins the game",
        K::Cursed => "Auras enchanting this player (curses)",
        K::LandDrop => "Land plays left this turn",
        K::Loyalty => "Extra loyalty activations available this turn",
        K::Redirect => "Damage to this player is dealt to a permanent instead",
        K::AnyColorMana => "Mana can be spent as though it were mana of any colour",
        K::Ante => "Cards this player has in the ante",
        K::OpenMana => "Untapped mana sources and the colours they can make (\"+any\" = a source of any colour): what this player holds up",
    })
}

/// Cards under the top of a library that its chip names; more are counted. A
/// puzzle shows its whole library, and the chip once read "Island, then
/// Island, Island, …" over half the screen.
const BELOW_TOP: usize = 3;

/// ", then B, C": the rest of a library top the viewer has looked at.
fn below_top(known: &[crabomination::net::KnownCard]) -> String {
    let rest: Vec<&str> = known.iter().skip(1).map(|c| c.name.as_str()).collect();
    if rest.is_empty() {
        return String::new();
    }
    let more = rest.len().saturating_sub(BELOW_TOP);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    format!(", then {}{more}", rest[..rest.len().min(BELOW_TOP)].join(", "))
}

/// "open 4 {U}{R}": the untapped mana sources `seat` controls and the
/// colours they make — what an opponent holds up for a trick, counted
/// before by eye off their lands (2026-12-13 screenshot read). A source is
/// an untapped permanent with a {T} mana ability; a creature only once it
/// can tap (not summoning sick, or hasty). An "add one mana of any colour"
/// source shows as "+any" (the UI font has no ✱). `None` with nothing open.
pub(super) fn open_mana_label(cv: &crabomination::net::ClientView, seat: usize) -> Option<String> {
    use crabomination::card::{CardType, Keyword};
    const SYMBOLS: [&str; 6] = ["{W}", "{U}", "{B}", "{R}", "{G}", "{C}"];
    let mut sources = 0;
    let mut makes = [false; SYMBOLS.len()];
    let mut any_colour = false;
    for p in cv.battlefield.iter().filter(|p| p.controller == seat && !p.tapped) {
        if p.card_types.contains(&CardType::Creature) && p.summoning_sick && !p.keywords.contains(&Keyword::Haste) {
            continue;
        }
        let mut mana = p
            .abilities
            .iter()
            .filter(|a| (a.is_mana || a.effect_label.starts_with("Add ")) && a.cost_label.contains("{T}"))
            .peekable();
        if mana.peek().is_none() {
            continue;
        }
        sources += 1;
        for a in mana {
            let mut named = false;
            for (i, sym) in SYMBOLS.iter().enumerate() {
                if a.effect_label.contains(sym) {
                    makes[i] = true;
                    named = true;
                }
            }
            any_colour |= !named;
        }
    }
    if sources == 0 {
        return None;
    }
    let pips: String = SYMBOLS.iter().zip(makes).filter(|(_, on)| *on).map(|(sym, _)| *sym).collect();
    let any = if any_colour { " +any" } else { "" };
    Some(format!("open {sources} {pips}{any}").trim_end().to_string())
}

/// Who plays a seat whose turn someone else controls (CR 720).
fn controller_chip(cv: &crabomination::net::ClientView, by: usize) -> String {
    let who = if by == cv.your_seat { "you".to_string() } else { super::player_name(cv, by) };
    format!("⛓ played by {who}")
}

/// Label for the land-drop chip (CR 305.2). `None` on the ordinary
/// one-land-per-turn baseline — the chip only earns space when the seat is
/// locked out of land plays or has extra ones banked.
pub(super) fn land_drop_chip_body(remaining: u32, played: u32) -> Option<String> {
    match (remaining, played) {
        (0, 0) => Some("\u{1F726} no land drops".to_string()),
        (0, _) => None,
        (1, 0) => None,
        (n, _) => Some(format!("\u{1F726} {}", crate::ui_kit::count(n as usize, "land drop"))),
    }
}

/// Label for the ante chip (CR 407.2). Names the cards while there are few,
/// then falls back to a count. `None` when the seat has anted nothing.
pub(super) fn ante_chip_body(ante: &[crabomination::net::GraveyardCardView]) -> Option<String> {
    match ante.len() {
        0 => None,
        1..=2 => {
            let names: Vec<&str> = ante.iter().map(|c| c.name.as_str()).collect();
            Some(format!("\u{1F3B0} {}", names.join(", ")))
        }
        n => Some(format!("\u{1F3B0} ante \u{00D7}{n}")),
    }
}

/// Label for the "enchanted player" chip (CR 303.4a): the Aura names while
/// there are few, a count once the pile grows. `None` when the seat is clean.
pub(super) fn cursed_chip_body(names: &[String]) -> Option<String> {
    match names.len() {
        0 => None,
        1..=2 => Some(format!("⛧ {}", names.join(", "))),
        n => Some(format!("⛧ cursed ×{n}")),
    }
}

/// Label for the pending "your next creature spell" rider chip (CR 603.7e),
/// e.g. `"🐺 next +1/+1"` / `"🐺 next haste"` / `"🐺 next +1/+1 haste"`.
/// `None` when nothing is pending, so callers skip the chip.
pub(super) fn summon_chip_body(bonus_counters: u32, gains_haste: bool) -> Option<String> {
    let mut parts = Vec::new();
    if bonus_counters > 0 {
        parts.push(format!("+{bonus_counters}/+{bonus_counters}"));
    }
    if gains_haste {
        parts.push("haste".to_string());
    }
    (!parts.is_empty()).then(|| format!("\u{1F43A} next {}", parts.join(" ")))
}

/// Compact per-color devotion readout (CR 700.5), e.g. `"{B}3 {G}1"`. Returns
/// `None` when the player has no devotion (the common non-Theros case), so
/// callers can skip the chip entirely. Shared by the viewer and opponent rows.
/// The win-chance chip's text: the net's estimate to the nearest 5 %, since
/// a finer number would claim more than the net knows.
pub(super) fn win_chance_label(estimate: Option<f32>) -> Option<String> {
    let p = estimate?.clamp(0.0, 1.0);
    Some(format!("Win ~{} %", ((p * 20.0).round() * 5.0) as u32))
}

/// Whether devotion matters in this game right now: a permanent on the table
/// or a card in the viewer's hand mentions it. Every coloured permanent adds
/// devotion, so gated on "nonzero" the chip showed in nearly every game —
/// a row of pips that read as floating mana.
pub(super) fn devotion_matters(cv: &crabomination::net::ClientView) -> bool {
    let mentions = |name: &str| {
        crate::card::oracle::printed(name)
            .is_some_and(|faces| faces.iter().flat_map(|f| f.paragraphs()).any(|p| p.contains("devotion")))
    };
    let hand = cv.players.get(cv.your_seat).into_iter().flat_map(|p| &p.hand).filter_map(|h| match h {
        crabomination::net::HandCardView::Known(k) => Some(k.name.as_str()),
        _ => None,
    });
    cv.battlefield.iter().map(|c| c.name.as_str()).chain(hand).any(mentions)
}

pub(super) fn devotion_chip_body(devotion: &[u32; 5]) -> Option<String> {
    if !devotion.iter().any(|&d| d > 0) {
        return None;
    }
    // A pip and its count: `spawn_stat_chip` draws the `{W}` (`mana_text`).
    const SYM: [&str; 5] = ["W", "U", "B", "R", "G"];
    Some(
        devotion
            .iter()
            .enumerate()
            .filter(|&(_, &d)| d > 0)
            .map(|(i, &d)| format!("{{{}}}{}", SYM[i], d))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Whether to surface the "spells cast this turn" chip. Shown once a
/// second spell has been cast this turn (the point where Storm / magecraft
/// / prowess payoffs start to matter), so single-spell turns stay
/// uncluttered.
pub(super) fn storm_chip_visible(spells_cast_this_turn: u32) -> bool {
    spells_cast_this_turn >= 2
}

/// A condition the viewer's chip row reports as met: an ability word (coven,
/// threshold, descend, …) or a committed crime. Met is not the same as
/// mattering — a board of three creatures lights coven, formidable and
/// ferocious in most games — so each chip shows only while one of the
/// viewer's cards checks it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Condition {
    Coven,
    Threshold,
    Metalcraft,
    Ferocious,
    Hellbent,
    Formidable,
    Descend,
    Void,
    Corrupted,
    Crime,
}

impl Condition {
    const ALL: [Condition; 10] = [
        Condition::Coven,
        Condition::Threshold,
        Condition::Metalcraft,
        Condition::Ferocious,
        Condition::Hellbent,
        Condition::Formidable,
        Condition::Descend,
        Condition::Void,
        Condition::Corrupted,
        Condition::Crime,
    ];

    /// Text in a card definition's `Debug` form that means the card checks
    /// this condition: the engine's name for it (`Predicate::CovenActive`,
    /// `DescendActive`, `CommittedCrime`, …) or the ability word opening a
    /// static's description ("Threshold — …").
    fn needles(self) -> &'static [&'static str] {
        match self {
            Condition::Coven => &["Coven"],
            Condition::Threshold => &["Threshold"],
            Condition::Metalcraft => &["Metalcraft"],
            Condition::Ferocious => &["Ferocious"],
            Condition::Hellbent => &["Hellbent"],
            Condition::Formidable => &["Formidable"],
            Condition::Descend => &["Descend"],
            // Bare "Void" is also a counter type and a dozen card names.
            Condition::Void => &["VoidActive", "Void —"],
            Condition::Corrupted => &["Corrupted"],
            Condition::Crime => &["Crime"],
        }
    }

    pub(super) fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// The conditions the card named `name` checks, as a mask of
/// [`Condition::bit`]s. A card the catalog doesn't know (a token) checks none.
pub(super) fn conditions_checked(name: &str) -> u16 {
    let Some(def) = crabomination::catalog::lookup_by_name(name) else { return 0 };
    let text = format!("{def:?}");
    Condition::ALL
        .into_iter()
        .filter(|c| c.needles().iter().any(|n| text.contains(n)))
        .fold(0, |mask, c| mask | c.bit())
}

/// [`conditions_checked`] per card name, memoised: a definition's `Debug`
/// form runs to kilobytes and the chip row rebuilds on every view.
#[derive(Default)]
pub struct CheckedConditions(std::collections::HashMap<String, u16>);

impl CheckedConditions {
    /// The conditions any of `p`'s cards checks: its hand, the permanents it
    /// controls, and its commanders.
    fn of(&mut self, cv: &crabomination::net::ClientView, p: &crabomination::net::PlayerView) -> u16 {
        let hand = p.hand.iter().filter_map(|c| match c {
            crabomination::net::HandCardView::Known(k) => Some(k.name.as_str()),
            crabomination::net::HandCardView::Hidden { .. } => None,
        });
        let board = cv.battlefield.iter().filter(|c| c.controller == p.seat).map(|c| c.name.as_str());
        let commanders = p.commander_casts.iter().map(|(name, _)| name.as_str());
        hand.chain(board).chain(commanders).fold(0, |mask, name| {
            let checked = match self.0.get(name) {
                Some(&checked) => checked,
                None => *self.0.entry(name.to_owned()).or_insert_with(|| conditions_checked(name)),
            };
            mask | checked
        })
    }
}

/// Library size at or below which the Deck chip switches to its amber
/// deck-out warning style (CR 104.3a — a player with an empty library
/// loses the next time they'd draw).
pub(super) const LOW_LIBRARY_WARN: usize = 3;

/// Pick the Deck chip style based on remaining library size.
fn deck_chip_kind(library_size: usize) -> StatChipKind {
    if library_size <= LOW_LIBRARY_WARN {
        StatChipKind::DeckLow
    } else {
        StatChipKind::Deck
    }
}

/// "Attractions 7", "Contraptions 12 · crank 2": what is left of an Attraction or a Contraption deck.
fn side_decks_label(p: &crabomination::net::PlayerView) -> Option<String> {
    let mut parts = Vec::new();
    if p.attraction_deck_size > 0 {
        parts.push(format!("Attractions {}", p.attraction_deck_size));
    }
    if p.contraption_deck_size > 0 || p.crank_sprocket > 0 {
        parts.push(format!("Contraptions {}", p.contraption_deck_size));
    }
    if p.crank_sprocket > 0 {
        parts.push(format!("crank {}", p.crank_sprocket));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Label for the CR 702.179 speed chip. At max speed (4) it reads "🏁 MAX" so
/// the threshold that unlocks "Max speed —" abilities is glanceable, otherwise
/// the running count "🏁 N/4".
fn speed_chip_label(speed: u32, at_max: bool) -> String {
    if at_max {
        "🏁 MAX".to_string()
    } else {
        format!("🏁 {speed}/4")
    }
}

/// Label for the hand-size chip (CR 402.2 / 514.1 cleanup discard). No maximum
/// (Reliquary Tower, Vnwxt) reads "✋ N ∞"; at or over the cap, or whenever the
/// cap has been moved off the printed seven (Locust Miser, Minamo Scrollkeeper),
/// it reads "✋ N/M" so both the looming discard and the shifted cap are
/// glanceable; otherwise the plain count.
pub(super) fn hand_chip_label(hand: usize, max_hand_size: Option<usize>) -> String {
    const DEFAULT_MAX: usize = 7;
    match max_hand_size {
        None => format!("✋ {hand} ∞"),
        Some(m) if hand >= m || m != DEFAULT_MAX => format!("✋ {hand}/{m}"),
        _ => format!("✋ {hand}"),
    }
}

pub(super) fn spawn_stat_chip(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    kind: StatChipKind,
    text: String,
) -> Entity {
    let (bg, fg) = stat_chip_style(kind);
    let mut chip = parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            // The row wraps by the chips' own widths (they are never
            // squeezed), and one longer than the row wraps in itself.
            flex_shrink: 0.0,
            max_width: Val::Percent(100.0),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(bg),
        // Chip itself is non-interactive — clicks fall through to
        // the enclosing `PlayerHudPanel` Button so the whole row
        // acts as a single targeting hit-region. Its tip is found by
        // rect (`systems::hover_tip`), not by picking.
        Pickable::IGNORE,
    ));
    if let Some(tip) = stat_chip_tip(kind) {
        chip.insert(crate::systems::hover_tip::HoverTip::new(tip));
    }
    chip
        .with_children(|chip| {
            // A chip with a mana symbol in it (devotion) draws it as a pip.
            if crate::mana_text::has_pips(&text) {
                chip.spawn((crate::mana_text::mana_text(text, 12.0, fg), Pickable::IGNORE));
            } else {
                chip.spawn((Text::new(text), ui_fonts.tf(12.0), TextColor(fg), Pickable::IGNORE));
            }
        });
    chip.id()
}

/// A chip that names a card, which shows it on hover: a plane or a scheme has
/// rules of its own, and lies nowhere on the table.
fn spawn_card_chip(parent: &mut ChildSpawnerCommands, ui_fonts: &UiFonts, kind: StatChipKind, text: String, card: &str) {
    let (bg, fg) = stat_chip_style(kind);
    parent
        .spawn((
            crate::ui_button::Button,
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                flex_shrink: 0.0,
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(bg),
            crate::systems::ui_card_hover::UiCardHover::card(card, None),
        ))
        .with_child((Text::new(text), ui_fonts.tf(12.0), TextColor(fg), Pickable::IGNORE));
}

/// A face-up plane's name and what is counted on it ("🎲 Naar Isle · 3 flame").
fn plane_label(plane: &crabomination::net::FaceUp) -> String {
    let counted = plane.counters.iter().map(|(kind, n)| {
        format!(" · {n} {}", crate::systems::counter_tooltip::counter_label(*kind).to_lowercase())
    });
    std::iter::once(format!("🎲 {}", plane.name)).chain(counted).collect()
}

// ── Avatar + prominent life ───────────────────────────────────────────────────

/// Stable per-seat identity colour. Indexed by seat so each player keeps
/// the same colour all game (Arena / MTGO-style player colours), wrapping
/// for more than `Tone::SEATS.len()` seats. This is the player's visual
/// identity in the HUD now that the 3-D coloured disc is gone.
pub(crate) fn seat_color(seat: usize) -> Color {
    Tone::SEATS[seat % Tone::SEATS.len()].color()
}

/// Threshold-graded `(background, text)` colours for the life badge,
/// mirroring the tiers the old crest life numeral used.
pub(super) fn life_badge_style(life: i32) -> (Color, Color) {
    match life {
        l if l <= 0 => (Color::srgb(0.55, 0.10, 0.10), theme::TEXT_PRIMARY),
        l if l <= 5 => (Color::srgb(0.45, 0.14, 0.14), theme::text_danger()),
        l if l <= 10 => (Color::srgb(0.36, 0.26, 0.10), Color::srgb(1.0, 0.80, 0.42)),
        _ => (Color::srgba(0.30, 0.18, 0.18, 1.0), theme::ACCENT_GOLD),
    }
}

/// Spawn the prominent life readout — a larger badge than the other
/// chips, since life is the number the eye goes to. Replaces the
/// floating 3-D life numeral the crest used to project over each disc.
fn spawn_life_badge(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    ticker: &super::life_ticker::LifeTicker,
    seat: usize,
    life: i32,
    starting_life: i32,
) {
    let (bg, fg) = life_badge_style(life);
    let readout = super::life_ticker::LifeReadout {
        seat,
        starting: starting_life,
        style: super::life_ticker::LifeStyle::Badge,
        ink: fg,
    };
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_shrink: 0.0,
                border_radius: BorderRadius::all(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(bg),
            Pickable::IGNORE,
            crate::systems::hover_tip::HoverTip(format!("Life {life} (started at {starting_life})")),
        ))
        .with_children(|chip| {
            chip.spawn(super::life_ticker::readout_text(ticker, readout, life, ui_fonts, 24.0));
        });
}

/// The viewer's life badge: "♥ 17", with a "(+N)"/"(−N)" suffix relative to
/// the starting total that contextualizes life-threshold cards (Speaker of
/// the Heavens, Righteous Valkyrie).
pub(super) fn badge_life_label(life: i32, starting_life: i32) -> String {
    match life - starting_life {
        0 => format!("\u{2665} {life}"),
        d if d > 0 => format!("\u{2665} {life} (+{d})"),
        d => format!("\u{2665} {life} ({d})"),
    }
}

// ── Commander damage (CR 903.10a) ─────────────────────────────────────────────

/// Shorten a commander's name for the compact HUD chip: take the part
/// before the first comma (so "Atraxa, Praetors' Voice" → "Atraxa") and
/// cap the length with an ellipsis so a long legendary name can't blow out
/// the row. Pure helper.
pub(super) fn commander_short_name(name: &str) -> String {
    let head = name.split(',').next().unwrap_or(name).trim();
    if head.chars().count() > 14 {
        let mut s: String = head.chars().take(13).collect();
        s.push('…');
        s
    } else {
        head.to_string()
    }
}

/// `(background, text)` for a commander-damage chip, graded by proximity to
/// what loses the game (CR 903.10a), 21 from a single commander. Tracked
/// quietly while low, ambers as it climbs, and goes danger-red once a single
/// extra hit from a typical commander could be lethal. Pure helper.
fn commander_damage_style(amount: u32, loses: u32) -> (Color, Color) {
    match amount + 21 - loses.min(21) {
        0..=10 => (Color::srgba(0.30, 0.18, 0.18, 1.0), theme::ACCENT_GOLD),
        11..=17 => (Color::srgba(0.40, 0.26, 0.10, 1.0), Color::srgb(1.0, 0.80, 0.42)),
        _ => (Color::srgb(0.52, 0.12, 0.12), theme::TEXT_PRIMARY),
    }
}

/// Spawn one commander-damage chip — `⚔ <commander> N/21` — styled by how
/// close the tally is to the lethal threshold. Its own spawn fn (rather than
/// a `StatChipKind`) since the colour depends on the running amount, mirroring
/// [`spawn_life_badge`].
fn spawn_commander_damage_chip(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    entry: &crabomination::net::CommanderDamageEntry,
    loses: u32,
) {
    let (bg, fg) = commander_damage_style(entry.amount, loses);
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(bg),
            Pickable::IGNORE,
            crate::systems::hover_tip::HoverTip(format!(
                "Combat damage from {}: {loses} from one commander loses the game",
                entry.source_name
            )),
            // Lets `commander_ui::pulse_commander_damage_chips` flash the chip
            // whose tally just rose.
            crate::systems::commander_ui::CommanderDamageChip::new(entry, bg),
        ))
        .with_children(|chip| {
            chip.spawn((
                Text::new(format!(
                    "\u{2694} {} {}/{loses}",
                    commander_short_name(&entry.source_name),
                    entry.amount
                )),
                ui_fonts.tf(12.0),
                TextColor(fg),
                Pickable::IGNORE,
            ));
        });
}

/// Label for the commander-tax chip: `\u{2318} <commander> +N` where N = {2} x
/// prior command-zone casts (CR 903.8). `None` while the tax is zero - an
/// uncast commander needs no chip. Pure helper.
pub(super) fn commander_tax_label(name: &str, casts: u32) -> Option<String> {
    if casts == 0 {
        return None;
    }
    Some(format!("\u{2318} {} +{}", commander_short_name(name), 2 * casts))
}

/// Spawn one commander-tax chip per commander that has been cast from the
/// command zone at least once, so the whole pod can price the next recast.
fn spawn_commander_tax_chips(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    commander_casts: &[(String, u32)],
) {
    for (name, casts) in commander_casts {
        let Some(label) = commander_tax_label(name, *casts) else { continue };
        // Regal gold on a command-zone slate, distinct from the red-graded
        // commander-damage chips beside it.
        parent
            .spawn((
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.24, 0.22, 0.12, 1.0)),
                Pickable::IGNORE,
                crate::systems::hover_tip::HoverTip(format!(
                    "Commander tax: casting {name} from the command zone costs {{{}}} more",
                    2 * casts
                )),
            ))
            .with_children(|chip| {
                chip.spawn((
                    Text::new(label),
                    ui_fonts.tf(12.0),
                    TextColor(theme::ACCENT_GOLD),
                    Pickable::IGNORE,
                ));
            });
    }
}

/// `(background, text)` for a poison chip, graded by proximity to the
/// CR 104.3c / 704.5c lethal threshold of 10 poison counters. A sickly green
/// while low, ambering as it climbs, danger-red once one more Toxic/Infect hit
/// from a typical source could be lethal. Pure helper.
/// Colour the poison chip by how far along the tally is toward its threshold,
/// which is ten normally and fifteen for a shared-pool 2HG team (CR 810.8d).
fn poison_chip_style(count: u32, threshold: u32) -> (Color, Color) {
    match count * 10 / threshold.max(1) {
        0..=4 => (Color::srgba(0.20, 0.32, 0.14, 1.0), theme::TEXT_PRIMARY),
        5..=7 => (Color::srgba(0.40, 0.26, 0.10, 1.0), Color::srgb(1.0, 0.80, 0.42)),
        _ => (Color::srgb(0.52, 0.12, 0.12), theme::TEXT_PRIMARY),
    }
}

/// Spawn the poison chip — `☠ N/10` (`N/15` on a 2HG team) — coloured by how
/// close the tally is to a poison-out. Its own spawn fn (rather than a flat
/// `StatChipKind`) so the colour can track the count, mirroring
/// [`spawn_commander_damage_chip`].
fn spawn_poison_chip(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    count: u32,
    threshold: u32,
) {
    let (bg, fg) = poison_chip_style(count, threshold);
    parent
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(bg),
            Pickable::IGNORE,
            crate::systems::hover_tip::HoverTip(format!("Poison counters: {threshold} loses the game")),
        ))
        .with_children(|chip| {
            chip.spawn((
                Text::new(format!("\u{2620} {count}/{threshold}")),
                ui_fonts.tf(12.0),
                TextColor(fg),
                Pickable::IGNORE,
            ));
        });
}

// ── Seat-stamp + targeting outline ───────────────────────────────────────────

/// Patch the viewer's `PlayerHudPanel.seat` to match the current
/// `your_seat`. The viewer panel is spawned at setup time before any
/// `ClientView` exists, so we stamp the seat in lazily once the first
/// view arrives. Cheap (a single component write on view changes).
pub fn sync_player_hud_seat(
    view: Res<CurrentView>,
    mut q: Query<&mut PlayerHudPanel>,
) {
    let Some(cv) = &view.0 else { return };
    for mut panel in &mut q {
        if panel.seat == usize::MAX {
            panel.seat = cv.your_seat;
        }
    }
}

/// Border colours for the player-chip "I am a click target" affordance.
/// Pulses the same yellow used by [`crate::card::ValidTarget`] permanent
/// outlines and the picked-up blocker's chip so the visual vocabulary
/// is consistent across the targeting flow.
const PLAYER_CHIP_BORDER_IDLE: Color = Color::NONE;
/// Active player's panel — soft gold, mirrors the crest ring's
/// active-player ambient.
const PLAYER_PANEL_ACTIVE: Tone = Tone::PanelActive;
/// CR 117 — the seat that actually has priority, i.e. the one the game is
/// waiting on. Distinct from (and drawn over) the turn-player border,
/// because the two differ for the whole of every response window.
const PLAYER_PANEL_PRIORITY: Tone = Tone::PanelPriority;
/// Viewer's own panel when threatened (low life or lethal-on-board) —
/// the red warning the crest ring used to glow.
const PLAYER_PANEL_THREAT: Tone = Tone::PanelThreat;
/// Solid (non-pulsing) bright yellow for the seat currently under the
/// keyboard cursor — replaces the disc's hover-brighten cue, so the user
/// can see which player the keyboard has selected.
const PLAYER_PANEL_KB_SELECTED: Color = Color::srgb(1.0, 0.95, 0.40);

/// Pulse the border of any [`PlayerHudPanel`] that is currently a legal
/// click target — i.e. either:
///
/// * Spell / ability / decision targeting is active and a player would
///   be a valid pick (the engine's per-spell filter isn't consulted
///   here — we highlight all seats and let the click try; an invalid
///   choice surfaces as a `GameError` rather than silently failing).
/// * The viewer is mid-declare-attackers and has a pending attacker
///   (`AttackingState::last_added`) waiting for a defender pick. Only
///   *opponent* seats highlight in that case.
pub fn update_player_chip_target_outline(
    targeting: Res<TargetingState>,
    legal_targets: Res<crate::game::LegalTargets>,
    attacking: Res<crate::game::AttackingState>,
    cursor: Res<KeyboardCursor>,
    view: Res<CurrentView>,
    time: Res<Time>,
    motion: Res<crate::systems::animate::ReducedMotion>,
    mut q: Query<(&PlayerHudPanel, &mut BorderColor)>,
) {
    let Some(cv) = &view.0 else {
        for (_, mut border) in &mut q {
            border.set_if_neq(BorderColor::all(PLAYER_CHIP_BORDER_IDLE));
        }
        return;
    };
    let your_seat = cv.your_seat;

    // Pulsing yellow — same period as the existing target-highlight
    // material on permanents.
    let pulse = motion.pulse(0.55 + 0.45 * (time.elapsed_secs() * 4.0).sin().abs());
    let pulsed = Color::srgb(pulse, pulse * 0.88, 0.0);

    let targeting_active = targeting.active;
    // Any targeting flow with an enumerated legal set (server-driven
    // `Decision::ChooseTarget` OR cast-time targeting via the catalog
    // evaluator) restricts the pulse to seats actually listed. Spell /
    // ability targets we couldn't enumerate fall through to the "any
    // seat is clickable" behaviour.
    // A computed legal set (even an empty one) is authoritative: restrict
    // the pulse to the listed seats. Only a *non-enumerated* pick (unknown
    // filter) falls through to the "any seat is clickable" behaviour, so an
    // enumerated-but-empty set (Beaming Defiance with no creatures you
    // control) correctly highlights no players.
    let have_legal_set = targeting_active && legal_targets.enumerated;
    let legal_player_set = if have_legal_set {
        Some(&legal_targets.players)
    } else {
        None
    };
    let attack_pick = super::table_awareness::planning_attack(cv) && attacking.last_added.is_some();

    // Nothing threatens someone watching, whose panel shares their number.
    let viewer_threatened = viewer_threatened(cv);

    for (panel, mut border) in &mut q {
        // Priority: a live targeting/attack pick (pulsing yellow) wins,
        // then the viewer's own threat warning (red), then the active
        // player's turn ambient (gold), else idle.
        let targetable = if let Some(set) = legal_player_set {
            set.contains(&panel.seat)
        } else if targeting_active {
            true
        } else if attack_pick {
            // CR 802 / 803 — only the seats the server says are legal
            // defenders pulse (excludes teammates, and the single legal seat
            // under the attack-left / attack-right options).
            cv.attackable_players.contains(&panel.seat)
        } else {
            false
        };
        let kb_selected = cursor.selection == Some(KbSelection::PlayerZone(panel.seat));
        let color = if kb_selected {
            PLAYER_PANEL_KB_SELECTED
        } else if targetable {
            pulsed
        } else if panel.seat == your_seat && viewer_threatened {
            PLAYER_PANEL_THREAT.color()
        } else if panel.seat == cv.priority {
            // Priority outranks the turn marker: it is the seat everyone
            // else is waiting on, and it moves several times a turn.
            PLAYER_PANEL_PRIORITY.color()
        } else if cv.has_turn(panel.seat) {
            PLAYER_PANEL_ACTIVE.color()
        } else {
            PLAYER_CHIP_BORDER_IDLE
        };
        // Compared: this runs every frame, and only a pulsing border
        // should keep the reactive frame loop awake.
        border.set_if_neq(BorderColor::all(color));
    }
}

// ── Viewer chip row ──────────────────────────────────────────────────────────

/// From here a round trip is felt: a quarter of a second between a click and
/// its effect.
const SLOW_PING_MS: u32 = 250;

/// `seat`'s ping, in a match on a server, or that its player is away, and that
/// we don't listen to them; nothing for a bot.
fn spawn_link_chips(
    row: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    cv: &ClientView,
    link: &ServerLink,
    muted: bool,
    seat: usize,
) {
    use crabomination::net::Absence;
    for (label, broken) in crate::systems::deals::chips(cv, link, seat) {
        spawn_stat_chip(row, ui_fonts, if broken { StatChipKind::DealBroken } else { StatChipKind::Deal }, label);
    }
    if muted {
        spawn_stat_chip(row, ui_fonts, StatChipKind::Muted, "Muted".to_string());
    }
    match (link.away.is_away(seat), link.rtt_ms.get(seat).copied().flatten()) {
        (Some(Absence::Bot), _) => _ = spawn_stat_chip(row, ui_fonts, StatChipKind::StandIn, "Bot playing".to_string()),
        (Some(Absence::Idle { .. }), _) => _ = spawn_stat_chip(row, ui_fonts, StatChipKind::Idle, "Idle".to_string()),
        (Some(Absence::Gone { .. }), _) => _ = spawn_stat_chip(row, ui_fonts, StatChipKind::Away, "Away".to_string()),
        (None, Some(ms)) => {
            let kind = if ms >= SLOW_PING_MS { StatChipKind::PingSlow } else { StatChipKind::Ping };
            spawn_stat_chip(row, ui_fonts, kind, format!("{ms} ms"));
        }
        (None, None) => {}
    }
}

/// Rebuild the viewer's panel, their name and life over a row of chips,
/// whenever the view changes. Sibling system to `update_mana_pips` — same
/// visual vocabulary.
#[allow(clippy::too_many_arguments)]
pub fn update_player_stats_chips(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    row_q: Query<Entity, With<PlayerStatsRow>>,
    name_q: Query<Entity, With<ViewerNameRow>>,
    ticker: Res<super::life_ticker::LifeTicker>,
    gameplay: Res<crate::config::GameplayConfig>,
    (link, portraits): (Res<ServerLink>, Res<crate::looks::Portraits>),
    mut checked: Local<CheckedConditions>,
) {
    if !view.is_changed() && !link.is_changed() && !portraits.is_changed() {
        return;
    }
    let (Ok(row), Ok(top)) = (row_q.single(), name_q.single()) else { return };
    let Some(cv) = &view.0 else { return };
    let Some(p) = cv.players.iter().find(|p| p.seat == cv.your_seat) else { return };
    let checked = checked.of(cv, p);
    let checks = |c: Condition| checked & c.bit() != 0;
    commands.entity(row).despawn_children();
    commands.entity(top).despawn_children();
    // Out of a pod that goes on: the dimmed "☠ OUT · cause" summary an
    // opponent's row collapses to, not a live-looking status bar.
    let mut out = false;
    commands.entity(top).with_children(|top| {
        out = p.eliminated && super::table_awareness::spawn_opponent_summary(top, &ui_fonts, &ticker, &portraits, p, cv);
        if out {
            return;
        }
        super::table_awareness::spawn_avatar(top, &ui_fonts, p.seat, &p.name, portraits.of(p.seat), 34.0);
        spawn_stat_chip(top, &ui_fonts, StatChipKind::Name, super::table_awareness::short_name(&p.name));
        // The life total at the other end.
        top.spawn((Node { flex_grow: 1.0, ..default() }, Pickable::IGNORE));
        spawn_life_badge(top, &ui_fonts, &ticker, p.seat, p.life, p.starting_life);
    });
    if out {
        return;
    }
    commands.entity(row).with_children(|row| {
        if let Some(team) = super::table_awareness::team_label(cv, p.seat) {
            let chip = spawn_stat_chip(row, &ui_fonts, StatChipKind::Team, team);
            if let Some(role) = p.role {
                row.commands().entity(chip).insert(crate::systems::hover_tip::HoverTip::new(role.goal()));
            }
        }
        if let Some(label) = win_chance_label(cv.win_estimate.filter(|_| gameplay.win_meter)) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::WinChance, label);
        }
        spawn_link_chips(row, &ui_fonts, cv, &link, false, p.seat);
        if link.table.is_some_and(|t| t.allow_cheats) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Cheats, "Cheats on".to_string());
        }
        // CR 903.10a commander damage taken — surfaced right next to life
        // since 21 from a single commander is its own loss condition. Only
        // present in Commander games (the vec is empty otherwise).
        if let Some(loses) = crate::systems::commander_ui::lethal_damage(cv) {
            for entry in &p.commander_damage_taken {
                spawn_commander_damage_chip(row, &ui_fonts, entry, loses);
            }
        }
        // CR 903.8 - the running commander tax, once it's nonzero.
        spawn_commander_tax_chips(row, &ui_fonts, &p.commander_casts);
        spawn_stat_chip(row, &ui_fonts, StatChipKind::Hand, hand_chip_label(p.hand.len(), p.max_hand_size));
        if let Some(open) = open_mana_label(cv, p.seat) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::OpenMana, open);
        }
        if let Some(by) = p.controlled_by {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Controlled, controller_chip(cv, by));
        }
        spawn_stat_chip(row, &ui_fonts, deck_chip_kind(p.library.size), format!("▤ {}", p.library.size));
        // CR 401.5 — a revealed (or owner-peekable) library top is public
        // info; show it right next to the deck count.
        if let Some(top) = p.library.known_top.first() {
            // Show the mana value on a nonland top card — it's the life a
            // Bolas's Citadel controller pays to cast it off the top.
            let label = if top.card_types.contains(&crabomination::card::CardType::Land) {
                format!("▲ {}", top.name)
            } else {
                format!("▲ {} · {}", top.name, top.cost.cmc())
            };
            let label = label + &below_top(&p.library.known_top);
            spawn_stat_chip(row, &ui_fonts, StatChipKind::TopCard, label);
        }
        spawn_stat_chip(row, &ui_fonts, StatChipKind::Grave, format!("✟ {}", p.graveyard.len()));
        // Poison is a hidden lose condition (lethal at 10) — only surface
        // the chip once the player has actually been poisoned to avoid
        // cluttering the HUD in non-infect games.
        if p.poison_counters > 0 {
            spawn_poison_chip(row, &ui_fonts, p.poison_counters, p.poison_loss_threshold);
        }
        // CR 122 energy — only surface once the player has banked any {E}.
        if p.energy > 0 {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Energy, format!("⚡ {}", p.energy));
        }
        // Experience counters — surface once the player has any (Mizzix/Ezuri).
        if p.experience > 0 {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Experience, format!("✦ {}", p.experience));
        }
        if p.tickets > 0 {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Tickets, format!("TK {}", p.tickets));
        }
        // CR 702.179 speed — surface once "Start your engines!" has started it.
        if p.speed > 0 {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Speed, speed_chip_label(p.speed, p.at_max_speed));
        }
        // CR 122 rad counters — only surface once the player has any (Phyrexia
        // poison-mill clock).
        if p.rad_counters > 0 {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Rad, format!("☢ {}", p.rad_counters));
        }
        // A turn-scoped noncombat damage bump (Taii Wakeen) — it changes how
        // every burn spell reads, so it belongs on the HUD.
        if p.noncombat_damage_bonus > 0 {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::DamageBonus,
                format!("🔥 +{}", p.noncombat_damage_bonus),
            );
        }
        // CR 702.26 phased-out permanents — named when few, counted when many.
        if !p.phased_out.is_empty() {
            let label = if p.phased_out.len() <= 2 {
                let names: Vec<&str> =
                    p.phased_out.iter().map(|(_, n)| n.as_str()).collect();
                format!("◌ {}", names.join(", "))
            } else {
                format!("◌ phased ×{}", p.phased_out.len())
            };
            spawn_stat_chip(row, &ui_fonts, StatChipKind::PhasedOut, label);
        }
        // CR 305.2 — the land drop, only when it's off-baseline, and only on
        // the viewer's own turn: it counts what they can't do on another's.
        if cv.has_turn(p.seat) && let Some(label) = land_drop_chip_body(p.land_plays_remaining, p.lands_played_this_turn) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::LandDrop, label);
        }
        // CR 606.3 — loyalty activations The Chain Veil banked for this turn.
        if p.extra_loyalty_activations > 0 {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Loyalty,
                format!("\u{1F702} +{} loyalty", p.extra_loyalty_activations),
            );
        }
        // CR 303.4a — Auras enchanting this player. Named when few, counted
        // when many; they live on no permanent, so this is the only place the
        // table can see them.
        if let Some(label) = cursed_chip_body(&p.enchanted_by) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Cursed, label);
        }
        // Storm / magecraft count — surface once a second spell lands this
        // turn so Storm / prowess / magecraft payoffs can be read at a glance.
        if storm_chip_visible(p.spells_cast_this_turn) {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Storm,
                format!("✷ {}", p.spells_cast_this_turn),
            );
        }
        // CR 121.2b draw cap — only surface when a draw lock is active.
        if let Some(cap) = p.draw_cap {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::DrawCap,
                format!("✎ {}/{}", p.cards_drawn_this_turn, cap),
            );
        }
        // CR 611.2 spell-cast lock — surface only the categories this player has
        // already spent (Rule of Law / Deafening Silence / Ethersworn Canonist).
        {
            let lock = &p.spell_cast_lock;
            let label = if lock.any_reached {
                Some("⊘ spell")
            } else if lock.noncreature_reached {
                Some("⊘ noncreature")
            } else if lock.nonartifact_reached {
                Some("⊘ nonartifact")
            } else {
                None
            };
            if let Some(label) = label {
                spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, label.to_string());
            }
            // Single Combat — creature/planeswalker casts barred until end of
            // the lock owner's next turn.
            if lock.creature_pw_locked {
                spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ creature/pw".to_string());
            }
            // Dosan / City of Solitude / Voice of Victory — this seat is shut
            // out off-turn; the wider label also covers activated abilities.
            if lock.off_turn_locked || lock.off_turn_abilities_locked {
                let label = if lock.off_turn_abilities_locked {
                    "⊘ off-turn (+abilities)"
                } else {
                    "⊘ off-turn"
                };
                spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, label.to_string());
            }
        }
        // CR 601.3e — Void Winnower locks this player's even-mana-value casts.
        if p.even_mv_cast_locked {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ even".to_string());
        }
        // Mana Maze — no spell may share a colour with the turn's last cast.
        if !p.locked_cast_colors.is_empty() {
            let pips: String = p
                .locked_cast_colors
                .iter()
                .map(|c| match c {
                    crabomination::mana::Color::White => 'W',
                    crabomination::mana::Color::Blue => 'U',
                    crabomination::mana::Color::Black => 'B',
                    crabomination::mana::Color::Red => 'R',
                    crabomination::mana::Color::Green => 'G',
                })
                .collect();
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, format!("⊘ {pips}"));
        }
        // Cease-Fire — a turn-scoped filtered cast lock.
        for kind in &p.locked_cast_kinds {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, format!("⊘ {kind}"));
        }
        // Abeyance — non-mana abilities are off for the turn.
        if p.nonmana_abilities_locked {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ abilities".to_string());
        }
        // Winding Canyons — creature spells have flash this turn.
        if p.creature_flash_this_turn {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Uncounterable, "⚡ creatures".to_string());
        }
        // Bösium Strip — the graveyard's top instant/sorcery is castable.
        if p.graveyard_top_castable {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Uncounterable, "⚰ top".to_string());
        }
        // Insist / Overmaster — the next spell of this kind can't be countered.
        for kind in &p.uncounterable_next {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Uncounterable, format!("⛨ {kind}"));
        }
        // Damping Engine — the seat ahead on permanents can't develop until it
        // sacrifices something.
        if p.development_locked {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ develop".to_string());
        }
        // CR 506 skipped combat (Stonehorn Dignitary) — surface so the player
        // knows their next combat phase won't happen.
        if p.skip_next_combat > 0 {
            let label = if p.skip_next_combat == 1 {
                "⚔ skip".to_string()
            } else {
                format!("⚔ skip×{}", p.skip_next_combat)
            };
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SkipCombat, label);
        }
        // CR 114 emblems — only surface when the player actually owns one.
        if !p.emblems.is_empty() {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Emblem,
                format!("✦ {}", p.emblems.len()),
            );
        }
        // CR 700.5 devotion — only while a card in play or in hand cares
        // (`devotion_matters`). Compact per-color readout, e.g. "◆ {B}3 {G}1".
        if let Some(body) = devotion_chip_body(&p.devotion).filter(|_| devotion_matters(cv)) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Devotion, format!("◆ {body}"));
        }
        // CR 725 monarch — a plain crown when the viewer holds it, otherwise a
        // crown tagged with whoever currently does, so the table always knows
        // where the monarchy sits (and who to attack to steal it back).
        if p.is_monarch {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Monarch, "👑".to_string());
        } else if let Some(king) = cv.players.iter().find(|q| q.is_monarch) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Monarch, format!("👑 {}", king.name));
        }
        // CR 701.38 — a vote-control grant (Illusion of Choice) means someone
        // else answers this seat's ballots for the rest of the turn.
        if let Some(voter) = cv.vote_controller
            && voter != p.seat
        {
            let name = cv
                .players
                .iter()
                .find(|q| q.seat == voter)
                .map(|q| q.name.as_str())
                .unwrap_or("?");
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Monarch, format!("🗳 {name}"));
        }
        // CR 727 the initiative — same treatment as the crown: whoever holds it
        // is who you attack to take the Undercity off them.
        if p.has_initiative {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Initiative, "🗝 initiative".to_string());
        } else if let Some(holder) = cv.players.iter().find(|q| q.has_initiative) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Initiative, format!("🗝 {}", holder.name));
        }
        // CR 700.6 city's blessing — surfaced once the viewer is blessed.
        if p.has_city_blessing {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Blessing, "✦ blessed".to_string());
        }
        // Innistrad Coven — lit when this player controls 3+ creatures with
        // different powers, so coven-gated payoffs are online.
        if p.coven_active && checks(Condition::Coven) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Coven, "✸ coven".to_string());
        }
        // CR 309 — venture progress: current room while in a dungeon, plus the
        // completed-dungeon tally once nonzero.
        if let Some((_, room)) = &p.dungeon {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Dungeon, format!("🏰 {room}"));
        } else if p.dungeons_completed > 0 {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Dungeon,
                format!("🏰 completed ×{}", p.dungeons_completed),
            );
        }
        // CR 603.7e — a pending "your next creature spell enters with …" rider.
        if let Some(label) =
            summon_chip_body(p.next_creature_bonus_counters, p.next_creature_gains_haste)
        {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Summon, label);
        }
        // CR 700.13 (OTJ) — lit once this player has committed a crime this turn.
        if p.committed_crime_this_turn && checks(Condition::Crime) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Crime, "🔫 crime".to_string());
        }
        // EOE Void — lit when this player's Void condition is met this turn, so
        // Void-matters payoffs are online.
        if p.void_active && checks(Condition::Void) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Void, "✦ void".to_string());
        }
        // ONE Corrupted (CR 702.166) — lit while an opponent has 3+ poison,
        // so this player's Corrupted payoffs are online.
        if checks(Condition::Corrupted)
            && cv.players.iter().any(|q| q.team != p.team && q.poison_counters >= 3)
        {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::AbilityWord, "✦ corrupted".to_string());
        }
        // Ability-word conditions — lit while the payoff is online, so cards
        // gated on Threshold / Metalcraft / Ferocious / Hellbent / Formidable
        // are easy to read at a glance.
        for (on, condition, label) in [
            (p.threshold_active, Condition::Threshold, "✦ threshold"),
            (p.metalcraft_active, Condition::Metalcraft, "✦ metalcraft"),
            (p.ferocious_active, Condition::Ferocious, "✦ ferocious"),
            (p.hellbent_active, Condition::Hellbent, "✦ hellbent"),
            (p.formidable_active, Condition::Formidable, "✦ formidable"),
        ] {
            if on && checks(condition) {
                spawn_stat_chip(row, &ui_fonts, StatChipKind::AbilityWord, label.to_string());
            }
        }
        // LCI Descend — show the permanent-card-in-graveyard count once it's
        // non-zero, so descend-4 / descend-8 thresholds are easy to track. When
        // the player has descended this turn, append the per-turn count too, so
        // CR 700.11 per-turn payoffs (The Mycotyrant) are legible at a glance.
        if p.descend_count > 0 && checks(Condition::Descend) {
            let label = if p.descended_this_turn_count > 0 {
                format!(
                    "\u{26CF} descend {} (+{} turn)",
                    p.descend_count, p.descended_this_turn_count
                )
            } else {
                format!("\u{26CF} descend {}", p.descend_count)
            };
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Descend, label);
        }
        // Maze's End (DGM) — a seat controlling a Maze's End is racing to ten
        // differently-named Gates; surface the running count so the win is
        // legible.
        if let Some(gates) = p.mazes_end_gate_progress {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::MazesEnd,
                format!("\u{1F6AA} gates {gates}/10"),
            );
        }
        // CR 701.54 The Ring — show the temptation level once the Ring has
        // tempted this player at least once.
        if p.ring_temptations > 0 {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Ring,
                format!("\u{27E1} the Ring ×{}", p.ring_temptations),
            );
        }
        // CR 119.7 — warn when this player can't gain life (Sunspine Lynx, Erebos).
        if p.cannot_gain_life {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::NoLifegain, "🚫 no lifegain".to_string());
        }
        // CR 119.8 — a life total nothing changes this turn (Flare of Fortitude).
        if p.life_locked {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::LifeLocked, "🔒 life".to_string());
        }
        // CR 615.12 — shields are off for everyone.
        if cv.damage_cant_be_prevented_this_turn {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Unpreventable, "⚠ no prevention".to_string());
        }
        // Angelic Arbiter — having done one, this player can't do the other.
        if p.arbiter_cant_cast {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ attacked: no spells".to_string());
        }
        if p.arbiter_cant_attack {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::CombatCap, "⊘ cast: no attacks".to_string());
        }
        if let Some(label) = side_decks_label(p) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SideDecks, label);
        }
        // "Can't cast noncreature spells this turn" (Aurelia's Fury, Ranger-Captain).
        if p.cant_cast_noncreature {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ no noncreature".to_string());
        }
        // CR 732 day/night — a global designation; show it whenever set.
        match cv.day_night {
            Some(true) => _ = spawn_stat_chip(row, &ui_fonts, StatChipKind::Day, "☀ day".to_string()),
            Some(false) => _ = spawn_stat_chip(row, &ui_fonts, StatChipKind::Night, "☾ night".to_string()),
            None => {}
        }
        // Peace Talks — a table-wide truce; surface once, on the active
        // player's row, so neither seat plans an attack or a targeted spell
        // the server will refuse.
        if cv.truce_active && p.seat == cv.active_player {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Fog, "☮ truce".to_string());
        }
        // CR 615.1 fog — a global turn state; surface once, on the active
        // player's row, so combat won't surprise either seat.
        if cv.combat_damage_prevented_this_turn && p.seat == cv.active_player {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Fog, "🌫 fog".to_string());
        }
        // CR 614 — everything you play this turn arrives tapped (Due Respect).
        if cv.permanents_enter_tapped_this_turn && p.seat == cv.active_player {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Fog,
                "⤵ enters tapped".to_string(),
            );
        }
        // CR 805 — the shared team turns option: teammates act on this turn.
        if cv.shared_team_turns && p.seat == cv.active_player {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Team, "👥 team turn".to_string());
        }
        // CR 506.2 / 509.1b — a global combat cap; surface it once, on the
        // active player's row, so neither seat plans an illegal declaration.
        // CR 103.5 / 103.8a — who won the die roll. The seat on the play
        // took the first turn and skipped its first draw; the difference
        // shapes every mulligan and race decision, so name it outright
        // rather than leaving the player to infer it from turn 1.
        spawn_stat_chip(
            row,
            &ui_fonts,
            StatChipKind::PlayOrder,
            if super::table_awareness::on_the_play(cv, p.seat) {
                "\u{25b6} on the play".to_string()
            } else {
                "\u{25c0} on the draw".to_string()
            },
        );
        // CR 117.1 — say plainly who the game is waiting on. The turn
        // marker alone was read as "it's their move", which is wrong for
        // every response window on the active player's own turn. When it is on
        // us the Pass button beside this says so.
        if p.seat == cv.priority && p.seat != cv.your_seat {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Priority,
                "→ priority".to_string(),
            );
        }
        if p.seat == cv.active_player {
            let cap = match (cv.max_attackers_per_combat, cv.max_blockers_per_combat) {
                (Some(a), Some(b)) if a == b => Some(format!("⚔ max {a} atk/blk")),
                (a, b) => match (a, b) {
                    (Some(a), None) => Some(format!("⚔ max {a} attackers")),
                    (None, Some(b)) => Some(format!("⚔ max {b} blockers")),
                    (Some(a), Some(b)) => Some(format!("⚔ max {a} atk / {b} blk")),
                    (None, None) => None,
                },
            };
            if let Some(label) = cap {
                spawn_stat_chip(row, &ui_fonts, StatChipKind::CombatCap, label);
            }
        }
        // CR 901 — which plane the game is on, on the viewer's own row. The
        // die has a button of its own ([`super::buttons::RollButton`]).
        if p.seat == cv.your_seat
            && let Some(planar) = &cv.planar
        {
            for plane in &planar.face_up {
                spawn_card_chip(row, &ui_fonts, StatChipKind::Planar, plane_label(plane), &plane.name);
            }
        }
        // CR 904 — the archenemy's face-up schemes: the ongoing ones and the
        // last one set in motion.
        if let Some(them) = cv.archenemy.as_ref().filter(|them| them.seat == p.seat) {
            for scheme in &them.schemes {
                spawn_card_chip(row, &ui_fonts, StatChipKind::Planar, format!("★ {}", scheme.name), &scheme.name);
            }
            let left = crate::ui_kit::count(them.deck_size, "scheme");
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Planar, format!("{left} left"));
        }
        // CR 508.1 / 509.1d — a turn-scoped symmetric combat toll; surface it
        // once, on the active player's row, so neither seat plans a
        // declaration they can't pay for.
        if p.seat == cv.active_player {
            let toll = match (cv.attack_tax_this_turn, cv.block_tax_this_turn) {
                (0, 0) => None,
                (a, 0) => Some(format!("⚔ {a} per attacker")),
                (0, b) => Some(format!("⚔ {b} per blocker")),
                (a, b) => Some(format!("⚔ {a} per atk / {b} per blk")),
            };
            if let Some(label) = toll {
                spawn_stat_chip(row, &ui_fonts, StatChipKind::CombatCap, label);
            }
        }
        // CR 615 — blanket damage immunity (Glacial Chasm) on the viewer.
        if p.damage_fully_prevented {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Shield, "🛡 immune".to_string());
        }
        // CR 614.9 — your incoming damage is landing somewhere else.
        if let Some((_, name)) = &p.damage_redirect_to {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Redirect, format!("↪ dmg → {name}"));
        }
        // CR 614 — Plagiarize: someone else is drawing this seat's cards.
        if let Some(thief) = p.draws_stolen_by {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::Redirect,
                format!("↪ draws → {}", super::table_awareness::seat_label(&cv.players, cv.your_seat, thief)),
            );
        }
        // CR 702.11 — player-level hexproof (Aegis, Leyline of Sanctity).
        if p.has_hexproof {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::PlayerHexproof, "◈ hexproof".to_string());
        }
        // CR 801.2 — this seat sits outside your range of influence.
        if !p.in_your_range {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::PlayerHexproof,
                "⊘ out of range".to_string(),
            );
        }
        // CR 702.18 — shroud binds you too, so the chip says *nobody* can aim
        // at this seat (Ivory Mask, Gilded Light).
        if p.untargetable && !p.has_hexproof && p.in_your_range {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::PlayerHexproof, "◈ shroud".to_string());
        }
        // CR 500 — turns this player will skip (Lethal Vapors, Chronatog).
        if p.skip_turns > 0 {
            let label = if p.skip_turns == 1 {
                "⏭ skip turn".to_string()
            } else {
                format!("⏭ skip×{}", p.skip_turns)
            };
            spawn_stat_chip(row, &ui_fonts, StatChipKind::SkipCombat, label);
        }
        // CR 615 — Equal Treatment: every damage number on the board is a lie
        // this turn. Global, so surface it once, on the active player's row.
        if p.seat == cv.active_player
            && let Some((at_least, becomes)) = cv.damage_rewritten_this_turn
        {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::TurnEffect,
                format!("⟲ dmg ≥{at_least} → {becomes}"),
            );
        }
        // Turn-scoped rules changes with no board trace (a land-tap mana
        // replacement, a floating "this turn, whenever …" watcher). Global, so
        // surface them once, on the active player's row.
        // Capped so a turn with many floating watchers can't push the rest of
        // the row (hexproof, any-colour mana) off screen.
        if p.seat == cv.active_player {
            const MAX_TURN_EFFECT_CHIPS: usize = 3;
            for note in cv.turn_effects.iter().take(MAX_TURN_EFFECT_CHIPS) {
                spawn_stat_chip(row, &ui_fonts, StatChipKind::TurnEffect, format!("⟲ {note}"));
            }
            if let Some(extra) = cv.turn_effects.len().checked_sub(MAX_TURN_EFFECT_CHIPS)
                && extra > 0
            {
                spawn_stat_chip(
                    row,
                    &ui_fonts,
                    StatChipKind::TurnEffect,
                    format!("⟲ +{extra} more"),
                );
            }
        }
        // CR 407 — the ante zone: names while the pile is small, a count once
        // it grows. Only ever populated in a game played for ante.
        if let Some(body) = ante_chip_body(&p.ante) {
            spawn_stat_chip(row, &ui_fonts, StatChipKind::Ante, body);
        }
        // CR 609.4b — board-wide (Mycosynth Lattice) or seat-scoped for the
        // turn (North Star).
        if cv.spend_mana_as_any_color || p.may_spend_any_color {
            spawn_stat_chip(
                row,
                &ui_fonts,
                StatChipKind::AnyColorMana,
                "◆ any colour".to_string(),
            );
        }
    });
}

// ── Mana pips ────────────────────────────────────────────────────────────────

/// Per-color visual style for a mana pip: background tint + readable
/// text colour for the count rendered on top — the mana symbols' own
/// palette (`mana_text`), so a pool's white is a cost's white.
fn mana_pip_colors(color: Option<crabomination::mana::Color>) -> (Color, Color) {
    match color {
        Some(c) => (crate::mana_text::fill(c), crate::mana_text::INK),
        None => (crate::mana_text::GREY, crate::mana_text::INK),
    }
}

/// Rebuild the `ManaPipRow` children to reflect the viewer's current
/// mana pool. One small tinted chip per non-zero colour, plus a
/// colorless chip if any colorless mana is in the pool. Width is
/// auto-sized so the chip grows with the digit count.
pub fn update_mana_pips(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    row_q: Query<Entity, With<ManaPipRow>>,
) {
    if !view.is_changed() {
        return;
    }
    let Ok(row) = row_q.single() else { return };
    let Some(cv) = &view.0 else { return };
    let Some(p) = cv.players.iter().find(|p| p.seat == cv.your_seat) else { return };

    commands.entity(row).despawn_children();

    use crabomination::mana::Color as MC;
    let colors = [
        (Some(MC::White), "W"),
        (Some(MC::Blue), "U"),
        (Some(MC::Black), "B"),
        (Some(MC::Red), "R"),
        (Some(MC::Green), "G"),
    ];
    let mut entries: Vec<(Option<MC>, &'static str, u32)> = colors
        .iter()
        .filter_map(|(c, sym)| {
            let n = p.mana_pool.amount(c.unwrap());
            (n > 0).then_some((*c, *sym, n))
        })
        .collect();
    let colorless = p.mana_pool.colorless_amount();
    if colorless > 0 {
        entries.push((None, "C", colorless));
    }

    // An empty pool shows nothing: a "(no mana)" placeholder was the usual
    // state, and when the chip row wrapped it took a line to itself.
    commands.entity(row).with_children(|row| {
        for (color, sym, count) in entries {
            let (bg, fg) = mana_pip_colors(color);
            row.spawn((
                Node {
                    min_width: Val::Px(22.0),
                    height: Val::Px(18.0),
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(0.0)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(2.0),
                    // Pill shape — pip identity is "a round mana token",
                    // not panel chrome, so it keeps its rounding even on
                    // the otherwise-square HUD.
                    border_radius: BorderRadius::all(Val::Px(9.0)),
                    ..default()
                },
                BackgroundColor(bg),
            ))
            .with_children(|chip| {
                let label = if count > 1 {
                    format!("{sym}{count}")
                } else {
                    sym.to_string()
                };
                chip.spawn((
                    Text::new(label),
                    ui_fonts.tf(12.0),
                    TextColor(fg),
                ));
            });
        }
        // CR 500.4 exception — flag mana that won't empty this turn (Savage
        // Ventmaw). A small lock chip next to the pips.
        if p.kept_mana > 0 {
            row.spawn((
                Text::new(format!("🔒{}", p.kept_mana)),
                ui_fonts.tf(12.0),
                TextColor(theme::text_muted()),
            ));
        }
        // CR 106.6 — spend-restricted mana is excluded from `mana_pool`, so
        // show it separately with the clause that limits it.
        for (pip, n, clause) in &p.restricted_mana {
            row.spawn((
                Text::new(format!("{pip}{n} ({clause})")),
                ui_fonts.tf(12.0),
                TextColor(theme::text_muted()),
            ));
        }
    });
}

// ── Opponent strip ───────────────────────────────────────────────────────────

/// Whether the viewer is actually in danger: at 5 life or less, or facing a
/// combat that would kill them — the one going on, by the engine's
/// `combat_preview` where it projects damage to them, else the biggest swing
/// the board holds. That is one opponent's untapped creatures that could
/// attack (awake or hasty, no Defender), or one opposing team's with shared
/// turns (CR 805.4): opponents who don't share a turn don't attack together,
/// and summed, a four-player table was "lethal" at 40 life by turn 6.
fn viewer_threatened(cv: &ClientView) -> bool {
    use crabomination::card::Keyword;
    let Some(viewer) = cv.players.iter().find(|p| p.seat == cv.your_seat) else { return false };
    let mut swings: std::collections::HashMap<usize, i32> = std::collections::HashMap::new();
    for c in &cv.battlefield {
        let Some(p) = cv.players.iter().find(|p| p.seat == c.controller) else { continue };
        if crate::systems::legal_target_filter::is_opponent(cv, p)
            && c.is_creature()
            && !c.tapped
            && (!c.summoning_sick || c.keywords.contains(&Keyword::Haste))
            && !c.keywords.contains(&Keyword::Defender)
        {
            *swings.entry(if cv.shared_team_turns { p.team } else { p.seat }).or_default() += c.power.max(0);
        }
    }
    let projected = cv
        .combat_preview
        .as_ref()
        .and_then(|cp| cp.damage_to_players.iter().find(|(seat, _)| *seat == cv.your_seat))
        .map_or_else(|| swings.values().copied().max().unwrap_or(0), |(_, damage)| *damage);
    viewer.life <= 5 || projected >= viewer.life
}

/// Flip the opponent strip's background between the neutral HUD colour
/// and the red `HUD_BG_DANGER` variant while the viewer is in danger
/// ([`viewer_threatened`]) — not merely while an opponent exists.
pub fn update_opponent_panel_tint(
    view: Res<CurrentView>,
    mut q: Query<&mut BackgroundColor, With<OpponentStatusPanel>>,
) {
    if !view.is_changed() {
        return;
    }
    let Ok(mut bg) = q.single_mut() else { return };
    let Some(cv) = &view.0 else { return };
    *bg = BackgroundColor(if viewer_threatened(cv) { theme::HUD_BG_DANGER } else { theme::hud_bg() });
}

/// Rebuild one chip-row per opponent inside the top-right panel.
/// Replaces the old single-`Text`-with-newlines approach so each
/// opponent is visually distinct (especially in Commander where there
/// are 3 of them) and uses the same chip vocabulary as the viewer.
pub fn update_opponent_stats_rows(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    container_q: Query<Entity, With<OpponentStatsContainer>>,
    ticker: Res<super::life_ticker::LifeTicker>,
    link: Res<ServerLink>,
    muted: Res<crate::systems::reactions::Muted>,
    portraits: Res<crate::looks::Portraits>,
    width: Res<super::hud::RowsWidth>,
) {
    if !view.is_changed() && !link.is_changed() && !muted.is_changed() && !portraits.is_changed() && !width.is_changed() {
        return;
    }
    let Ok(container) = container_q.single() else { return };
    let Some(cv) = &view.0 else { return };
    commands.entity(container).despawn_children();
    let opponents: Vec<_> = cv.players.iter().filter(|p| p.seat != cv.your_seat).collect();
    commands.entity(container).with_children(|col| {
        // Pods: "▶ You → Bob → Carol → Dave" over the rows.
        super::table_awareness::spawn_turn_order_strip(col, &ui_fonts, cv, width.0);
        for p in opponents {
            col.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    // What doesn't fit goes on a second line. The height is a
                    // floor: a wrapping row whose parent stretches it has come
                    // out with none.
                    flex_wrap: FlexWrap::Wrap,
                    row_gap: Val::Px(3.0),
                    max_width: Val::Px(width.0),
                    min_height: Val::Px(26.0),
                    padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(super::table_awareness::opponent_row_bg(p.eliminated)),
                BorderColor::all(Color::NONE),
                Button,
                // Opponent row is its own clickable player target — the
                // viewer can click it to satisfy spell targeting or to
                // reassign the in-progress attack-plan's last_added
                // attacker.
                PlayerHudPanel { seat: p.seat },
            ))
            .with_children(|row| {
                // Avatar, name, large life, hand/library, clickable
                // graveyard/exile — or a dimmed "☠ OUT" for a dead seat,
                // whose remaining chips no longer matter.
                if super::table_awareness::spawn_opponent_summary(row, &ui_fonts, &ticker, &portraits, p, cv) {
                    return;
                }
                spawn_link_chips(row, &ui_fonts, cv, &link, muted.is(p.seat, &p.name), p.seat);
                if let Some(open) = open_mana_label(cv, p.seat) {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::OpenMana, open);
                }
                // CR 903.10a commander damage taken — see the viewer row.
                if let Some(loses) = crate::systems::commander_ui::lethal_damage(cv) {
                    for entry in &p.commander_damage_taken {
                        spawn_commander_damage_chip(row, &ui_fonts, entry, loses);
                    }
                }
                // CR 903.8 - opponents' commander tax is public info too.
                spawn_commander_tax_chips(row, &ui_fonts, &p.commander_casts);
                if let Some(by) = p.controlled_by {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Controlled, controller_chip(cv, by));
                }
                // CR 401.5 — an opponent's revealed library top is public.
                if let Some(top) = p.library.known_top.first() {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::TopCard, format!("▲ {}{}", top.name, below_top(&p.library.known_top)));
                }
                // CR 701.19 — a hand we've looked at comes across as Known
                // cards; list them so the knowledge is actually usable.
                // A replay that shows every hand has a panel for them.
                let open = cv.read_only && p.hand.iter().all(|c| matches!(c, crabomination::net::HandCardView::Known(_)));
                if let Some(label) = revealed_hand_label(&p.hand, p.hand_revealed_to_viewer).filter(|_| !open) {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::RevealedHand, label);
                }
                if p.poison_counters > 0 {
                    spawn_poison_chip(row, &ui_fonts, p.poison_counters, p.poison_loss_threshold);
                }
                if p.energy > 0 {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Energy, format!("⚡ {}", p.energy));
                }
                if p.experience > 0 {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Experience, format!("✦ {}", p.experience));
                }
                if p.tickets > 0 {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Tickets, format!("TK {}", p.tickets));
                }
                if p.speed > 0 {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Speed, speed_chip_label(p.speed, p.at_max_speed));
                }
                if p.rad_counters > 0 {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Rad, format!("☢ {}", p.rad_counters));
                }
                if let Some(label) =
                    summon_chip_body(p.next_creature_bonus_counters, p.next_creature_gains_haste)
                {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Summon, label);
                }
                if let Some(cap) = p.draw_cap {
                    spawn_stat_chip(
                        row,
                        &ui_fonts,
                        StatChipKind::DrawCap,
                        format!("✎ {}/{}", p.cards_drawn_this_turn, cap),
                    );
                }
                if !p.emblems.is_empty() {
                    spawn_stat_chip(
                        row,
                        &ui_fonts,
                        StatChipKind::Emblem,
                        format!("✦ {}", p.emblems.len()),
                    );
                }
                // CR 700.5 devotion — surface an opponent's devotion the same
                // way the viewer's row does, so devotion-matters board states
                // (an opponent's Nyx god turning on) are legible.
                if let Some(body) = devotion_chip_body(&p.devotion).filter(|_| devotion_matters(cv)) {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Devotion, format!("◆ {body}"));
                }
                // CR 725 monarch crown — show which opponent holds the crown.
                if p.is_monarch {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Monarch, "👑".to_string());
                }
                // CR 727 — which opponent has the initiative.
                if p.has_initiative {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Initiative, "🗝".to_string());
                }
                // CR 303.4a — Curses stuck to this opponent.
                if let Some(label) = cursed_chip_body(&p.enchanted_by) {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Cursed, label);
                }
                // CR 700.6 city's blessing on an opponent.
                if p.has_city_blessing {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Blessing, "✦ blessed".to_string());
                }
                // CR 119.7 — an opponent who can't gain life.
                if p.cannot_gain_life {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::NoLifegain, "🚫 no lifegain".to_string());
                }
                // An opponent locked out of noncreature spells (Aurelia's Fury).
                if p.cant_cast_noncreature {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::SpellLock, "⊘ no noncreature".to_string());
                }
                // CR 615 — an opponent with blanket damage immunity (Glacial Chasm).
                if p.damage_fully_prevented {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Shield, "🛡 immune".to_string());
                }
                // CR 614.9 — an opponent's damage is being redirected.
                if let Some((_, name)) = &p.damage_redirect_to {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::Redirect, format!("↪ dmg → {name}"));
                }
                // CR 702.11 — an opponent with player-level hexproof.
                if p.has_hexproof {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::PlayerHexproof, "◈ hexproof".to_string());
                }
                // CR 801.2 — one you can't reach at all (the other emperor), or
                // CR 702.18 — an untargetable one your removal can't aim at.
                if !p.in_your_range {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::PlayerHexproof, "⊘ out of range".to_string());
                } else if p.untargetable && !p.has_hexproof {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::PlayerHexproof, "◈ shroud".to_string());
                }
                if p.life_locked {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::LifeLocked, "🔒 life".to_string());
                }
                if let Some(label) = side_decks_label(p) {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::SideDecks, label);
                }
                if p.skip_turns > 0 {
                    spawn_stat_chip(row, &ui_fonts, StatChipKind::SkipCombat, "⏭ skip turn".to_string());
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    /// Untapped {T} mana sources count, by colour; a tapped land, a
    /// summoning-sick dork and a non-mana ability don't. An any-colour
    /// source is "+any".
    #[test]
    fn open_mana_counts_untapped_sources_by_colour() {
        use crabomination::card::{CardId, CardType};
        use crabomination::net::{AbilityView, ClientView};
        let ability = |cost: &str, effect: &str, is_mana: bool| AbilityView {
            index: 0,
            cost_label: cost.into(),
            effect_label: effect.into(),
            needs_target: false,
            target_optional: false,
            is_mana,
            once_per_turn_used: false,
            spent: false,
            gate_label: String::new(),
            gate_blocked: false,
            opponents_only: false,
            any_player: false,
            modes: Vec::new(),
        };
        let permanent = |id, kind, tapped, sick, abilities: Vec<AbilityView>| {
            let mut p = crate::systems::counter_tooltip::tests::make_permanent_view(0, 1);
            p.id = CardId(id);
            p.controller = 1;
            p.card_types = vec![kind];
            p.tapped = tapped;
            p.summoning_sick = sick;
            p.abilities = abilities;
            p
        };
        let cv = ClientView {
            battlefield: vec![
                permanent(1, CardType::Land, false, false, vec![ability("{T}", "Add {U}", true)]),
                permanent(2, CardType::Land, false, false, vec![ability("{T}", "Add {R} or {G}", true)]),
                permanent(3, CardType::Land, true, false, vec![ability("{T}", "Add {W}", true)]),
                permanent(4, CardType::Creature, false, true, vec![ability("{T}", "Add {B}", true)]),
                permanent(5, CardType::Creature, false, false, vec![ability("{T}", "Add mana", false)]),
                permanent(6, CardType::Land, false, false, vec![ability("{T}, Pay 1 life, Sacrifice", "Search library", false)]),
            ],
            ..Default::default()
        };
        assert_eq!(super::open_mana_label(&cv, 1).as_deref(), Some("open 3 {U}{R}{G} +any"));
        assert_eq!(super::open_mana_label(&cv, 0), None);
    }

    use super::viewer_threatened;
    use super::{ante_chip_body, commander_damage_style, commander_short_name, commander_tax_label, deck_chip_kind, hand_chip_label, land_drop_chip_body, poison_chip_style, revealed_hand_body, storm_chip_visible, StatChipKind};

    fn ante_card(name: &str) -> crabomination::net::GraveyardCardView {
        crabomination::net::GraveyardCardView {
            id: crabomination::card::CardId(0),
            name: name.into(),
            card_types: Vec::new(),
            mana_cost: crabomination::mana::ManaCost::default(),
            power: 0,
            toughness: 0,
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
        }
    }

    /// The alarm is about one opponent's swing, not the table's, and knows
    /// who could attack at all.
    #[test]
    fn the_threat_alarm_counts_one_opponents_swing() {
        let mut state = crabomination::demo::build_commander_state_seeded(7);
        for seat in 1..4 {
            for _ in 0..8 {
                state.add_card_to_battlefield(seat, crabomination::catalog::grizzly_bears());
            }
        }
        let mut cv = crabomination::server::view::project(&state, 0);
        for c in &mut cv.battlefield {
            c.summoning_sick = false;
        }
        cv.players[0].life = 40;
        assert!(!viewer_threatened(&cv), "sixteen power each, 48 between them");
        cv.players[0].life = 16;
        assert!(viewer_threatened(&cv), "one of them has lethal");
        cv.battlefield.iter_mut().for_each(|c| c.summoning_sick = true);
        assert!(!viewer_threatened(&cv), "none of them can attack");
        // CR 805.4 — with shared turns a team swings together.
        cv.battlefield.iter_mut().for_each(|c| c.summoning_sick = false);
        cv.players[0].life = 30;
        cv.players.iter_mut().for_each(|p| p.team = p.seat / 2);
        cv.shared_team_turns = true;
        assert!(viewer_threatened(&cv));
        cv.players[0].life = 40;
        assert!(!viewer_threatened(&cv), "a teammate's creatures don't count");
    }

    /// CR 407.2 — the ante zone is open information, so the chip names what's
    /// in it until the pile outgrows the stat row.
    #[test]
    fn ante_chip_names_a_small_pile_then_counts() {
        assert_eq!(ante_chip_body(&[]), None);
        assert_eq!(
            ante_chip_body(&[ante_card("Black Lotus"), ante_card("Forest")]).as_deref(),
            Some("\u{1F3B0} Black Lotus, Forest")
        );
        assert_eq!(
            ante_chip_body(&[ante_card("A"), ante_card("B"), ante_card("C")]).as_deref(),
            Some("\u{1F3B0} ante \u{00D7}3")
        );
    }

    #[test]
    fn revealed_hand_chip_shows_empty_and_truncates_long_hands() {
        // Nothing known and no standing reveal → no chip at all.
        assert_eq!(revealed_hand_body(&[], false), None);
        // A standing reveal (Telepathy) still reports an empty hand.
        assert_eq!(revealed_hand_body(&[], true).as_deref(), Some("\u{1f441} (empty)"));
        // Short hands list in full.
        assert_eq!(
            revealed_hand_body(&["Forest", "Island"], false).as_deref(),
            Some("\u{1f441} Forest, Island")
        );
        // Long hands collapse the tail so the stat row can't overflow.
        assert_eq!(
            revealed_hand_body(&["C0", "C1", "C2", "C3", "C4", "C5"], true).as_deref(),
            Some("\u{1f441} C0, C1, C2, C3 +2 more")
        );
    }

    #[test]
    fn hand_chip_flags_no_max_and_over_cap() {
        // No maximum hand size (Reliquary Tower / Vnwxt) → the ∞ marker.
        assert_eq!(hand_chip_label(9, None), "✋ 9 ∞");
        // At or over the cap → show the ratio so the cleanup discard is visible.
        assert_eq!(hand_chip_label(7, Some(7)), "✋ 7/7");
        assert_eq!(hand_chip_label(9, Some(7)), "✋ 9/7");
        // Comfortably under the cap → plain count.
        assert_eq!(hand_chip_label(4, Some(7)), "✋ 4");
        // A cap moved off the printed seven is always shown (Locust Miser,
        // Minamo Scrollkeeper).
        assert_eq!(hand_chip_label(4, Some(5)), "✋ 4/5");
        assert_eq!(hand_chip_label(4, Some(9)), "✋ 4/9");
    }

    #[test]
    fn poison_chip_reddens_as_it_nears_its_threshold() {
        // Distinct backgrounds at the safe / warning / danger bands.
        let safe = poison_chip_style(2, 10).0;
        let warn = poison_chip_style(6, 10).0;
        let danger = poison_chip_style(9, 10).0;
        assert_ne!(safe, warn, "warning band differs from safe");
        assert_ne!(warn, danger, "danger band differs from warning");
        // The danger band is the reddest (highest red, lowest green).
        let to_lin = |c: bevy::prelude::Color| c.to_srgba();
        assert!(to_lin(danger).red > to_lin(safe).red);
        assert!(to_lin(danger).green < to_lin(warn).green);
        // The bands scale with the threshold: 9 of 15 (2HG) is still only the
        // warning band, not danger.
        assert_eq!(poison_chip_style(9, 15).0, warn);
        assert_eq!(poison_chip_style(14, 15).0, danger);
    }

    #[test]
    fn land_drop_chip_only_shows_off_baseline() {
        // The ordinary one-drop turn (unspent or spent) stays off the HUD.
        assert_eq!(land_drop_chip_body(1, 0), None);
        assert_eq!(land_drop_chip_body(0, 1), None);
        // Locked out with nothing played (Aggressive Mining) and extra drops
        // (Exploration) both earn a chip.
        assert!(land_drop_chip_body(0, 0).is_some_and(|s| s.contains("no land")));
        assert!(land_drop_chip_body(3, 0).is_some_and(|s| s.contains('3')));
    }

    /// A condition chip needs a card that checks the condition. Each payoff
    /// is found by the engine's name for its condition or by its ability
    /// word; the fixture board's cards, which light coven, ferocious and
    /// formidable without caring, check nothing — and Void Winnower is not a
    /// Void card.
    #[test]
    fn a_condition_chip_needs_a_card_that_checks_it() {
        use super::{Condition as C, conditions_checked};
        for (name, condition) in [
            ("Contortionist Troupe", C::Coven),
            ("Cabal Torturer", C::Threshold),
            ("Jagged Poppet", C::Hellbent),
            ("Sabertooth Outrider", C::Formidable),
            ("Frilled Cave-Wurm", C::Descend),
            ("Chorale of the Void", C::Void),
            ("Incisor Glider", C::Corrupted),
        ] {
            assert_eq!(conditions_checked(name), condition.bit(), "{name}");
        }
        for name in ["Tarmogoyf", "Serra Angel", "Birds of Paradise", "Void Winnower", "Forest", "No Such Card"] {
            assert_eq!(conditions_checked(name), 0, "{name}");
        }
    }

    /// Three boards of one, two and three bears: the worst of them is six
    /// damage, and the viewer's own creatures don't count.
    #[test]
    fn the_alarm_is_for_one_attack_not_the_whole_pod() {
        let mut g = crabomination::game::game_with_format(crabomination::format::Format::Commander, 4);
        for seat in 1..4 {
            for _ in 0..seat {
                let bear = g.add_card_to_battlefield(seat, crabomination::catalog::grizzly_bears());
                g.clear_sickness(bear);
            }
        }
        let threatened_at = |seat: usize, life: i32| {
            let mut cv = crabomination::server::view::project(&g, seat);
            cv.players.iter_mut().filter(|p| p.seat == seat).for_each(|p| p.life = life);
            viewer_threatened(&cv)
        };
        assert!(threatened_at(0, 6), "three bears attack together");
        assert!(!threatened_at(0, 7), "the other three have their own turns");
        assert!(!threatened_at(3, 6), "yours don't count: the worst is four");
    }

    #[test]
    fn storm_chip_hidden_until_second_spell() {
        assert!(!storm_chip_visible(0));
        assert!(!storm_chip_visible(1));
        assert!(storm_chip_visible(2));
        assert!(storm_chip_visible(7));
    }

    #[test]
    fn deck_chip_warns_only_when_low() {
        assert!(matches!(deck_chip_kind(3), StatChipKind::DeckLow));
        assert!(matches!(deck_chip_kind(4), StatChipKind::Deck));
    }

    #[test]
    fn commander_name_drops_title_after_comma() {
        assert_eq!(commander_short_name("Atraxa, Praetors' Voice"), "Atraxa");
        assert_eq!(commander_short_name("Krenko, Mob Boss"), "Krenko");
    }

    #[test]
    fn commander_name_truncates_long_single_word() {
        // No comma, longer than the 14-char cap → ellipsised.
        let out = commander_short_name("Gishath Sun of Tyrants Extra");
        assert!(out.ends_with('…'), "expected ellipsis, got {out}");
        assert!(out.chars().count() <= 14, "too long: {out}");
    }

    #[test]
    fn commander_name_short_unchanged() {
        assert_eq!(commander_short_name("Ghave"), "Ghave");
    }

    #[test]
    fn commander_tax_label_hides_until_first_cast() {
        assert_eq!(commander_tax_label("Atraxa, Praetors' Voice", 0), None);
        assert_eq!(
            commander_tax_label("Atraxa, Praetors' Voice", 1).as_deref(),
            Some("\u{2318} Atraxa +2"),
        );
        assert_eq!(
            commander_tax_label("Atraxa, Praetors' Voice", 3).as_deref(),
            Some("\u{2318} Atraxa +6"),
        );
    }

    #[test]
    fn commander_damage_style_escalates_with_amount() {
        // The danger-red tier (18+, one swing from lethal) must differ from
        // the quietly-tracked low tier so the player gets a clear warning.
        let (low_bg, _) = commander_damage_style(3, 21);
        let (mid_bg, _) = commander_damage_style(14, 21);
        let (high_bg, _) = commander_damage_style(20, 21);
        assert_eq!(commander_damage_style(15, 16).0, high_bg, "Brawl");
        assert_ne!(low_bg, mid_bg);
        assert_ne!(mid_bg, high_bg);
        assert_ne!(low_bg, high_bg);
    }
}

#[cfg(test)]
mod win_chip_tests {
    use super::win_chance_label;

    #[test]
    fn the_win_chip_rounds_to_five() {
        assert_eq!(win_chance_label(Some(0.634)).as_deref(), Some("Win ~65 %"));
        assert_eq!(win_chance_label(Some(1.2)).as_deref(), Some("Win ~100 %"));
        assert_eq!(win_chance_label(None), None);
    }
}
