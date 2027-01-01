//! Format rules and deck-construction validation.
//!
//! Each [`Format`] has [`FormatRules`] (deck size, copy limits, starting
//! life, ...). [`validate_deck`] checks a card list against a format.

use crate::fxhash::{HashMap, HashSet};
use serde::{Deserialize, Serialize};

use crate::card::{CardDefinition, CompanionRule, Supertype};
use crate::catalog::sets::all_factories;
use crate::mana::{ColorSet, ManaSymbol};
use crate::printings::{self, Legality, Rarity};

// ── Format enum ───────────────────────────────────────────────────────────────

/// A Magic: The Gathering constructed or limited format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    // ── Constructed ───────────────────────────────────────────────────────────
    /// The most recent sets (roughly the last two years).
    Standard,
    /// Pioneer (Return to Ravnica forward).
    Pioneer,
    /// Modern (Eighth Edition / Mirrodin forward).
    Modern,
    /// Legacy (all sets, with a ban list).
    Legacy,
    /// Vintage (all sets, restricted list instead of bans).
    Vintage,
    /// Pauper (commons only, with a ban list).
    Pauper,
    /// Sixty cards of any kind, four of each.
    Casual,

    // ── Multiplayer / casual ──────────────────────────────────────────────────
    /// Commander / EDH: 100-card singleton, 40 life, one legendary commander.
    Commander,
    /// Brawl: Standard-legal Commander variant, 60 cards.
    Brawl,
    /// Sixty different cards, led by a planeswalker with a spell of its own.
    Oathbreaker,
    /// Commander with commons, led by an uncommon creature.
    PauperCommander,
    /// Commander with what was drafted for it ([`crate::command_draft`]).
    CommanderDraft,
    /// Two-Headed Giant (team format; not enforced here, just tracked).
    TwoHeadedGiant,
    /// CR 904 — Archenemy: one player with a scheme deck faces a team.
    Archenemy,

    // ── Limited ───────────────────────────────────────────────────────────────
    /// Booster draft (40-card minimum deck).
    Draft,
    /// Sealed deck (40-card minimum deck).
    Sealed,

    // ── Custom ────────────────────────────────────────────────────────────────
    /// No deck-construction restrictions applied.
    Freeform,
}

// ── Format rules ──────────────────────────────────────────────────────────────

/// Rules that govern deck construction and game setup for a given format.
#[derive(Debug, Clone)]
pub struct FormatRules {
    /// Minimum number of cards in the main deck.
    pub min_deck_size: u32,
    /// Maximum number of cards in the main deck (`None` = unlimited).
    pub max_deck_size: Option<u32>,
    /// Maximum number of copies of any single non-basic-land card.
    pub max_copies: u32,
    /// Starting life total.
    pub starting_life: i32,
    /// Whether each player may have a sideboard and how large it can be.
    pub sideboard_size: Option<u32>,
    /// Whether the format is singleton (at most 1 copy of each non-basic card).
    pub singleton: bool,
    /// Starting life total in multiplayer (overrides `starting_life` when > 2 players).
    pub multiplayer_starting_life: Option<i32>,
}

impl Format {
    /// What a player calls it.
    pub fn label(self) -> &'static str {
        match self {
            Format::Standard => "Standard",
            Format::Pioneer => "Pioneer",
            Format::Modern => "Modern",
            Format::Legacy => "Legacy",
            Format::Vintage => "Vintage",
            Format::Pauper => "Pauper",
            Format::Casual => "Any Cards",
            Format::Commander => "Commander",
            Format::Brawl => "Brawl",
            Format::Oathbreaker => "Oathbreaker",
            Format::PauperCommander => "Pauper Commander",
            Format::CommanderDraft => "Commander Draft",
            Format::TwoHeadedGiant => "Two-Headed Giant",
            Format::Archenemy => "Archenemy",
            Format::Draft => "Draft",
            Format::Sealed => "Sealed",
            Format::Freeform => "Freeform",
        }
    }

    /// Whether the card named `name` may be played in this format, by the
    /// lists of [`crate::printings`]. Commander goes by its ban list alone:
    /// its players let in what was never printed for play, the catalog's own
    /// cards too, but not Arena's or a playtest card. A format without a list
    /// lets in everything.
    pub fn legality(self, name: &str) -> Legality {
        let paper = !matches!(
            self,
            Format::Casual | Format::Freeform | Format::Draft | Format::Sealed | Format::CommanderDraft
        );
        if paper && (all_factories::is_digital_only(name) || all_factories::is_playtest(name)) {
            return Legality::Out;
        }
        match printings::legality(name, self) {
            None => Legality::Legal,
            Some(Legality::Out) if self == Format::Commander => Legality::Legal,
            Some(how) => how,
        }
    }

    /// Return the rules for this format.
    pub fn rules(self) -> FormatRules {
        match self {
            // Vintage's restricted cards are the deck check's ([`validate_deck`]).
            Format::Standard
            | Format::Pioneer
            | Format::Modern
            | Format::Legacy
            | Format::Vintage
            | Format::Pauper
            | Format::Casual => FormatRules {
                min_deck_size: 60,
                max_deck_size: None,
                max_copies: 4,
                starting_life: 20,
                sideboard_size: Some(15),
                singleton: false,
                multiplayer_starting_life: None,
            },
            Format::Commander => FormatRules {
                min_deck_size: 100,
                max_deck_size: Some(100),
                max_copies: 1,
                starting_life: 40,
                sideboard_size: None,
                singleton: true,
                multiplayer_starting_life: Some(40),
            },
            Format::Brawl => FormatRules {
                min_deck_size: 60,
                max_deck_size: Some(60),
                max_copies: 1,
                starting_life: 25,
                sideboard_size: None,
                singleton: true,
                // CR 903.12c
                multiplayer_starting_life: Some(30),
            },
            Format::Oathbreaker => FormatRules {
                min_deck_size: 60,
                max_deck_size: Some(60),
                max_copies: 1,
                starting_life: 20,
                sideboard_size: None,
                singleton: true,
                multiplayer_starting_life: None,
            },
            Format::PauperCommander => FormatRules {
                min_deck_size: 100,
                max_deck_size: Some(100),
                max_copies: 1,
                starting_life: 30,
                sideboard_size: None,
                singleton: true,
                multiplayer_starting_life: None,
            },
            // As many copies as one has drafted.
            Format::CommanderDraft => FormatRules {
                min_deck_size: 60,
                max_deck_size: None,
                max_copies: u32::MAX,
                starting_life: 40,
                sideboard_size: None,
                singleton: false,
                multiplayer_starting_life: Some(40),
            },
            Format::TwoHeadedGiant => FormatRules {
                min_deck_size: 60,
                max_deck_size: None,
                max_copies: 4,
                // Teams share 30 life in 2HG (sometimes house-ruled to 40).
                starting_life: 30,
                sideboard_size: Some(15),
                singleton: false,
                multiplayer_starting_life: None,
            },
            // CR 904.5 — the archenemy starts at 40, everyone else at 20.
            Format::Archenemy => FormatRules {
                min_deck_size: 60,
                max_deck_size: None,
                max_copies: 4,
                starting_life: 20,
                sideboard_size: Some(15),
                singleton: false,
                multiplayer_starting_life: None,
            },
            Format::Draft | Format::Sealed => FormatRules {
                min_deck_size: 40,
                max_deck_size: None,
                max_copies: u32::MAX,
                starting_life: 20,
                sideboard_size: None,
                singleton: false,
                multiplayer_starting_life: None,
            },
            Format::Freeform => FormatRules {
                min_deck_size: 1,
                max_deck_size: None,
                max_copies: u32::MAX,
                starting_life: 20,
                sideboard_size: None,
                singleton: false,
                multiplayer_starting_life: None,
            },
        }
    }
}

/// The cards a sixty is built from: what tells one 60-card format from
/// another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CardPool {
    Standard,
    Pioneer,
    #[default]
    Modern,
    Legacy,
    Vintage,
    Pauper,
    /// Every card there is.
    Any,
}

impl CardPool {
    /// From the fewest cards to the most, and Pauper's.
    pub const ALL: [CardPool; 7] = [
        CardPool::Standard,
        CardPool::Pioneer,
        CardPool::Modern,
        CardPool::Legacy,
        CardPool::Vintage,
        CardPool::Pauper,
        CardPool::Any,
    ];

    pub fn format(self) -> Format {
        match self {
            CardPool::Standard => Format::Standard,
            CardPool::Pioneer => Format::Pioneer,
            CardPool::Modern => Format::Modern,
            CardPool::Legacy => Format::Legacy,
            CardPool::Vintage => Format::Vintage,
            CardPool::Pauper => Format::Pauper,
            CardPool::Any => Format::Casual,
        }
    }

    pub fn label(self) -> &'static str {
        self.format().label()
    }

    /// What is in it, in a line.
    pub fn about(self) -> &'static str {
        match self {
            CardPool::Standard => "The sets of the last few years",
            CardPool::Pioneer => "Cards from 2012 on",
            CardPool::Modern => "Cards from 2003 on",
            CardPool::Legacy => "Every set, with a ban list",
            CardPool::Vintage => "Every set, the strongest cards one to a deck",
            CardPool::Pauper => "Commons only",
            CardPool::Any => "Any card there is, four of each",
        }
    }

    /// The pool a player means: "pioneer", "any".
    pub fn named(name: &str) -> Option<CardPool> {
        let name = name.trim();
        let same = |pool: &CardPool| pool.label().eq_ignore_ascii_case(name);
        CardPool::ALL.into_iter().find(same).or(name.eq_ignore_ascii_case("any").then_some(CardPool::Any))
    }
}

/// Which game with commanders it is: what tells one from another, in the decks
/// and in play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CommanderKind {
    #[default]
    Commander,
    Brawl,
    Oathbreaker,
    Pauper,
    /// With decks that were drafted for it ([`crate::command_draft`]).
    Draft,
}

impl CommanderKind {
    pub const ALL: [CommanderKind; 5] = [
        CommanderKind::Commander,
        CommanderKind::Brawl,
        CommanderKind::Oathbreaker,
        CommanderKind::Pauper,
        CommanderKind::Draft,
    ];
    /// Those whose players bring a deck.
    pub const BUILT: [CommanderKind; 4] =
        [CommanderKind::Commander, CommanderKind::Brawl, CommanderKind::Oathbreaker, CommanderKind::Pauper];

    pub fn format(self) -> Format {
        match self {
            CommanderKind::Commander => Format::Commander,
            CommanderKind::Brawl => Format::Brawl,
            CommanderKind::Oathbreaker => Format::Oathbreaker,
            CommanderKind::Pauper => Format::PauperCommander,
            CommanderKind::Draft => Format::CommanderDraft,
        }
    }

    pub fn of(format: Format) -> Option<CommanderKind> {
        CommanderKind::ALL.into_iter().find(|kind| kind.format() == format)
    }

    pub fn label(self) -> &'static str {
        self.format().label()
    }

    /// What its decks are and how it plays, in a sentence or two.
    pub fn about(self) -> &'static str {
        match self {
            CommanderKind::Commander => {
                "100 different cards led by a legendary creature. 40 life, and 21 damage from one commander is enough."
            }
            CommanderKind::Brawl => {
                "60 different cards from Standard, led by a legendary creature or planeswalker. 25 life for two, 30 for more."
            }
            CommanderKind::Oathbreaker => {
                "60 different cards, led by a planeswalker with a spell that can be cast again and again. 20 life."
            }
            CommanderKind::Pauper => {
                "99 different commons led by any uncommon creature. 30 life, and 16 damage from one commander is enough."
            }
            CommanderKind::Draft => {
                "Draft the cards, two at a time, from packs of twenty, and build 60 around a legend you picked. 40 life."
            }
        }
    }

    /// How many cards a deck has, with those that lead it.
    pub fn deck_size(self) -> u32 {
        self.format().rules().min_deck_size
    }

    /// The combat damage from one commander that loses the game (CR 903.10a),
    /// where it does.
    pub fn commander_damage(self) -> Option<u32> {
        match self {
            CommanderKind::Commander | CommanderKind::Draft => Some(21),
            CommanderKind::Pauper => Some(16),
            // CR 903.12b
            CommanderKind::Brawl | CommanderKind::Oathbreaker => None,
        }
    }

    /// Whether `card` can lead a deck, by itself or with one it goes with.
    pub fn leads(self, card: &CardDefinition) -> bool {
        if !self.format().legality(card.name).is_allowed() {
            return false;
        }
        match self {
            CommanderKind::Commander | CommanderKind::Draft => {
                is_legal_commander(card) || card.is_legendary() && is_background(card)
            }
            CommanderKind::Brawl => is_legal_commander(card) || card.is_legendary() && card.is_planeswalker(),
            CommanderKind::Oathbreaker => card.is_planeswalker(),
            CommanderKind::Pauper => {
                let uncommon = |known: printings::Printed| known.sets().any(|(_, rarity)| rarity == Rarity::Uncommon);
                card.is_creature() && printings::printed(card.name).is_some_and(uncommon)
            }
        }
    }

    /// Whether these two can lead a deck together: by what they say, and in a draft any
    /// two of one color each, so that nobody is stuck with a single color.
    pub fn may_pair(self, a: &CardDefinition, b: &CardDefinition) -> bool {
        let plain = |card: &CardDefinition| is_legal_commander(card) && color_identity(card).len() <= 1;
        commanders_may_pair(a, b) || self == CommanderKind::Draft && a.name != b.name && plain(a) && plain(b)
    }

    /// Whether `card` can be the spell beside the one that leads the deck.
    pub fn is_signature(self, card: &CardDefinition) -> bool {
        self == CommanderKind::Oathbreaker && (card.is_instant() || card.is_sorcery())
    }

    /// Whether `card` can be one of the rest of a deck, by the lists.
    pub fn allows(self, name: &str) -> bool {
        match self.format().legality(name) {
            Legality::Legal => true,
            Legality::Restricted => self != CommanderKind::Pauper,
            Legality::Banned | Legality::Out => false,
        }
    }
}

// ── Deck validation ───────────────────────────────────────────────────────────

/// The ways a deck can be invalid for a given format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckError {
    /// The deck has fewer cards than the format minimum.
    TooFewCards { found: u32, minimum: u32 },
    /// The deck has more cards than the format maximum.
    TooManyCards { found: u32, maximum: u32 },
    /// A non-basic-land card appears more times than allowed.
    TooManyCopies { card_name: &'static str, found: u32, maximum: u32 },
    /// The card is on the format's ban list.
    BannedCard { card_name: &'static str },
    /// The card isn't among the format's.
    NotInFormat { card_name: &'static str, format: Format },
    /// The card is restricted (Vintage) and appears more than once.
    RestrictedCard { card_name: &'static str, found: u32 },
    /// A card violates the chosen companion's deck-construction restriction
    /// (CR 702.139c). `card_name` is the first offending card.
    CompanionRestriction { companion: &'static str, card_name: &'static str },
    /// CR 100.4a — the sideboard is over the format's limit.
    SideboardTooLarge { found: u32, maximum: u32 },
    /// CR 100.4 — the format doesn't use sideboards at all.
    SideboardNotAllowed { found: u32 },
    /// CR 407.3 — an ante-only card in a deck that isn't playing for ante.
    AnteCardOutsideAnteGame { card_name: &'static str },
    /// One of Arena's own cards in a paper format.
    DigitalOnlyCard { card_name: &'static str },
    /// A playtest or un-set card, legal in no format.
    PlaytestCard { card_name: &'static str },
    /// A face only specializing reaches (`CardDefinition::specialized`).
    SpecializedFace { card_name: &'static str },
    /// Sovereign's Realm — "your starting deck can't have basic land cards".
    BasicLandsForbidden { card_name: &'static str },
}

impl std::fmt::Display for DeckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeckError::TooFewCards { found, minimum } => {
                write!(f, "Deck has {found} cards but needs at least {minimum}")
            }
            DeckError::TooManyCards { found, maximum } => {
                write!(f, "Deck has {found} cards but the maximum is {maximum}")
            }
            DeckError::TooManyCopies { card_name, found, maximum } => {
                write!(f, "{card_name}: {found} copies, maximum is {maximum}")
            }
            DeckError::SpecializedFace { card_name } => {
                write!(f, "{card_name} is a face, not a card to put in a deck")
            }
            DeckError::DigitalOnlyCard { card_name } => {
                write!(f, "{card_name} exists only on MTG Arena")
            }
            DeckError::PlaytestCard { card_name } => {
                write!(f, "{card_name} is a playtest or un-set card, legal in no format")
            }
            DeckError::BannedCard { card_name } => {
                write!(f, "{card_name} is banned in this format")
            }
            DeckError::NotInFormat { card_name, format } => {
                write!(f, "{card_name} isn't legal in {}", format.label())
            }
            DeckError::RestrictedCard { card_name, found } => {
                write!(f, "{card_name} is restricted ({found} copies, maximum is 1)")
            }
            DeckError::CompanionRestriction { companion, card_name } => {
                write!(f, "{card_name} violates {companion}'s companion restriction")
            }
            DeckError::SideboardTooLarge { found, maximum } => {
                write!(f, "Sideboard has {found} cards but the maximum is {maximum}")
            }
            DeckError::SideboardNotAllowed { found } => {
                write!(f, "This format has no sideboard, but {found} cards were listed")
            }
            DeckError::AnteCardOutsideAnteGame { card_name } => {
                write!(f, "{card_name} may only be played in a game played for ante")
            }
            DeckError::BasicLandsForbidden { card_name } => {
                write!(f, "{card_name}: your starting deck can't have basic land cards")
            }
        }
    }
}

impl std::error::Error for DeckError {}

/// A complete deck list, for the loader and formats that separate main deck
/// from sideboard / command zone. `commanders` is plural for Partner /
/// Background (zero to two); other formats leave it empty.
#[derive(Debug, Clone, Default)]
pub struct Deck {
    pub main: Vec<CardDefinition>,
    pub commanders: Vec<CardDefinition>,
    pub sideboard: Vec<CardDefinition>,
}

/// Basic land names that are exempt from the copies-per-deck limit.
const BASIC_LANDS: &[&str] = &["Plains", "Island", "Swamp", "Mountain", "Forest",
                                "Wastes", "Snow-Covered Plains", "Snow-Covered Island",
                                "Snow-Covered Swamp", "Snow-Covered Mountain", "Snow-Covered Forest"];

/// CR 100.2a / 903.5b — the most copies of `def` a deck may hold: the
/// format's limit unless the card says otherwise (`u32::MAX` for "any
/// number").
fn copy_limit(def: &CardDefinition, format_max: u32) -> u32 {
    def.static_abilities
        .iter()
        .find_map(|sa| match sa.effect {
            crate::effect::StaticEffect::DeckMayHaveCopies(n) => Some(n.unwrap_or(u32::MAX)),
            _ => None,
        })
        .unwrap_or(format_max)
}

fn is_basic_land(def: &CardDefinition) -> bool {
    // Prefer the supertype check; fall back to the name list for legacy definitions.
    if def.supertypes.contains(&Supertype::Basic) && def.is_land() {
        return true;
    }
    def.is_land() && BASIC_LANDS.contains(&def.name)
}

/// Validate a deck against the given format's construction rules.
///
/// Returns `Ok(())` if the deck is legal or a list of errors otherwise.
pub fn validate_deck(deck: &[CardDefinition], format: Format) -> Result<(), Vec<DeckError>> {
    let refs: Vec<&CardDefinition> = deck.iter().collect();
    validate_deck_refs(&refs, format)
}

/// [`validate_deck`] over borrowed cards, so a caller can validate a deck it
/// holds in two pieces without cloning it. CR 903.5a's "100 cards including
/// its commander" is exactly that caller.
pub fn validate_deck_refs(deck: &[&CardDefinition], format: Format) -> Result<(), Vec<DeckError>> {
    let mut errors = construction_errors(deck, format);
    errors.extend(legality_errors(deck.iter().copied(), format));
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Which of `cards` the format doesn't have or allows fewer of, in their order
/// and each named once. A basic land counts too: Standard has no snow-covered
/// ones.
fn legality_errors<'a>(cards: impl Iterator<Item = &'a CardDefinition> + Clone, format: Format) -> Vec<DeckError> {
    let mut copies: HashMap<&'static str, u32> = HashMap::default();
    for card in cards.clone() {
        *copies.entry(card.name).or_default() += 1;
    }
    let mut seen = HashSet::default();
    let of_card = |card_name: &'static str| match format.legality(card_name) {
        Legality::Banned => Some(DeckError::BannedCard { card_name }),
        Legality::Out if all_factories::is_digital_only(card_name) => Some(DeckError::DigitalOnlyCard { card_name }),
        Legality::Out if all_factories::is_playtest(card_name) => Some(DeckError::PlaytestCard { card_name }),
        Legality::Out => Some(DeckError::NotInFormat { card_name, format }),
        Legality::Restricted => {
            let found = copies[card_name];
            (found > 1).then_some(DeckError::RestrictedCard { card_name, found })
        }
        Legality::Legal => None,
    };
    cards.filter(|card| seen.insert(card.name)).filter_map(|card| of_card(card.name)).collect()
}

/// What is wrong with the size of the deck and the copies in it.
fn construction_errors(deck: &[&CardDefinition], format: Format) -> Vec<DeckError> {
    let rules = format.rules();
    let mut errors = Vec::new();

    let count = deck.len() as u32;

    if count < rules.min_deck_size {
        errors.push(DeckError::TooFewCards { found: count, minimum: rules.min_deck_size });
    }
    if let Some(max) = rules.max_deck_size
        && count > max {
            errors.push(DeckError::TooManyCards { found: count, maximum: max });
        }

    for card in deck.iter().filter(|c| c.specialized) {
        errors.push(DeckError::SpecializedFace { card_name: card.name });
    }
    // CR 407.3 — "Remove this card from your deck before playing if you're not
    // playing for ante." No format here is an ante game.
    for card in deck.iter().filter(|c| c.ante_only) {
        errors.push(DeckError::AnteCardOutsideAnteGame { card_name: card.name });
    }

    // Count copies of each non-basic card.
    let mut copy_counts: HashMap<&'static str, (u32, u32)> = HashMap::default();
    for card in deck {
        if !is_basic_land(card) {
            copy_counts.entry(card.name).or_insert((0, copy_limit(card, rules.max_copies))).0 += 1;
        }
    }

    for (name, (count, max)) in &copy_counts {
        if count > max {
            errors.push(DeckError::TooManyCopies {
                card_name: name,
                found: *count,
                maximum: *max,
            });
        }
    }

    errors
}

/// Total "your minimum deck size is reduced by N" across a deck's cards
/// (Advantageous Proclamation lives in the sideboard / command zone).
pub fn min_deck_size_reduction(deck: &Deck) -> u32 {
    deck.main
        .iter()
        .chain(deck.sideboard.iter())
        .flat_map(|c| c.static_abilities.iter())
        .filter_map(|sa| match sa.effect {
            crate::effect::StaticEffect::ReduceMinimumDeckSize(n) => Some(n),
            _ => None,
        })
        .sum()
}

/// CR 100.2a / 100.4a — validate a whole decklist: the main deck against
/// [`validate_deck`], the sideboard against the format's size limit, and the
/// copy limit and the format's lists against **main + sideboard combined**
/// (the printed rule counts both). Basic lands may be there any number of
/// times.
pub fn validate_full_deck(deck: &Deck, format: Format) -> Result<(), Vec<DeckError>> {
    let rules = format.rules();
    let mut errors = construction_errors(&deck.main.iter().collect::<Vec<_>>(), format);
    errors.extend(legality_errors(deck.main.iter().chain(&deck.sideboard), format));
    // CR 100.2 — Advantageous Proclamation and friends shrink the minimum.
    // The reduction lives on cards outside the deck proper, so it can only be
    // applied after `validate_deck` has counted.
    let reduction = min_deck_size_reduction(deck);
    if reduction > 0 {
        let floor = rules.min_deck_size.saturating_sub(reduction);
        errors.retain(|e| !matches!(e, DeckError::TooFewCards { found, .. } if *found >= floor));
    }

    // Sovereign's Realm — a command-zone conspiracy can forbid basics outright.
    if deck.sideboard.iter().flat_map(|c| c.static_abilities.iter()).any(|sa| {
        matches!(sa.effect, crate::effect::StaticEffect::StartingDeckCantHaveBasicLands)
    }) {
        for card in deck.main.iter().filter(|c| is_basic_land(c)) {
            errors.push(DeckError::BasicLandsForbidden { card_name: card.name });
        }
    }

    let side = deck.sideboard.len() as u32;
    match rules.sideboard_size {
        None if side > 0 => errors.push(DeckError::SideboardNotAllowed { found: side }),
        Some(max) if side > max => {
            errors.push(DeckError::SideboardTooLarge { found: side, maximum: max })
        }
        _ => {}
    }

    // CR 100.2a — the four-of limit counts the sideboard too. `validate_deck`
    // already flagged main-only overruns, so only report names the combined
    // count pushes over that the main deck alone did not.
    let mut main_counts: HashMap<&'static str, u32> = HashMap::default();
    let mut total_counts: HashMap<&'static str, (u32, u32)> = HashMap::default();
    for card in deck.main.iter().chain(deck.sideboard.iter()) {
        if is_basic_land(card) {
            continue;
        }
        total_counts.entry(card.name).or_insert((0, copy_limit(card, rules.max_copies))).0 += 1;
    }
    for card in &deck.main {
        if !is_basic_land(card) {
            *main_counts.entry(card.name).or_insert(0) += 1;
        }
    }
    for (name, (total, max)) in &total_counts {
        let main = main_counts.get(name).copied().unwrap_or(0);
        if total > max && main <= *max {
            errors.push(DeckError::TooManyCopies {
                card_name: name,
                found: *total,
                maximum: *max,
            });
        }
    }

    // CR 407.3 — "from your deck" is the sideboard's too (CR 100.4a). A
    // companion there is only a card like any other until its owner chooses it
    // (CR 702.139a), so its restriction isn't the deck's: see
    // [`companion_restriction_met`] for one that is chosen.
    for card in &deck.sideboard {
        if card.specialized {
            errors.push(DeckError::SpecializedFace { card_name: card.name });
        }
        if card.ante_only {
            errors.push(DeckError::AnteCardOutsideAnteGame { card_name: card.name });
        }
    }

    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

// ── Companion deck restriction (CR 702.139c) ──────────────────────────────

/// Does a single card satisfy a companion's per-card restriction? Returns
/// `false` for the *offending* card so the caller can name it. Lands are
/// exempt from the mana-value clauses (which speak of "each card" but the
/// printed restrictions only ever constrain nonland / permanent cards).
fn card_meets_companion(rule: &CompanionRule, c: &CardDefinition) -> bool {
    let mv = c.cost.cmc();
    match rule {
        CompanionRule::PermanentsManaValueAtMost(n) => !c.is_permanent() || mv <= *n,
        CompanionRule::NonlandManaValueAtLeast(n) => c.is_land() || mv >= *n,
        CompanionRule::NonlandEvenManaValue => c.is_land() || mv.is_multiple_of(2),
        CompanionRule::NonlandOddManaValue => c.is_land() || !mv.is_multiple_of(2),
        CompanionRule::NoDuplicateManaSymbols => !cost_has_duplicate_symbol(c),
        CompanionRule::Singleton => true, // handled deck-wide below
        CompanionRule::CreatureTypesAmong(types) => {
            !c.is_creature()
                || c.subtypes.creature_types.iter().any(|t| types.contains(t))
                // Changelings are every creature type (CR 702.73a).
                || c.keywords.contains(&crate::card::Keyword::Changeling)
        }
        CompanionRule::NonlandShareACardType => true, // handled deck-wide below
        CompanionRule::DeckSizeAtLeastOverMinimum(_) => true, // deck-wide
        CompanionRule::PermanentsHaveActivatedAbility => {
            !c.is_permanent() || !c.activated_abilities.is_empty()
        }
    }
}

/// True if any single mana symbol appears two or more times in the cost
/// (Jegantha). Hybrid/Phyrexian pips count by their printed symbol.
fn cost_has_duplicate_symbol(c: &CardDefinition) -> bool {
    use crate::fxhash::HashMap;
    let mut seen: HashMap<String, u32> = HashMap::default();
    for s in &c.cost.symbols {
        // Generic/colorless/X amounts are a single symbol regardless of size.
        let key = match s {
            ManaSymbol::Colored(col) => format!("{col:?}"),
            ManaSymbol::Hybrid(a, b) => format!("H{a:?}{b:?}"),
            ManaSymbol::MonoHybrid(n, col) => format!("M{n}{col:?}"),
            ManaSymbol::ColorlessHybrid(col) => format!("CH{col:?}"),
            ManaSymbol::Phyrexian(col) => format!("P{col:?}"),
            ManaSymbol::PhyrexianHybrid(a, b) => format!("PH{a:?}{b:?}"),
            ManaSymbol::Generic(_) => "generic".into(),
            ManaSymbol::Colorless(_) => "colorless".into(),
            ManaSymbol::Snow => "snow".into(),
            ManaSymbol::X => "x".into(),
        };
        let e = seen.entry(key).or_insert(0);
        *e += 1;
        if *e >= 2 {
            return true;
        }
    }
    false
}

/// CR 702.139c — validate a deck (main + any lands) against the companion's
/// deck-construction restriction. `min_deck_size` feeds Yorion's "≥N over the
/// minimum" clause. Returns the first offending card, if any.
pub fn companion_restriction_met(
    companion: &CardDefinition,
    deck: &[CardDefinition],
    min_deck_size: u32,
) -> Result<(), DeckError> {
    let Some(rule) = &companion.companion else { return Ok(()) };

    // Deck-wide clauses first.
    match rule {
        CompanionRule::DeckSizeAtLeastOverMinimum(extra)
            if (deck.len() as u32) < min_deck_size + extra => {
                return Err(DeckError::CompanionRestriction {
                    companion: companion.name,
                    card_name: "deck size",
                });
            }
        CompanionRule::Singleton => {
            let mut seen: crate::fxhash::HashMap<&str, u32> = crate::fxhash::HashMap::default();
            for c in deck {
                if is_basic_land(c) {
                    continue;
                }
                let e = seen.entry(c.name).or_insert(0);
                *e += 1;
                if *e > 1 {
                    return Err(DeckError::CompanionRestriction {
                        companion: companion.name,
                        card_name: c.name,
                    });
                }
            }
        }
        CompanionRule::NonlandShareACardType => {
            // Umori: there must exist a card type held by every nonland card.
            use crate::card::CardType;
            let candidates = [
                CardType::Creature, CardType::Artifact, CardType::Enchantment,
                CardType::Instant, CardType::Sorcery, CardType::Planeswalker,
            ];
            let nonland: Vec<&CardDefinition> = deck.iter().filter(|c| !c.is_land()).collect();
            let shared = candidates
                .iter()
                .any(|t| nonland.iter().all(|c| c.card_types.contains(t)));
            if !shared && let Some(c) = nonland.last() {
                return Err(DeckError::CompanionRestriction {
                    companion: companion.name,
                    card_name: c.name,
                });
            }
        }
        _ => {}
    }

    // Per-card clauses.
    for c in deck {
        if !card_meets_companion(rule, c) {
            return Err(DeckError::CompanionRestriction {
                companion: companion.name,
                card_name: c.name,
            });
        }
    }
    Ok(())
}

// ── Commander color identity (CR 903.4) ───────────────────────────────────

/// CR 903.4 — a card's color identity. Re-exported from
/// [`crate::color_identity`], which walks the whole serialized definition:
/// rules-text mana symbols (every dual land, every Mox), color indicators
/// and both faces all count, not just the mana cost.
pub use crate::color_identity::color_identity;

/// Errors specific to Commander deck validation (on top of the
/// generic [`DeckError`] checks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommanderDeckError {
    /// No commander was supplied (Commander requires at least one).
    MissingCommander,
    /// More than two commanders were supplied (Partner / Background
    /// caps at two — anything beyond is illegal).
    TooManyCommanders { found: u32 },
    /// CR 903.3 / 903.3a — the card is none of the kinds a commander may be
    /// (see [`is_legal_commander`]), nor the Background half of a CR 702.124k
    /// pair.
    IllegalCommander { card_name: &'static str },
    /// The card can't lead a deck of a kind with rules of its own for that.
    CantLead { card_name: &'static str, kind: CommanderKind },
    /// An Oathbreaker deck has a planeswalker and one spell beside its 58.
    NoSignatureSpell,
    /// Two commanders that may not lead a deck together (CR 702.124): neither
    /// both Partner, nor partners with each other, nor a
    /// Choose-a-Background commander with a Background.
    NotPartners { first: &'static str, second: &'static str },
    /// A main-deck card's color identity is not a subset of the
    /// commander's combined color identity.
    OffColorIdentity {
        card_name: &'static str,
        card_identity: ColorSet,
        commander_identity: ColorSet,
    },
}

impl std::fmt::Display for CommanderDeckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommanderDeckError::MissingCommander => write!(f, "Commander deck requires a commander"),
            CommanderDeckError::TooManyCommanders { found } => {
                write!(f, "Too many commanders ({found}); maximum is 2 (Partner / Background)")
            }
            CommanderDeckError::IllegalCommander { card_name } => write!(
                f,
                "{card_name} is not a legendary creature, Vehicle or Spacecraft with a \
                 power/toughness box, and does not say it can be your commander (CR 903.3)",
            ),
            CommanderDeckError::CantLead { card_name, kind } => {
                let who = match kind {
                    CommanderKind::Oathbreaker => "a planeswalker",
                    CommanderKind::Pauper => "a creature printed at uncommon",
                    _ => "a legendary creature or planeswalker",
                };
                write!(f, "{card_name} can't lead a deck in {}: that takes {who}", kind.label())
            }
            CommanderDeckError::NoSignatureSpell => {
                write!(f, "An Oathbreaker deck is led by a planeswalker and one instant or sorcery")
            }
            CommanderDeckError::NotPartners { first, second } => {
                write!(f, "{first} and {second} can't be commanders together (no Partner / Background pairing)")
            }
            CommanderDeckError::OffColorIdentity {
                card_name,
                card_identity,
                commander_identity,
            } => write!(
                f,
                "{card_name} (identity {card_identity}) is outside the commander's identity ({commander_identity})",
            ),
        }
    }
}

impl std::error::Error for CommanderDeckError {}

/// The first `shown` errors joined with "; ", plus how many were left out —
/// a one-line status can't hold a deck's fifteen off-colour cards, but it can
/// say there are fifteen.
pub fn error_summary<E: std::fmt::Display>(errs: &[E], shown: usize) -> String {
    let mut line = errs.iter().take(shown).map(ToString::to_string).collect::<Vec<_>>().join("; ");
    if errs.len() > shown {
        line.push_str(&format!(" (+{} more)", errs.len() - shown));
    }
    line
}

/// CR 702.124 — may `a` and `b` be a deck's two commanders? Plain Partner on
/// both (702.124a), "partner with" naming each other (702.124c), a
/// partner—[text] label shared (702.124i), a Choose-a-Background commander with
/// a Background (702.124k), or a Doctor's companion with a Doctor (702.124m).
pub fn commanders_may_pair(a: &CardDefinition, b: &CardDefinition) -> bool {
    use crate::card::{Keyword, KeywordSlice};
    let partners_with = |x: &CardDefinition, y: &CardDefinition| {
        x.keywords.iter().any(|k| matches!(k, Keyword::PartnerWith(n) if n == y.name))
    };
    // CR 702.124i — "partner—[text]" pairs on label equality, and only with
    // the same label: "Friends forever" does not pair with "Survivors".
    let label = |x: &CardDefinition| {
        x.keywords.iter().find_map(|k| match k {
            Keyword::PartnerLabel(t) => Some(t.clone()),
            _ => None,
        })
    };
    (a.keywords.has_kw(&Keyword::Partner) && b.keywords.has_kw(&Keyword::Partner))
        || (partners_with(a, b) && partners_with(b, a))
        || label(a).is_some_and(|x| label(b).is_some_and(|y| x == y))
        || is_background_pair(a, b)
        || is_background_pair(b, a)
        || is_doctor_pair(a, b)
        || is_doctor_pair(b, a)
}

/// CR 702.124m — `companion` has Doctor's companion and `doctor` is "a
/// legendary Time Lord Doctor creature card that has no other creature
/// types". That clause is the rule's teeth (Romana II, a Time Lord Scientist,
/// fails); the printed card is read, as deck construction sees it.
fn is_doctor_pair(companion: &CardDefinition, doctor: &CardDefinition) -> bool {
    use crate::card::{CreatureType, Keyword, KeywordSlice};
    companion.is_legendary()
        && companion.is_creature()
        && companion.keywords.has_kw(&Keyword::DoctorsCompanion)
        && doctor.is_legendary()
        && doctor.is_creature()
        && {
            let t = &doctor.subtypes.creature_types;
            t.len() == 2
                && t.contains(&CreatureType::TimeLord)
                && t.contains(&CreatureType::Doctor)
        }
}

/// `commander` has Choose a Background and `other` is a legendary Background.
fn is_background_pair(commander: &CardDefinition, other: &CardDefinition) -> bool {
    use crate::card::{Keyword, KeywordSlice};
    commander.is_creature()
        && commander.keywords.has_kw(&Keyword::ChooseABackground)
        && other.is_legendary()
        && is_background(other)
}

fn is_background(def: &CardDefinition) -> bool {
    def.is_enchantment()
        && def
            .subtypes
            .enchantment_subtypes
            .contains(&crate::card::EnchantmentSubtype::Background)
}

/// CR 903.3 — may `def` be a commander on its own? Legendary and either a
/// creature card (incl. creature only off the battlefield, CR 604.3), a
/// Vehicle (Shorikai), or a Spacecraft with a power/toughness box (The
/// Seriema); or it prints "can be your commander" (CR 903.3a, 113.6n),
/// legendary or not (Lava, Axe). A
/// CR 702.124k Background is legal only with its partner, which
/// `validate_commander_deck` checks, not this.
pub fn is_legal_commander(def: &CardDefinition) -> bool {
    def.can_be_commander
        || def.is_legendary()
            && (def.is_creature()
                // CR 604.3 — a card that is a creature while it isn't on the
                // battlefield (Grist, the Hunger Tide) is a creature card in
                // the command zone, where CR 903.3 judges it.
                || def.creature_off_battlefield
                || def.is_vehicle()
                || is_spacecraft_with_pt(def))
}

/// CR 903.3(c)'s qualifier — a Spacecraft "with one or more power/toughness
/// boxes". A station card's printed box is its band's `pt` (CR 722.2b), so The
/// Seriema (5/5 at its 7+ band) qualifies and The Eternity Elevator, whose only
/// band adds a mana ability, does not.
fn is_spacecraft_with_pt(def: &CardDefinition) -> bool {
    def.subtypes.artifact_subtypes.contains(&crate::card::ArtifactSubtype::Spacecraft)
        && def.station.iter().any(|b| b.pt.is_some())
}

/// CR 903.4b — whether a commander chooses a color before the game begins.
pub fn chooses_color(def: &CardDefinition) -> bool {
    def.static_abilities
        .iter()
        .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::CommanderChoosesColorBeforeGame))
}

/// CR 903.4b — a commander that "chooses its color before the game begins"
/// (Clara Oswald) takes it at deck construction, joining the identity: the
/// one colour the 99 need beyond the other commanders'. `None` when nobody
/// chooses, or the 99 need zero or several colours.
pub fn chosen_commander_color<'a>(
    commanders: &[&CardDefinition],
    main: impl IntoIterator<Item = &'a CardDefinition>,
) -> Option<crate::mana::Color> {
    if !commanders.iter().any(|c| chooses_color(c)) {
        return None;
    }
    let base = commanders.iter().fold(ColorSet::empty(), |acc, c| acc.union(color_identity(c)));
    let need = main.into_iter().fold(ColorSet::empty(), |acc, c| acc.union(color_identity(c)));
    let mut extra = crate::mana::Color::ALL.into_iter().filter(|c| need.contains(*c) && !base.contains(*c));
    match (extra.next(), extra.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

/// Does `cmd` print a Rulebreaker static matching `want`?
fn rulebreaker(cmd: &CardDefinition, want: impl Fn(&crate::effect::StaticEffect) -> bool) -> bool {
    cmd.static_abilities.iter().any(|sa| want(&sa.effect))
}

/// Is `card` one of the cards a Rulebreaker allowance names?
fn rulebreaker_allows(cards: &crate::effect::RulebreakerCards, card: &CardDefinition) -> bool {
    use crate::effect::RulebreakerCards as RC;
    let creature = card.card_types.contains(&crate::card::CardType::Creature);
    match cards {
        RC::CreaturesWithManaValueAtLeast(n) => creature && card.cost.cmc() >= *n,
        RC::OfCreatureType(t) => {
            card.subtypes.creature_types.contains(t) || card.keywords.contains(&crate::card::Keyword::Changeling)
        }
        RC::ArtifactCreaturesAndEquipment => {
            (creature && card.card_types.contains(&crate::card::CardType::Artifact))
                || card.subtypes.artifact_subtypes.contains(&crate::card::ArtifactSubtype::Equipment)
        }
        RC::Auras => card.is_aura(),
        RC::Lands => card.is_land(),
        RC::CreaturesWithPowerAtLeast(n) => creature && card.power >= *n,
        RC::InstantsAndSorceries => {
            [crate::card::CardType::Instant, crate::card::CardType::Sorcery].iter().any(|t| card.card_types.contains(t))
        }
        RC::LegendaryPermanents => card.supertypes.contains(&crate::card::Supertype::Legendary) && card.is_permanent(),
    }
}

/// Validate a Commander deck: [`validate_deck`]'s generic checks, then one or
/// two commanders (a pair must be able to partner), each accepted by
/// [`is_legal_commander`] (CR 903.3), and every card's colour identity within
/// the commanders' combined identity. Errors from both layers are returned
/// together (generic ones wrapped).
pub fn validate_commander_deck(
    deck: &Deck,
) -> Result<(), (Vec<DeckError>, Vec<CommanderDeckError>)> {
    validate_command_deck(deck, CommanderKind::Commander)
}

/// [`validate_commander_deck`] by the rules of `kind`.
pub fn validate_command_deck(
    deck: &Deck,
    kind: CommanderKind,
) -> Result<(), (Vec<DeckError>, Vec<CommanderDeckError>)> {
    // CR 903.5a — "A Commander deck must contain exactly 100 cards, including
    // its commander", and 903.5b's singleton rule counts the commander too
    // (a second copy of it in the 99 is illegal). Validating `main` alone
    // rejected every legal 99 + 1 list as `TooFewCards { 99, 100 }`.
    let mut generic = Vec::new();
    let all: Vec<&CardDefinition> = deck.commanders.iter().chain(deck.main.iter()).collect();
    if let Err(es) = validate_deck_refs(&all, kind.format()) {
        generic = es;
    }
    // A creature that may lead a Pauper deck needn't be a common.
    for card in deck.main.iter().filter(|card| !is_basic_land(card)) {
        let card_name = card.name;
        if kind.format().legality(card_name) == Legality::Restricted && !kind.allows(card_name) {
            generic.push(DeckError::NotInFormat { card_name, format: kind.format() });
        }
    }
    // Rulebreaker — "a deck with this commander has no maximum deck size"
    // (Whtz): CR 903.5a's 100 is only a floor.
    if deck.commanders.iter().any(|c| rulebreaker(c, |e| matches!(e, crate::effect::StaticEffect::RulebreakerNoMaxDeckSize))) {
        generic.retain(|e| !matches!(e, DeckError::TooManyCards { .. }));
    }
    // CR 903.5f — "Commander games do not use sideboards." `validate_deck_refs`
    // takes a flat card list, which is what lets CR 903.5a count the commander
    // with the 99; the price is that it never sees this deck's sideboard, so
    // the rule is checked here instead of falling out of `FormatRules`. The rest of
    // what was drafted is allowed to be there, as in any limited deck (CR 100.4b).
    if !deck.sideboard.is_empty() && kind != CommanderKind::Draft {
        generic.push(DeckError::SideboardNotAllowed { found: deck.sideboard.len() as u32 });
    }

    let mut cmd_errors = Vec::new();
    if deck.commanders.is_empty() {
        cmd_errors.push(CommanderDeckError::MissingCommander);
    } else if deck.commanders.len() > 2 {
        cmd_errors.push(CommanderDeckError::TooManyCommanders {
            found: deck.commanders.len() as u32,
        });
    }

    // CR 903.3 / 903.3a — each commander must be one of the card kinds
    // `is_legal_commander` lists, except the Background half of a
    // Choose-a-Background pair (CR 702.124k), which is a legendary enchantment
    // and legal only alongside its partner.
    let signature = kind == CommanderKind::Oathbreaker;
    let background_pair = match deck.commanders.as_slice() {
        [a, b] => is_background_pair(a, b) || is_background_pair(b, a),
        _ => false,
    };
    for cmd in &deck.commanders {
        let as_background = background_pair && is_background(cmd) && cmd.is_legendary();
        let card_name = cmd.name;
        match kind {
            CommanderKind::Commander | CommanderKind::Draft if !(is_legal_commander(cmd) || as_background) => {
                cmd_errors.push(CommanderDeckError::IllegalCommander { card_name });
            }
            // The spell has a rule of its own, below.
            CommanderKind::Oathbreaker if kind.is_signature(cmd) => {}
            CommanderKind::Brawl | CommanderKind::Oathbreaker | CommanderKind::Pauper
                if !kind.leads(cmd) && !as_background =>
            {
                cmd_errors.push(CommanderDeckError::CantLead { card_name, kind });
            }
            _ => {}
        }
    }
    let spells = deck.commanders.iter().filter(|cmd| kind.is_signature(cmd)).count();
    if signature && !(deck.commanders.is_empty() || spells == 1 && deck.commanders.len() == 2) {
        cmd_errors.push(CommanderDeckError::NoSignatureSpell);
    }

    // CR 702.124 — a second commander needs a pairing ability.
    if let [a, b] = deck.commanders.as_slice()
        && !signature
        && !kind.may_pair(a, b)
    {
        cmd_errors.push(CommanderDeckError::NotPartners { first: a.name, second: b.name });
    }

    // Combined color identity is the union of every commander's, plus a
    // color chosen before the game (CR 903.4b).
    let mut combined = ColorSet::empty();
    for cmd in deck.commanders.iter().filter(|cmd| !kind.is_signature(cmd)) {
        combined = combined.union(color_identity(cmd));
    }
    let cmd_refs: Vec<&CardDefinition> = deck.commanders.iter().collect();
    if let Some(c) = chosen_commander_color(&cmd_refs, deck.main.iter()) {
        combined.insert(c);
    }

    // Every main-deck card must fit inside the commander identity, but for
    // what a Rulebreaker commander lets in whatever its colors.
    let allowances: Vec<&crate::effect::RulebreakerCards> = deck
        .commanders
        .iter()
        .flat_map(|c| c.static_abilities.iter())
        .filter_map(|sa| match &sa.effect {
            crate::effect::StaticEffect::RulebreakerAnyColorIdentity { cards } => Some(cards),
            _ => None,
        })
        .collect();
    // Tolabow's Rulebreaker: instants and sorceries may reach one chosen color
    // past the identity — the one most of them need — and basics come along.
    let spells_extra = deck
        .commanders
        .iter()
        .any(|c| rulebreaker(c, |e| matches!(e, crate::effect::StaticEffect::RulebreakerSpellsOneExtraColor)));
    let is_spell = |c: &CardDefinition| {
        c.card_types.iter().any(|t| matches!(t, crate::card::CardType::Instant | crate::card::CardType::Sorcery))
    };
    let mut widened = combined;
    if spells_extra {
        let mut need = [0u32; 5];
        for card in deck.main.iter().filter(|c| is_spell(c)) {
            let id = color_identity(card);
            for (k, c) in crate::mana::Color::ALL.iter().enumerate() {
                if id.contains(c) && !combined.contains(c) {
                    need[k] += 1;
                }
            }
        }
        if let Some(k) = (0..5).filter(|&k| need[k] > 0).max_by_key(|&k| (need[k], std::cmp::Reverse(k))) {
            widened.insert(crate::mana::Color::ALL[k]);
        }
    }
    // CR 903.12d — with a colorless commander, basic lands of one type may be
    // there all the same.
    let mut any_basic = (kind == CommanderKind::Brawl && combined.is_empty())
        .then(|| deck.main.iter().find(|card| is_basic_land(card)).map(color_identity))
        .flatten();
    if let Some(of_first) = any_basic
        && deck.main.iter().any(|card| is_basic_land(card) && color_identity(card) != of_first)
    {
        any_basic = None;
    }
    let spells = deck.commanders.iter().filter(|cmd| kind.is_signature(cmd));
    for card in deck.main.iter().chain(spells) {
        let id = color_identity(card);
        if any_basic.is_some() && is_basic_land(card) {
            continue;
        }
        let excepted = ((!allowances.is_empty() || spells_extra) && is_basic_land(card))
            || allowances.iter().any(|a| rulebreaker_allows(a, card))
            || (spells_extra && is_spell(card) && id.is_subset_of(widened));
        if !id.is_subset_of(combined) && !excepted {
            cmd_errors.push(CommanderDeckError::OffColorIdentity {
                card_name: card.name,
                card_identity: id,
                commander_identity: combined,
            });
        }
    }

    if generic.is_empty() && cmd_errors.is_empty() {
        Ok(())
    } else {
        Err((generic, cmd_errors))
    }
}

