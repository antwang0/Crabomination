//! Games against bots, or between them, as they are dealt: the decks there are
//! to choose from for each seat, what the menu has picked, and the game made of
//! it.

use std::sync::OnceLock;

use crabomination::adventure;
use crabomination::bracket;
use crabomination::boosters::SetCode;
use crabomination::cube::{CardFactory, card_arc, card_def};
use crabomination::decklist::CommanderList;
use crabomination::deck_odds::{duel_score, odds, pod_score};
use crabomination::fra_mode::SealedSet;
use crabomination::format::{CardPool, CommanderKind};
use crabomination::game::GameState;
use crabomination::mana::ColorSet;
use crabomination::pod::{SeatDeck, target_decks};
use crabomination::horde::Army;
use crabomination::house::HouseRules;
use crabomination::jumpstart;
use crabomination::series::{Cards, seat_sideboard};
use crabomination::stock_decks::STOCK_DECKS;
use crabomination::variant::Variant;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};

use crate::deck_builder::ToBuild;
use crate::deck_tile::{DeckFace, colors_of};
use crate::menu::{DraftedDecks, ImportedDeck, MatchFormat, MenuFields, PartOf};
use crate::saved_decks::{self, DeckName, SavedDeck};

/// The most seats a table has.
pub(crate) const MOST_SEATS: usize = 6;

/// The decks that a seat can be given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeckKind {
    Pod(CommanderKind),
    Sixty(CardPool),
}

impl DeckKind {
    /// What the seats of a game of `format` can be given; `None` if it deals
    /// them their decks.
    pub(crate) fn of(format: MatchFormat) -> Option<Self> {
        match format {
            // Those decks are drafted.
            MatchFormat::Commander(CommanderKind::Draft) => None,
            MatchFormat::Commander(kind) => Some(DeckKind::Pod(kind)),
            MatchFormat::Constructed(pool) => Some(DeckKind::Sixty(pool)),
            MatchFormat::Cube | MatchFormat::Sos | MatchFormat::Sealed | MatchFormat::Jumpstart | MatchFormat::Momir => None,
        }
    }

    fn format(self) -> MatchFormat {
        match self {
            DeckKind::Pod(kind) => MatchFormat::Commander(kind),
            DeckKind::Sixty(pool) => MatchFormat::Constructed(pool),
        }
    }

    /// Its stock decks, by their place in [`Self::stock`].
    pub(crate) fn field(self) -> Vec<usize> {
        let of_pool = |pool| move |i: &usize| pool == CardPool::Any || STOCK_DECKS[*i].pool == pool;
        match self {
            DeckKind::Pod(_) => (0..self.stock().len()).collect(),
            DeckKind::Sixty(pool) => (0..STOCK_DECKS.len()).filter(of_pool(pool)).collect(),
        }
    }

    /// Every stock deck for games like these: of all the pools, for one of
    /// them. Commander's kin have none: a deck is made when one is needed
    /// ([`SeatsDeck::made`]).
    pub(crate) fn stock(self) -> &'static [StockEntry] {
        static POD: OnceLock<Vec<StockEntry>> = OnceLock::new();
        static SIXTY: OnceLock<Vec<StockEntry>> = OnceLock::new();
        match self {
            DeckKind::Pod(CommanderKind::Commander) => POD.get_or_init(|| {
                let commanders = |cards: &[CardFactory]| cards.iter().map(|f| card_def(*f).name).collect::<Vec<_>>();
                target_decks().iter().map(|d| StockEntry::new(d.name, commanders(d.commanders).join(" + "))).collect()
            }),
            DeckKind::Pod(_) => &[],
            DeckKind::Sixty(_) => SIXTY.get_or_init(|| {
                STOCK_DECKS.iter().map(|d| StockEntry::new(d.name, d.detail())).collect()
            }),
        }
    }

    /// What stands for the stock deck at that place.
    pub(crate) fn face(self, stock: usize) -> DeckFace {
        let colors = self.strengths().map(|all| all[stock].colors);
        match self {
            DeckKind::Pod(_) => target_decks().get(stock).map(|d| DeckFace::of(d.commanders, d.main, colors)),
            DeckKind::Sixty(_) => STOCK_DECKS.get(stock).map(|d| DeckFace::of(&[], &d.main, colors)),
        }
        .unwrap_or_default()
    }

    /// How good its stock decks are, by the same places, once [`Self::rate`] has
    /// gone through them.
    pub(crate) fn strengths(self) -> Option<&'static [Strength]> {
        self.rated().get().map(Vec::as_slice)
    }

    fn rated(self) -> &'static OnceLock<Vec<Strength>> {
        static POD: OnceLock<Vec<Strength>> = OnceLock::new();
        static SIXTY: OnceLock<Vec<Strength>> = OnceLock::new();
        static NONE: OnceLock<Vec<Strength>> = OnceLock::new();
        match self {
            DeckKind::Pod(CommanderKind::Commander) => &POD,
            DeckKind::Pod(_) => &NONE,
            DeckKind::Sixty(_) => &SIXTY,
        }
    }

    /// Have the strengths worked out, in the background: there are thousands of
    /// Commander decks.
    pub(crate) fn rate(self) {
        let work = move || {
            self.rated().get_or_init(|| match self {
                DeckKind::Pod(CommanderKind::Commander) => {
                    target_decks().iter().map(|d| Strength::of(d.commanders, d.main)).collect()
                }
                DeckKind::Pod(_) => Vec::new(),
                DeckKind::Sixty(_) => STOCK_DECKS.iter().map(|d| Strength::of(&[], &d.main)).collect(),
            });
        };
        if self.rated().get().is_none() {
            let thread = std::thread::Builder::new().name("rate-decks".into());
            // Without it the picker has the names.
            let _ = thread.stack_size(crabomination::server::ENGINE_STACK_BYTES).spawn(work);
        }
    }
}

/// A stock deck, as it is listed.
pub(crate) struct StockEntry {
    pub(crate) name: &'static str,
    /// Its commanders' full names, "A + B" for a pair, or the pool it is for
    /// (`StockDeck::detail`).
    pub(crate) detail: String,
    /// Both in lower case, for [`Self::matches`].
    key: String,
}

impl StockEntry {
    fn new(name: &'static str, detail: String) -> Self {
        let key = format!("{name} {detail}").to_lowercase();
        StockEntry { name, detail, key }
    }

    /// Every word of `query` has to be in its name or its detail, in any case:
    /// "doctor rose" finds The Tenth Doctor + Rose Tyler, "(gw)" the Selesnya
    /// decks.
    pub(crate) fn matches(&self, query: &str) -> bool {
        query.split_whitespace().all(|t| self.key.contains(&t.to_lowercase()))
    }
}

/// How good a deck is, and its colors, found on the same way through its cards.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Strength {
    /// As `crabomination::deck_odds` scores it.
    pub(crate) score: f32,
    /// Its Commander bracket.
    pub(crate) bracket: Option<u8>,
    pub(crate) colors: ColorSet,
}

impl Strength {
    pub(crate) fn of(commanders: &[CardFactory], main: &[CardFactory]) -> Self {
        let cards = |f: &CardFactory| card_def(*f);
        let colors = colors_of(commanders, main);
        if commanders.is_empty() {
            return Strength { score: duel_score(main.iter().map(cards)), bracket: None, colors };
        }
        let names = commanders.iter().chain(main).map(|f| card_def(*f).name);
        Strength {
            score: pod_score(commanders.iter().map(cards), main.iter().map(cards)),
            bracket: Some(bracket::check(names).bracket),
            colors,
        }
    }

    /// Its chance to win at a table of `seats` against stock decks of `kind`,
    /// which have been rated.
    pub(crate) fn chance(self, kind: DeckKind, seats: usize) -> Option<f32> {
        match kind {
            DeckKind::Pod(CommanderKind::Commander) => {
                return Some(crabomination::deck_odds::against_stock(self.score, seats));
            }
            // Nobody has scored their decks.
            DeckKind::Pod(_) => return None,
            DeckKind::Sixty(_) => {}
        }
        let rated = kind.strengths()?;
        let others = kind.field();
        let against = |first: usize| {
            let theirs = (first..).take(seats - 1).map(|i| rated[others[i % others.len()]].score);
            odds(&std::iter::once(self.score).chain(theirs).collect::<Vec<_>>())[0]
        };
        Some((0..others.len()).map(against).sum::<f32>() / others.len() as f32)
    }
}

/// A seat's deck: a stock one by its place in [`DeckKind::stock`], one of the
/// player's own ([`saved_decks`]), or one dealt at random.
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) enum DeckChoice {
    #[default]
    Random,
    Stock(usize),
    Saved(DeckName),
}

impl DeckChoice {
    /// The deck's name, or "Random".
    pub(crate) fn label(&self, kind: DeckKind) -> &str {
        match self {
            DeckChoice::Random => "Random",
            DeckChoice::Stock(i) => kind.stock().get(*i).map_or("?", |d| d.name),
            DeckChoice::Saved(name) => name,
        }
    }

    /// As it is for a table of `kind`: a deck of another pool isn't dealt there.
    pub(crate) fn at(&self, kind: DeckKind) -> DeckChoice {
        match self {
            DeckChoice::Stock(i) if !kind.field().contains(i) => DeckChoice::Random,
            choice => choice.clone(),
        }
    }
}

/// The choice for every seat there can be: the player's, then the bots'.
#[derive(Clone, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Decks(pub(crate) [DeckChoice; MOST_SEATS]);

impl Decks {
    /// For Commander: a random deck of the middle power tier for the player,
    /// and for each bot one near it. The player's was the first of the stock
    /// decks once, which is one of the weakest.
    pub(crate) fn for_a_pod() -> Self {
        let mut decks = Decks::default();
        decks.0[0] = middle_tier_deck(&mut rand::rng());
        decks
    }
}

/// A stock deck drawn at random from the middle power tier
/// ([`crabomination::pod::power::MIDDLE`]); the first stock deck if the table
/// rates none there.
fn middle_tier_deck(rng: &mut impl rand::Rng) -> DeckChoice {
    use crabomination::pod::power;
    use rand::seq::IndexedRandom;
    let of_tier = |(_, d): &(usize, crabomination::pod::PodDeck)| power::tier(d.name) == Some(power::MIDDLE);
    let middle: Vec<usize> = target_decks().into_iter().enumerate().filter(of_tier).map(|(i, _)| i).collect();
    DeckChoice::Stock(middle.choose(rng).copied().unwrap_or(0))
}

/// Who leads a side in Archenemy or Emperor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) enum Lead {
    #[default]
    You,
    Bot,
    Anyone,
}

impl MenuFields {
    /// The decks of the seats in a game of `kind`.
    pub(crate) fn decks(&self, kind: DeckKind) -> &Decks {
        match kind {
            DeckKind::Pod(_) => &self.pod_decks,
            DeckKind::Sixty(_) => &self.duel_decks,
        }
    }

    pub(crate) fn decks_mut(&mut self, kind: DeckKind) -> &mut Decks {
        match kind {
            DeckKind::Pod(_) => &mut self.pod_decks,
            DeckKind::Sixty(_) => &mut self.duel_decks,
        }
    }

    /// The variant, as far as `format` has it.
    pub(crate) fn variant_in(&self, format: MatchFormat) -> Variant {
        if format.is_commander() || self.variant.for_limited() { self.variant } else { Variant::None }
    }

    /// How many can play a game of `format`.
    pub(crate) fn sizes_in(&self, format: MatchFormat) -> std::ops::RangeInclusive<usize> {
        let variant = self.variant_in(format);
        let sizes = if format.is_commander() { variant.seats() } else { variant.limited_seats() };
        (*sizes.start()).max(1 + usize::from(self.two_here))..=*sizes.end()
    }

    /// How many play a game of `format`.
    pub(crate) fn seats_in(&self, format: MatchFormat) -> usize {
        let sizes = self.sizes_in(format);
        let asked = if format.is_commander() { self.pod_size } else { self.table_size };
        asked.clamp(*sizes.start(), *sizes.end())
    }

    /// How many bots are at a game of `format`. A Horde needs nobody.
    pub(crate) fn bots_in(&self, format: MatchFormat) -> usize {
        self.seats_in(format) - 1 - usize::from(self.two_here)
    }

    /// Whether a game of `format` can be played as the best of three.
    pub(crate) fn can_be_a_match(&self, format: MatchFormat) -> bool {
        let duel = !format.is_commander() && format != MatchFormat::Momir && self.seats_in(format) == 2;
        duel && self.variant_in(format) != Variant::Horde && !self.two_here
    }

    /// Whether commanders have damage of their own in the format that is picked.
    pub(crate) fn has_commander_damage(&self) -> bool {
        self.format.commander().is_some_and(|kind| kind.commander_damage().is_some())
    }

    /// The rules of the house, as far as the format that is picked has them.
    pub(crate) fn house_rules(&self) -> HouseRules {
        self.house.tidy(self.has_commander_damage())
    }

    /// Lay out the variant for a game of `format` that is about to begin, and
    /// bring the rules of the house to it.
    pub(crate) fn set_up(&self, format: MatchFormat, state: &mut GameState) {
        self.set_up_variant(format, state);
        self.house.tidy(format.is_commander()).set_up(state);
    }

    fn set_up_variant(&self, format: MatchFormat, state: &mut GameState) {
        let seats = state.players.len();
        let variant = self.variant_in(format);
        if !variant.seats().contains(&seats) {
            return;
        }
        let mut rng = rand::rng();
        let lead = match self.lead {
            _ if variant == Variant::Horde => match self.army {
                Some(army) => Army::ALL.iter().position(|a| *a == army).unwrap_or(0),
                None => rng.random_range(0..Army::ALL.len()),
            },
            // Your partner is the one beside you.
            _ if variant == Variant::TwoHeadedGiant => 1,
            // In Emperor they are the one beside you.
            Lead::Bot if variant == Variant::Emperor => 1,
            Lead::You => 0,
            Lead::Bot => rng.random_range(1..seats),
            Lead::Anyone => rng.random_range(0..seats),
        };
        variant.set_up(state, lead);
    }
}

impl MenuFields {
    /// A match with these `decks` is to begin: what the menu has settled holds for it as
    /// far as it can, or not at all where a match has rules of its own.
    pub(crate) fn sit_down_with(&mut self, decks: &DraftedDecks) {
        self.table_size = 1 + decks.others.len();
        // Whoever drafted plays what they drafted against.
        self.two_here = false;
        if decks.others.len() > 1 && self.variant.side(0, 0).is_some() {
            // Each of them is for themselves.
            self.variant = Variant::None;
        }
        match decks.part_of {
            PartOf::Nothing | PartOf::Run(..) => return,
            PartOf::Adventure(id, _) => self.best_of_three = adventure::find(id).is_some_and(adventure::is_boss),
            PartOf::Climb(..) => self.best_of_three = false,
            PartOf::Famous | PartOf::Champion(..) => {}
        }
        (self.variant, self.house) = (Variant::None, HouseRules::default());
    }
}

/// A game about to begin, without the sideboards that its decks have.
pub(crate) struct Dealt {
    pub(crate) state: GameState,
    /// What the deck in seat 0 is called; empty if it has no name.
    pub(crate) name: String,
    pub(crate) sides: Vec<Cards>,
}

impl Dealt {
    fn of(state: GameState, name: impl Into<String>, sides: Vec<Cards>) -> Self {
        Dealt { state, name: name.into(), sides }
    }

    /// Put the sideboards by.
    pub(crate) fn seat_sideboards(&mut self, format: MatchFormat) {
        for (seat, side) in self.sides.iter().enumerate() {
            seat_sideboard(&mut self.state, seat, side, format.is_constructed());
        }
    }
}

fn arcs(cards: &[CardFactory]) -> Cards {
    cards.iter().map(|f| card_arc(*f)).collect()
}

/// Deal a game of `format` as `fields` has it, `player` in seat 0 with `yours`
/// if they bring a deck. Without a player there are only bots.
pub(crate) fn deal(fields: &MenuFields, format: MatchFormat, yours: Option<ImportedDeck>, player: Option<&str>) -> Dealt {
    let seed = rand::rng().random();
    let seats = fields.seats_in(format);
    match (yours, format) {
        // A Commander list is for a pod, whatever the menu says.
        (Some(deck), _) if !deck.commanders.is_empty() => {
            pod(fields, format.commander().unwrap_or_default(), Some(deck), player, seed)
        }
        (yours, MatchFormat::Commander(kind)) => pod(fields, kind, yours, player, seed),
        (yours, MatchFormat::Constructed(pool)) => sixty(fields, pool, yours, player, seed),
        (Some(deck), _) => {
            let mut mains = vec![arcs(&deck.main)];
            let mut label = String::new();
            for seat in 1..seats {
                let (theirs, called) = opponent_of(fields, format, &deck.main, seed.wrapping_add(seat as u64));
                mains.push(arcs(&theirs));
                label = called;
            }
            let mut state = crabomination::draft::deal_limited(mains.iter().map(Vec::as_slice));
            name_seats(&mut state, player, "Bot");
            if let (2, Some(_)) = (seats, player) {
                state.players[1].name = label;
            }
            Dealt::of(state, deck.name, vec![arcs(&deck.side), Cards::new()])
        }
        (None, MatchFormat::Jumpstart) => {
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
            let mut packs: Vec<_> = (0..seats).map(|_| jumpstart::any(&mut rng)).collect();
            packs[0] = fields.packs.unwrap_or(packs[0]);
            let decks: Vec<_> = packs.iter().map(|two| jumpstart::deck(*two)).collect();
            let mut state = jumpstart::deal(&decks);
            name_seats(&mut state, player, "Bot");
            for (p, two) in state.players.iter_mut().zip(&packs).skip(usize::from(player.is_some())) {
                p.name = format!("{}: {}", p.name, jumpstart::name(*two));
            }
            Dealt::of(state, jumpstart::name(packs[0]), Vec::new())
        }
        (None, _) => {
            let mut state = match (format, fields.own_cube()) {
                (MatchFormat::Momir, _) => crabomination::momir::deal(seats, true),
                (MatchFormat::Cube, Some(cube)) => cube.deal(seats),
                (MatchFormat::Cube, None) => crabomination::cube::build_cube_state_for(seats),
                (MatchFormat::Sos, _) => crabomination::sos_mode::build_sos_state_for(seats),
                _ if seats == 2 && fields.set == SealedSet::default().code() => format.build_state(),
                _ => {
                    let sealed = |seat: usize| {
                        let seed = seed.wrapping_add(seat as u64);
                        let set = crate::sets::sealed(fields.set);
                        arcs(&crabomination::selfplay::random_sealed_opponent_of(set, seed).0)
                    };
                    let mains: Vec<Cards> = (0..seats).map(sealed).collect();
                    crabomination::draft::deal_limited(mains.iter().map(Vec::as_slice))
                }
            };
            name_seats(&mut state, player, "Bot");
            let name = if format == MatchFormat::Sealed && player.is_some() { "Sealed deck" } else { "" };
            Dealt::of(state, name, Vec::new())
        }
    }
}

/// A game with decks that are none of the menu's.
pub(crate) fn deal_drafted(decks: DraftedDecks, player: &str) -> Dealt {
    let yours = SeatDeck { commanders: &decks.commanders, main: &decks.player_deck };
    let theirs = decks.others.iter().map(|o| SeatDeck { commanders: &o.commanders, main: &o.deck });
    let seats: Vec<SeatDeck<'_>> = std::iter::once(yours).chain(theirs).collect();
    let mut state = if decks.commanders.is_empty() {
        let mains: Vec<Cards> = seats.iter().map(|seat| arcs(seat.main)).collect();
        crabomination::draft::deal_limited(mains.iter().map(Vec::as_slice))
    } else {
        crabomination::demo::build_commander_pod_seeded(&seats, CommanderKind::Draft, rand::random())
    };
    let sides = std::iter::once(&decks.player_side).chain(decks.others.iter().map(|o| &o.side)).map(|side| arcs(side)).collect();
    let others = decks.others.into_iter().map(|o| (o.label, o.notes, o.face));
    let seated = std::iter::once((player.into(), decks.notes, decks.face)).chain(others);
    for (at, (name, notes, face)) in state.players.iter_mut().zip(seated) {
        (at.name, at.draft_notes, at.look.portrait) = (name, notes, face);
    }
    Dealt::of(state, decks.name, sides)
}

/// Stamp display names onto a game, so that the HUD and the log have "Alice"
/// and "Bot" where the engine has "P0" and "P1". The bots are numbered when
/// there are several.
pub(crate) fn name_seats(state: &mut GameState, player: Option<&str>, bot: &str) {
    let bots = state.players.len() - usize::from(player.is_some());
    for (i, p) in state.players.iter_mut().enumerate() {
        p.name = match player {
            Some(player) if i == 0 => player.into(),
            _ if bots == 1 => bot.into(),
            _ => format!("{bot} {}", i + usize::from(player.is_none())),
        };
    }
}

/// A seat's deck once it is dealt.
#[derive(Clone, Debug)]
struct SeatsDeck {
    name: String,
    commanders: Vec<CardFactory>,
    main: Vec<CardFactory>,
    side: Vec<CardFactory>,
}

impl SeatsDeck {
    fn stock(kind: DeckKind, i: usize) -> Self {
        match kind {
            DeckKind::Pod(_) => {
                let d = target_decks()[i];
                let [commanders, main] = [d.commanders, d.main].map(<[_]>::to_vec);
                SeatsDeck { name: d.name.into(), commanders, main, side: Vec::new() }
            }
            DeckKind::Sixty(_) => {
                let d = &STOCK_DECKS[i];
                SeatsDeck { name: d.name.into(), commanders: Vec::new(), main: d.main.clone(), side: d.side.clone() }
            }
        }
    }

    /// One for a kind of game that has no stock decks.
    fn made(kind: DeckKind, rng: &mut impl rand::Rng) -> Self {
        let DeckKind::Pod(kind) = kind else { return Self::stock(kind, 0) };
        crabomination::command_decks::deck(kind, rng).into()
    }

    /// Those of bots that have drafted a set for Commander, eight at the most.
    fn drafted(set: SetCode, seats: usize) -> Vec<Self> {
        crabomination::command_draft::bots(set).into_iter().take(seats).map(Self::from).collect()
    }

    /// The player's saved deck `name`, if it is still there and one for `kind`.
    fn saved(kind: DeckKind, name: &str) -> Option<Self> {
        let deck = saved_decks::find(name)?;
        let deck = SeatsDeck::from(own_deck(kind, &deck)?);
        Some(SeatsDeck { name: name.into(), ..deck })
    }

    fn score(&self) -> f32 {
        Strength::of(&self.commanders, &self.main).score
    }
}

/// Called what its commanders are.
impl From<CommanderList> for SeatsDeck {
    fn from(deck: CommanderList) -> Self {
        let name = deck.commanders.iter().map(|card| card_def(*card).name).collect::<Vec<_>>().join(" + ");
        SeatsDeck { name, commanders: deck.commanders, main: deck.main, side: Vec::new() }
    }
}

impl From<ImportedDeck> for SeatsDeck {
    fn from(deck: ImportedDeck) -> Self {
        SeatsDeck { name: deck.name, commanders: deck.commanders, main: deck.main, side: deck.side }
    }
}

/// A saved deck, if it can be played in games of `kind`.
pub(crate) fn own_deck(kind: DeckKind, deck: &SavedDeck) -> Option<ImportedDeck> {
    crate::deck_import::import_deck(&deck.text, kind.format()).ok().map(|d| ImportedDeck { name: deck.name.clone(), ..d })
}

/// So many decks are looked at to find some like the player's.
const LOOK_AT: usize = 60;

/// The deck of each seat, as it was chosen, and for each Random one a stock deck
/// that no other seat plays, while there are enough. `near`: the score of a deck
/// to deal them decks about as good as: any of the third of what it looks at
/// that is closest to it. The same `seed` deals the same decks. A saved deck
/// that is gone since, or can't be played, is dealt as Random.
fn resolve(kind: DeckKind, choices: &[DeckChoice], near: Option<f32>, seed: u64) -> Vec<SeatsDeck> {
    let field = kind.field();
    let fixed = |c: &DeckChoice| match c {
        DeckChoice::Stock(i) if field.contains(i) => Some(*i),
        _ => None,
    };
    let taken: Vec<usize> = choices.iter().filter_map(fixed).collect();
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    let mut spare: Vec<usize> = field.iter().copied().filter(|i| !taken.contains(i)).collect();
    spare.shuffle(&mut rng);
    if let Some(near) = near {
        spare.truncate(LOOK_AT);
        let mut by_distance: Vec<(f32, usize)> =
            spare.iter().map(|i| ((SeatsDeck::stock(kind, *i).score() - near).abs(), *i)).collect();
        by_distance.sort_by(|a, b| a.0.total_cmp(&b.0));
        by_distance.truncate((by_distance.len() / 3).max(choices.len()).max(3));
        spare = by_distance.into_iter().map(|(_, i)| i).collect();
        spare.shuffle(&mut rng);
    }
    let mut spare = spare.into_iter().cycle();
    choices
        .iter()
        .map(|c| {
            let saved = match c {
                DeckChoice::Saved(name) => SeatsDeck::saved(kind, name),
                _ => None,
            };
            saved.unwrap_or_else(|| {
                match fixed(c).or_else(|| spare.next()).or_else(|| field.first().copied()) {
                    Some(i) => SeatsDeck::stock(kind, i),
                    None => SeatsDeck::made(kind, &mut rng),
                }
            })
        })
        .collect()
}

/// The deck the player would sit down with, for the deck builder: the one they chose in
/// the menu, or any. A format that deals its decks gets one of sixty cards.
pub(crate) fn chosen_deck(fields: &MenuFields) -> ToBuild {
    let kind = DeckKind::of(fields.format).unwrap_or(DeckKind::Sixty(fields.pool));
    let choice = fields.decks(kind).0[0].at(kind);
    if let DeckChoice::Saved(name) = &choice
        && let Some(deck) = saved_decks::find(name)
    {
        return ToBuild::Saved(deck);
    }
    let Some(deck) = resolve(kind, &[choice], None, rand::random()).pop() else { return ToBuild::New };
    let part = |title: &str, cards: &[CardFactory]| {
        let lines = cards.iter().map(|card| format!("1 {}\n", card_def(*card).name));
        if cards.is_empty() { String::new() } else { format!("{title}\n{}\n", lines.collect::<String>()) }
    };
    let text = [("Commander", &deck.commanders), ("Deck", &deck.main), ("Sideboard", &deck.side)];
    ToBuild::List { name: Some(deck.name), text: text.map(|(title, cards)| part(title, cards)).concat() }
}

/// The decks for a table of `seats`: `yours` or the one chosen for seat 0, and
/// the bots' about as good.
fn table(fields: &MenuFields, kind: DeckKind, seats: usize, yours: Option<ImportedDeck>, seed: u64) -> Vec<SeatsDeck> {
    if kind == DeckKind::Pod(CommanderKind::Draft) {
        let set = yours.as_ref().map_or(fields.pod_set, |deck| crabomination::command_draft::set_of(&deck.main));
        let mut decks = SeatsDeck::drafted(set, seats);
        if let Some(yours) = yours {
            decks[0] = yours.into();
        }
        return decks;
    }
    let choices = &fields.decks(kind).0[..seats];
    let yours = match yours {
        Some(deck) => deck.into(),
        // Not one that a bot is to have.
        None => {
            let mut decks = resolve(kind, choices, None, seed);
            decks.swap_remove(0)
        }
    };
    let near = yours.score();
    let mut decks = vec![yours];
    let bots = resolve(kind, &choices[1..], Some(near), seed.rotate_left(32));
    decks.extend(bots);
    decks
}

/// The decks that one is tested against (`deck_builder`'s Test Deck): some about as good,
/// each in several games, so that there is something to say about every one of them.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Gauntlet {
    yours: ImportedDeck,
    others: Vec<SeatsDeck>,
    fields: MenuFields,
    format: MatchFormat,
    seats: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Gauntlet {
    /// So many are looked for, for a table of two and for others.
    const OTHERS: [usize; 2] = [8, 9];

    pub(crate) fn new(fields: &MenuFields, format: MatchFormat, yours: ImportedDeck, seats: usize) -> Self {
        let mut others = Vec::new();
        if format == MatchFormat::Commander(CommanderKind::Draft) {
            others = SeatsDeck::drafted(crabomination::command_draft::set_of(&yours.main), Self::OTHERS[0]);
        } else if let Some(kind) = DeckKind::of(format) {
            let near = Strength::of(&yours.commanders, &yours.main).score;
            let all = vec![DeckChoice::Random; Self::OTHERS[usize::from(seats > 2)]];
            // The same ones for the same deck.
            others = resolve(kind, &all, Some(near), u64::from(near.to_bits()));
            let mut names = std::collections::HashSet::new();
            others.retain(|d| names.insert(d.name.clone()));
        }
        Gauntlet { yours, others, fields: fields.clone(), format, seats }
    }

    /// Game number `n`, with the deck that is tested in the first seat, and what the
    /// others are.
    pub(crate) fn game(&self, n: u32) -> (GameState, Vec<String>) {
        if self.others.is_empty() {
            // A sealed deck meets another every time.
            let (theirs, _) = opponent_of(&self.fields, self.format, &self.yours.main, rand::random());
            let colors = colors_of(&[], &theirs);
            let mains = [arcs(&self.yours.main), arcs(&theirs)];
            let name = format!("{} decks", crabomination::selfplay::color_identity_name(colors));
            return (crabomination::draft::deal_limited(mains.iter().map(Vec::as_slice)), vec![name]);
        }
        // Everyone in turn, and in other company every time around.
        let (n, of) = (n as usize, self.others.len());
        let each = (self.seats - 1).min(of);
        let mut order: Vec<usize> = (0..of).collect();
        order.shuffle(&mut rand::rngs::StdRng::seed_from_u64((n * each / of) as u64));
        let theirs: Vec<&SeatsDeck> = (0..each).map(|i| &self.others[order[(n * each + i) % of]]).collect();
        let names = theirs.iter().map(|d| d.name.clone()).collect();
        if self.seats == 2 {
            let mains = [arcs(&self.yours.main), arcs(&theirs[0].main)];
            return (crabomination::draft::deal_limited(mains.iter().map(Vec::as_slice)), names);
        }
        let yours = SeatDeck { commanders: &self.yours.commanders, main: &self.yours.main };
        let theirs = theirs.iter().map(|d| SeatDeck { commanders: &d.commanders, main: &d.main });
        let seats: Vec<SeatDeck<'_>> = std::iter::once(yours).chain(theirs).collect();
        (crabomination::pod::build_pod_template_from(&seats), names)
    }
}

/// A Commander game: every bot is named after the deck it plays, which its
/// commander tells anyway.
fn pod(
    fields: &MenuFields,
    kind: CommanderKind,
    yours: Option<ImportedDeck>,
    player: Option<&str>,
    seed: u64,
) -> Dealt {
    let decks = table(fields, DeckKind::Pod(kind), fields.seats_in(MatchFormat::Commander(kind)), yours, seed);
    let seats: Vec<SeatDeck<'_>> =
        decks.iter().map(|d| SeatDeck { commanders: &d.commanders, main: &d.main }).collect();
    let mut state = crabomination::demo::build_commander_pod_seeded(&seats, kind, seed);
    name_seats(&mut state, player, "Bot");
    let named = usize::from(player.is_some());
    for (p, deck) in state.players.iter_mut().zip(&decks).skip(named) {
        p.name = format!("{}: {}", p.name, deck.name);
    }
    // A pod of two has one bot, and it has its number all the same.
    if let (2, Some(_)) = (decks.len(), player) {
        state.players[1].name = format!("Bot 1: {}", decks[1].name);
    }
    Dealt::of(state, decks[0].name.clone(), Vec::new())
}

/// A game with decks of sixty cards from `pool`. With several bots, each is
/// named after what it plays.
fn sixty(fields: &MenuFields, pool: CardPool, yours: Option<ImportedDeck>, player: Option<&str>, seed: u64) -> Dealt {
    let kind = DeckKind::Sixty(pool);
    let decks = table(fields, kind, fields.seats_in(kind.format()), yours, seed);
    let mains: Vec<Cards> = decks.iter().map(|d| arcs(&d.main)).collect();
    let mut state = crabomination::draft::deal_limited(mains.iter().map(Vec::as_slice));
    name_seats(&mut state, player, "Bot");
    if decks.len() > 2 {
        for (p, deck) in state.players.iter_mut().zip(&decks).skip(usize::from(player.is_some())) {
            p.name = format!("{}: {}", p.name, deck.name);
        }
    }
    Dealt::of(state, decks[0].name.clone(), decks.iter().map(|d| arcs(&d.side)).collect())
}

/// The deck that a decklist of forty cards meets, and its name: one of the same
/// kind, from packs of its own set if it is of one that has them.
fn opponent_of(fields: &MenuFields, format: MatchFormat, main: &[CardFactory], seed: u64) -> (Vec<CardFactory>, String) {
    let set = crabomination::deck_helper::DeckHelper::for_cards(main).map(|helper| helper.set);
    let sealed = |set| crabomination::selfplay::random_sealed_opponent_of(set, seed);
    match format {
        MatchFormat::Sealed => sealed(set.unwrap_or_else(|| crate::sets::sealed(fields.set))),
        MatchFormat::Sos => sealed(set.unwrap_or(SealedSet::Sos)),
        _ => {
            // Six packs of the cube.
            let cube = fields.own_cube().map_or_else(|| crabomination::draft::DraftPool::Cube.factories(), |c| c.cards);
            let mut packs = cube;
            packs.shuffle(&mut rand::rngs::StdRng::seed_from_u64(seed));
            packs.truncate(6 * 15);
            (crabomination::selfplay::draft_deck_build(&packs, seed).deck(), "Bot".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::format::CardPool;

    const POD: DeckKind = DeckKind::Pod(CommanderKind::Commander);

    fn names(decks: Vec<SeatsDeck>) -> Vec<String> {
        decks.into_iter().map(|d| d.name).collect()
    }

    fn with(choices: &[(usize, DeckChoice)]) -> Decks {
        let mut decks = Decks::default();
        for (seat, choice) in choices {
            decks.0[*seat] = choice.clone();
        }
        decks
    }

    /// Every stock deck is listed by its name, and a search narrows the list by
    /// the name of the deck or of a commander, in any case and word order.
    #[test]
    fn a_search_finds_decks_by_name_and_commander() {
        let decks = POD.stock();
        assert_eq!(decks.len(), target_decks().len());
        assert_eq!((decks[0].name, decks[0].detail.as_str()), ("Sigarda (GW)", "Sigarda, Host of Herons"));
        let hits = |q: &str| decks.iter().filter(|d| d.matches(q)).map(|d| d.name).collect::<Vec<_>>();
        assert_eq!(hits("").len(), decks.len());
        // The other Doctors and the other Rose have decks too.
        assert_eq!(hits("ROSE tyler TENTH doctor"), ["The Tenth Doctor + Rose Tyler (URW)"]);
        assert!(hits("host of herons").contains(&"Sigarda (GW)"));
        assert!(hits("zzzz").is_empty());
    }

    /// A fixed pick is dealt as chosen; the Random seats get decks nobody else at
    /// the table plays, the same ones for the same seed.
    #[test]
    fn random_seats_get_decks_that_nobody_else_has() {
        let choices = [DeckChoice::Stock(2), DeckChoice::Random, DeckChoice::Random, DeckChoice::Stock(1)];
        for near in [None, Some(0.0)] {
            let dealt = names(resolve(POD, &choices, near, 11));
            assert_eq!((dealt[0].as_str(), dealt[3].as_str()), ("Hanna (UW)", "Judith (BR)"));
            let mut different = dealt.clone();
            different.sort_unstable();
            different.dedup();
            assert_eq!(different.len(), 4, "{dealt:?}");
            assert_eq!(dealt, names(resolve(POD, &choices, near, 11)));
        }
        // The same deck twice is allowed if someone wants it.
        assert_eq!(names(resolve(POD, &[DeckChoice::Stock(2), DeckChoice::Stock(2)], None, 11)), ["Hanna (UW)"; 2]);
        // A saved deck that isn't there any more is dealt as Random.
        let gone = names(resolve(POD, &[DeckChoice::Saved("no such deck, surely".into())], None, 11));
        assert!(target_decks().iter().any(|d| d.name == gone[0]), "{gone:?}");
        // And so is one of another pool.
        let burn = STOCK_DECKS.iter().position(|d| d.pool == CardPool::Pauper).unwrap();
        let modern = DeckKind::Sixty(CardPool::Modern);
        assert_eq!(DeckChoice::Stock(burn).at(modern), DeckChoice::Random);
        assert_eq!(DeckChoice::Stock(burn).at(DeckKind::Sixty(CardPool::Any)), DeckChoice::Stock(burn));
        let dealt = names(resolve(modern, &[DeckChoice::Stock(burn)], None, 11));
        assert!(STOCK_DECKS.iter().any(|d| d.pool == CardPool::Modern && d.name == dealt[0]));
    }

    /// Bots are dealt decks about as good as the player's.
    #[test]
    fn random_bots_have_decks_like_yours() {
        let mean = |near: f32| {
            let dealt = (0..8).flat_map(|seed| resolve(POD, &Decks::default().0[..3], Some(near), seed));
            dealt.map(|d| d.score()).sum::<f32>() / 24.0
        };
        let (weak, strong) = (mean(-3.0), mean(3.0));
        assert!(strong > weak + 1.0, "{weak} {strong}");
    }

    #[test]
    fn your_deck_is_a_random_one_of_the_middle_tier() {
        use crabomination::pod::power;
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let field = target_decks();
        let picks: Vec<usize> = (0..20)
            .map(|_| match middle_tier_deck(&mut rng) {
                DeckChoice::Stock(i) => i,
                other => panic!("a stock deck, not {other:?}"),
            })
            .collect();
        assert!(picks.iter().all(|i| power::tier(field[*i].name) == Some(power::MIDDLE)));
        assert!(picks.iter().any(|&i| i != picks[0]), "one deck every time: {picks:?}");
    }

    /// The decks that are picked are dealt, the player's in seat 0, and each bot
    /// is named after its own.
    #[test]
    fn a_pod_is_dealt_as_picked() {
        let decks = with(&[(0, DeckChoice::Stock(4)), (1, DeckChoice::Stock(1)), (3, DeckChoice::Stock(3))]);
        let mut fields = MenuFields { pod_size: 4, pod_decks: decks, ..Default::default() };
        let dealt = deal(&fields, MatchFormat::COMMANDER, None, Some("Ann"));
        let commanders: Vec<&str> = dealt.state.players[0].command.iter().map(|c| c.definition.name).collect();
        let krark: Vec<&str> = target_decks()[4].commanders.iter().map(|f| f().name).collect();
        assert_eq!((commanders, dealt.name.as_str()), (krark, "Krark/Rograkh (R)"));
        let names: Vec<&str> = dealt.state.players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!((names[0], names[1], names[3]), ("Ann", "Bot 1: Judith (BR)", "Bot 3: Tatyova (GU)"));
        // Watched, a bot plays it.
        let watched = deal(&fields, MatchFormat::COMMANDER, None, None).state;
        assert_eq!(watched.players[0].name, "Bot 1: Krark/Rograkh (R)");
        assert_eq!(watched.players[3].name, "Bot 4: Tatyova (GU)");
        // A deck the player brings takes the place of the one picked, with a pod
        // around it of the size that is picked.
        fields.pod_size = 3;
        let hers = target_decks()[0];
        let brought = ImportedDeck {
            name: "Hers".into(),
            main: hers.main.to_vec(),
            commanders: hers.commanders.to_vec(),
            side: Vec::new(),
        };
        let dealt = deal(&fields, MatchFormat::default(), Some(brought), Some("Ann"));
        assert_eq!((dealt.state.players.len(), dealt.name.as_str()), (3, "Hers"));
        assert_eq!(dealt.state.players[0].command.len(), hers.commanders.len());
        assert!(dealt.state.players.iter().all(|p| p.life == 40));
        fields.pod_size = 2;
        assert!(deal(&fields, MatchFormat::COMMANDER, None, Some("Ann")).state.players[1].name.starts_with("Bot 1: Judith"));
    }

    /// Decks of sixty come from the pool that is picked, both with a sideboard.
    #[test]
    fn a_constructed_game_is_dealt_from_its_pool() {
        for pool in CardPool::ALL {
            let mut dealt = deal(&MenuFields::default(), MatchFormat::Constructed(pool), None, Some("Ann"));
            assert!(crabomination::stock_decks::named(pool, &dealt.name).is_some(), "{} in {pool:?}", dealt.name);
            dealt.seat_sideboards(MatchFormat::Constructed(pool));
            for p in &dealt.state.players {
                assert_eq!((p.library.len(), p.sideboard.len()), (60, 15), "{pool:?}");
            }
            assert_eq!(dealt.state.players[1].name, "Bot");
        }
    }

    /// The bot plays the deck that is picked for it, against one the player
    /// picked as against one they brought.
    #[test]
    fn a_duel_is_dealt_as_picked() {
        let pool = CardPool::Modern;
        let (kind, format) = (DeckKind::Sixty(pool), MatchFormat::Constructed(pool));
        let [yours, theirs] = [1, 2].map(|i| &STOCK_DECKS[kind.field()[i]]);
        let decks = with(&[(0, DeckChoice::Stock(kind.field()[1])), (1, DeckChoice::Stock(kind.field()[2]))]);
        let fields = MenuFields { duel_decks: decks, ..Default::default() };
        let names = |cards: &mut dyn Iterator<Item = &'static str>| {
            let mut names: Vec<_> = cards.collect();
            names.sort_unstable();
            names
        };
        let list = |main: &[CardFactory]| names(&mut main.iter().map(|f| card_def(*f).name));
        let dealt = |state: &GameState, seat: usize| {
            names(&mut state.players[seat].library.iter().map(|c| c.definition.name))
        };
        let state = deal(&fields, format, None, Some("Ann")).state;
        assert_eq!((dealt(&state, 0), dealt(&state, 1)), (list(&yours.main), list(&theirs.main)));
        let hers = &STOCK_DECKS[kind.field()[0]];
        let brought = ImportedDeck { name: "Hers".into(), main: hers.main.clone(), ..Default::default() };
        let state = deal(&fields, format, Some(brought), Some("Ann")).state;
        assert_eq!((dealt(&state, 0), dealt(&state, 1)), (list(&hers.main), list(&theirs.main)));
    }

    /// A forty meets a forty of its own kind: a Reality Fracture list met
    /// Strixhaven decks once, and a Strixhaven or cube one a Modern deck.
    #[test]
    fn a_decklist_meets_a_deck_like_it() {
        use crabomination::deck_helper::DeckHelper;
        use crabomination::fra_mode::SealedSet;
        let pool = |set| crabomination::selfplay::sealed_pool_of(set, 4, 2);
        for (format, main, set) in [
            (MatchFormat::Sealed, pool(SealedSet::Fra), Some(SealedSet::Fra)),
            (MatchFormat::Sos, pool(SealedSet::Sos), Some(SealedSet::Sos)),
            (MatchFormat::Cube, pool(SealedSet::Sos), None),
        ] {
            let (deck, _) = opponent_of(&MenuFields::default(), format, &main, 8);
            assert_eq!(deck.len(), 40, "{format:?}");
            assert_eq!(DeckHelper::for_cards(&deck).map(|h| h.set), set, "{format:?}");
        }
    }

    /// A variant is laid out where the format has it, and says how many play.
    #[test]
    fn a_variant_is_laid_out() {
        let fields = |variant, lead| MenuFields { variant, lead, pod_size: 2, ..Default::default() };
        let game = |fields: &MenuFields, format| {
            let mut state = crabomination::game::multi_player_game(fields.seats_in(format));
            fields.set_up(format, &mut state);
            state
        };
        let modern = MatchFormat::default();
        let planes = fields(Variant::Planechase, Lead::You);
        assert_eq!(game(&planes, modern).face_up_planes().len(), 1);
        let pod = MatchFormat::COMMANDER;
        let archenemy = fields(Variant::Archenemy, Lead::You);
        assert_eq!(game(&archenemy, modern).archenemy, None);
        assert_eq!((game(&archenemy, pod).archenemy, archenemy.seats_in(pod)), (Some(0), 3));
        assert!((0..9).all(|_| game(&fields(Variant::Archenemy, Lead::Bot), pod).archenemy > Some(0)));
        let emperor = game(&fields(Variant::Emperor, Lead::You), pod);
        assert!(emperor.players.len() == 6 && emperor.players[0].is_emperor);
        assert!(!game(&fields(Variant::Emperor, Lead::Bot), pod).players[0].is_emperor);
        // Two and two, whoever leads elsewhere: the first bot is the partner.
        let heads = game(&fields(Variant::TwoHeadedGiant, Lead::Bot), pod);
        assert_eq!(heads.players.len(), 4);
        assert!(heads.two_heads(0, 1) && heads.two_heads(2, 3) && !heads.two_heads(1, 2));
    }
}
