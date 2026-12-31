//! N-player Commander pods for bot self-play — the format's smoke test.
//!
//! [`crate::recommend`]'s play loop is two-seat by signature (`[Pilot; 2]`,
//! `build_match_template(seat0, seat1)`), and a Commander game is three or four
//! seats with a command zone seated before the first draw. This module is the
//! N-seat sibling: same fixed points (`stop_reason`, `STALE_ROUNDS`, the
//! settled-state adoption), same seeded-shuffle discipline, different arity.
//!
//! It is not on the 2-player throughput path and does not touch it.

/// The deck lists and their table are a crate of their own, `crabomination_decks`: 220,000 lines that every engine edit read again.
pub use crabomination_decks::{PodDeck, decks, target_decks};
mod controlled;
pub(crate) mod fuzz;
mod person;
mod no_win;
pub mod power;
mod power_table;
pub mod probe;
mod reload;
mod salt;
mod variant;
mod view_probe;

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};

use crate::cube::CardFactory;
use crate::game::GameState;
use crate::player::Player;
use crate::recommend::{ActionCensus, Pilot, StopReason, stop_reason};
use crate::server::bot::Bot;

/// The total-action backstop, as a multiple of the play budget: a game that
/// passes this many times per allowed play is stuck, whatever its plays say.
/// Passes run ~10-65 per play from four seats to thirty-four.
const PASSES_PER_PLAY_BACKSTOP: usize = 200;

/// Consecutive priority passes with no play between them that call a game an
/// action cap: a mandatory trigger loop that makes progress (a life total
/// growing every pass) never repeats a board, so the loop watch can't name
/// it, and the play-count backstop above let one 8-seat game pass 1.6 M
/// times — 90 minutes on the audit build (Golgari Grave-Troll under Out of
/// the Tombs and Moldervine Reclamation, fuzzed seed 19200324, game 7). A
/// legal trigger chain is far shorter: the board cap stops a stack at
/// `MAX_STACK_ITEMS` long before.
const PASS_STREAK_CAP: usize = 50_000;

/// One finished pod game.
#[derive(Debug, Clone, Copy)]
pub struct PodOutcome {
    /// The surviving seat, or `None` for a draw or an undecided game.
    pub winner: Option<usize>,
    pub actions: usize,
    /// The accepted actions that were not a priority pass. Passes are
    /// ~90 % of a 34-seat game (every stack item and step waits on every
    /// live seat), so they grow with seats squared; plays grow with seats.
    pub plays: usize,
    pub turns: u32,
    pub stop: StopReason,
}

/// What a batch of pod games did. The Commander smoke test's whole report:
/// a panic aborts the process, so everything here is about the games that
/// finished and the ones that did not decide.
#[derive(Debug, Default, Clone)]
pub struct PodTally {
    pub games: u32,
    /// Wins by seat index.
    pub wins: Vec<u32>,
    /// `is_game_over()` with no winner (CR 104.4 draw).
    pub draws: u32,
    /// Ran out of the action budget.
    pub action_capped: u32,
    /// Blew past `MAX_BATTLEFIELD`.
    pub board_capped: u32,
    /// [`crate::recommend::STALE_ROUNDS`] rounds with no bot able to move.
    pub no_legal_move: u32,
    pub total_turns: u64,
    pub total_actions: u64,
    pub total_plays: u64,
    /// The single longest game's `(actions, turns)` — a cap is read against
    /// this: a capped game near it is a long game, one far below it a loop.
    pub longest: (usize, u32),
    /// `(game index, turns, actions)` of every undecided game, so a stall can
    /// be replayed (`bot_ladder --commander --first I --games 1`).
    pub undecided_games: Vec<(u32, u32, usize)>,
}

impl PodTally {
    fn record(&mut self, index: u32, o: &PodOutcome) {
        self.games += 1;
        self.total_turns += u64::from(o.turns);
        self.total_actions += o.actions as u64;
        self.total_plays += o.plays as u64;
        self.longest = self.longest.max((o.actions, o.turns));
        if !(o.stop == StopReason::GameOver && o.winner.is_some()) {
            self.undecided_games.push((index, o.turns, o.actions));
        }
        match o.stop {
            StopReason::GameOver => match o.winner {
                Some(s) => {
                    if let Some(n) = self.wins.get_mut(s) {
                        *n += 1;
                    }
                }
                None => self.draws += 1,
            },
            StopReason::ActionCap => self.action_capped += 1,
            StopReason::BoardCap => self.board_capped += 1,
            StopReason::NoLegalMove => self.no_legal_move += 1,
        }
    }

    /// Games that ended without a winner, for any reason. The number the
    /// smoke test watches.
    pub fn undecided(&self) -> u32 {
        self.draws + self.action_capped + self.board_capped + self.no_legal_move
    }

    /// Fold another worker's tally in. Order-independent, so the smoke
    /// test's thread split does not change what it reports.
    pub fn merge(&mut self, other: &PodTally) {
        self.games += other.games;
        if self.wins.len() < other.wins.len() {
            self.wins.resize(other.wins.len(), 0);
        }
        for (a, b) in self.wins.iter_mut().zip(&other.wins) {
            *a += b;
        }
        self.draws += other.draws;
        self.action_capped += other.action_capped;
        self.board_capped += other.board_capped;
        self.no_legal_move += other.no_legal_move;
        self.total_turns += other.total_turns;
        self.total_actions += other.total_actions;
        self.total_plays += other.total_plays;
        self.longest = self.longest.max(other.longest);
        self.undecided_games.extend_from_slice(&other.undecided_games);
        self.undecided_games.sort_unstable();
    }

    pub fn mean_turns(&self) -> f64 {
        if self.games == 0 { 0.0 } else { self.total_turns as f64 / f64::from(self.games) }
    }
}

/// `seats` decks for a pod, cycling [`target_decks`] when there are fewer
/// lists than seats. A pod of identical lists is still a valid smoke test —
/// mirror pods are what the two-player ladder uses for the same reason.
pub fn pod_field(seats: usize) -> Vec<PodDeck> {
    let decks = target_decks();
    (0..seats).map(|i| decks[i % decks.len()]).collect()
}

/// An unshuffled N-seat Commander state with every library loaded and every
/// command zone seated — the clone-me template for [`play_one_pod_game`].
///
/// `apply_format` runs before the commanders are seated so the 40-life and
/// multiplayer-draw rules are in place when the zone is populated.
pub fn build_pod_template(decks: &[PodDeck]) -> GameState {
    let seats: Vec<SeatDeck<'_>> = decks.iter().map(SeatDeck::from).collect();
    build_pod_template_from(&seats)
}

/// One seat's Commander deck by reference — a [`PodDeck`], or a list the
/// caller owns (a decklist imported in the client). Same shape and same
/// 100-card contract as [`PodDeck`]; it just doesn't have to be `'static`.
#[derive(Clone, Copy)]
pub struct SeatDeck<'a> {
    pub commanders: &'a [CardFactory],
    pub main: &'a [CardFactory],
}

impl From<&PodDeck> for SeatDeck<'static> {
    fn from(d: &PodDeck) -> Self {
        SeatDeck { commanders: d.commanders, main: d.main }
    }
}

/// [`build_pod_template`] over arbitrary seat decks, so a pod can seat a
/// player's own list beside the stock [`target_decks`].
pub fn build_pod_template_from(decks: &[SeatDeck<'_>]) -> GameState {
    let players = (0..decks.len()).map(|i| Player::new(i, format!("Seat {i}"))).collect();
    let mut g = GameState::new(players);
    g.apply_format(crate::format::Format::Commander);
    for (seat, deck) in decks.iter().enumerate() {
        for &f in deck.main {
            g.add_card_to_library(seat, crate::cube::card_arc(f));
        }
        g.seat_commanders(seat, deck.commanders.iter().map(|f| f()).collect());
        g.players[seat].starting_deck_size = (deck.main.len() + deck.commanders.len()) as u32;
        if deck.commanders.iter().chain(deck.main).any(|f| opens_attractions(&f())) {
            g.seat_attraction_deck(seat, POD_ATTRACTIONS.iter().map(|f| f()).collect());
        }
        g.players[seat].wants_ui = true;
    }
    g
}

/// CR 718.2 — the Attraction deck a pod seat brings when its deck opens
/// Attractions: every Attraction in the catalog, one of each name (CR
/// 717.2a: at least ten). EDHREC's averages list no Attraction deck, so
/// without this Myra the Magnificent, Draconian Gate-Bot and the other
/// "open an Attraction" cards did nothing in pods. Shuffled per game beside
/// the library.
const POD_ATTRACTIONS: &[CardFactory] = &[
    crate::catalog::balloon_stand,
    crate::catalog::bounce_chamber,
    crate::catalog::bumper_cars,
    crate::catalog::clown_extruder,
    crate::catalog::concession_stand,
    crate::catalog::costume_shop,
    crate::catalog::foam_weapons_kiosk,
    crate::catalog::fortune_teller,
    crate::catalog::information_booth,
    crate::catalog::kiddie_coaster,
    crate::catalog::roller_coaster,
    crate::catalog::merry_go_round,
    crate::catalog::spinny_ride,
    crate::catalog::trash_bin,
    crate::catalog::swinging_ship,
    crate::catalog::pick_a_beeble,
];

/// Whether any of `d`'s abilities (either face) opens an Attraction.
fn opens_attractions(d: &crate::card::CardDefinition) -> bool {
    let hit = |e: &crate::effect::Effect| e.any_nested(&|e| matches!(e, crate::effect::Effect::OpenAnAttraction));
    hit(&d.effect)
        || d.triggered_abilities.iter().any(|t| hit(&t.effect))
        || d.activated_abilities.iter().any(|a| hit(&a.effect))
        || d.loyalty_abilities.iter().any(|a| hit(&a.effect))
        || d.back_face.as_deref().is_some_and(opens_attractions)
}

/// Play one seeded pod game from a prebuilt template.
///
/// The seat loop is [`crate::recommend`]'s, generalised past two seats: poll
/// each live seat in turn, adopt the bot's settled state when it hands one
/// back, and stop on the first of game-over / action cap / board cap /
/// staleness that [`stop_reason`] reports.
pub fn play_one_pod_game(
    template: &GameState,
    pilots: &[Pilot],
    max_actions: usize,
    seed: u64,
) -> PodOutcome {
    play_one_pod_game_censused(template, pilots, max_actions, seed, None)
}

/// CR 733.1b / 733.2a — an optional loop repeats as often as its player
/// chooses. Past this many activations of one ability of one permanent in a
/// turn, the bot is in a loop it cannot price (Woe Strider / Prowling
/// Geistcatcher / Gravespawn Sovereign: 2,723 scries in one main phase), so
/// its next one is a pass. Casts of one card count the same way: a cast its
/// own answer made illegal is rewound (CR 734.1) and can be re-cast until the
/// cap (Launch the Fleet, 643 casts in a turn). Pods only.
const POD_SAME_ACTIVATION_PER_TURN: u32 = 64;

/// Casts per turn of a legend whose name the seat already controls. The copy
/// dies to the legend rule (CR 704.5j), so each cast is net zero unless a
/// recursion engine pays it back (Scrap Trawler + The Eternity Elevator +
/// Liberator: 64 casts a name per turn, one 8-seat game ran for hours). Pods
/// only.
const POD_DUPLICATE_LEGEND_CASTS_PER_TURN: u32 = 2;

/// This turn's activation counts by (seat, source, ability index; a cast is
/// index `usize::MAX`), and casts again by (seat, card name); see
/// [`POD_SAME_ACTIVATION_PER_TURN`].
#[derive(Default)]
struct RepeatGuard {
    turn: u32,
    seen: Vec<(usize, crate::card::CardId, usize, u32)>,
    /// Casts and equips by name: a free creature that dies and comes back to
    /// hand spreads its loop over every copy (Shadowborn Apostle under
    /// Edgewalker and Athreos, God of Passage: 760 casts over sixteen copies in
    /// one turn, none past the per-card cap), and so does an army of token
    /// Equipment (351 Improvised Arsenal copies, 821 equips, 31967 8 seats
    /// game 325). Keyed by (seat, name, pseudo-index).
    names: Vec<(usize, &'static str, usize, u32)>,
    /// Duplicate-legend casts by (seat, name); see
    /// [`POD_DUPLICATE_LEGEND_CASTS_PER_TURN`].
    legends: Vec<(usize, &'static str, u32)>,
    /// Accepted optional target picks by (seat, source name); see
    /// [`RepeatGuard::admit_optional_pick`].
    picks: Vec<(usize, &'static str, u32)>,
}

impl RepeatGuard {
    /// A new turn clears every count.
    fn roll(&mut self, turn: u32) {
        if turn != self.turn {
            self.turn = turn;
            self.seen.clear();
            self.names.clear();
            self.legends.clear();
            self.picks.clear();
        }
    }

    /// CR 733.1b / 733.2a — count an accepted "up to one target" pick of a trigger
    /// from a source named `name`; `false` past [`POD_SAME_ACTIVATION_PER_TURN`]
    /// this turn, and the seat declines. Token copies share the name, so a
    /// copy-and-blink loop (Preston, the Vanisher + Wispweaver Angel: 17,000
    /// blinks in one end step, seed 29552 game 105) stops.
    fn admit_optional_pick(&mut self, turn: u32, seat: usize, name: &'static str) -> bool {
        self.roll(turn);
        let n = match self.picks.iter_mut().find(|r| r.0 == seat && r.1 == name) {
            Some(r) => {
                r.2 += 1;
                r.2
            }
            None => {
                self.picks.push((seat, name, 1));
                1
            }
        };
        n <= POD_SAME_ACTIVATION_PER_TURN
    }

    /// Count a cast of a legend `seat` already controls a copy of; `false`
    /// past [`POD_DUPLICATE_LEGEND_CASTS_PER_TURN`] this turn.
    fn admit_duplicate_legend(&mut self, turn: u32, seat: usize, name: &'static str) -> bool {
        self.roll(turn);
        let n = match self.legends.iter_mut().find(|r| r.0 == seat && r.1 == name) {
            Some(r) => {
                r.2 += 1;
                r.2
            }
            None => {
                self.legends.push((seat, name, 1));
                1
            }
        };
        n <= POD_DUPLICATE_LEGEND_CASTS_PER_TURN
    }

    /// Count `action` for `seat`; `false` once it is past the per-turn cap.
    #[cfg(test)]
    fn admit(&mut self, turn: u32, seat: usize, action: &crate::game::GameAction) -> bool {
        self.admit_named(turn, seat, action, None)
    }

    /// [`Self::admit`], with `name` the cast card's when the action is a
    /// cast.
    fn admit_named(
        &mut self,
        turn: u32,
        seat: usize,
        action: &crate::game::GameAction,
        name: Option<&'static str>,
    ) -> bool {
        use crate::game::GameAction as A;
        // The activations with their own action carry a pseudo-index under
        // the cast's `usize::MAX`: a free Equip (Puresteel Paladin) moved one
        // Equipment between two creatures 401 times in a turn (sweep 306001).
        let (card_id, ability_index) = match *action {
            A::ActivateAbility { card_id, ability_index, .. }
            | A::ActivateAbilityWaterbend { card_id, ability_index, .. } => (card_id, ability_index),
            A::Equip { equipment, .. } => (equipment, usize::MAX - 1),
            A::Reconfigure { equipment, .. } => (equipment, usize::MAX - 2),
            A::Crew { vehicle, .. } => (vehicle, usize::MAX - 3),
            A::Saddle { mount, .. } => (mount, usize::MAX - 4),
            // CR 702.49 — one seat's ninjutsus count together: Moon-Circuit
            // Hacker and Mistblade Shinobi returned each other ~330 times in a
            // declare-blockers step, each entry investigating under Academy
            // Manufactor (its Treasure paid the next {U}; 7 seats 32274 game
            // 174, board cap).
            A::Ninjutsu { .. } => (crate::card::CardId(0), usize::MAX - 5),
            _ => match action.cast_card_id() {
                Some(id) => (id, usize::MAX),
                None => return true,
            },
        };
        self.roll(turn);
        if let Some(name) = name.filter(|_| ability_index >= usize::MAX - 1) {
            let n = match self.names.iter_mut().find(|r| r.0 == seat && r.1 == name && r.2 == ability_index) {
                Some(r) => {
                    r.3 += 1;
                    r.3
                }
                None => {
                    self.names.push((seat, name, ability_index, 1));
                    1
                }
            };
            if n > POD_SAME_ACTIVATION_PER_TURN {
                return false;
            }
        }
        let key = (seat, card_id, ability_index);
        let n = match self.seen.iter_mut().find(|r| (r.0, r.1, r.2) == key) {
            Some(r) => {
                r.3 += 1;
                r.3
            }
            None => {
                self.seen.push((seat, card_id, ability_index, 1));
                1
            }
        };
        n <= POD_SAME_ACTIVATION_PER_TURN
    }
}

/// CR 733.2a — `action` accepting an optional pick of the pending decision:
/// an "up to one target" (Wispweaver Angel's blink) or a non-empty answer to
/// a min-0 card pick (Kodama of the East Tree's put from hand). Names the
/// source and the answer that declines it.
fn accepted_optional_pick(
    g: &GameState,
    action: &crate::game::GameAction,
) -> Option<(&'static str, crate::decision::DecisionAnswer)> {
    use crate::decision::{Decision, DecisionAnswer as A};
    let crate::game::GameAction::SubmitDecision(answer) = action else { return None };
    let (source, decline) = match (&g.pending_decision.as_ref()?.decision, answer) {
        (Decision::ChooseTarget { source, optional: true, .. }, A::Target(_)) => (*source, A::DeclineTarget),
        (Decision::ChooseCards { source, min: 0, .. }, A::Cards(ids)) if !ids.is_empty() => {
            (*source, A::Cards(Vec::new()))
        }
        _ => return None,
    };
    Some((g.find_card_anywhere(source)?.definition.name, decline))
}

/// [`crate::recommend::TOKEN_DOUBLER_CEILING`], the pod loop's name for it.
const POD_TOKEN_DOUBLER_CEILING: u32 = crate::recommend::TOKEN_DOUBLER_CEILING;

/// An activation or cast the bot picked that would carry the battlefield past
/// the board gate — its tokens under the seat's doublers (CR 614.13), or token
/// copies of a doubler or tripler that take the seat to
/// [`POD_TOKEN_DOUBLER_CEILING`] doublings. Romana II copying a token Mondrak,
/// Glory Dominus each turn ran an eight-seat pod to 901 Mondraks (seed 990872,
/// game 5); Quantum Misalignment copying Ojer Taq under Anointed Procession made
/// six triplers, and the rebound's next copy 1,458 Lorans (seed 2811128).
/// Equipping a recurring token copier (Helm of the Host) to a doubler or
/// tripler is the same spiral on a mandatory trigger: Helm on Ojer Taq made 30
/// triplers and 938 Cat Beasts (3 seats, `--pod-decks 2101,360,779 --seed
/// 29780 --first 117`). The loop plays a pass instead; mana abilities are
/// never gated.
/// `seat` controls a "whenever you sacrifice" token mint (Nuka-Cola Vending
/// Machine's Treasure per Food).
fn sacrifice_mints(g: &GameState, seat: usize) -> bool {
    g.battlefield.iter().filter(|c| c.controller == seat).flat_map(|c| c.definition.triggered_abilities.iter()).any(|t| {
        t.event.kind == crate::card::EventKind::PermanentSacrificed
            && t.event.scope == crate::card::EventScope::YourControl
            && t.effect.any_nested(&|e| {
                matches!(e, crate::effect::Effect::CreateToken { .. } | crate::effect::Effect::CreateTokenCopyOf { .. })
            })
    })
}

/// CR 614.13 — `copies` token copies of the doubler `id` for `seat`, each
/// under the doublings the ones before it added, reach
/// [`POD_TOKEN_DOUBLER_CEILING`] (one copy is `token_copy_is_runaway_doubler`).
fn cast_copies_compound(g: &GameState, seat: usize, id: crate::card::CardId, copies: u32) -> bool {
    let Some(w) = g.battlefield_find(id).map(GameState::token_multiplier_weight).filter(|w| *w > 0) else {
        return false;
    };
    let mut d = g.token_doubling_equivalents(seat);
    for _ in 0..copies {
        d = d.saturating_add(w.saturating_mul(1u32 << d.min(POD_TOKEN_DOUBLER_CEILING)));
        if d >= POD_TOKEN_DOUBLER_CEILING {
            return true;
        }
    }
    false
}

fn token_blowup(g: &GameState, seat: usize, action: &crate::game::GameAction) -> bool {
    use crate::effect::{Effect, Selector};
    use crate::game::GameAction;
    if let GameAction::Equip { equipment, target } = action {
        return g.battlefield_find(*target).is_some_and(GameState::multiplies_tokens)
            && g.battlefield_find(*equipment).is_some_and(|eq| GameState::copies_its_host(&eq.definition));
    }
    // CR 603.6a / 400.7 — an "up to one target" blink trigger's pick prices
    // the returning card's entering mints: Airbender Ascension's end-step
    // blink of a nontoken Exalted Sunborn fed Preston, the Vanisher under ten
    // Sunborn tokens, 1,024 copies (7 seats 32325 game 187).
    if let GameAction::SubmitDecision(crate::decision::DecisionAnswer::Target(crate::game::Target::Permanent(t))) = action
        && let Some(pd) = g.pending_decision.as_ref()
        && let crate::decision::Decision::ChooseTarget { source, optional: true, .. } = &pd.decision
    {
        let blinks = |e: &Effect| {
            e.any_nested(&|e| {
                matches!(
                    e,
                    Effect::ExileAndReturnToOwner { .. }
                        | Effect::ExileAndReturnUnderYourControl { .. }
                        | Effect::ExileReturnToOwnerNextEndStep { .. }
                        | Effect::ExileReturnAtOwnersNextEndStep { .. }
                        | Effect::ExileReturnNextEndStep { .. }
                        | Effect::ExileReturnAtYourNextUpkeep { .. }
                )
            }) || (e.any_nested(&|e| matches!(e, Effect::Exile { what: Selector::Target(0) }))
                && e.any_nested(&|e| {
                    matches!(e, Effect::Move { what: Selector::Target(0), to: crate::effect::ZoneDest::Battlefield { .. } })
                }))
        };
        return g.find_card_anywhere(*source).is_some_and(|s| s.definition.triggered_abilities.iter().any(|tr| blinks(&tr.effect)))
            && g.battlefield_find(*t).is_some_and(|c| {
                g.battlefield.len() as i64 + g.reentry_mint(c, c.owner) > crate::recommend::BOARD_GATE as i64
            });
    }
    let chosen_modes;
    let no_target = None;
    let (card_id, target, effect, x_value, entering) = match action {
        // CR 601.2 — a "you may cast it without paying its mana cost" pick off
        // a reveal is priced as the cast: Cosmic Cube cast Second Harvest over
        // three Adrix and Nev tokens (19 doublers), then Koma, Cosmos Serpent,
        // whose next upkeep was 2^19 Coils (6 seats 32271 game 1870).
        GameAction::SubmitDecision(crate::decision::DecisionAnswer::Cards(ids)) => {
            let ([id], Some(pd)) = (ids.as_slice(), g.pending_decision.as_ref()) else { return false };
            let crate::decision::Decision::ChooseCards { prompt, min: 0, .. } = &pd.decision else { return false };
            if !prompt.contains("without paying") || g.players.get(seat).is_none_or(|p| p.commanders.is_empty()) {
                return false;
            }
            let Some(c) = g.find_card_anywhere(*id) else { return false };
            (*id, &no_target, &c.definition.effect, None, c.definition.is_permanent().then_some(c))
        }
        GameAction::ActivateAbility { card_id, ability_index, target, x_value, .. } => {
            let Some(ab) = g.battlefield_find(*card_id).and_then(|c| c.definition.activated_abilities.get(*ability_index))
            else {
                return false;
            };
            // CR 614.13 — a self-sacrifice cost fires "whenever you sacrifice"
            // mints: cracking Clues under Nuka-Cola, Academy Manufactor,
            // Anointed Procession and Peregrin Took netted ~8 tokens a crack
            // to 1,000 permanents (8 seats 31999 game 759).
            // A mintless sacrifice never holds: past the gate the bare sum
            // refused every Clue or fetchland crack.
            if ab.sac_cost
                && let d = g.sacrifice_token_estimate(seat, *card_id)
                && d > 0
                && g.battlefield.len() as i64 + d > crate::recommend::BOARD_GATE as i64
            {
                return true;
            }
            // A "sacrifice N [filter]" cost the same way, priced on the first
            // fodder (Bosco's Food under Nuka-Cola, Academy Manufactor, Doubling
            // Season and Peregrin Took: 996 permanents, 5 seats 32040 game 586).
            if let Some((filter, n)) = &ab.sac_other_filter {
                let fodder = g.battlefield.iter().find(|c| {
                    c.controller == seat
                        && c.id != *card_id
                        && g.evaluate_requirement_static(filter, &crate::game::Target::Permanent(c.id), seat, Some(*card_id))
                });
                if let Some(f) = fodder {
                    let each = g.sacrifice_token_estimate(seat, f.id);
                    if each > 0 && g.battlefield.len() as i64 + each * (*n).max(1) as i64 > crate::recommend::BOARD_GATE as i64 {
                        return true;
                    }
                }
            }
            // CR 605.1a — past the gate, paying the mana cost can sacrifice
            // minting mana sources: Ninja Pizza's Foods under Nuka-Cola
            // Vending Machine, Peregrin Took, Bilbo and Doubling Season netted
            // ~13 permanents a Quina activation, 55 to 1,025 in one turn (7
            // seats 32211 game 1324).
            if g.battlefield.len() >= crate::recommend::BOARD_GATE && ab.mana_cost.cmc() > 0 && sacrifice_mints(g, seat) {
                return true;
            }
            (*card_id, target, &ab.effect, *x_value, None)
        }
        // Elspeth, Storm Slayer's +1 under eight Mondraks made 512 Soldiers a
        // go (2 seats, `--pod-decks 1081,3517 --seed 31157 --first 444`).
        GameAction::ActivateLoyaltyAbility { card_id, ability_index, target, x_value } => {
            let Some(ab) = g.battlefield_find(*card_id).and_then(|c| c.definition.loyalty_abilities.get(*ability_index))
            else {
                return false;
            };
            (*card_id, target, &ab.effect, *x_value, None)
        }
        GameAction::CastSpell { card_id, target, x_value, .. } => {
            // CR 614.13 — Vesuvan Duplimancy copies the single permanent a
            // spell targets: aiming any spell at a doubler past the ceiling
            // is the copy-spiral the gate below stops (seed 31154 / 8 / 594's
            // Extravagant Replication twin).
            // Orvar, the All-Form copies "one of those" targets too, and each
            // copier's copy lands under the doublings the earlier ones made:
            // Quasiduplicate on Mondrak beside two Mondraks and three Orvars
            // made 11 Mondraks, 735 Knights (4 seats 32241 game 2607).
            if let Some(crate::game::Target::Permanent(t)) = target {
                fn reads_cast_target(s: &Selector) -> bool {
                    match s {
                        Selector::CastSpellTarget(_) | Selector::AllCastSpellTargets => true,
                        Selector::MatchingAmong { inner, .. } | Selector::TakeGreatestManaValue { inner, .. } => {
                            reads_cast_target(inner)
                        }
                        _ => false,
                    }
                }
                let copiers = g
                    .battlefield
                    .iter()
                    .filter(|p| p.controller == seat)
                    .flat_map(|p| p.definition.triggered_abilities.iter())
                    .filter(|tr| {
                        tr.effect.any_nested(&|e| match e {
                            Effect::CreateTokenCopyOf { source, .. } => reads_cast_target(source),
                            // Orvar asks which of them, then copies the pick.
                            Effect::ChooseOneAmong { what, chosen, .. } => {
                                reads_cast_target(what)
                                    && chosen.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. }))
                            }
                            _ => false,
                        })
                    })
                    .count() as u32;
                if copiers > 0 && (g.token_copy_is_runaway_doubler(seat, *t) || cast_copies_compound(g, seat, *t, copiers)) {
                    return true;
                }
            }
            let Some(c) = g.players.get(seat).and_then(|p| p.hand.iter().find(|c| c.id == *card_id)) else {
                return false;
            };
            // Equip's spiral as an Aura: Followed Footsteps on a doubler copies
            // it each upkeep, every copy under the last (Helm of the Host's).
            if let Some(crate::game::Target::Permanent(t)) = target
                && GameState::copies_its_host(&c.definition)
                && g.battlefield_find(*t).is_some_and(GameState::multiplies_tokens)
            {
                return true;
            }
            (*card_id, target, &c.definition.effect, *x_value, c.definition.is_permanent().then_some(c))
        }
        // A commander cast from the command zone is priced as a hand cast.
        GameAction::CastFromCommandZone { card_id, target, x_value, .. } => {
            let Some(c) = g.players.get(seat).and_then(|p| p.command.iter().find(|c| c.id == *card_id)) else {
                return false;
            };
            (*card_id, target, &c.definition.effect, *x_value, c.definition.is_permanent().then_some(c))
        }
        // So is a graveyard / exile / alternative-cost cast: Quasiduplicate's
        // jump-start copied a Bard, King of Dale with three Bards out — 11
        // doublings, 979 Sidar Kondos (`--a dflt` 31982 5 seats game 78).
        // A spree / "choose N" cast is priced on the modes it chose: Kozilek's
        // Command's Spawn mode at X = 1,121 under Parallel Lives (32080 3
        // seats game 1392).
        GameAction::CastSpellSpree { card_id, spree_modes, target, x_value, .. } => {
            let Some(c) = g.players.get(seat).and_then(|p| p.hand.iter().find(|c| c.id == *card_id)) else {
                return false;
            };
            let pick = |n: usize, mode: &dyn Fn(usize) -> Effect| {
                Effect::Seq(spree_modes.iter().map(|&i| usize::from(i)).filter(|&i| i < n).map(mode).collect())
            };
            chosen_modes = match &c.definition.effect {
                Effect::Spree { modes } | Effect::Tiered { modes } => pick(modes.len(), &|i| modes[i].effect.clone()),
                Effect::ChooseModesCast { modes, .. } | Effect::ChooseModesByPoints { modes, .. } => {
                    pick(modes.len(), &|i| modes[i].clone())
                }
                e => e.clone(),
            };
            (*card_id, target, &chosen_modes, *x_value, c.definition.is_permanent().then_some(c))
        }
        // Every other cast of the card's own face, whatever its cost rider:
        // a convoked Of Herbs and Stewed Rabbit (chapter III, a Halfling per
        // Food over 270 Foods) and a convoked Anointed Procession beside it
        // were never priced (3 seats 32273 game 1452, board cap).
        GameAction::CastFlashback { card_id, target, x_value, .. }
        | GameAction::CastMayhem { card_id, target, x_value, .. }
        | GameAction::CastForetold { card_id, target, x_value, .. }
        | GameAction::CastPlotted { card_id, target, x_value, .. }
        | GameAction::CastSpellAlternative { card_id, target, x_value, .. }
        | GameAction::CastSpellGrantedAlternative { card_id, target, x_value, .. }
        | GameAction::CastSpellKicked { card_id, target, x_value, .. }
        | GameAction::CastSpellKickers { card_id, target, x_value, .. }
        | GameAction::CastSpellMultikicked { card_id, target, x_value, .. }
        | GameAction::CastSpellBuyback { card_id, target, x_value, .. }
        | GameAction::CastSpellEntwine { card_id, target, x_value, .. }
        | GameAction::CastGift { card_id, target, x_value, .. }
        | GameAction::CastSpellCasualty { card_id, target, x_value, .. }
        | GameAction::CastSpellBargain { card_id, target, x_value, .. }
        | GameAction::CastSpellSpliced { card_id, target, x_value, .. }
        | GameAction::CastSpellSacrificeReduce { card_id, target, x_value, .. }
        | GameAction::CastSpellSquad { card_id, target, x_value, .. }
        | GameAction::CastSpellReplicate { card_id, target, x_value, .. }
        | GameAction::CastSpellConspire { card_id, target, x_value, .. }
        | GameAction::CastSpellConvoke { card_id, target, x_value, .. }
        | GameAction::CastSpellWaterbend { card_id, target, x_value, .. }
        | GameAction::CastSpellDelve { card_id, target, x_value, .. }
        | GameAction::CastSpellConvokeDelve { card_id, target, x_value, .. }
        | GameAction::CastHarmonize { card_id, target, x_value, .. }
        | GameAction::CastRetrace { card_id, target, x_value, .. }
        | GameAction::CastEscape { card_id, target, x_value, .. }
        | GameAction::CastFlashbackTap { card_id, target, x_value, .. }
        | GameAction::CastFromZoneWithoutPaying { card_id, target, x_value, .. } => {
            let Some(c) = g.find_card_anywhere(*card_id).filter(|c| c.owner == seat) else { return false };
            (*card_id, target, &c.definition.effect, *x_value, c.definition.is_permanent().then_some(c))
        }
        _ => return false,
    };
    // CR 707.10f — a copy of a permanent spell is a token mint too; so is a
    // mill under "whenever you mill" mints (`effect_token_estimate`'s arm).
    let mints = |e: &Effect| {
        e.any_nested(&|e| {
            matches!(
                e,
                Effect::CreateToken { .. }
                    | Effect::CreateTokenCopyOf { .. }
                    | Effect::Mill { .. }
                    | Effect::CopySpell { .. }
                    | Effect::CopySpellMayChooseTargets { .. }
                    | Effect::CopySpellWithRiders { .. }
            )
        })
    };
    // A permanent spell's own "when this enters" mint counts with the cast
    // (Farmer Cotton's X Halflings and X Foods), and the cast's X reaches the
    // estimate: before, every X token spell was priced at X = 0. So does an
    // upkeep mint, which fires before its controller's next turn whatever
    // they do: Koma, Cosmos Serpent cast under eleven Adrix and Nev copies
    // made 998 Coils at the next upkeep (31962 7 seats game 1486).
    let mint_trigger = |t: &&crate::card::TriggeredAbility| {
        (t.event.kind == crate::card::EventKind::EntersBattlefield
            && t.event.scope == crate::card::EventScope::SelfSource
            || t.event.kind == crate::card::EventKind::StepBegins(crate::game::TurnStep::Upkeep))
            && mints(&t.effect)
    };
    let etb_mints = || entering.into_iter().flat_map(|c| c.definition.triggered_abilities.iter()).filter(mint_trigger);
    // A cast also fires the seat's "whenever you cast" mints: Parallel Lives
    // cast under Song of the Worldsoul populated an Ojer Taq into the board cap
    // (`--a dflt` 32062 6 seats game 581).
    let cast_mints = if matches!(action, GameAction::ActivateAbility { .. } | GameAction::ActivateLoyaltyAbility { .. }) {
        0
    } else {
        g.you_cast_token_estimate(seat)
    };
    // CR 707.2 — a blink re-enters uncast, so an entering-copy trigger
    // (Preston, the Vanisher) copies a blinked doubler (6 seats 32101 game 815).
    // An opponent's doubler returns to its owner, under the owner's copiers:
    // The Eternal Wanderer's +1 on an Exalted Sunborn beside its owner's
    // Preston made 987 Sunborns at the return (4 seats 32355 game 1363).
    let more = action.targets().1;
    let blink_runs_away = |id: crate::card::CardId| {
        g.blink_copy_runs_away(seat, id) || g.battlefield_find(id).is_some_and(|c| c.controller != seat && g.blink_copy_runs_away(c.controller, id))
    };
    if GameState::effect_blinks(effect) && target.iter().chain(more).any(|t| matches!(t, crate::game::Target::Permanent(id) if blink_runs_away(*id)))
    {
        return true;
    }
    // CR 603.10a — removing a permanent fires its controller's leave mints.
    if target.iter().chain(more).any(|t| g.removal_mint_runs_away(effect, t)) {
        return true;
    }
    let mut ctx = crate::game::effects::EffectContext::for_ability(card_id, seat, target.clone());
    ctx.source = Some(card_id);
    ctx.x_value = x_value.unwrap_or(0);
    // CR 603.10a — counters on a power-counting leave minter (Nadier) grow
    // the tokens its leave makes.
    if target.iter().chain(more).any(|t| g.counter_mint_runs_away(effect, &ctx, t)) {
        return true;
    }
    // CR 305.2 / 603.2 — each land the effect puts onto the battlefield fires
    // the seat's landfall mints: Nissa, Who Shakes the World's -8 fetched
    // Forests one by one under 299 Scute Swarms, 4,042 triggers (4 seats 32101
    // game 85). `landfall_token_estimate` reads 0 on a small board.
    let lands = g.effect_land_entry_estimate(effect, &ctx);
    let landfall = if lands > 0 { lands.saturating_mul(g.landfall_token_estimate(seat)) } else { 0 };
    if let Some(c) = entering
        && !matches!(action, GameAction::ActivateAbility { .. } | GameAction::ActivateLoyaltyAbility { .. })
        && GameState::token_multiplier_weight(c) > 0
        && g.multiplier_cast_copies_run_away(seat, c, g.cast_copy_estimate(seat, c))
    {
        return true;
    }
    // CR 603.7 / 707.2 — an entering copier cast while a flickered doubler of
    // the seat waits in exile copies it as it comes back: Semester's End and
    // Eerie Interlude took Exalted Sunborn, Preston, the Vanisher was cast, and
    // the end step made 11 Sunborns, then 846 Skyclave Apparitions (8 seats
    // 32301 game 2626).
    if let Some(c) = entering
        && c.definition.triggered_abilities.iter().any(GameState::copies_entering_creatures)
        && g.doubler_awaits_return(seat)
    {
        return true;
    }
    // CR 603.2 — a step trigger on the cast permanent mints every turn it
    // stays: Nesting Dovehawk's beginning-of-combat populate under nine Exalted
    // Sunborns made 512 copies of a populating token a turn into an Authority
    // of the Consuls seat (8 seats 32304 game 63). A quarter of the gate a turn
    // is a runaway rate (`token_copy_of_runaway_minter`'s bound).
    if let Some(c) = entering {
        let mut sctx = crate::game::effects::EffectContext::for_ability(c.id, seat, None);
        sctx.source = Some(c.id);
        let per_turn = c
            .definition
            .triggered_abilities
            .iter()
            .filter(|t| matches!(t.event.kind, crate::card::EventKind::StepBegins(_)))
            .map(|t| g.effect_token_estimate(&t.effect, &sctx))
            .fold(0i64, i64::saturating_add);
        if per_turn >= (crate::recommend::BOARD_GATE / 4) as i64 {
            return true;
        }
    }
    // CR 714.2 / 714.3b — a Saga's chapters fire on their own once it lands:
    // Of Herbs and Stewed Rabbit's III (a Halfling per Food) cast over 270
    // Foods under three doublers board-capped two turns later (3 seats 32273
    // game 1452).
    let saga = entering.map_or(0, |c| g.saga_copy_mint(seat, c));
    // CR 707.10f — each copy of a permanent spell resolves into a token, mint
    // or not: Thought Vessel cast beside The Sixth Doctor under 286 Twinning
    // Staff tokens stacked 287 copies onto 886 permanents (5 seats 32316 game
    // 649).
    if let Some(c) = entering
        && !matches!(action, GameAction::ActivateAbility { .. } | GameAction::ActivateLoyaltyAbility { .. })
        && let copies = g.cast_copy_estimate(seat, c)
        && copies > 0
        && g.battlefield.len() as i64 + copies > crate::recommend::BOARD_GATE as i64
    {
        return true;
    }
    if !mints(effect) && etb_mints().next().is_none() && cast_mints == 0 && landfall == 0 && saga == 0 {
        return false;
    }
    // CR 603.2d — each ETB doubler fires the entering mint again (Hare
    // Apparent under Panharmonicon + Delney: three batches a cast).
    let fires = entering.map_or(1, |c| g.entering_etb_fires(seat, c));
    // CR 707.10 — and each copy a cast trigger makes of it (Thousand-Year Storm).
    let copies = match action {
        GameAction::ActivateAbility { .. } | GameAction::ActivateLoyaltyAbility { .. } => 0,
        _ => g.find_card_anywhere(card_id).map_or(0, |c| g.cast_copy_estimate(seat, c)),
    };
    let mut made = g.effect_token_estimate(effect, &ctx).saturating_mul(1 + copies)
        + etb_mints()
            .map(|t| {
                let n = g.effect_token_estimate(&t.effect, &ctx);
                if t.event.kind == crate::card::EventKind::EntersBattlefield { n.saturating_mul(fires) } else { n }
            })
            .sum::<i64>()
        + cast_mints
        + landfall
        // CR 707.10f — each copy of a Saga spell is a Saga token running its
        // own chapters: City of Death cast under 64 The Sixth Doctor tokens and
        // six Adrix and Nev was 65 Sagas (6 seats 32330 game 2435).
        + saga.saturating_mul(1 + copies);
    // CR 707.2 — a token copy carries the copied permanent's own mints: Romana
    // II copied a Koma, Cosmos Serpent token under six Mondraks, and the 64
    // Komas made 4,096 Coils at the next upkeep (FUZZ=100 32022 7 seats game 818).
    if let Some(crate::game::Target::Permanent(t)) = target
        && effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. }))
        && let Some(copied) = g.battlefield_find(*t)
    {
        let mut tctx = crate::game::effects::EffectContext::for_ability(copied.id, seat, None);
        tctx.source = Some(copied.id);
        let each: i64 = copied
            .definition
            .triggered_abilities
            .iter()
            .filter(mint_trigger)
            .map(|tr| g.effect_token_estimate(&tr.effect, &tctx))
            .sum();
        made = made.saturating_add(made.saturating_mul(each));
    }
    if g.battlefield.len() as i64 + made > crate::recommend::BOARD_GATE as i64 {
        return true;
    }
    let weight = match target {
        Some(crate::game::Target::Permanent(t)) => g.battlefield_find(*t).map_or(0, GameState::token_multiplier_weight),
        _ => 0,
    };
    if weight == 0 || !effect.any_nested(&|e| matches!(e, Effect::CreateTokenCopyOf { .. })) {
        return false;
    }
    let ceiling = i64::from(POD_TOKEN_DOUBLER_CEILING);
    let after = i64::from(g.token_doubling_equivalents(seat)) + made * i64::from(weight);
    // CR 702.144a / 702.78a — a demonstrated or conspired copy resolves first,
    // so the spell itself copies under every doubler that copy made:
    // Replication Technique on a Mondrak beside a Sakashima-Mondrak went 2 → 6
    // → 11 doublings, and the eleven-Mondrak seat's probe never returned (8
    // seats, seed 30030 game 819). Rally the Galadhrim's conspire is the same.
    let demonstrated = matches!(action, GameAction::CastSpell { .. })
        && g.players.get(seat).and_then(|p| p.hand.iter().find(|c| c.id == card_id)).is_some_and(|c| {
            c.definition.triggered_abilities.iter().any(|t| matches!(t.effect, Effect::Demonstrate))
                || c.definition.keywords.contains(&crate::card::Keyword::Conspire)
                    && g.battlefield.iter().filter(|p| p.controller == seat && !p.tapped && g.computed_is_creature(p)).count() >= 2
        });
    after >= ceiling || demonstrated && after + (1i64 << after.clamp(0, 30)) * i64::from(weight) >= ceiling
}

/// CR 104.4b / 733.2c — "loops that contain an optional action don't result
/// in a draw": the looping seat must choose differently. A seat whose library
/// is one Nexus of Fate drew, cast and shuffled it back each turn until the
/// turn watch drew the game (32080 3 seats game 231; 31615 7 seats game 1723).
/// Two samples short of that draw, an extra-turn cast is refused.
fn extends_optional_loop(g: &GameState, action: &crate::game::GameAction) -> bool {
    g.no_progress_watch.1 + 2 >= GameState::NO_PROGRESS_DRAW_REPEATS
        && action.cast_card_id().and_then(|id| g.find_card_anywhere(id)).is_some_and(|c| {
            c.definition.effect.any_nested(&|e| matches!(e, crate::effect::Effect::TakeExtraTurn { .. }))
        })
}

/// `CRAB_POD_TRACE=<n>`: from action `n` on, every accepted action of a pod
/// game on stderr — turn, step, stack depth, seat, action — and every
/// rejected one as a `REJECT` line with the engine's error. Names a capped
/// game's loop without a rebuild (`--first I --games 1` replays it).
fn pod_trace_from() -> Option<usize> {
    static FROM: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *FROM.get_or_init(|| std::env::var("CRAB_POD_TRACE").ok().and_then(|s| s.parse().ok()))
}

/// The action's `Debug`, then the name of every `CardId` it mentions; an
/// answer also names the ask it answers.
fn trace_line(g: &GameState, action: &crate::game::GameAction) -> String {
    let mut dbg = format!("{action:?}");
    if matches!(action, crate::game::GameAction::SubmitDecision(_))
        && let Some(d) = g.pending_decision.as_ref()
    {
        let ask = format!("{:?}", d.decision);
        // On a char boundary: a card name can carry "é" (Everett K. Ross,
        // Hapless Attaché) and a byte cut inside it panics.
        dbg = format!("{dbg} <- {}", &ask[..ask.floor_char_boundary(160)]);
    }
    let names: Vec<String> = dbg
        .split("CardId(")
        .skip(1)
        .filter_map(|rest| rest.split(')').next()?.parse::<u32>().ok())
        .map(|n| {
            let id = crate::card::CardId(n);
            g.find_card_anywhere(id).map_or_else(|| format!("{n}=?"), |c| format!("{n}={}", c.definition.name))
        })
        .collect();
    let mut dbg = if names.is_empty() { dbg } else { format!("{dbg} [{}]", names.join(", ")) };
    // An attack declaration carries the declarer's creature census, so an
    // attack stall reads without a probe: untapped able / tapped / sick.
    if let crate::game::GameAction::DeclareAttackers(_) = action {
        let seat = g.active_player_idx;
        let (mut able, mut tapped, mut sick) = (0, 0, 0);
        for c in g.battlefield.iter().filter(|c| c.controller == seat && g.computed_is_creature(c)) {
            if c.tapped {
                tapped += 1;
            } else if c.summoning_sick && !c.has_keyword(&crate::card::Keyword::Haste) {
                sick += 1;
            } else {
                able += 1;
            }
        }
        dbg = format!("{dbg} <creatures able {able} tapped {tapped} sick {sick}>");
    }
    // Name the stack's top object, so a trigger loop names its trigger.
    match g.stack.last() {
        Some(crate::game::StackItem::Trigger { source, .. }) => {
            let name = g.find_card_anywhere(*source).map_or("?", |c| c.definition.name);
            format!("{dbg} {{top: trigger of {name}}}")
        }
        Some(crate::game::StackItem::Spell { card, .. }) => format!("{dbg} {{top: {}}}", card.definition.name),
        None => dbg,
    }
}

/// The nontoken cards each seat owns, across every zone a card can be in (a
/// melded or merged permanent counts its component cards). A spell copy is a
/// token here (CR 707.10a). For the debug conservation invariant.
#[cfg(debug_assertions)]
fn owned_card_counts(g: &GameState) -> Vec<Vec<crate::card::CardId>> {
    let mut n = vec![Vec::new(); g.players.len()];
    let mut add = |c: &crate::card::CardInstance| {
        let mut parts: Vec<&crate::card::CardInstance> = c.component_cards().collect();
        if parts.is_empty() {
            parts.push(c);
        }
        for part in parts {
            if !part.is_token
                && !g.is_conjured(part.id)
                // CR 901.15b — a communal deck is the planar controller's, and passes on.
                && !((part.definition.is_plane() || part.definition.is_phenomenon()) && g.planar_deck_is_communal())
                && let Some(slot) = n.get_mut(part.owner)
            {
                slot.push(part.id);
            }
        }
    };
    g.battlefield.iter().for_each(&mut add);
    g.phased_out.iter().for_each(&mut add);
    g.exile.iter().for_each(&mut add);
    for si in g.stack.iter() {
        if let crate::game::types::StackItem::Spell { card, .. } = si {
            add(card);
        }
    }
    for p in g.players.iter() {
        for z in [&*p.graveyard, &*p.hand, &*p.library, &*p.command, &*p.ante, &*p.sideboard, &*p.attraction_deck, &*p.attraction_junkyard, &*p.contraption_deck, &*p.scrapyard, &*p.planar_deck, &*p.scheme_deck] {
            z.iter().for_each(&mut add);
        }
    }
    for ids in &mut n {
        ids.sort_unstable();
    }
    n
}

/// Which zone `id` is in, for an invariant's message. Debug-only.
#[cfg(debug_assertions)]
fn zone_label(g: &GameState, id: crate::card::CardId) -> &'static str {
    let has = |z: &[crate::card::CardInstance]| z.iter().any(|c| c.id == id);
    if g.battlefield_find(id).is_some() {
        "the battlefield"
    } else if g.battlefield.iter().any(|c| c.component_cards().any(|p| p.id == id)) {
        "a melded or merged permanent"
    } else if has(&g.phased_out)
        // A phased-out merged or melded permanent keeps its parts (Talon Gates
        // of Madara phasing out a mutated commander, seed 221030).
        || g.phased_out.iter().any(|c| c.component_cards().any(|p| p.id == id))
    {
        "phased out"
    } else if has(&g.exile) {
        "exile"
    } else if g.stack.iter().any(|si| matches!(si, crate::game::types::StackItem::Spell { card, .. } if card.id == id))
        // CR 608.2n — a spell is on the stack until it finishes resolving; one
        // paused on a decision (a legendary sorcery commander's Discover ask,
        // Ashaya's Enduring Bond) is carried by the resume, popped from `stack`.
        || g.pending_decision.as_ref().and_then(|d| d.held_spell()).is_some_and(|card| card.id == id)
    {
        "the stack"
    } else if g.players.iter().any(|p| has(&p.graveyard)) {
        "a graveyard"
    } else if g.players.iter().any(|p| has(&p.hand)) {
        "a hand"
    } else if g.players.iter().any(|p| has(&p.library)) {
        "a library"
    } else if g.players.iter().any(|p| has(&p.attraction_deck)) {
        "an Attraction deck"
    } else if g.players.iter().any(|p| has(&p.attraction_junkyard)) {
        "a junkyard"
    } else if g.players.iter().any(|p| has(&p.contraption_deck) || has(&p.scrapyard)) {
        "a Contraption deck or scrapyard"
    } else if g.players.iter().any(|p| has(&p.planar_deck) || has(&p.scheme_deck)) {
        "a planar or scheme deck"
    } else if g.players.iter().any(|p| has(&p.command)) {
        "a command zone"
    } else if let Some(zone) = {
        // Still a failure (CR 713.8: off the battlefield a melded or merged
        // card is its parts), but one that names where the shell went.
        let inside = |z: &[crate::card::CardInstance]| {
            z.iter().any(|c| c.component_cards().any(|p| p.id == id))
        };
        if inside(&g.exile) {
            Some("nowhere (inside a melded or merged card in exile)")
        } else if g.players.iter().any(|p| inside(&p.graveyard)) {
            Some("nowhere (inside a melded or merged card in a graveyard)")
        } else if g.players.iter().any(|p| inside(&p.hand) || inside(&p.library)) {
            Some("nowhere (inside a melded or merged card in a hand or library)")
        } else if g.players.iter().any(|p| inside(&p.command)) {
            Some("nowhere (inside a melded or merged card in a command zone)")
        } else {
            None
        }
    } {
        zone
    } else {
        "nowhere"
    }
}

/// The per-action commander invariants (debug pods): CR 903.3 a living
/// seat's commander is a card still in the game (a melded or merged one is in
/// its permanent); CR 903.8 the tax count never falls but to zero (Shedding Snake), and rises when a
/// commander goes from the command zone to the stack; CR 903.10a only a
/// commander deals commander damage. `seen` is each commander's zone and
/// count after the previous action.
#[cfg(debug_assertions)]
fn check_commanders(
    g: &GameState,
    seed: u64,
    actions: usize,
    seen: &mut Vec<(crate::card::CardId, &'static str, u32)>,
) {
    if g.is_game_over() {
        return;
    }
    for (i, p) in g.players.iter().enumerate().filter(|(_, p)| p.is_alive()) {
        for &cmd in &p.commanders {
            let zone = zone_label(g, cmd);
            let now = g.commander_cast_count.get(&cmd).copied().unwrap_or(0);
            let (was, before) = seen.iter().find(|s| s.0 == cmd).map_or(("unknown", 0), |s| (s.1, s.2));
            assert!(
                // A token made a commander ceases to exist like any other (its zone was never noted).
                !zone.starts_with("nowhere") || was == "unknown",
                "seed {seed}: p{i}'s commander {cmd:?} left {was} for {zone} (turn {}, {:?}, after {actions} actions; pending {:?})",
                g.turn_number,
                g.step,
                g.pending_decision.as_ref().map(|p| &p.decision),
            );
            assert!(
                (now >= before || now == 0) && (was != "a command zone" || zone != "the stack" || now > before),
                "seed {seed}: commander {cmd:?}'s cast count went {before} -> {now} moving from {was} to {zone} (turn {}, after {actions} actions)",
                g.turn_number,
            );
        }
    }
    if let Some(&(victim, id)) =
        // One replaced since (`MakeCommander`) dealt its damage as a commander.
        g.commander_damage
            .keys()
            .find(|(_, id)| !g.players.iter().any(|p| p.commanders.contains(id)) && !seen.iter().any(|s| s.0 == *id))
    {
        panic!("seed {seed}: p{victim} took commander damage from {id:?}, which is no commander (turn {})", g.turn_number);
    }
    seen.retain(|s| !g.players.iter().any(|p| p.commanders.contains(&s.0)));
    for p in g.players.iter() {
        seen.extend(
            p.commanders
                .iter()
                .filter(|&&c| g.find_card_anywhere(c).is_some_and(|b| !b.is_token))
                .map(|&c| (c, zone_label(g, c), g.commander_cast_count.get(&c).copied().unwrap_or(0))),
        );
    }
}

/// `CRAB_POD_SWEEP_PROBE=1` (debug builds): after every settled action, a
/// clone's fresh CR 704.3 sweep must do nothing — the strict form of the
/// per-rule invariants below, one clone an action, so opt-in.
#[cfg(debug_assertions)]
fn pod_sweep_probe() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CRAB_POD_SWEEP_PROBE").is_some())
}

/// `CRAB_POD_CONCEDE=<n>`: after each accepted action, a living seat concedes
/// with probability `n / 10_000` (CR 104.3a) — CR 800.4a's leave path driven
/// at arbitrary points (mid-combat, mid-payment, under a pending ask), where a
/// pod's own losses only ever reach it from a state-based check. Its own
/// seeded stream, so an unset run is the run it always was.
fn pod_concede_rate() -> Option<u32> {
    static RATE: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *RATE.get_or_init(|| std::env::var("CRAB_POD_CONCEDE").ok().and_then(|s| s.parse().ok()))
}

/// [`play_one_pod_game`] with the action census handed in, so a caller can
/// total across games. `None` keeps the `CRAB_CAP_DIAG` behaviour: a census
/// armed for this game only, rendered if the game did not decide.
/// `max_actions` is the budget in plays (non-pass actions); see
/// `PodOutcome::plays`.
pub fn play_one_pod_game_censused(
    template: &GameState,
    pilots: &[Pilot],
    max_actions: usize,
    seed: u64,
    into: Option<&mut ActionCensus>,
) -> PodOutcome {
    play_pod_game(template, pilots, max_actions, seed, into, pod_concede_rate())
}

/// The pod loop; `concede_rate` is [`pod_concede_rate`]'s knob as a value.
fn play_pod_game(
    template: &GameState,
    pilots: &[Pilot],
    max_actions: usize,
    seed: u64,
    into: Option<&mut ActionCensus>,
    concede_rate: Option<u32>,
) -> PodOutcome {
    play_pod_game_observed(template, pilots, max_actions, seed, into, concede_rate, None)
}

/// [`play_pod_game`] calling `observe` with the state before every round of
/// seat polls — the table recorder's snapshot hook
/// (`table_selfplay::record_table_game`). `None` is the plain game.
pub(crate) fn play_pod_game_observed(
    template: &GameState,
    pilots: &[Pilot],
    max_actions: usize,
    seed: u64,
    into: Option<&mut ActionCensus>,
    concede_rate: Option<u32>,
    mut observe: Option<&mut dyn FnMut(&GameState)>,
) -> PodOutcome {
    crate::server::bot::set_jitter_seed(Some(seed));
    let mut g = template.clone();
    let mut shuffle = StdRng::seed_from_u64(seed);
    // `zip`, not `players[seat]`: a caller that hands over more pilots than
    // the template has seats gets the extras ignored rather than a panic.
    for (player, pilot) in g.players.iter_mut().zip(pilots) {
        if let Some(w) = pilot.weights() {
            player.smart_tap = w.smart_tap;
            player.converge_rarest = w.converge_rarest;
        }
        player.hostile_player_targets = match pilot {
            Pilot::Scored(w) | Pilot::Policy(w) => w.hostile_player_targets,
            Pilot::Mcts(cfg) => cfg.weights.hostile_player_targets,
            Pilot::Uniform => false,
        };
        player.library.shuffle(&mut shuffle);
        // Only a seat that brought one draws from the stream, so every other
        // pod deals exactly as before.
        if !player.attraction_deck.is_empty() {
            player.attraction_deck.shuffle(&mut shuffle);
        }
    }
    // A seeded deal implies a seeded game — mulligan reshuffles and every
    // other in-game roll come off the state's own stream (see
    // `play_one_game_traced`, which this mirrors).
    g.rng.reseed(shuffle.random());
    if let Some(v) = variant::from_env() {
        v.apply(&mut g);
    }
    g.start_mulligan_phase();

    let mut bots: Vec<Box<dyn Bot>> =
        pilots.iter().take(g.players.len()).map(|p| p.build()).collect();
    if let Some(rate) = fuzz::fuzz_rate() {
        bots = bots
            .into_iter()
            .enumerate()
            .map(|(i, b)| fuzz::FuzzBot::wrap(b, rate, seed ^ 0xF0CC_0000 ^ i as u64))
            .collect();
    }
    let (mut actions, mut plays, mut stale) = (0usize, 0usize, 0usize);
    let mut pass_streak = 0usize;
    let (diag_floor, mut diag_said) = (crate::recommend::cap_diag_floor().flatten(), false);
    let trace_from = pod_trace_from();
    let reload_every = reload::rate();
    let view_every = view_probe::rate();
    let people = person::seats();
    let mut repeats = RepeatGuard::default();
    let mut no_win = no_win::NoWinWatch::default();
    #[cfg(debug_assertions)]
    let mut last_turn: Option<(u32, usize, Option<usize>)> = None;
    // Each permanent's controller as the last action left it (CR 302.6's check).
    #[cfg(debug_assertions)]
    let mut last_controllers: Vec<(crate::card::CardId, usize)> = Vec::new();
    #[cfg(debug_assertions)]
    let mut commanders_seen: Vec<(crate::card::CardId, &'static str, u32)> = Vec::new();
    let mut concede = concede_rate.map(|n| (n, StdRng::seed_from_u64(seed ^ 0xC0DE_C0DE)));
    // One `OnceLock` read a game, not a bool per action: off, `record` is a
    // field test and the `Debug` format below never runs.
    // CR 400.1 — a card is always somewhere: each seat's nontoken card
    // count holds while it is in the game (debug; checked on settled boards).
    #[cfg(debug_assertions)]
    let owned_at_start = owned_card_counts(&g);
    #[cfg(debug_assertions)]
    let commanders_at_start: Vec<Vec<crate::card::CardId>> = g.players.iter().map(|p| p.commanders.to_vec()).collect();
    let mut census =
        if into.is_some() { ActionCensus::forced() } else { ActionCensus::armed() };
    // The budget counts plays, not priority passes (`PodOutcome::plays`), with
    // a total-action backstop far above anything a play budget allows.
    let spent = |actions: usize, plays: usize, pass_streak: usize| {
        if actions >= max_actions.saturating_mul(PASSES_PER_PLAY_BACKSTOP) || pass_streak >= PASS_STREAK_CAP {
            max_actions
        } else {
            plays
        }
    };
    while stop_reason(&g, spent(actions, plays, pass_streak), max_actions, stale).is_none() {
        if let Some(o) = observe.as_mut() {
            o(&g);
        }
        // No seat can win (every living seat can't lose): spend the budget.
        if no_win.locked(&g) {
            plays = max_actions;
            continue;
        }
        let mut any = false;
        for (seat, bot) in bots.iter_mut().enumerate() {
            // Eliminated seats are polled like any other (the bot answers
            // `None` without priority; CR 800.4a already took their objects and
            // asks). Skipping them deadlocked on a pending decision never polled.
            let Some(step) = bot.next_action_settled(&g, seat) else { continue };
            let crate::server::bot::BotStep { mut action, mut settled } = step;
            let cast_card = action.cast_card_id().and_then(|id| g.find_card_anywhere(id));
            let cast_name = cast_card.map(|c| c.definition.name);
            let duplicate_legend = cast_card.is_some_and(|c| {
                let d = &c.definition;
                d.is_permanent()
                    && d.supertypes.contains(&crate::card::Supertype::Legendary)
                    && g.battlefield.iter().any(|b| {
                        b.controller == seat
                            && b.definition.name == d.name
                            && !(b.is_token && b.definition.nonlegendary_as_token)
                    })
            });
            let equip_name = match action {
                crate::game::GameAction::Equip { equipment, .. } => g.battlefield_find(equipment).map(|c| c.definition.name),
                _ => None,
            };
            if !repeats.admit_named(g.turn_number, seat, &action, cast_name.or(equip_name))
                || (duplicate_legend && !repeats.admit_duplicate_legend(g.turn_number, seat, cast_name.unwrap_or("")))
                || token_blowup(&g, seat, &action)
                || crate::server::land_return_gate::action_spends_returning_lands(&g, seat, &action, settled.as_deref())
                || crate::server::end_step_mint::outgrows_board(&g, seat, &action, settled.as_deref())
                || extends_optional_loop(&g, &action)
            {
                // A gated decision answer (a free-cast pick) takes its decline.
                action = match accepted_optional_pick(&g, &action) {
                    Some((_, decline)) => crate::game::GameAction::SubmitDecision(decline),
                    None => crate::game::GameAction::PassPriority,
                };
                settled = None;
            }
            // An accepted optional pick, counted per source name.
            if let Some((name, decline)) = accepted_optional_pick(&g, &action)
                && !repeats.admit_optional_pick(g.turn_number, seat, name)
            {
                action = crate::game::GameAction::SubmitDecision(decline);
                settled = None;
            }
            // CR 724.5 — a controlled seat plays the controller's policy; an
            // override the rules reject falls back to the seat's own action.
            let mut fallback = None;
            if let Some(forced) = controlled::controller_override(&g, seat, &action) {
                fallback = Some(std::mem::replace(&mut action, forced));
                settled = None;
            }
            let is_pass = matches!(action, crate::game::GameAction::PassPriority);
            // Keyed against the pre-action state: a cast names the card while
            // it is still in the zone it is cast from.
            let key = census.key_for(&g, seat, &action);
            let traced = trace_from.is_some_and(|n| actions >= n).then(|| trace_line(&g, &action));
            let reloaded = reload_every
                .filter(|n| actions.is_multiple_of(*n) && fallback.is_none())
                .map(|_| (trace_line(&g, &action), g.step, reload::Reloaded::of(&g, &action)));
            // A person's action has questions its probe never met.
            let ok = if let Some(settled) = settled.filter(|_| people == 0) {
                g = *settled;
                true
            } else {
                let result = match (person::perform(&mut g, action, people), fallback) {
                    (Err(_), Some(own)) => person::perform(&mut g, own, people),
                    (r, _) => r,
                };
                match result {
                    Ok(events) => {
                        g.recycle_events(events);
                        true
                    }
                    Err(e) => {
                        if let Some(a) = &traced {
                            let (t, step, act) = (g.turn_number, g.step, g.active_player_idx);
                            eprintln!("REJECT t{t} {step:?} active p{act} p{seat} {a} :: {e:?}");
                        }
                        false
                    }
                }
            };
            if ok {
                if let Some((line, step, copy)) = reloaded {
                    let found = copy.map_or_else(|e| vec![e], |c| c.differences(&g, people));
                    if !found.is_empty() {
                        reload::report(format!("seed {seed} action {actions} {step:?} p{seat} {line}: {}", found.join(" | ")));
                    }
                }
                if view_every.is_some_and(|n| actions.is_multiple_of(n)) {
                    for fault in view_probe::faults(&g) {
                        eprintln!("VIEW seed {seed} action {actions} {:?} {fault}", g.step);
                    }
                }
                if let Some(a) = traced {
                    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
                    eprintln!("{actions} t{} {:?} stack {} bf {} life {life:?} p{seat} {a}", g.turn_number, g.step, g.stack.len(), g.battlefield.len());
                    // A live seat at 0 or less life names what spares it (CR 704.5a).
                    for (i, p) in g.players.iter().enumerate().filter(|&(i, p)| p.is_alive() && g.effective_life(i) <= 0) {
                        eprintln!(
                            "  p{i} alive at {} life: cant_lose_game {} (this turn {}), unlife {}",
                            p.life,
                            g.player_cant_lose_game(i),
                            p.cant_lose_this_turn,
                            g.player_unlife_active(i),
                        );
                    }
                }
                census.bump(key);
                census.note_triggers(&g);
                // CR 728 — a restart (Karn Liberated) begins a new game: its
                // commander tax starts over, so the history does too.
                #[cfg(debug_assertions)]
                if last_turn.is_some_and(|(t, ..)| g.turn_number < t) {
                    commanders_seen.clear();
                }
                #[cfg(debug_assertions)]
                check_commanders(&g, seed, actions, &mut commanders_seen);
                // CR 514.1 — the turn that just ended left its active player at
                // or under their maximum hand size. Debug-only.
                #[cfg(debug_assertions)]
                {
                    // The maximum as the turn's last action left it: CR 514.1
                    // discards before 514.2 ends "until end of turn" effects,
                    // so a borrowed Body of Knowledge ("no maximum hand size")
                    // covers the discard and is gone by the next turn.
                    if let Some((turn, prev, Some(max))) = last_turn
                        && turn != g.turn_number
                        && !g.is_game_over()
                        && g.players.get(prev).is_some_and(|p| p.is_alive())
                    {
                        assert!(
                            g.players[prev].hand.len() <= max + g.players[prev].cards_drawn_this_turn as usize,
                            "seed {seed}: p{prev} ended turn {turn} with {} cards in hand, max {max} (after {actions} actions, now {:?})",
                            g.players[prev].hand.len(),
                            g.step,
                        );
                    }
                    // CR 514.2 — and its cleanup removed every permanent's
                    // marked damage (phased-out ones too) and ended every
                    // "until end of turn" effect; "until end of combat" ended
                    // before that (CR 511.3). A turn that ends without its
                    // cleanup, or a cleanup window (CR 514.3a) that marks
                    // damage and is not followed by another, leaves one.
                    if let Some((turn, ..)) = last_turn
                        && turn != g.turn_number
                        && !g.is_game_over()
                    {
                        use crate::game::layers::EffectDuration;
                        // Uthgardt Fury keeps it on a Vehicle that was a creature as cleanup ran.
                        let granted = g.battlefield.iter().flat_map(|c| &c.definition.static_abilities).any(|sa| {
                            use crate::effect::StaticEffect as S;
                            matches!(&sa.effect, S::GrantStaticAbility { ability, .. }
                                if matches!(ability.effect, S::KeepsDamageThroughCleanup))
                        });
                        if let Some(c) = g
                            .battlefield
                            .iter()
                            .chain(g.phased_out.iter())
                            .find(|c| {
                                // Ancient Adamantoise keeps its damage (CR 514.2's own exception).
                                let keeps = c.definition.static_abilities.iter().any(|sa| {
                                    matches!(sa.effect, crate::effect::StaticEffect::KeepsDamageThroughCleanup)
                                });
                                (c.damage != 0 && !keeps && !granted) || !c.end_of_turn_effects_are_clear()
                            })
                        {
                            panic!(
                                "seed {seed}: {} {:?} kept {} damage / an end-of-turn bonus past turn {turn}'s cleanup (after {actions} actions, now {:?})",
                                c.definition.name, c.id, c.damage, g.step,
                            );
                        }
                        if let Some(e) = g.continuous_effects.iter().find(|e| {
                            matches!(e.duration, EffectDuration::UntilEndOfTurn | EffectDuration::UntilEndOfCombat)
                        }) {
                            panic!(
                                "seed {seed}: a {:?} effect from {:?} outlived turn {turn}'s cleanup (after {actions} actions, now {:?})",
                                e.duration, e.source, g.step,
                            );
                        }
                        // CR 302.6 — the new active player has controlled
                        // each of their permanents since their turn began.
                        // One that changed hands in this turn's own upkeep
                        // (a cumulative upkeep's "gain control of a land")
                        // was not theirs then: only permanents the last turn
                        // already left under their control are checked.
                        if let Some(c) = g.battlefield.iter().find(|c| {
                            g.on_active_team(c.controller) && c.summoning_sick && last_controllers.contains(&(c.id, c.controller))
                        }) {
                            let ap = c.controller;
                            panic!(
                                "seed {seed}: p{ap}'s {} {:?} is still summoning sick in turn {} (after {actions} actions, {:?})",
                                c.definition.name, c.id, g.turn_number, g.step,
                            );
                        }
                        // The state serializes (undo snapshots, the action
                        // guard's diff): a tuple-keyed map once didn't (CR 903.10a).
                        if let Err(e) = serde_json::to_string(&g) {
                            panic!("seed {seed}: the state failed to serialize in turn {} ({e})", g.turn_number);
                        }
                        // CR 500.4 — and every step change since emptied the
                        // pools, save what a retention static keeps.
                        let keeps = g.battlefield.iter().any(|c| {
                            c.definition.static_abilities.iter().any(|sa| {
                                matches!(
                                    sa.effect,
                                    crate::effect::StaticEffect::UnspentManaBecomesColorless
                                        | crate::effect::StaticEffect::UnspentManaBecomesBlack
                                        | crate::effect::StaticEffect::UnspentManaBecomesRed
                                        | crate::effect::StaticEffect::ManaPoolsNeverEmpty
                                        | crate::effect::StaticEffect::UnspentColorManaPersists(_)
                                )
                            })
                        });
                        // Braid of Fire pays its cumulative upkeep with mana
                        // in the new turn's upkeep (CR 702.24a).
                        let upkeep_mana = |i: usize| {
                            g.on_active_team(i)
                                && g.step == crate::game::types::TurnStep::Upkeep
                                && g.battlefield.iter().any(|c| {
                                    c.controller == i
                                        && c.definition.keywords.iter().any(|k| {
                                            matches!(
                                                k,
                                                crate::card::Keyword::CumulativeUpkeep(
                                                    crate::card::CumulativeUpkeepCost::AddMana(_)
                                                )
                                            )
                                        })
                                })
                        };
                        if !keeps
                            && let Some((i, p)) = g.players.iter().enumerate().find(|(i, p)| {
                                p.is_alive()
                                    && !p.mana_pool.is_empty()
                                    && p.kept_mana_this_turn.is_empty()
                                    && p.firebending_kept_red == 0
                                    && !upkeep_mana(*i)
                            })
                        {
                            panic!(
                                "seed {seed}: p{i} carried {} mana past turn {turn} (after {actions} actions, now {:?})",
                                p.mana_pool.total(),
                                g.step,
                            );
                        }
                        // CR 511.3 / 508.5 — and its end of combat removed the
                        // attacked permanents' defender record with the attackers.
                        if let Some((pw, d)) = g.attacked_permanent_defenders.first() {
                            panic!(
                                "seed {seed}: {pw:?}'s attack record (defender p{d}) outlived turn {turn} (after {actions} actions, now {:?})",
                                g.step,
                            );
                        }
                    }
                    last_turn =
                        Some((g.turn_number, g.active_player_idx, g.effective_max_hand_size(g.active_player_idx)));
                    last_controllers.clear();
                    last_controllers.extend(g.battlefield.iter().map(|c| (c.id, c.controller)));
                }
                any = true;
                actions += 1;
                plays += usize::from(!is_pass);
                pass_streak = if is_pass { pass_streak + 1 } else { 0 };
                if let Some((rate, rng)) = concede.as_mut()
                    && !g.is_game_over()
                    && rng.random_range(0..10_000u32) < *rate
                {
                    let live: Vec<usize> = g.living_seats().collect();
                    if let Some(&quitter) = live.get(rng.random_range(0..live.len().max(1))) {
                        if trace_from.is_some_and(|n| actions >= n) {
                            eprintln!("{actions} t{} {:?} p{quitter} CONCEDES", g.turn_number, g.step);
                        }
                        let events = g.concede(quitter);
                        g.recycle_events(events);
                        // CR 514.1 / 800.4a — a leave can move the maximum the
                        // end-of-turn hand check compares against (a departed
                        // seat's "each opponent's maximum hand size" static,
                        // audit seed 3180673): the cleanup discard reads it
                        // as it is answered, so the check re-reads it too.
                        #[cfg(debug_assertions)]
                        if let Some((t, p, _)) = last_turn
                            && t == g.turn_number
                            && p < g.players.len()
                        {
                            last_turn = Some((t, p, g.effective_max_hand_size(p)));
                        }
                    }
                }
                if g.is_game_over() {
                    break;
                }
            }
        }
        // CR 800.4f/g/h — no ask may be owed by a seat that has left the game.
        // `seat_prompts` and `route_ask` keep it so; this audits real boards,
        // since a new ask site that forgets the rule reintroduces the bug
        // silently (this check found the class). Debug-only.
        debug_assert!(
            g.pending_decision
                .as_ref()
                .is_none_or(|pd| g.players[pd.acting_player()].is_alive()),
            "seed {seed}: seat {} has left the game and still owes an ask: {:?}",
            g.pending_decision.as_ref().map(|pd| pd.acting_player()).unwrap_or(usize::MAX),
            g.pending_decision.as_ref().map(|pd| &pd.decision),
        );
        // CR 400.1 — one object, one zone: the golden traces check this in
        // duels only, and a pod reaches far more cards. Debug-only.
        #[cfg(debug_assertions)]
        if let Some(dup) = g.duplicate_zone_id() {
            panic!("seed {seed}: card {dup:?} is in two zones (turn {}, after {actions} actions)", g.turn_number);
        }
        // CR 704.3 — once an action has settled the state-based actions have
        // run: no living player at 0 life (704.5a), no creature at 0
        // toughness (704.5f), no 0-loyalty planeswalker (704.5i) and no
        // permanent attached to a host that is gone (704.5m/n). Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() && g.pending_decision.is_none() && g.suspend_signal.is_none() {
            // CR 704.5a — a living player at 0 or less life who can lose has lost.
            // The waiver is the sweep's own: Phyrexian Unlife *and* a live
            // `ControllerDoesntLoseForZeroLife` (Pact Weapon while attached —
            // seed 931068 had Gollum's pilot alive at -13 under one).
            if let Some(i) = (0..g.players.len()).find(|&i| {
                g.players[i].is_alive()
                    && g.effective_life(i) <= 0
                    && !g.player_cant_lose_game(i)
                    && !g.player_zero_life_waived(i)
            }) {
                panic!(
                    "seed {seed}: p{i} is alive at {} life after the sweep (turn {}, {:?}, after {actions} actions)",
                    g.effective_life(i), g.turn_number, g.step,
                );
            }
            for c in g.battlefield.iter() {
                if let Some(cp) = g.computed_permanent(c.id)
                    && cp.card_types().contains(&crate::card::CardType::Creature)
                    && cp.toughness <= 0
                    && !cp.keywords().contains(&crate::card::Keyword::SurvivesZeroToughness)
                {
                    let mut probe = g.clone();
                    probe.check_state_based_actions();
                    panic!(
                        "seed {seed}: {} is a {}-toughness creature after the sweep (turn {}, {:?}, after {actions} actions; counters {:?}; a fresh sweep removes it: {})",
                        c.definition.name,
                        cp.toughness,
                        g.turn_number,
                        g.step,
                        c.counters,
                        probe.battlefield_find(c.id).is_none(),
                    );
                }
                if c.definition.is_planeswalker()
                    && c.counter_count(crate::card::CounterType::Loyalty) == 0
                    && !g.planeswalkers_survive_zero_loyalty(c.controller)
                    && g.computed_permanent(c.id).is_some_and(|cp| cp.card_types().contains(&crate::card::CardType::Planeswalker))
                {
                    panic!(
                        "seed {seed}: {} is a 0-loyalty planeswalker after the sweep (turn {}, {:?}, after {actions} actions)",
                        c.definition.name, g.turn_number, g.step,
                    );
                }
                if let Some(h) = c.attached_to
                    && g.battlefield_find(h).is_none()
                    && !g.follows_its_commander(c, h)
                {
                    let zone = zone_label(&g, h);
                    panic!(
                        "seed {seed}: {} is attached to {h:?}, which is in {zone} (turn {}, {:?}, after {actions} actions)",
                        c.definition.name, g.turn_number, g.step,
                    );
                }
            }
        }
        // CR 704.3 — the sweep repeats until no state-based action applies, so
        // a settled state is a fixed point: a fresh sweep on a clone removes no
        // permanent, ends no seat, annihilates no counter (704.5c/g/h/j/q/s
        // without re-deriving each). Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() && g.pending_decision.is_none() && g.suspend_signal.is_none() && g.stack.is_empty() {
            use crate::card::CounterType::{MinusOneMinusOne, PlusOnePlusOne};
            let sig = |s: &crate::game::GameState| {
                let mut b: Vec<_> = s
                    .battlefield
                    .iter()
                    .map(|c| (c.id, c.counter_count(PlusOnePlusOne).min(c.counter_count(MinusOneMinusOne))))
                    .collect();
                b.sort_unstable();
                (b, s.players.iter().map(|p| p.is_alive()).collect::<Vec<_>>())
            };
            let mut probe = g.clone();
            probe.check_state_based_actions();
            if probe.pending_decision.is_none() && sig(&probe) != sig(&g) {
                let (before, after) = (sig(&g), sig(&probe));
                let gone: Vec<_> = before
                    .0
                    .iter()
                    .filter(|e| !after.0.contains(e))
                    .map(|(id, _)| g.battlefield_find(*id).map_or("?", |c| c.definition.name))
                    .collect();
                panic!(
                    "seed {seed}: a settled state was not a state-based-action fixed point (turn {}, {:?}, after {actions} actions): \
                     a fresh sweep moves {gone:?}, seats alive {:?} -> {:?}",
                    g.turn_number, g.step, before.1, after.1,
                );
            }
        }
        // CR 506.4 — an attacker or blocker that left the battlefield, phased
        // out, changed controller or stopped being a creature is removed from
        // combat. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            let name = |id: crate::card::CardId| g.battlefield_find(id).map_or_else(|| "<gone>".to_string(), |c| c.definition.name.to_string());
            let in_combat = |id: crate::card::CardId, attacking: bool| {
                g.battlefield_find(id).is_some_and(|c| !attacking || g.on_active_team(c.controller))
                    && g.computed_permanent(id)
                        .is_some_and(|cp| cp.card_types().contains(&crate::card::CardType::Creature))
            };
            if let Some(a) = g.attacking.iter().find(|a| !in_combat(a.attacker, true)) {
                panic!(
                    "seed {seed}: {:?} ({}) is still attacking after leaving combat (turn {}, {:?}, after {actions} actions)",
                    a.attacker,
                    name(a.attacker),
                    g.turn_number,
                    g.step,
                );
            }
            if let Some(&b) = g.block_map.keys().find(|&&b| !in_combat(b, false)) {
                panic!(
                    "seed {seed}: {b:?} ({}) is still blocking after leaving combat (turn {}, {:?}, after {actions} actions)",
                    name(b),
                    g.turn_number,
                    g.step,
                );
            }
        }
        // CR 511.3 — outside the combat phase nothing is attacking or
        // blocking (an "enters attacking" effect outside combat does nothing,
        // CR 506.3). Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over()
            && !matches!(
                g.step,
                crate::game::types::TurnStep::DeclareAttackers
                    | crate::game::types::TurnStep::DeclareBlockers
                    | crate::game::types::TurnStep::FirstStrikeDamage
                    | crate::game::types::TurnStep::CombatDamage
                    | crate::game::types::TurnStep::EndCombat
            )
            && (!g.attacking.is_empty() || !g.block_map.is_empty())
        {
            panic!(
                "seed {seed}: {} attackers / {} blockers outside combat (turn {}, {:?}, after {actions} actions)",
                g.attacking.len(),
                g.block_map.len(),
                g.turn_number,
                g.step,
            );
        }
        // CR 506.2 / 508.1b — an attacker attacking a player attacks an opponent
        // of its controller, one who may have left since (CR 508.1k); CR 506.4 — a blocker's attackers are all
        // still attacking. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            for a in g.attacking.iter() {
                if let crate::game::types::AttackTarget::Player(q) = a.target
                    && let Some(c) = g.battlefield_find(a.attacker)
                    && !g.players[q].left_game
                    && !g.opponents_of(c.controller).contains(&q)
                {
                    panic!(
                        "seed {seed}: {} {:?} (p{}) attacks p{q}, no opponent (turn {}, {:?}, after {actions} actions)",
                        c.definition.name,
                        a.attacker,
                        c.controller,
                        g.turn_number,
                        g.step,
                    );
                }
            }
            if let Some((b, atk)) = g.block_map.iter().find_map(|(b, atks)| {
                atks.iter().find(|x| !g.attacking.iter().any(|a| a.attacker == **x)).map(|x| (*b, *x))
            }) {
                panic!(
                    "seed {seed}: {b:?} blocks {atk:?}, which is not attacking (turn {}, {:?}, after {actions} actions)",
                    g.turn_number,
                    g.step,
                );
            }
        }
        // CR 704.5m / 800.4a — an Aura on a player is on one still in the
        // game; CR 701.42 — a melded permanent's halves were exiled into it,
        // so they hold no battlefield state of their own. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            if let Some(c) = g
                .battlefield
                .iter()
                .find(|c| c.attached_to_player.is_some_and(|p| !g.players.get(p).is_some_and(|q| q.is_alive())))
            {
                panic!(
                    "seed {seed}: {} {:?} is attached to p{:?}, who has left (turn {}, after {actions} actions)",
                    c.definition.name, c.id, c.attached_to_player, g.turn_number,
                );
            }
            if let Some((shell, part)) = g.battlefield.iter().find_map(|c| {
                c.meld_parts.iter().find(|p| p.tapped || p.attached_to.is_some() || !p.counters.is_empty()).map(|p| (c, p))
            }) {
                panic!(
                    "seed {seed}: {}'s half {} kept battlefield state (tapped {}, counters {:?}; turn {}, after {actions} actions)",
                    shell.definition.name,
                    part.definition.name,
                    part.tapped,
                    part.counters.iter().collect::<Vec<_>>(),
                    g.turn_number,
                );
            }
        }
        // CR 408.1 / 903.3 — a command zone holds its own player's objects,
        // and a card there is a commander or a card that lives there (a
        // plane, phenomenon, scheme, conspiracy or vanguard), one that was a commander
        // until an effect named another (`MakeCommander`), or a stand-in for an
        // emblem's ability. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            use crate::card::CardType as T;
            for (i, p) in g.players.iter().enumerate() {
                if let Some(c) = p.command.iter().find(|c| {
                    c.owner != i
                        || (!p.commanders.contains(&c.id)
                            && !c.is_token
                            && !commanders_at_start[i].contains(&c.id)
                            && !c.definition.card_types.iter().any(|t| {
                                matches!(t, T::Plane | T::Phenomenon | T::Scheme | T::Conspiracy | T::Vanguard)
                            }))
                }) {
                    panic!(
                        "seed {seed}: {} {:?} (owner p{}) is in p{i}'s command zone (turn {}, after {actions} actions)",
                        c.definition.name, c.id, c.owner, g.turn_number,
                    );
                }
            }
        }
        // CR 726.4 / 727.4 — the monarch and the initiative pass on when their
        // holder leaves; neither stays with a seat that has left. Debug-only.
        #[cfg(debug_assertions)]
        // As for the ownership check below: a departure deferred past a
        // pending ask hands the monarchy on once it runs (a win drawn off an
        // empty library under Chulane, fuzzed audit pod, seed 3206512 game 19).
        if !g.is_game_over()
            && (g.pending_decision.is_none() || !g.players.iter().any(|p| p.eliminated && !p.left_game))
        {
            for (what, holder) in [("monarch", g.monarch), ("initiative", g.initiative)] {
                if let Some(p) = holder.filter(|&p| !g.players.get(p).is_some_and(|q| q.is_alive())) {
                    panic!("seed {seed}: p{p} left holding the {what} (turn {}, after {actions} actions)", g.turn_number);
                }
            }
        }
        // CR 400.7 — a card that changed zones is a new object: off the
        // battlefield it is untapped, unpumped and attached to nothing, and
        // carries no counters but the printed loyalty / defense it was built
        // with (exile keeps suspend's time counters). Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            // Which zone a card sits in, for what it may keep there.
            #[derive(Clone, Copy, PartialEq)]
            enum Off {
                Hand,
                Library,
                Graveyard,
                Command,
                Exile,
            }
            let stale = |c: &crate::card::CardInstance, z: Off| {
                let counters_kept = match z {
                    // Suspend's time counters, a hideaway card, …
                    Off::Exile => true,
                    // CR 122.2 — a card that keeps its counters (Skullbriar),
                    // into the command zone too: only a hand or library strips them.
                    Off::Graveyard => c.definition.keeps_counters_off_battlefield,
                    // A face-up plane or scheme collects its own (Naar Isle, CR 311.4; Your Inescapable Doom).
                    Off::Command => c.definition.keeps_counters_off_battlefield || c.definition.is_plane() || c.definition.is_scheme() || c.definition.is_vanguard(),
                    Off::Hand | Off::Library => false,
                };
                // Not `damage`: it is cleared as a card enters, not as it
                // leaves (ENGINE_BACKLOG 2026-09-08, a priced CoW write).
                c.tapped
                    || c.attached_to.is_some()
                    || c.attached_to_player.is_some()
                    || c.perm_power_bonus != 0
                    || c.perm_toughness_bonus != 0
                    || c.echo_paid
                    // CR 708.9 / 712.6d — face up and front face up off the
                    // battlefield (exile keeps foretold / hidden cards down).
                    || (z != Off::Exile && c.face_down)
                    || c.transformed
                    // CR 710.4 / 709.5c / 717 / MKM — flip, Room, Class and
                    // Case designations are battlefield-only; so are a soulbond
                    // pair, a phasing link and this turn's loyalty activations
                    // (a planeswalker back the same turn is a new object).
                    || c.flipped
                    || c.unlocked_doors != 0
                    || c.class_level != 0
                    || c.case_solved
                    || c.soulbond_partner.is_some()
                    || c.phased_out_by.is_some()
                    || c.loyalty_uses_this_turn != 0
                    || c.loyalty_twice_this_turn
                    // CR 701.37b / 702.112b / 701.60a / 701.64b — monstrous,
                    // renowned, suspected and harnessed end as it leaves.
                    || c.monstrous
                    || c.renowned
                    || c.suspected
                    || c.harnessed
                    // CR 400.7 — an "as this enters, choose" answer belongs to
                    // the permanent (exile may hold a link's chosen card; a
                    // spell's gift recipient, `chosen_player`, rides along).
                    || (z != Off::Exile
                        // An avatar chooses where it stands (CR 902.5).
                        && !c.definition.is_vanguard()
                        && (c.chosen_creature_type.is_some()
                            || c.chosen_land_type.is_some()
                            || c.chosen_number.is_some()
                            || c.chosen_card_type.is_some()
                            || c.chosen_permanent.is_some()))
                    || (!counters_kept
                        && c.counters.iter().any(|(k, &n)| match k {
                            // A new instance is built holding its printed
                            // loyalty / defense (`CardInstance::new`).
                            crate::card::CounterType::Loyalty => n != c.definition.base_loyalty,
                            crate::card::CounterType::Defense => n != c.definition.defense,
                            _ => true,
                        }))
            };
            let found = g
                .players
                .iter()
                .flat_map(|p| {
                    p.hand
                        .iter()
                        .map(|c| (c, Off::Hand))
                        .chain(p.library.iter().map(|c| (c, Off::Library)))
                        .chain(p.graveyard.iter().map(|c| (c, Off::Graveyard)))
                        .chain(p.command.iter().map(|c| (c, Off::Command)))
                })
                .chain(g.exile.iter().map(|c| (c, Off::Exile)))
                .find(|(c, z)| stale(c, *z));
            if let Some((c, _)) = found {
                panic!(
                    "seed {seed}: {} {:?} in {} kept battlefield state (tapped {}, pump {}/{}, echo {}, face down {}, transformed {}, attached {:?}/{:?}, counters {:?}; flipped {} doors {} class {} case {} soulbond {:?} phased-by {:?} loyalty uses {}/{} chosen {:?}/{:?}/{:?}/{:?}/{:?} designations {}/{}/{}/{}; turn {}, after {actions} actions)",
                    c.definition.name,
                    c.id,
                    zone_label(&g, c.id),
                    c.tapped,
                    c.perm_power_bonus,
                    c.perm_toughness_bonus,
                    c.echo_paid,
                    c.face_down,
                    c.transformed,
                    c.attached_to,
                    c.attached_to_player,
                    c.counters.iter().collect::<Vec<_>>(),
                    c.flipped,
                    c.unlocked_doors,
                    c.class_level,
                    c.case_solved,
                    c.soulbond_partner,
                    c.phased_out_by,
                    c.loyalty_uses_this_turn,
                    c.loyalty_twice_this_turn,
                    c.chosen_creature_type,
                    c.chosen_land_type,
                    c.chosen_number,
                    c.chosen_card_type,
                    c.chosen_permanent,
                    c.monstrous,
                    c.renowned,
                    c.suspected,
                    c.harnessed,
                    g.turn_number,
                );
            }
            // CR 400.7 — links and spell choices a new object doesn't carry:
            // an "until this leaves" exile link outside exile, a may-play
            // permission on a card in a hand or command zone ("that card"
            // stops naming it once it moves; a miracle window excepted), a kicked flag off the
            // battlefield, stack and exile.
            let linked = g
                .players
                .iter()
                .flat_map(|p| {
                    p.hand
                        .iter()
                        .map(|c| (c, Off::Hand))
                        .chain(p.library.iter().map(|c| (c, Off::Library)))
                        .chain(p.graveyard.iter().map(|c| (c, Off::Graveyard)))
                        .chain(p.command.iter().map(|c| (c, Off::Command)))
                })
                .find(|(c, z)| {
                    // CR 702.94 — a miracle reveal's permission IS a hand
                    // permission, live for the step it was drawn in.
                    // A grant made to a card in hand for this turn (Zaffai and
                    // the Tempests' free cast) is a hand permission too.
                    c.exiled_by.is_some()
                        || (matches!(z, Off::Hand | Off::Command)
                            && c.may_play_until.as_ref().is_some_and(|m| {
                                !m.miracle
                                    && !(matches!(z, Off::Hand)
                                        && m.duration == crate::card::MayPlayDuration::EndOfThisTurn
                                        && m.granted_turn == g.turn_number)
                            }))
                        || c.kicked
                });
            if let Some((c, _)) = linked.filter(|_| g.pending_decision.is_none()) {
                panic!(
                    "seed {seed}: {} {:?} in {} kept a link (exiled_by {:?}, may_play {}, kicked {}; turn {}, {:?}, after {actions} actions)",
                    c.definition.name,
                    c.id,
                    zone_label(&g, c.id),
                    c.exiled_by.map(|l| l.source),
                    c.may_play_until.is_some(),
                    c.kicked,
                    g.turn_number,
                    g.step,
                );
            }
            // CR 704.5d / 704.5e — a token or a copy of a card off the
            // battlefield and the stack ceases to exist at the next sweep, so
            // none survives a settled action (one may wait out a paused one).
            let token = g
                .players
                .iter()
                .flat_map(|p| p.hand.iter().chain(p.library.iter()).chain(p.graveyard.iter()).chain(p.command.iter()))
                .chain(g.exile.iter())
                // The stand-in for an emblem's own ability stays with the emblem.
                .find(|c| c.is_token && c.definition.name != "Emblem");
            if let Some(c) = token.filter(|_| g.pending_decision.is_none()) {
                panic!(
                    "seed {seed}: token {} {:?} survived in {} (turn {}, {:?}, after {actions} actions)",
                    c.definition.name,
                    c.id,
                    zone_label(&g, c.id),
                    g.turn_number,
                    g.step,
                );
            }
            // CR 800.4a — a departed player's spells and abilities on the
            // stack cease to exist with them.
            let orphan = g.stack.iter().find_map(|si| match si {
                crate::game::types::StackItem::Spell { card, caster, .. } => Some((card.definition.name, *caster, si)),
                crate::game::types::StackItem::Trigger { source, controller, .. } => {
                    Some((g.find_card_anywhere(*source).map_or("?", |c| c.definition.name), *controller, si))
                }
            }.filter(|&(_, p, _)| !g.players.get(p).is_some_and(|q| q.is_alive())));
            if let Some((name, p, si)) = orphan {
                let dbg = format!("{si:?}");
                panic!(
                    "seed {seed}: {name} on the stack is controlled by departed p{p} ({:?}) (turn {}, {:?}, after {actions} actions)\n  {}",
                    g.players.get(p).and_then(|q| q.loss_cause),
                    g.turn_number, g.step,
                    &dbg[..dbg.floor_char_boundary(600)],
                );
            }
            // CR 400.7 — a spell is a new object too: it carries no
            // battlefield state onto the stack (a face-down or transformed
            // cast is the spell's own characteristics, so those may stand).
            let spell = g.stack.iter().find_map(|si| match si {
                crate::game::types::StackItem::Spell { card, .. }
                    if card.tapped
                        || card.attached_to.is_some()
                        || card.attached_to_player.is_some()
                        || card.perm_power_bonus != 0
                        || card.perm_toughness_bonus != 0
                        || card.flipped
                        || card.class_level != 0
                        || card.case_solved
                        || card.soulbond_partner.is_some()
                        || card.phased_out_by.is_some()
                        || card.loyalty_uses_this_turn != 0
                        // CR 122.2 — a card that keeps its counters (Me, the Immortal).
                        || (!card.definition.keeps_counters_off_battlefield
                            && card.counters.iter().any(|(k, &n)| match k {
                            crate::card::CounterType::Loyalty => n != card.definition.base_loyalty,
                            crate::card::CounterType::Defense => n != card.definition.defense,
                            _ => n != 0,
                        })) =>
                {
                    Some(card)
                }
                _ => None,
            });
            if let Some(c) = spell {
                panic!(
                    "seed {seed}: spell {} {:?} on the stack kept battlefield state (tapped {}, pump {}/{}, attached {:?}/{:?}, counters {:?}, flipped {} class {} case {} soulbond {:?} phased-by {:?} loyalty uses {}; turn {}, after {actions} actions)",
                    c.definition.name,
                    c.id,
                    c.tapped,
                    c.perm_power_bonus,
                    c.perm_toughness_bonus,
                    c.attached_to,
                    c.attached_to_player,
                    c.counters.iter().collect::<Vec<_>>(),
                    c.flipped,
                    c.class_level,
                    c.case_solved,
                    c.soulbond_partner,
                    c.phased_out_by,
                    c.loyalty_uses_this_turn,
                    g.turn_number,
                );
            }
        }
        // CR 509.1a — a blocker is controlled by the defending player of each
        // attacker it blocks (control changes remove it, CR 506.4); CR 400.3 —
        // a card in a hand, library, graveyard or command zone is in its
        // owner's. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            for (&b, atks) in g.block_map.iter() {
                let Some(bc) = g.battlefield_find(b).map(|c| c.controller) else { continue };
                for a in atks.iter().filter_map(|&a| g.attack_for(a)) {
                    let defender = match a.target {
                        crate::game::types::AttackTarget::Player(q) => Some(q),
                        crate::game::types::AttackTarget::Planeswalker(id)
                        | crate::game::types::AttackTarget::Battle(id) => g
                            .attacked_permanent_defenders
                            .iter()
                            .find(|(c, _)| *c == id)
                            .map(|&(_, d)| d)
                            .or_else(|| g.defender_for(a.target)),
                    };
                    assert!(
                        // Its team's where turns are shared (CR 805.10d).
                        defender.is_none_or(|d| g.blocks_for(bc, d)),
                        "seed {seed}: p{bc}'s {} blocks {:?}, which attacks p{defender:?} (turn {}, {:?}, after {actions} actions)",
                        g.battlefield_find(b).map_or("?", |c| c.definition.name),
                        a.attacker,
                        g.turn_number,
                        g.step,
                    );
                }
            }
            for (i, p) in g.players.iter().enumerate() {
                for (zone, cards) in
                    [("hand", &p.hand[..]), ("library", &p.library[..]), ("graveyard", &p.graveyard[..]), ("command zone", &p.command[..])]
                {
                    if let Some(c) = cards.iter().find(|c| c.owner != i) {
                        panic!(
                            "seed {seed}: p{}'s {} is in p{i}'s {zone} (turn {}, {:?}, after {actions} actions)",
                            c.owner, c.definition.name, g.turn_number, g.step,
                        );
                    }
                }
            }
        }
        // CR 613.7d — every permanent carries its entry timestamp once the
        // action is done; an unstamped one reads as its `CardId`, older than
        // everything (the resolving-spell and token paths were). Debug-only.
        #[cfg(debug_assertions)]
        if let Some(c) = g.battlefield.iter().find(|c| c.battlefield_timestamp == 0) {
            panic!(
                "seed {seed}: {} ({:?}) is on the battlefield with no timestamp (turn {}, {:?}, after {actions} actions)",
                c.definition.name,
                c.id,
                g.turn_number,
                g.step,
            );
        }
        // CR 610.3 — a card exiled "until [source] leaves the battlefield"
        // returns once the source has left (a phased-out source hasn't). A
        // printed leave TRIGGER returns it as it resolves, so only with the
        // stack empty. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over()
            && g.stack.is_empty()
            && g.pending_decision.is_none()
            && g.suspend_signal.is_none()
            && let Some((c, link)) = g.exile.iter().find_map(|c| {
                c.exiled_by
                    .filter(|l| {
                        l.monarch_guard.is_none()
                            && g.battlefield_find(l.source).is_none()
                            && !g.phased_out.iter().any(|p| p.id == l.source)
                    })
                    .map(|l| (c, l))
            })
        {
            panic!(
                "seed {seed}: {} is still exiled until {:?} leaves, which is in {} (turn {}, {:?}, after {actions} actions)",
                c.definition.name,
                link.source,
                zone_label(&g, link.source),
                g.turn_number,
                g.step,
            );
        }
        // CR 800.4a — priority passes on from a player who left. Debug-only.
        #[cfg(debug_assertions)]
        if !g.is_game_over() {
            let holder = g.priority.player_with_priority;
            assert!(
                g.players.get(holder).is_some_and(|p| p.is_alive()),
                "seed {seed}: departed p{holder} holds priority (turn {}, {:?}, after {actions} actions)",
                g.turn_number,
                g.step,
            );
        }
        #[cfg(debug_assertions)]
        if !g.is_game_over() && g.pending_decision.is_none() && g.suspend_signal.is_none() {
            let now = owned_card_counts(&g);
            if let Some(p) = (0..g.players.len()).find(|&p| g.players[p].is_alive() && now[p] != owned_at_start[p]) {
                let gone: Vec<String> = owned_at_start[p]
                    .iter()
                    .filter(|id| now[p].binary_search(id).is_err())
                    .map(|id| format!("{id:?} {:?}", g.find_card_anywhere(*id).map(|c| (c.definition.name, c.owner))))
                    .collect();
                let new: Vec<String> = now[p]
                    .iter()
                    .filter(|id| owned_at_start[p].binary_search(id).is_err())
                    .map(|id| format!("{id:?} {:?}", g.find_card_anywhere(*id).map(|c| (c.definition.name, c.owner))))
                    .collect();
                panic!(
                    "seed {seed}: p{p} owns {} nontoken cards, {} at the start (turn {}, {:?}, after {actions} actions): gone {gone:?}, new {new:?}",
                    now[p].len(), owned_at_start[p].len(), g.turn_number, g.step,
                );
            }
        }
        // CR 704.3 — the sweep repeats until a pass does nothing, so a second
        // sweep over a settled state finds nothing either. Debug-only, opt-in.
        #[cfg(debug_assertions)]
        if pod_sweep_probe()
            && !g.is_game_over()
            && g.pending_decision.is_none()
            && g.suspend_signal.is_none()
        {
            let mut probe = g.clone();
            let events = probe.check_state_based_actions();
            if !events.is_empty() || probe.pending_decision.is_some() {
                // The creatures it kills, by name, P/T and attachments.
                let died: Vec<String> = events
                    .iter()
                    .filter_map(|e| match e {
                        crate::game::GameEvent::CreatureDied { card_id } => g.battlefield_find(*card_id).map(|c| {
                            let pt = g.computed_permanent(c.id).map(|cp| (cp.power, cp.toughness, c.damage));
                            let on: Vec<&str> =
                                g.battlefield.iter().filter(|a| a.attached_to == Some(c.id)).map(|a| a.definition.name).collect();
                            format!("{} {pt:?} attached {on:?}", c.definition.name)
                        }),
                        _ => None,
                    })
                    .collect();
                panic!(
                    "seed {seed}: a fresh sweep still acts after {actions} actions (turn {}, {:?}, stack {}): {events:?} {died:?}; asks {:?}",
                    g.turn_number,
                    g.step,
                    g.stack.len(),
                    probe.pending_decision.as_ref().map(|p| &p.decision),
                );
            }
        }
        // CR 800.4a — a player who left took every object they owned, and
        // control they held over another player's object ended. Debug-only.
        // A loss marked mid-resolution runs its departure pass once the
        // action settles, so a pending ask defers the check (a win drawn off
        // an empty library while a stolen Chulane's ask was open, fuzzed
        // audit pod, seed 3195569 game 17).
        #[cfg(debug_assertions)]
        if !g.is_game_over()
            && (g.pending_decision.is_none() || !g.players.iter().any(|p| p.eliminated && !p.left_game))
        {
            let gone = |p: usize| g.players.get(p).is_none_or(|pl| !pl.is_alive());
            if let Some(c) = g.battlefield.iter().find(|c| gone(c.owner) || gone(c.controller)) {
                panic!(
                    "seed {seed}: {} (owner p{}, controller p{}) outlived a departed seat (turn {}, {:?}, after {actions} actions; left {:?}; pending {:?})",
                    c.definition.name,
                    c.owner,
                    c.controller,
                    g.turn_number,
                    g.step,
                    g.players.iter().map(|p| (p.eliminated, p.left_game)).collect::<Vec<_>>(),
                    g.pending_decision.as_ref().map(|p| &p.decision),
                );
            }
            if let Some((src, controller)) = g.stack.iter().find_map(|si| match si {
                crate::game::types::StackItem::Trigger { source, controller, .. } if gone(*controller) => {
                    Some((*source, *controller))
                }
                _ => None,
            }) {
                panic!(
                    "seed {seed}: a trigger of {src:?} controlled by departed p{controller} is on the stack (turn {})",
                    g.turn_number,
                );
            }
            if let Some((c, caster)) = g.stack.iter().find_map(|si| match si {
                crate::game::types::StackItem::Spell { card, caster, .. } if gone(*caster) || gone(card.owner) => {
                    Some((card, *caster))
                }
                _ => None,
            }) {
                panic!(
                    "seed {seed}: spell {} (owner p{}, caster p{caster}) outlived a departed seat (turn {})",
                    c.definition.name, c.owner, g.turn_number,
                );
            }
        }
        // CR 903.9b — every pod seat answers the library redirect "yes", so a
        // commander in a library and not waiting on its offer reached it past
        // `resolve_zone_change` (an inline push the replacement never saw).
        // Debug-only; off under fuzz, whose seats may decline (CR 903.9b allows it).
        #[cfg(debug_assertions)]
        if fuzz::fuzz_rate().is_none()
            && let Some(c) = g
            .players
            .iter()
            .flat_map(|p| p.library.iter())
            .find(|c| {
                g.players.iter().any(|q| q.commanders.contains(&c.id)) && !g.commander_redirect_offers.contains(&c.id)
            })
        {
            panic!(
                "seed {seed}: commander {} reached a library past the CR 903.9b replacement (turn {}, after {actions} actions)",
                c.definition.name, g.turn_number,
            );
        }
        if any { stale = 0 } else { stale += 1 }
        // `CRAB_CAP_DIAG=<n>` names a *slow* game's board too, once, as it
        // passes `n` actions — a decided game never reaches the line below.
        if let Some(n) = diag_floor.filter(|n| actions >= *n && !diag_said) {
            diag_said = true;
            eprintln!("pod past {n} actions seed {seed}: {}", crate::recommend::cap_diagnosis(&g, actions));
        }
    }
    crate::server::bot::set_jitter_seed(None);
    let stop = stop_reason(&g, spent(actions, plays, pass_streak), max_actions, stale).unwrap_or(StopReason::NoLegalMove);
    // `CRAB_CAP_DIAG` is the two-player loop's knob and it says the same thing
    // here: what was an undecided game actually doing. One `OnceLock` read a
    // game, on the undecided ones only.
    // A draw (CR 104.4a) is undecided too, so it gets the board as well.
    let undecided = !matches!(stop, StopReason::GameOver) || g.game_over == Some(None);
    if crate::recommend::cap_diag_floor().is_some() && undecided {
        eprintln!(
            "pod {stop:?} seed {seed}: {}\n  actions: {}",
            crate::recommend::cap_diagnosis(&g, actions),
            census.render(),
        );
    }
    if let Some(total) = into {
        total.merge(&census);
    }
    PodOutcome { winner: g.game_over.flatten(), actions, plays, turns: g.turn_number, stop }
}

/// Play games `first .. first + count`, rotating the decks through the seats
/// so turn order is not confounded with deck strength (seat 0 is worth a lot
/// in a pod). Game `i` puts deck `d` in seat `(d + i) % n`, and the tally
/// reports wins by *deck*.
///
/// Game `i`'s seed is a pure function of `seed_base` and `i`, so a worker
/// pool can split the range any way it likes and still reproduce the run.
pub fn run_pod_games(
    decks: &[PodDeck],
    first: u32,
    count: u32,
    seed_base: u64,
    max_actions: usize,
    pilot: Pilot,
) -> PodTally {
    run_pod_games_censused(decks, first, count, seed_base, max_actions, pilot, None)
}

/// [`run_pod_games`] with an action census totalled across the batch — the
/// deck-coverage run. Handing one in turns the census on for every game, so
/// this is the slower path and the smoke test does not take it.
pub fn run_pod_games_censused(
    decks: &[PodDeck],
    first: u32,
    count: u32,
    seed_base: u64,
    max_actions: usize,
    pilot: Pilot,
    mut census: Option<&mut ActionCensus>,
) -> PodTally {
    let n = decks.len();
    let mut tally = PodTally { wins: vec![0; n], ..Default::default() };
    if n < 2 {
        return tally;
    }
    let pilots = vec![pilot; n];
    let game_seed = |i: u32| seed_base.wrapping_add(u64::from(i).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    if let Some(cards) = salt::rate() {
        // Every game draws its own salt, so nothing is shared between games.
        for i in first..first.saturating_add(count) {
            let rot = (i as usize) % n;
            let seated: Vec<PodDeck> = (0..n)
                .map(|seat| salt::salted(&decks[(seat + n - rot) % n], cards, game_seed(i), seat))
                .collect();
            let template = build_pod_template(&seated);
            let o = play_one_pod_game_censused(&template, &pilots, max_actions, game_seed(i), census.as_deref_mut());
            tally.record(i, &PodOutcome { winner: o.winner.map(|s| (s + n - rot) % n), ..o });
        }
        return tally;
    }
    // One template per rotation, not per game: a `GameState` clone is a
    // reference bump per zone where rebuilding 100 card definitions a seat
    // is not.
    let templates: Vec<GameState> = (0..n)
        .map(|rot| {
            let seated: Vec<PodDeck> = (0..n).map(|seat| decks[(seat + n - rot) % n]).collect();
            build_pod_template(&seated)
        })
        .collect();
    for i in first..first.saturating_add(count) {
        let rot = (i as usize) % n;
        let o = play_one_pod_game_censused(
            &templates[rot],
            &pilots,
            max_actions,
            game_seed(i),
            census.as_deref_mut(),
        );
        // Seat `s` in rotation `rot` holds deck `(s + n - rot) % n`.
        let by_deck = PodOutcome { winner: o.winner.map(|s| (s + n - rot) % n), ..o };
        tally.record(i, &by_deck);
    }
    tally
}

/// A pod A/B's result: one pilot (the *hero*) in one seat, another in every
/// other seat. Kept per deal group — the `n` games of one deal with the hero
/// in each seat once — because the group, not the game, is the independent
/// unit (its games share decks and shuffle).
#[derive(Debug, Default, Clone)]
pub struct HeroTally {
    pub tally: PodTally,
    /// Games the hero's seat won.
    pub hero_wins: u32,
    /// `group -> (hero wins, games played)` for every group touched.
    pub groups: std::collections::BTreeMap<u32, (u32, u32)>,
}

impl HeroTally {
    /// Fold another worker's tally in; a group split across workers joins up.
    pub fn merge(&mut self, other: &HeroTally) {
        self.tally.merge(&other.tally);
        self.hero_wins += other.hero_wins;
        for (g, (w, n)) in &other.groups {
            let e = self.groups.entry(*g).or_default();
            e.0 += w;
            e.1 += n;
        }
    }

    /// The hero's share of games won, and its standard error over the deal
    /// groups (independent draws; the games inside one are not). Equal
    /// pilots win `1 / seats` of the games.
    pub fn share(&self) -> (f64, f64) {
        let shares: Vec<f64> =
            self.groups.values().filter(|(_, n)| *n > 0).map(|(w, n)| f64::from(*w) / f64::from(*n)).collect();
        let k = shares.len() as f64;
        if k == 0.0 {
            return (0.0, 0.0);
        }
        let mean = shares.iter().sum::<f64>() / k;
        let var = if k > 1.0 { shares.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / (k - 1.0) } else { 0.0 };
        (mean, (var / k).sqrt())
    }
}

/// Play pod A/B games `first .. first + count`: `hero` in one seat, `field`
/// in the rest. Game `i` is deal group `i / n` with the hero in seat `i % n`,
/// so every seat hosts the hero once per deal — the seat advantage and the
/// deal cancel inside a group, the pod version of the two-player ladder's
/// seat-swapped pairs. Group `g` rotates the decks by `g % n` and shuffles
/// off a seed that is a pure function of `seed_base` and `g`, so a worker
/// pool can split the range anywhere.
pub fn run_pod_hero_games(
    decks: &[PodDeck],
    first: u32,
    count: u32,
    seed_base: u64,
    max_actions: usize,
    hero: Pilot,
    field: Pilot,
) -> HeroTally {
    let n = decks.len();
    let mut out = HeroTally { tally: PodTally { wins: vec![0; n], ..Default::default() }, ..Default::default() };
    if n < 2 {
        return out;
    }
    let templates: Vec<GameState> = (0..n)
        .map(|rot| {
            let seated: Vec<PodDeck> = (0..n).map(|seat| decks[(seat + n - rot) % n]).collect();
            build_pod_template(&seated)
        })
        .collect();
    for i in first..first.saturating_add(count) {
        let (group, hero_seat) = (i / n as u32, i as usize % n);
        let rot = group as usize % n;
        let seed = seed_base.wrapping_add(u64::from(group).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let pilots: Vec<Pilot> = (0..n).map(|s| if s == hero_seat { hero } else { field }).collect();
        let o = play_one_pod_game(&templates[rot], &pilots, max_actions, seed);
        let won = o.winner == Some(hero_seat) && o.stop == StopReason::GameOver;
        out.hero_wins += u32::from(won);
        let e = out.groups.entry(group).or_default();
        e.0 += u32::from(won);
        e.1 += 1;
        // Wins by seat, as the smoke test tallies them.
        out.tally.record(i, &o);
    }
    out
}

/// [`run_pod_games`] over `0 .. games`.
pub fn run_pod(
    decks: &[PodDeck],
    games: u32,
    seed_base: u64,
    max_actions: usize,
    pilot: Pilot,
) -> PodTally {
    run_pod_games(decks, 0, games, seed_base, max_actions, pilot)
}

#[cfg(test)]
mod tests {
    /// CR 704.3 — the step advance into the next turn's upkeep sweeps before
    /// anyone has priority: a commander that went home across End → Upkeep
    /// left its Darksteel Mutation attached to nothing (a replay: debug
    /// builds assert the settled-board invariants after every action).
    #[test]
    fn a_step_advance_sweeps_before_upkeep_priority() {
        let d = target_decks();
        let field = [d[88], d[89], d[90], d[91]];
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_games(&field, 17, 1, 43022, 4_000, pilot);
        assert_eq!(t.games, 1);
    }

    /// CR 704.5j — two Vensers, Fervent Forger at one table: each seat's
    /// token-copy ETB took the other's Venser, whose tokens' ETBs copied it
    /// again, 1,538 triggers to the action cap. The copy now takes a
    /// nonlegendary permanent (a replay: it proves the game decides).
    #[test]
    fn two_vensers_do_not_copy_each_other_to_the_action_cap() {
        let d = target_decks();
        let field = [d[160], d[161], d[162], d[163]];
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_games(&field, 11, 1, 34040, 4_000, pilot);
        assert_eq!((t.games, t.undecided()), (1, 0));
    }

    /// CR 707.2 / 104.4b — Astral Dragon's ETB copied a Cursed Mirror into
    /// tokens that each entered as another Astral Dragon aiming at the Mirror
    /// again: 404 Dragons, a growth-loop draw at turn 14 (2 seats 32390 game
    /// 1802). A clone token now declines a self-ETB token copier. A replay.
    #[test]
    fn a_mirror_token_does_not_enter_as_another_astral_dragon() {
        let d = target_decks();
        let field = [d[3333], d[6273]];
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_games(&field, 1802, 1, 32390, 4_000, pilot);
        assert_eq!((t.games, t.undecided()), (1, 0));
    }

    /// CR 603.6a — a Three Blind Mice chapter copied a Trostani token under
    /// six Mondraks: 64 Trostanis each hearing the batch, 4,096 triggers (4
    /// seats 32390 game 49). The copy now takes a target whose batch the
    /// board's listeners can absorb (the Mouse). A replay.
    #[test]
    fn a_saga_copy_skips_a_listener_whose_batch_floods_the_stack() {
        let d = target_decks();
        let field = [d[4207], d[4810], d[1080], d[1832]];
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_games(&field, 49, 1, 32390, 4_000, pilot);
        assert_eq!((t.games, t.undecided()), (1, 0));
    }

    /// CR 601.2g — a `{1}, {T}` mana source must not pay its own {1}: the
    /// restricted-source search (Vedalken Engineer) restored a payment
    /// snapshot taken before the {T}, so Dimir Signet funded itself until the
    /// stack overflowed casting Breya. A replay: once the bot or decks change
    /// it only proves the game still finishes.
    #[test]
    fn a_mana_source_paying_for_itself_does_not_overflow() {
        let d = target_decks();
        let field = [d[50], d[47], d[44], d[38]];
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_games(&field, 544, 1, 10129, 4_000, pilot);
        assert_eq!(t.games, 1);
    }

    /// CR 614.13 — a doubled one-token mint marks the token list before it
    /// mints; a resumed resolution inside the bot's loop probe left the list
    /// shorter than the mark and `len() - mark` sliced out of range (a panic,
    /// pod sweep 31138, 6 seats, game 886). A replay: it proves the game ends.
    #[test]
    fn a_resumed_token_mint_does_not_slice_past_its_mark() {
        let d = target_decks();
        let field = [d[5388], d[3669], d[5767], d[5514], d[2527], d[5284]];
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_games(&field, 886, 1, 31138, 4_000, pilot);
        assert_eq!(t.games, 1);
    }

    use super::*;

    /// CR 718.2 — a seat whose deck opens Attractions brings an Attraction
    /// deck of distinct names (at least ten), shuffled per game; a seat
    /// whose deck doesn't brings none.
    #[test]
    fn cr_718_2_a_seat_that_opens_attractions_brings_an_attraction_deck() {
        let myra = SeatDeck { commanders: decks::MYRA_THE_MAGNIFICENT_COMMANDERS, main: decks::MYRA_THE_MAGNIFICENT_MAIN };
        let other = SeatDeck::from(&target_decks()[0]);
        let g = build_pod_template_from(&[myra, other]);
        let names: std::collections::HashSet<_> =
            g.players[0].attraction_deck.iter().map(|c| c.definition.name).collect();
        assert!(names.len() >= 10 && names.len() == g.players[0].attraction_deck.len());
        assert!(g.players[1].attraction_deck.is_empty());
    }

    fn rofellos_pod(seats: usize) -> Vec<PodDeck> {
        pod_field(seats)
    }

    /// CR 903.5a/903.5b — every target deck is 100 cards, singleton, on
    /// identity and led by a legal commander. The pod run is only a smoke
    /// test of the *format* if its decks are legal to begin with.
    #[test]
    fn cr_903_5a_target_decks_are_legal_commander_decks() {
        for d in target_decks() {
            // CR 903.5a; a Rulebreaker "no maximum deck size" commander (Whtz)
            // only sets the floor.
            if d.no_max_deck_size() {
                assert!(d.card_count() >= 100, "{}: deck size", d.name);
            } else {
                assert_eq!(d.card_count(), 100, "{}: deck size", d.name);
            }
            let deck = crate::format::Deck {
                main: d.main.iter().map(|f| f()).collect(),
                commanders: d.commanders.iter().map(|f| f()).collect(),
                ..Default::default()
            };
            if let Err(e) = crate::format::validate_commander_deck(&deck) {
                panic!("{} is not a legal Commander deck: {e:?}", d.name);
            }
        }
    }

    /// CR 903.7 — every seat starts with its commander in the command zone,
    /// and CR 903.6 gives every seat 40 life.
    #[test]
    fn cr_903_7_every_seat_starts_with_a_seated_commander() {
        let g = build_pod_template(&rofellos_pod(4));
        assert_eq!(g.players.len(), 4);
        for p in &g.players {
            assert_eq!(p.life, 40);
            assert_eq!(p.command.len(), 1);
            assert_eq!(p.commanders.len(), 1);
            assert_eq!(p.library.len(), 99);
        }
    }

    /// CR 702.124b/d — the partner seat, so the pair is exercised by real
    /// games: both commanders start in the command zone, its 99 is 98, and the
    /// games finish. It sits past `pod_field(4)`, so the test names the field.
    ///
    /// ⚠ Found by shape, not position (`last()` broke when Edgar was
    /// appended), and the shape is CR 702.124h's — two *creature* cards with
    /// Partner — since the Background seat is also a pair.
    #[test]
    fn cr_702_124b_a_two_commander_seat_plays_a_pod_game() {
        let field = target_decks();
        let partner = *field
            .iter()
            .find(|d| d.commanders.len() == 2 && d.commanders.iter().all(|f| f().is_creature()))
            .expect("a two-creature-commander deck");
        assert_eq!(partner.commanders.len(), 2);
        assert_eq!(partner.card_count(), 100, "CR 702.124b counts both commanders");

        let decks = vec![partner, field[0], field[1], field[2]];
        let t = build_pod_template(&decks);
        assert_eq!(t.players[0].command.len(), 2, "both begin in the command zone");
        assert_eq!(t.players[0].commanders.len(), 2);
        assert_eq!(t.players[0].library.len(), 98);
        for p in &t.players {
            assert_eq!(p.life, 40);
        }

        let pilots = vec![Pilot::default(); 4];
        for seed in [0xC0FFEE_u64, 43, 4242] {
            let o = play_one_pod_game(&t, &pilots, 50_000, seed);
            assert!(o.winner.is_some(), "seed {seed} left the pod undecided");
            assert!(o.turns > 0);
        }
    }

    /// CR 903.3a — a non-creature commander (planeswalker), the seat that
    /// pilots `CardDefinition::can_be_commander`; found by shape like the
    /// Partner test. It is recast under the CR 903.8 tax like any other, and
    /// its commander-damage tally stays zero: CR 903.10a counts combat damage.
    #[test]
    fn cr_903_3a_a_planeswalker_commander_seat_plays_a_pod_game() {
        let field = target_decks();
        // One commander, not a creature: the arity keeps this off the
        // Background seat, whose second commander is a non-creature too.
        let pw = *field
            .iter()
            .find(|d| d.commanders.len() == 1 && !d.commanders[0]().is_creature())
            .expect("a lone non-creature commander");
        assert_eq!(pw.card_count(), 100);
        let def = pw.commanders[0]();
        assert!(def.can_be_commander, "CR 903.3a — the printed permission");
        assert!(!def.is_creature(), "and it is not a creature");

        let decks = vec![pw, field[0], field[1], field[3]];
        let t = build_pod_template(&decks);
        assert_eq!(t.players[0].command.len(), 1, "it begins in the command zone");
        assert_eq!(t.players[0].commanders.len(), 1);
        assert_eq!(t.players[0].library.len(), 99);

        let pilots = vec![Pilot::default(); 4];
        for seed in [0xC0FFEE_u64, 43, 4242] {
            let o = play_one_pod_game(&t, &pilots, 50_000, seed);
            assert!(o.winner.is_some(), "seed {seed} left the pod undecided");
            assert!(o.turns > 0);
        }
    }

    /// CR 702.124k — "Choose a Background": the seat that pilots the keyword
    /// and `format::is_background_pair`. Unlike the Partner test, the second
    /// commander is not a creature (which `is_legal_commander` rejects on its
    /// own), CR 702.124c combines identities across a creature and an
    /// enchantment, and CR 702.124d's second tally stays zero (an enchantment
    /// deals no combat damage) — why this pair rather than Gut + Archaeologist.
    #[test]
    fn cr_702_124k_a_background_pair_plays_a_pod_game() {
        use crate::card::KeywordSlice;
        use crate::format::is_legal_commander;
        let field = target_decks();
        let bg = *field
            .iter()
            .find(|d| d.commanders.len() == 2 && !d.commanders[1]().is_creature())
            .expect("a Choose-a-Background deck");
        assert_eq!(bg.card_count(), 100, "CR 903.5a counts both commanders");

        let (lead, back) = (bg.commanders[0](), bg.commanders[1]());
        assert!(
            lead.keywords.has_kw(&crate::card::Keyword::ChooseABackground),
            "CR 702.124k — the first half carries the keyword",
        );
        assert!(back.is_enchantment() && back.is_legendary(), "and the second is a legendary enchantment");
        assert!(
            !is_legal_commander(&back),
            "CR 702.124k — a Background is not a commander on its own",
        );
        assert!(
            crate::format::commanders_may_pair(&lead, &back),
            "but the pair is legal together",
        );

        let decks = vec![bg, field[0], field[1], field[2]];
        let t = build_pod_template(&decks);
        assert_eq!(t.players[0].command.len(), 2, "both begin in the command zone");
        assert_eq!(t.players[0].commanders.len(), 2);
        assert_eq!(t.players[0].library.len(), 98);

        let pilots = vec![Pilot::default(); 4];
        for seed in [0xC0FFEE_u64, 43, 4242] {
            let o = play_one_pod_game(&t, &pilots, 50_000, seed);
            assert!(o.winner.is_some(), "seed {seed} left the pod undecided");
            assert!(o.turns > 0);
        }
    }

    /// CR 702.49d — commander ninjutsu: the one way out of the command zone
    /// that is not a cast, so the CR 903.8 tax never applies. The commander
    /// starts in the command zone, ninjutsu leaves `commander_cast_count`
    /// untouched, and seeded games finish; unlike the planeswalker and
    /// Background seats, its commander-damage tally is live (CR 903.10a).
    #[test]
    fn cr_702_49d_a_commander_ninjutsu_seat_plays_a_pod_game() {
        use crate::card::{Keyword, KeywordSlice};
        let field = target_decks();
        let nin = *field
            .iter()
            .find(|d| {
                d.commanders.len() == 1
                    && d.commanders[0]()
                        .keywords
                        .iter()
                        .any(|k| matches!(k, Keyword::CommanderNinjutsu(_)))
            })
            .expect("a commander-ninjutsu deck");
        assert_eq!(nin.card_count(), 100);
        let def = nin.commanders[0]();
        assert!(def.is_creature(), "CR 702.49d rides a creature");
        assert!(
            !def.keywords.has_kw(&Keyword::Ninjutsu(Default::default())),
            "the command-zone keyword is its own, not plain ninjutsu",
        );

        let decks = vec![nin, field[0], field[1], field[2]];
        let t = build_pod_template(&decks);
        assert_eq!(t.players[0].command.len(), 1, "it begins in the command zone");
        assert_eq!(t.players[0].commanders.len(), 1);
        assert_eq!(t.players[0].library.len(), 99);
        assert!(
            t.commander_cast_count.is_empty(),
            "CR 903.8's tally starts empty and ninjutsu never adds to it",
        );

        let pilots = vec![Pilot::default(); 4];
        for seed in [0xC0FFEE_u64, 43, 4242] {
            let o = play_one_pod_game(&t, &pilots, 50_000, seed);
            assert!(o.winner.is_some(), "seed {seed} left the pod undecided");
            assert!(o.turns > 0);
        }
    }

    /// CR 903.5a/c — the official-list seats, taken card for card. They seat
    /// what no hand-built list did — graveyard casts (Kotis, CR 601.2a),
    /// graveyard-only mana (Lord of the Forsaken, CR 106.6), a pay-one-of-three
    /// additional cost (Dusk Mangler, CR 601.2b), a trigger that works while
    /// suspended (Nihilith, CR 702.62b) — so a four-seat pod with each must
    /// finish.
    ///
    /// The full sweep is `#[ignore]`d (6,138 seats: about 25 minutes debug on
    /// the default suite's cores, 2026-12-02); run it whenever seats are added
    /// or a pod-bot change lands: `cargo nextest run -p crabomination --lib
    /// --run-ignored only -E 'test(cr_903_5a_the_official_precon_seats_play_pod_games)'`
    /// (`--cargo-profile overflow` and `CRAB_SEAT_SHARD` as before). The
    /// default suite plays a fixed sample instead
    /// (`cr_903_5a_a_sample_of_the_official_precon_seats_play_pod_games`).
    #[test]
    #[ignore = "the full sweep: run with --run-ignored (see the doc comment)"]
    fn cr_903_5a_the_official_precon_seats_play_pod_games() {
        play_precon_seats(false);
    }

    /// The default suite's slice of the sweep above: every 16th seat plus the
    /// newest 48, about 430 games (each seat entry names the rule it was added
    /// for, so the newest are the ones most likely to break). `CRAB_SEAT` or
    /// `CRAB_SEAT_SHARD` selects from the whole table instead.
    #[test]
    fn cr_903_5a_a_sample_of_the_official_precon_seats_play_pod_games() {
        play_precon_seats(true);
    }

    fn play_precon_seats(sample: bool) {
        let field = target_decks();
        // One seeded game a seat (three a seat took the sweep to 55 minutes).
        let seats: &[(&str, &[u64])] = &[
            ("Teval", &[0x7E7A1_u64]),
            ("N'ghathrod", &[0xC1B]),
            ("Clavileño", &[0xB100D]),
            ("Zndrsplt", &[0xC0141]),
            ("Zada", &[0x2ADA]),
            ("Gisa", &[0x6154]),
            ("Ghalta", &[0x6A17A]),
            // CR 903.3a — a planeswalker commander with a lieutenant in its 99.
            ("Teferi", &[0x7EFE41]),
            ("Kalemne", &[0xCA1E]),
            ("Kardur", &[0xCA2D]),
            ("Kaalia", &[0xCAA1]),
            ("Zedruu", &[0x2ED7]),
            ("The Mimeoplasm", &[0x3133]),
            ("Riku", &[0x21C0]),
            ("Saskia", &[0x5A5C]),
            ("Isperia", &[0x15BE]),
            ("Ranar", &[0x5A4A]),
            ("Wilhelt", &[0x3117]),
            ("Hazel", &[0x4A2E]),
            ("Lord Windgrace", &[0x7D18]),
            ("Derevi", &[0xDE7E]),
            ("Atarka", &[0xA7A4]),
            // CR 701.15 — goad from resolutions, holds and attachments.
            ("Nelly Borca", &[0xBE11]),
            // A random-opponent attack requirement (Territorial Hellkite).
            ("Eshki", &[0xE5C1]),
            ("Zinnia", &[0x2177]),
            ("Ellivere", &[0xE111]),
            // CR 702.51 — convoke taps fire "becomes tapped" triggers.
            ("Kasla", &[0xCA51]),
            // CR 903.9 — Myth Unbound's command-zone draws, Empyrial Storm's copies.
            ("Estrid", &[0xE571]),
            // CR 122.1b — keyword counters from the graveyard (Kathril).
            ("Kathril", &[0xCA7B]),
            // Library-top Equipment riders, CR 706.2 natural-max draws.
            ("Galea", &[0x6A1E]),
            // CR 700.9 — modified creatures; CR 603.10 computed LKI power.
            ("Chishiro", &[0xC415]),
            // CR 903.3a — a planeswalker commander; CR 105.2c all-colors tokens.
            ("Jared", &[0x7A2E]),
            // CR 614.1c — enters-with counters read from a graveyard (Dearly
            // Departed); CR 702.16 protection from a chosen creature type.
            ("Jirina", &[0x1714]),
            // CR 702.181a Mobilize, CR 614.1a token replacement, CR 903.3 commander attacks.
            ("Zurgo Stormrender", &[0x2B60]),
            // CR 613.1d layered outlaws; CR 122.1 hit counters in exile.
            ("Olivia", &[0x0117]),
            // CR 707.10 — copies, Twinning Staff's +1, granted conspire.
            ("Kalamax", &[0xCA1A]),
            // CR 702.94 granted miracle, CR 122.1d stun lock, CR 709 Rooms.
            ("Aminatou, Veil", &[0xA417]),
            // CR 702.140 mutate, CR 306.5b X loyalty, CR 207.2c spell mastery.
            ("Otrimi", &[0x0791]),
            // Coven (three different powers), CR 303.4a player Curses, CR 107.3 X.
            ("Leinore", &[0x1E17]),
            // CR 113.6b eminence from the command zone; CR 602.5b tap-X costs.
            ("Sidar", &[0x51DA]),
            // Everything counters (every land type), CR 701.5 Summary Dismissal.
            ("Omo", &[0x0A0A]),
            // CR 702.152 granted blitz, CR 508.1a Weathered Sentinels, CR 701.15 goad.
            ("Henzie", &[0x4E21]),
            // CR 113.6b command-zone upkeep life; CR 701.10g power exchange;
            // Order of Succession's pass around the table.
            ("Oloro", &[0x0107]),
            // CR 702.29 cycling for {0} (Gavi, New Perspectives); CR 614.1a Sarcophagus.
            ("Gavi", &[0x6A71]),
            // CR 701.34 manifest from another library, CR 106.6 spend
            // restrictions, CR 702.99 cipher.
            ("Gonti, Canny", &[0x6071]),
            // CR 614.13/614.16 for every player (Primal Vigor); owners regain
            // control (Brooding Saurian); a cast trigger counting mana spent.
            ("Prossh", &[0x9055]),
            // CR 700.8 parties (Stick Together), CR 611.2b next-turn copies.
            ("Morophon", &[0x0A0B]),
            // CR 700.8 full party, CR 702.84 granted unearth, CR 603.3d
            // once-each-turn grants (Folk Hero).
            ("Nalia", &[0x4A11]),
            // CR 107.16 energy; CR 118.9 an energy alternative cost.
            ("Saheeli, Radiant", &[0x5A4E]),
            // CR 614 Warlocks exiled instead of dying (Lorcan); CR 603.10 a dead
            // blocker (Death Tyrant); CR 508.1 "whenever you attack a player".
            ("Prosper", &[0x9A05]),
            // CR 702.37 morph and megamorph, CR 614 Rayami's death exile,
            // CR 903.9 commanders sent home.
            ("Kadena", &[0x6ADE]),
            // CR 122.1b kinds of counters, CR 122.1c shields, CR 707.10c
            // copies that spread their removal.
            ("Perrie", &[0x9E44]),
            // CR 702.74 granted evoke (Ashling), CR 702.143 foretold
            // Haunting Voyage, CR 702.141 encore.
            ("Ashling", &[0xA541]),
            // CR 702.35 madness (paid, {X}, targeted), a reversed turn order.
            ("Anje", &[0xA41E]),
            // CR 702.34 flashback copied by Sevinne, CR 725.2 ending the
            // combat phase.
            ("Sevinne", &[0x5E71]),
            // CR 603.2d Wayta's doubled enrage, CR 615 Temple Altisaur's
            // prevention, CR 610.3 Bronzebeak Foragers' exile.
            ("Pantlaza", &[0x9A47]),
            // CR 702.143 foretell, CR 107.3 an {X}{X} payment (Numa).
            ("Lathril", &[0x1A7A]),
            // CR 702.124j partner with, CR 701.54 the Ring tempts you.
            ("Frodo", &[0xF20D]),
            // CR 702.6 equip (a legendary equip cost), CR 702.143 foretold
            // "cast from exile" riders, one destroy per opponent.
            ("Cloud, Ex", &[0xC10D]),
            // CR 702.152 blitz from the graveyard, CR 700.2 a random mode,
            // CR 101.4 opponents choosing in turn order.
            ("Terra, Herald", &[0x7E44]),
            // CR 306.5b Empower Jace tokens, CR 508.1 Jace's attack tax,
            // CR 702.26 Teferi's Reproach.
            ("Jace, Multiverse", &[0x7ACE]),
            // CR 726 the monarch, CR 508.1c a gated attack restriction,
            // restricted Vibranium mana.
            ("T'Challa", &[0x7C4A]),
            // CR 702.157 squad's non-mana cost, CR 701.38 a most-votes
            // council, CR 702.138 granted escape.
            ("Caesar", &[0xCAE5]),
            // CR 701.50 connive triggers, CR 702.62 granted suspend.
            ("Doctor Doom", &[0xD00D]),
            // CR 702.85 granted cascade, CR 615 Khârn's control swap, CR
            // 508.1d a forced attack.
            ("Abaddon", &[0xABAD]),
            // CR 701.55 villainous choices (doubled by The Valeyard), CR 708.2
            // face-down Cybermen.
            ("Davros", &[0xDA05]),
            // CR 701.54 time travel, CR 702.62 suspend, a Doctor's companion.
            ("The Tenth Doctor", &[0x7E17]),
            // CR 603.2c "each lose exactly 1 life" batches, Manabarbs' per-land
            // triggers, Mount Doom's choose-two wipe.
            ("Ob Nixilis, Captive", &[0x0B41]),
            // CR 702.40 a granted storm, Ashling's escalating Magecraft.
            ("Storm, Force", &[0x5704]),
            // CR 702.130 enrage loops (Polyraptor, Forerunner of the Empire).
            ("Indoraptor", &[0x1D0A]),
            // CR 702.61 split second from artifact mana, Knuckles' Treasures.
            ("Shadow the", &[0x5ADE]),
            // CR 614.1a the noncombat floor, CR 712 Ojer and Urabrask flipping.
            ("Ojer Axonil", &[0x03E5]),
            // A turn discount sized by life lost (Rowan), Vilis' draws.
            ("Rowan, Scion", &[0x2043]),
            // CR 612 exchanged text boxes, CR 702.116 myriad.
            ("Deadpool", &[0xDEAD]),
            // CR 702.49 ninjutsu granted to every creature card in hand.
            ("Satoru", &[0x5A70]),
            // Volo's copied creature spells, Volo's Journal's noted types.
            ("Volo, Guide", &[0x7010]),
            // CR 701.55 villainous choices each end step, Blitzwing converting.
            ("Dr. Eggman", &[0xE66]),
            // Death triggers twice (Teysa), CR 701.21 untap-proliferate (Kilo),
            // draw pings (Niv-Mizzet), enchantment flicker (Yuna), library-top
            // casting (Elsha), extra mana (Kinnan), slime counters (Toxrill).
            ("Teysa Karlov", &[0x7E5A]),
            ("Kilo, Apogee", &[0x4110]),
            ("Niv-Mizzet, Parun", &[0x41F0]),
            ("Yuna, Grand", &[0x4A1A]),
            ("Elsha", &[0xE15A]),
            ("Kinnan", &[0x4144]),
            ("Toxrill", &[0x7055]),
            // Towns (Minstrel), CR 702.85 granted cascade (First Sliver),
            // enchantment tutors (Zur), free casts off every library (Etali),
            // X copies (Lucea), CR 701.38 council's dilemma votes (Tivit),
            // exile-until-land (Umbris), granted storm (Prismari), counter
            // pings (Shalai and Hallar), granted mill abilities (Phenax).
            ("The Wandering Minstrel", &[0x3135]),
            ("The First Sliver", &[0x5115]),
            ("Zur the Enchanter", &[0x2042]),
            ("Etali, Primal Conqueror", &[0xE7A1]),
            ("Magus Lucea", &[0x1CEA]),
            ("Tivit", &[0x7171]),
            ("Umbris", &[0x0B15]),
            ("Prismari", &[0x9215]),
            ("Shalai and Hallar", &[0x5A1A]),
            ("Phenax", &[0x9E4A]),
            // Token taps (Baylen), CR 614.1a token replacement (Chatterfang),
            // Dragon digs (Ureni), draw triggers (Xyris, Sheoldred), CR 603.2d
            // doubled enters triggers (Yarok), goaded Birds (Rendmaw),
            // graveyard returns (Celes), CR 702.153 granted casualty
            // (Silverquill), cast triggers and bounce (Chulane), Rabbit
            // pumps (Finneas), discard-to-cast (Cruelclaw).
            ("Baylen, the Haymaker", &[0xBA71]),
            ("Chatterfang, Squirrel General", &[0xC4A7]),
            ("Ureni of the Unwritten", &[0x02E1]),
            ("Xyris, the Writhing Storm", &[0x0715]),
            ("Yarok, the Desecrated", &[0x7A40]),
            ("Rendmaw, Creaking Nest", &[0x2E4D]),
            ("Celes, Rune Knight", &[0xCE1E]),
            ("Sheoldred, the Apocalypse", &[0x5E0A]),
            ("Silverquill, the Disputant", &[0x5117]),
            ("Chulane, Teller of Tales", &[0xC401]),
            ("Finneas, Ace Archer", &[0xF1EA]),
            ("The Infamous Cruelclaw", &[0xC2E1]),
            // Spell-cast payoffs (Vivi, Kykar, Alania, Veyran, Bria), draw
            // pings (Nekusar), death drains and a transform (Sephiroth), X
            // Hydras (Zaxara), landfall tiers (Omnath), token draws (Marneus),
            // Zombie loots (Varina), graveyard artifact casts (Noctis).
            ("Vivi Ornitier", &[0x0171]),
            ("Nekusar, the Mindrazer", &[0x4E45]),
            ("Sephiroth, Fabled SOLDIER", &[0x5E91]),
            ("Zaxara, the Exemplary", &[0x2A4A]),
            ("Omnath, Locus of Creation", &[0x0C2E]),
            ("Marneus Calgar", &[0x4A2E]),
            ("Kykar, Wind's Fury", &[0x4F4A]),
            ("Varina, Lich Queen", &[0x7A21]),
            ("Alania, Divergent Storm", &[0xA1A1]),
            ("Veyran, Voice of Duality", &[0x7E72]),
            ("Bria, Riptide Rogue", &[0xB21A]),
            ("Noctis, Prince of Lucis", &[0x40C7]),
            // CR 106.4 lost mana turned black; CR 310.12b Invasion of Alara.
            ("Omnath, Locus of All", &[0x0A11]),
            // Graveyard replays (Muldrotha), play/cast loots (Flubs), cast
            // drains and a life-paid CR 903.8 tax (Liesa), counters spent as mana
            // (Ramos), kept green mana (Omnath), landfall pings (Tannuk),
            // Hydra cost cuts and fights (Gargos).
            ("Muldrotha, the Gravetide", &[0x40D2]),
            ("Flubs, the Fool", &[0xF1B5]),
            ("Liesa, Shroud of Dusk", &[0x1E5A]),
            ("Ramos, Dragon Engine", &[0x2A05]),
            ("Omnath, Locus of Mana", &[0x0A7A]),
            ("Tannuk, Memorial Ensign", &[0x7A44]),
            ("Gargos, Vicious Watcher", &[0x6A26]),
            // Creature-spell discounts (Animar), 1-damage pings (Ghyrson),
            // Sliver tutors and thefts (Sliver Overlord), land-to-graveyard
            // draws (Gitrog), lifegain drains (Dina).
            ("Animar, Soul of Elements", &[0xA41A]),
            ("Ghyrson Starn, Kelermorph", &[0x6475]),
            ("Sliver Overlord", &[0x5110]),
            ("The Gitrog Monster", &[0x6170]),
            ("Dina, Soul Steeper", &[0xD1A5]),
            ("Betor, Ancestor's Voice", &[0xBE70]),
            ("Witherbloom, the Balancer", &[0x3B10]),
            ("Judith, Carnage Connoisseur", &[0x1D17]),
            ("Korvold, Fae-Cursed King", &[0xC0B0]),
            ("Hope Estheim", &[0x40BE]),
            ("Alela, Artful Provocateur", &[0xA1E1]),
            ("The Scarab God", &[0x5CAB]),
            ("Grand Arbiter Augustin IV", &[0x6A4B]),
            ("Thalia and The Gitrog Monster", &[0x7A16]),
            ("Queza, Augur of Agonies", &[0x0E2A]),
            ("Omnath, Locus of Rage", &[0x0AA6]),
            ("The Necrobloom", &[0xEC0B]),
            ("Atraxa, Grand Unifier", &[0xA7AA]),
            ("Codie, Vociferous Codex", &[0xC0D1]),
            ("Blech, Loafing Pest", &[0xB1EC]),
            ("Fynn, the Fangbearer", &[0xF1BB]),
            ("Feather, the Redeemed", &[0xFEA7]),
            ("Narset, Enlightened Exile", &[0x4A25]),
            ("Raffine, Scheming Seer", &[0x4AFF]),
            ("The Mindskinner", &[0x3155]),
            ("Atla Palani, Nest Tender", &[0xA71A]),
            ("Betor, Kin to All", &[0xBE71]),
            ("Lumra, Bellow of the Woods", &[0x1B4A]),
            // 9196, not 9195: once the bot stopped buying evasion under Sphere
            // of Safety (CR 508.1g), 9195 reached Ghostly Dancers + Secret
            // Arcade, a true unbounded mandatory loop that ends as a board cap.
            ("Marina Vendrell", &[0x3A41]),
            ("Aloy, Savior of Meridian", &[0xA109]),
            ("Marchesa, the Black Rose", &[0x3A4C]),
            ("Brago, King Eternal", &[0xB4A6]),
            ("Jetmir, Nexus of Revels", &[0x7E71]),
            ("Kefka, Court Mage", &[0xEFCA]),
            ("Glarb, Calamity's Augur", &[0x61A8]),
            ("Hashaton, Scarab's Fist", &[0x4A54]),
            ("Kraum, Ludevic's Opus", &[0x7A4B]),
            ("Thrasios, Triton Hero", &[0x7A51]),
            ("Infinite Guideline Station", &[0x16E5]),
            ("Gishath, Sun's Avatar", &[0x615A]),
            ("Shorikai, Genesis Engine", &[0x5401]),
            ("Golbez, Crystal Collector", &[0x601B]),
            ("Urza, Lord High Artificer", &[0x0F2A]),
            ("Mendicant Core, Guidelight", &[0x3E4D]),
            ("Wick, the Whorled Mind", &[0x31C4]),
            ("Vren, the Relentless", &[0x7E0E]),
            ("Krenko, Mob Boss", &[0x4E7B]),
            ("Arabella, Abandoned Doll", &[0xA4AB]),
            ("Coram, the Undertaker", &[0xC0A4]),
            ("Sythis, Harvest's Hand", &[0x5717]),
            ("Jin Sakai, Ghost of Tsushima", &[0x715A]),
            ("Sonic the Hedgehog", &[0x5021]),
            ("Arcades, the Strategist", &[0xA4CA]),
            ("Queen Marchesa", &[0x4A2C]),
            ("Kenrith, the Returned King", &[0x4E7A]),
            ("Fire Lord Azula", &[0xA2A1]),
            ("Minsc & Boo, Timeless Heroes", &[0xB00B]),
            ("The Jolly Balloon Man", &[0xBA11]),
            ("Eriette of the Charmed Apple", &[0xE21E]),
            ("Alela, Cunning Conqueror", &[0xA1E1]),
            ("Ovika, Enigma Goliath", &[0x0F1C]),
            ("Tannuk, Steadfast Second", &[0x7A23]),
            ("Gev, Scaled Scorch", &[0x6E55]),
            ("Kudo, King Among Bears", &[0xBEA2]),
            ("Rocco, Cabaretti Caterer", &[0x20CC]),
            ("Sokka, Tenacious Tactician", &[0x50CA]),
            ("Tifa Lockhart", &[0x71FA]),
            ("Winota, Joiner of Forces", &[0x3107]),
            ("Ziatora, the Incinerator", &[0x21A7]),
            ("Helga, Skittish Seer", &[0x4E16]),
            ("Vihaan, Goldwaker", &[0x71AA]),
            ("Tayam, Luminous Enigma", &[0x7A4A]),
            ("Brenard, Ginger Sculptor", &[0xB2E9]),
            ("Hazezon, Shaper of Sand", &[0x4A2E]),
            ("Eluge, the Shoreless Sea", &[0xE106]),
            ("Roxanne, Starfall Savant", &[0x20A2]),
            ("Lightning, Army of One", &[0x1197]),
            ("Isshin, Two Heavens as One", &[0x1551]),
            ("Jodah, the Unifier", &[0x10DA]),
            ("Ygra, Eater of All", &[0x1964]),
            ("Orvar, the All-Form", &[0x0A7F]),
            ("Sisay, Weatherlight Captain", &[0x515A]),
            ("Kuja, Genome Sorcerer", &[0x0C1A]),
            ("Urtet, Remnant of Memnarch", &[0x0B7E]),
            ("Kona, Rescue Beastie", &[0x0C0A]),
            ("Marrow-Gnawer", &[0x0A12]),
            ("Alexios, Deimos of Kosmos", &[0x0A1E]),
            ("Raggadragga, Goreguts Boss", &[0x0A6A]),
            ("Athreos, Shroud-Veiled", &[0x0A71]),
            ("Rakdos, the Muscle", &[0x0A72]),
            ("Captain N'ghathrod, EDHREC", &[0x0A73]),
            ("Kotis, the Fangkeeper", &[0x0A74]),
            ("Henzie \"Toolbox\" Torre, EDHREC", &[0x0A75, 335, 9260]),
            ("Frodo + Sam, EDHREC", &[0x0A76]),
            ("K'rrik, Son of Yawgmoth, EDHREC", &[0x0A77]),
            ("Voja, Jaws of the Conclave", &[0x0A78]),
            ("Choco, Seeker of Paradise", &[0x0A79]),
            ("Light-Paws, Emperor's Voice", &[0x0A7A]),
            ("Yurlok of Scorch Thrash", &[0x0A7B]),
            ("Rocco, Street Chef", &[0x0A7C]),
            ("Tinybones, Bauble Burglar", &[0x0A7D]),
            ("Indominus Rex, Alpha", &[0x0A7E]),
            ("Tergrid, God of Fright", &[0x0A7F]),
            ("Athreos, God of Passage", &[0x0A80]),
            ("Ketramose, the New Dawn", &[0x0A81]),
            ("Niko, Light of Hope", &[0x0A82]),
            ("Syr Gwyn, Hero of Ashvale", &[0x0A83]),
            ("Kastral, the Windcrested", &[0x0A84]),
            ("Jodah, Archmage Eternal", &[0x0A85]),
            ("Child of Alara", &[0x0A86]),
            ("Rakdos, Lord of Riots", &[0x0A87]),
            ("Myrel, Shield of Argive", &[0x0A88]),
            ("Be'lakor, the Dark Master", &[0x0A89]),
            ("Anti-Venom, Horrifying Healer", &[0x0A8A]),
            ("Fire Lord Zuko", &[0x0A8B]),
            ("Arna Kennerüd, Skycaptain", &[0x0A8C]),
            ("Terra, Magical Adept", &[0x0A8D]),
            ("Atreus, Impulsive Son", &[0x0A8E]),
            ("Kratos, God of War", &[0x0A8F]),
            ("Eddie Brock", &[0x0A90]),
            ("Nicol Bolas, the Ravager", &[0x0A91]),
            ("Shilgengar, Sire of Famine", &[0x0A92]),
            ("Norin the Wary", &[0x0A93]),
            ("Katara, the Fearless", &[0x0A94]),
            ("Azlask, the Swelling Scourge", &[0x0A95]),
            ("The Mycotyrant", &[0x0A96]),
            ("Shroofus Sproutsire", &[0x0A97]),
            ("Miirym, Sentinel Wyrm", &[0x0A98]),
            ("Tiamat", &[0x0A99]),
            ("Thranduil, the Elvenking", &[0x0A9A]),
            ("Maralen, Fae Ascendant", &[0x0A9B]),
            ("Najeela, the Blade-Blossom", &[0x0A9C]),
            ("Toph, the First Metalbender", &[0x0A9D]),
            ("Wolverine, Best There Is", &[0x0A9E]),
            ("Captain Howler, Sea Scourge", &[0x0A9F]),
            ("Magda, Brazen Outlaw", &[0x0AA0]),
            ("Avatar Aang", &[0x0AA1]),
            ("Lorehold, the Historian", &[0x0AA2]),
            ("High Perfect Morcant", &[0x0AA3]),
            ("Iroh, Grand Lotus", &[0x0AA4]),
            ("Galadriel, Light of Valinor", &[0x0AA5]),
            ("Skullbriar, the Walking Grave", &[0x0AA6]),
            ("Aragorn, the Uniter", &[0x0AA7]),
            // 9311 is a CR 104.4a draw: Descent into Avernus drops both
            // survivors to 0 in one upkeep. The seat test wants a winner.
            ("Ragost, Deft Gastronaut", &[0x0AA8]),
            ("Iron Man, Titan of Innovation", &[0x0AA9]),
            ("Jon Irenicus, Shattered One", &[0x0AAA]),
            ("Obeka, Splitter of Seconds", &[0x0AAB]),
            ("Captain America, First Avenger", &[0x0AAC]),
            ("Doran, Besieged by Time", &[0x0AAD]),
            ("Lord of the Nazgûl", &[0x0AAE]),
            ("Leonardo, the Balance", &[0x0AAF]),
            ("Norman Osborn", &[0x0AB0]),
            ("Reaper King", &[0x0AB1]),
            ("Sauron, the Dark Lord", &[0x0AB2]),
            ("Saruman, the White Hand", &[0x0AB3]),
            ("Kibo, Uktabi Prince", &[0x0AB4]),
            ("Shelob, Child of Ungoliant", &[0x0AB5]),
            ("Marvo, Deep Operative", &[0x0AB6]),
            ("Tom Bombadil", &[0x0AB7]),
            ("Edward Kenway", &[0x0AB8]),
            ("Hylda of the Icy Crown", &[0x0AB9]),
            ("Mr. House, President and CEO", &[0x0ABA]),
            ("Ezio Auditore da Firenze", &[0x0ABB]),
            ("Tovolar, Dire Overlord", &[0x0ABC]),
            ("Xenagos, God of Revels", &[0x0ABD]),
            ("Kess, Dissident Mage", &[0x0ABE]),
            ("Vnwxt, Verbose Host", &[0x0ABF]),
            ("Szarel, Genesis Shepherd", &[0x0AC0]),
            ("Winter, Misanthropic Guide", &[0x0AC1]),
            ("Niv-Mizzet, Visionary", &[0x0AC2]),
            ("Bristly Bill, Spine Sower", &[0x0AC3]),
            ("Talion, the Kindly Lord", &[0x0AC4]),
            ("Tifa, Martial Artist", &[0x0AC5]),
            ("Lathiel, the Bounteous Dawn", &[0x0AC6]),
            ("Koma, Cosmos Serpent", &[0x0AC7]),
            ("Bilbo, Birthday Celebrant", &[0x0AC8]),
            ("Bruvac the Grandiloquent", &[0x0AC9]),
            ("Ayara, First of Locthwain", &[0x0ACA]),
            ("Zurgo, Thunder's Decree", &[0x0ACB]),
            ("Laughing Jasper Flint", &[0x0ACC]),
            ("Jenova, Ancient Calamity", &[0x0ACD]),
            ("The Lord of Pain", &[0x0ACE]),
            ("Marisi, Breaker of the Coil", &[0x0ACF]),
            ("Elenda, the Dusk Rose", &[0x0AD0]),
            ("Emry, Lurker of the Loch", &[0x0AD1]),
            ("Felothar, Dawn of the Abzan", &[0x0AD2]),
            ("Sin, Spira's Punishment", &[0x0AD3]),
            ("Mr. Foxglove", &[0x0AD4]),
            ("Tasigur, the Golden Fang", &[0x0AD5]),
            ("Loot, the Pathfinder", &[0x0AD6]),
            ("Jinnie Fay, Jetmir's Second", &[0x0AD7]),
            ("Loot, Exuberant Explorer", &[0x0AD8]),
            ("Scion of the Ur-Dragon", &[0x0AD9]),
            ("Rhys the Redeemed", &[0x0ADA]),
            ("Jarad, Golgari Lich Lord", &[0x0ADB]),
            ("Alesha, Who Smiles at Death", &[0x0ADC]),
            ("Quandrix, the Proof", &[0x0ADD]),
            ("Yuna, Hope of Spira", &[0x0ADE]),
            ("Goreclaw, Terror of Qal Sisma", &[0x0ADF]),
            ("Garth One-Eye", &[0x0AE0]),
            ("Rat King, Verminister", &[0x0AE1]),
            ("Liberty Prime, Recharged", &[0x0AE2]),
            ("Samut, the Driving Force", &[0x0AE3]),
            ("Black Waltz No. 3", &[0x0AE4]),
            ("Otharri, Suns' Glory", &[0x0AE5]),
            ("Vito, Thorn of the Dusk Rose", &[0x0AE6]),
            ("Cloud, Midgar Mercenary", &[0x0AE7]),
            ("Elas il-Kor, Sadistic Pilgrim", &[0x0AE8]),
            ("Braids, Arisen Nightmare", &[0x0AE9]),
            ("Haldan, Avid Arcanist", &[0x0AEA]),
            ("The Master of Keys", &[0x0AEB]),
            ("The Unbeatable Squirrel Girl", &[0x0AEC]),
            ("Squall, SeeD Mercenary", &[0x0AED]),
            ("Kellan, the Kid", &[0x0AEE]),
            ("Tuvasa the Sunlit", &[0x0AEF]),
            ("Sidisi, Brood Tyrant", &[0x0AF0]),
            ("Extus, Oriq Overlord", &[0x0AF1]),
            ("Nethroi, Apex of Death", &[0x0AF2]),
            ("Sigarda, Font of Blessings", &[0x0AF3]),
            ("Azusa, Lost but Seeking", &[0x0AF4]),
            ("Yawgmoth, Thran Physician", &[0x0AF5]),
            ("Astarion, the Decadent", &[0x0AF6]),
            ("The Locust God", &[0x0AF7]),
            ("Jaws, Relentless Predator", &[0x0AF8]),
            ("Don Andres, the Renegade", &[0x0AF9]),
            ("Karador, Ghost Chieftain", &[0x0AFA]),
            ("Delney, Streetwise Lookout", &[0x0AFB]),
            ("Sorin of House Markov", &[0x0AFC]),
            ("Teval, Arbiter of Virtue", &[0x0AFD]),
            ("Gisa, the Hellraiser", &[0x0AFE]),
            ("Felix Five-Boots", &[0x0AFF]),
            ("Black Panther, Wakandan King", &[0x0B00]),
            ("Camellia, the Seedmiser", &[0x0B01]),
            ("Karlov of the Ghost Council", &[0x0B02]),
            ("Hamza, Guardian of Arashin", &[0x0B03]),
            ("Anim Pakal, Thousandth Moon", &[0x0B04]),
            ("Sami, Wildcat Captain", &[0x0B05]),
            ("Jan Jansen, Chaos Crafter", &[0x0B06]),
            ("Tamiyo, Inquisitive Student", &[0x0B07]),
            ("Karona, False God", &[0x0B08]),
            ("Solphim, Mayhem Dominus", &[0x0B09]),
            ("Neera, Wild Mage", &[0x0B0A]),
            ("Vincent Valentine", &[0x0B0B]),
            ("Heliod, Sun-Crowned", &[0x0B0C]),
            ("Syr Vondam, Sunstar Exemplar", &[0x0B0D]),
            ("Ghired, Mirror of the Wilds", &[0x0B0E]),
            ("Vishgraz, the Doomhive", &[0x0B0F]),
            ("Herigast, Erupting Nullkite", &[0x0B10]),
            ("Tinybones, Trinket Thief", &[0x0B11]),
            ("Cayth, Famed Mechanist", &[0x0B12]),
            ("G'raha Tia, Scion Reborn", &[0x0B13]),
            ("Slimefoot and Squee", &[0x0B14]),
            ("Elesh Norn, Mother of Machines", &[0x0B15]),
            ("Evereth, Viceroy of Plunder", &[0x0B16]),
            ("Kiora, Sovereign of the Deep", &[0x0B17]),
            ("Juri, Master of the Revue", &[0x0B18]),
            ("Eshki Dragonclaw", &[0x0B19]),
            ("Aang, at the Crossroads", &[0x0B1A]),
            ("Aragorn, King of Gondor", &[0x0B1B]),
            ("Arixmethes, Slumbering Isle", &[0x0B1C]),
            ("Rivaz of the Claw", &[0x0B1D]),
            ("Aurelia, the Warleader", &[0x0B1E]),
            ("Toph, Hardheaded Teacher", &[0x0B1F]),
            ("Xantcha, Sleeper Agent", &[0x0B20]),
            ("Kyler, Sigardian Emissary", &[0x0B21]),
            ("Muerra, Trash Tactician", &[0x0B22]),
            ("Alesha, Who Laughs at Fate", &[0x0B23]),
            ("Plagon, Lord of the Beach", &[0x0B24]),
            ("Toph, Earthbending Master", &[0x0B25]),
            ("Amalia Benavides Aguirre", &[0x0B26]),
            ("Sen Triplets", &[0x0B27]),
            ("Tasha, the Witch Queen", &[0x0B28]),
            ("Clement, the Worrywort", &[0x0B29]),
            ("Marwyn, the Nurturer", &[0x0B2A]),
            ("Imotekh the Stormlord", &[0x0B2B]),
            ("Clive, Ifrit's Dominant", &[0x0B2C]),
            ("Mabel, Heir to Cragflame", &[0x0B2D]),
            ("Jhoira, Weatherlight Captain", &[0x0B2E]),
            ("Talrand, Sky Summoner", &[0x0B2F]),
            ("Karumonix, the Rat King", &[0x0B30]),
            ("Kambal, Profiteering Mayor", &[0x0B31]),
            ("Smaug the Impenetrable", &[0x0B32]),
            ("Zur, Eternal Schemer", &[0x0B33]),
            ("The Reaper, King No More", &[0x0B34]),
            ("Progenitus", &[0x0B35]),
            ("Massacre Girl, Known Killer", &[0x0B36]),
            ("Bre of Clan Stoutarm", &[0x0B37]),
            ("Eirdu, Carrier of Dawn", &[0x0B38]),
            ("Tatsunari, Toad Rider", &[0x0B39]),
            ("Gonti, Night Minister", &[0x0B3A]),
            ("Minthara, Merciless Soul", &[0x0B3B]),
            ("Asmoranomardicadaistinaculdacar", &[0x0B3C]),
            ("Slicer, Hired Muscle", &[0x0B3D]),
            ("Kozilek, the Great Distortion", &[0x0B3E]),
            ("Savra, Queen of the Golgari", &[0x0B3F]),
            ("Lonis, Cryptozoologist", &[0x0B40]),
            ("Baral, Chief of Compliance", &[0x0B41]),
            ("Marchesa, Dealer of Death", &[0x0B42]),
            ("Grolnok, the Omnivore", &[0x0B43]),
            ("Arthur, Marigold Knight", &[0x0B44]),
            ("Uril, the Miststalker", &[0x0B45]),
            ("Zurgo Helmsmasher", &[0x0B46]),
            ("Taii Wakeen, Perfect Shot", &[0x0B47]),
            ("Silvar, Devourer of the Free", &[0x0B48]),
            ("Lady Octopus, Inspired Inventor", &[0x0B49]),
            ("Elsha of the Infinite", &[0x0B4A]),
            ("Cazur, Ruthless Stalker and Ukkima, Stalking Shadow", &[0x0B4B]),
            ("Purphoros, God of the Forge", &[0x0B4C]),
            ("Mogis, God of Slaughter", &[0x0B4D]),
            ("Yargle and Multani", &[0x0B4E]),
            ("Will, Scion of Peace", &[0x0B4F]),
            ("Kruphix, God of Horizons", &[0x0B50]),
            ("Beledros Witherbloom", &[0x0B51]),
            ("Muddle, the Ever-Changing", &[0x0B52]),
            ("Dionus, Elvish Archdruid", &[0x0B53]),
            ("Rukarumel, Biologist", &[0x0B54]),
            ("Sliver Hivelord", &[0x0B55]),
            ("Emet-Selch, Unsundered", &[0x0B56]),
            ("Radagast of Rhosgobel", &[0x0B57]),
            ("Carmen, Cruel Skymarcher", &[0x0B58]),
            ("Zenos yae Galvus", &[0x0B59]),
            ("Archelos, Lagoon Mystic", &[0x0B5A]),
            ("Halana and Alena, Partners", &[0x0B5B]),
            ("Homer, the Hermit", &[0x0B5C]),
            ("Sovereign Okinec Ahau", &[0x0B5D]),
            ("Torbran, Thane of Red Fell", &[0x0B5E]),
            ("Bumi, Unleashed", &[0x0B5F]),
            ("Kresh the Bloodbraided", &[0x0B60]),
            ("Merry, Warden of Isengard and Pippin, Warden of Isengard", &[0x0B61]),
            ("Phelia, Exuberant Shepherd", &[0x0B62]),
            ("Urza, Lord Protector", &[0x0B63]),
            ("Kutzil, Malamet Exemplar", &[0x0B64]),
            ("Rashmi and Ragavan", &[0x0B65]),
            ("Zimone, Paradox Sculptor", &[0x0B66]),
            ("Oviya, Automech Artisan", &[0x0B67]),
            ("Sab-Sunen, Luxa Embodied", &[0x0B68]),
            ("Bonny Pall, Clearcutter", &[0x0B69]),
            ("Ardyn, the Usurper", &[0x0B6A]),
            ("Kykar, Zephyr Awakener", &[0x0B6B]),
            ("The Master, Transcendent", &[0x0B6C]),
            ("Neheb, the Eternal", &[0x0B6D]),
            ("Niv-Mizzet, Guildpact", &[0x0B6E]),
            ("Cadira, Caller of the Small", &[0x0B6F]),
            ("Primo, the Unbounded", &[0x0B70]),
            ("Brallin, Skyshark Rider and Shabraz, the Skyshark", &[0x0B71]),
            ("Yenna, Redtooth Regent", &[0x0B72]),
            ("Koma, World-Eater", &[0x0B73]),
            ("Shiko, Paragon of the Way", &[0x0B74]),
            ("Octavia, Living Thesis", &[0x0B75]),
            ("General Tazri", &[0x0B76]),
            ("Valgavoth, Terror Eater", &[0x0B77]),
            ("Mog, Moogle Warrior", &[0x0B78]),
            ("Sephiroth, Fallen Hero", &[0x0B79]),
            ("Adeline, Resplendent Cathar", &[0x0B7A]),
            ("Mazirek, Kraul Death Priest", &[0x0B7B]),
            ("Roon of the Hidden Realm", &[0x0B7C]),
            ("Errant and Giada", &[0x0B7D]),
            ("Ashcoat of the Shadow Swarm", &[0x0B7E]),
            ("Lord Xander, the Collector", &[0x0B7F]),
            ("Wildsear, Scouring Maw", &[0x0B80]),
            ("Sephiroth, Planet's Heir", &[0x0B81]),
            ("Damia, Sage of Stone", &[0x0B82]),
            ("Lavinia, Azorius Renegade", &[0x0B83]),
            ("Chainer, Nightmare Adept", &[0x0B84]),
            ("Elenda, Saint of Dusk", &[0x0B85]),
            ("Katara, Waterbending Master", &[0x0B86]),
            ("Rionya, Fire Dancer", &[0x0B87]),
            ("Joshua, Phoenix's Dominant", &[0x0B88]),
            ("Círdan the Shipwright", &[0x0B89]),
            ("Zul Ashur, Lich Lord", &[0x0B8A]),
            ("Licia, Sanguine Tribune", &[0x0B8B]),
            ("Baeloth Barrityl, Entertainer and Noble Heritage", &[0x0B8C]),
            ("Mimeoplasm, Revered One", &[0x0B8D]),
            ("Amy Rose", &[0x0B8E]),
            ("Calix, Guided by Fate", &[0x0B8F]),
            ("Ashnod the Uncaring", &[0x0B90]),
            ("Sharuum the Hegemon", &[0x0B91]),
            ("Cloud, Planet's Champion", &[0x0B92]),
            ("Lara Croft, Tomb Raider", &[0x0B93]),
            // Re-seeded 2026-11-22: at 0x0B94 the `own_blink_pick` fix fed
            // Preston an Illusion per blink into a board cap (turn 45), never
            // using its "sacrifice five Illusions" outlet (ENGINE_BACKLOG). Not
            // a loop; 0x7EFE44 decides at turn 51.
            ("Preston, the Vanisher", &[0x7EFE44]),
            ("Jenson Carthalion, Druid Exile", &[0x0B95]),
            ("Lazav, Dimir Mastermind", &[0x0B96]),
            ("Elenda and Azor", &[0x0B97]),
            ("Me, the Immortal", &[0x0B98]),
            ("Sydri, Galvanic Genius", &[0x0B99]),
            ("Ragavan, Nimble Pilferer", &[0x0B9A]),
            ("Xolatoyac, the Smiling Flood", &[0x0B9B]),
            ("Aziza, Mage Tower Captain", &[0x0B9C]),
            ("Mondrak, Glory Dominus", &[0x0B9D]),
            ("Gisela, Blade of Goldnight", &[0x0B9E]),
            ("Treebeard, Gracious Host", &[0x0B9F]),
            ("Narset, Jeskai Waymaster", &[0x0BA0]),
            ("Aerith, Last Ancient", &[0x0BA1]),
            ("Lurrus of the Dream-Den", &[0x0BA2]),
            ("Rona, Herald of Invasion", &[0x0BA3]),
            ("Olivia Voldaren", &[0x0BA4]),
            ("Greymond, Avacyn's Stalwart", &[0x0BA5]),
            ("Molecule Man", &[0x0BA6]),
            ("General Kreat, the Boltbringer", &[0x0BA7]),
            ("Agent Frank Horrigan", &[0x0BA8]),
            ("Nissa, Leyline Tamer", &[0x0BA9]),
            ("Kosei, Penitent Warlord", &[0x0BAA]),
            ("Ureni, the Song Unending", &[0x0BAB]),
            ("Katilda, Dawnhart Prime", &[0x0BAC]),
            ("Titania, Protector of Argoth", &[0x0BAD]),
            ("Aurelia, the Law Above", &[0x0BAE]),
            ("Dyadrine, Synthesis Amalgam", &[0x0BAF]),
            ("Thalisse, Reverent Medium", &[0x0BB0]),
            ("Dragonhawk, Fate's Tempest", &[0x0BB1]),
            ("Liberator, Urza's Battlethopter", &[0x0BB2]),
            ("Neriv, Crackling Vanguard", &[0x0BB3]),
            ("Eladamri, Korvecdal", &[0x0BB4]),
            ("Yorion, Sky Nomad", &[0x0BB5]),
            ("Alandra, Sky Dreamer", &[0x0BB6]),
            ("Kroxa, Titan of Death's Hunger", &[0x0BB7]),
            ("Thraximundar", &[0x0BB8]),
            ("Kambal, Consul of Allocation", &[0x0BB9]),
            ("Victor, Valgavoth's Seneschal", &[0x0BBA]),
            ("Alibou, Ancient Witness", &[0x0BBB]),
            ("Felisa, Fang of Silverquill", &[0x0BBC]),
            ("Missy", &[0x0BBD]),
            ("Ephara, God of the Polis", &[0x0BBE]),
            ("Greensleeves, Maro-Sorcerer", &[0x0BBF]),
            ("Klauth, Unrivaled Ancient", &[0x0BC0]),
            ("Lae'zel, Vlaakith's Champion and Master Chef", &[0x0BC1]),
            ("Galazeth Prismari", &[0x0BC2]),
            ("Grimgrin, Corpse-Born", &[0x0BC3]),
            ("Rev, Tithe Extractor", &[0x0BC4]),
            ("Chiss-Goria, Forge Tyrant", &[0x0BC5]),
            ("Knuckles the Echidna", &[0x0BC6]),
            ("The Watcher in the Water", &[0x0BC7]),
            ("Urabrask", &[0x0BC8]),
            ("Graaz, Unstoppable Juggernaut", &[0x0BC9]),
            ("Volrath, the Shapestealer", &[0x0BCA]),
            ("Liesa, Forgotten Archangel", &[0x0BCB]),
            ("The Pride of Hull Clade", &[0x0BCC]),
            ("Dawnsire, Sunstar Dreadnought", &[0x0BCD]),
            ("Glissa, the Traitor", &[0x0BCE]),
            ("Ezuri, Renegade Leader", &[0x0BCF]),
            ("Grismold, the Dreadsower", &[0x0BD0]),
            ("God-Eternal Oketra", &[0x0BD1]),
            ("The Ghoul, Gunslinger", &[0x0BD2]),
            ("Goro-Goro and Satoru", &[0x0BD3]),
            ("Neriv, Heart of the Storm", &[0x0BD4]),
            ("Xavier Sal, Infested Captain", &[0x0BD5]),
            ("Myrkul, Lord of Bones", &[0x0BD6]),
            ("The Beamtown Bullies", &[0x0BD7]),
            ("Kwain, Itinerant Meddler", &[0x0BD8]),
            ("Zimone and Dina", &[0x0BD9]),
            ("Brudiclad, Telchor Engineer", &[0x0BDA]),
            ("Riku of Many Paths", &[0x0BDB]),
            ("Ratadrabik of Urborg", &[0x0BDC]),
            ("Narset, Enlightened Master", &[0x0BDD]),
            ("Syr Konrad, the Grim", &[0x0BDE]),
            ("Runo Stromkirk", &[0x0BDF]),
            ("Altaïr Ibn-La'Ahad", &[0x0BE0]),
            ("Kumena, Tyrant of Orazca", &[0x0BE1]),
            ("Kediss, Emberclaw Familiar", &[0x0BE2]),
            ("Nahiri, Forged in Fury", &[0x0BE3]),
            ("Selvala, Heart of the Wilds", &[0x0BE4]),
            ("Liliana, Heretical Healer", &[0x0BE5]),
            ("Vraska, Soul of Stone", &[0x0BE6]),
            ("Darien, King of Kjeldor", &[0x0BE7]),
            ("Zacama, Primal Calamity", &[0x0BE8]),
            ("Selvala, Explorer Returned", &[0x0BE9]),
            ("Abdel Adrian, Gorion's Ward and Candlekeep Sage", &[0x0BEA]),
            ("Crystal, Inhuman Princess", &[0x0BEB]),
            ("Zilortha, Strength Incarnate", &[0x0BEC]),
            ("Illuna, Apex of Wishes", &[0x0BED]),
            ("Mm'menon, the Right Hand", &[0x0BEE]),
            ("Niv-Mizzet, Ghost Counsel", &[0x0BEF]),
            ("Bjorna, Nightfall Alchemist and Wernog, Rider's Chaplain", &[0x0BF0]),
            ("Yarus, Roar of the Old Gods", &[0x0BF1]),
            ("Burakos, Party Leader and Folk Hero", &[0x0BF2]),
            ("Super Shredder", &[0x0BF3]),
            ("Gyome, Master Chef", &[0x0BF4]),
            ("Skithiryx, the Blight Dragon", &[0x0BF5]),
            ("Old Stickfingers", &[0x0BF6]),
            ("Balmor, Battlemage Captain", &[0x0BF7]),
            ("Iroas, God of Victory", &[0x0BF8]),
            ("Kellan, the Fae-Blooded", &[0x0BF9]),
            ("Ares, God of War", &[0x0BFA]),
            ("Gwenom, Remorseless", &[0x0BFB]),
            ("Imskir Iron-Eater", &[0x0BFC]),
            ("Jolene, the Plunder Queen", &[0x0BFD]),
            ("Balan, Wandering Knight", &[0x0BFE]),
            ("Red Death, Shipwrecker", &[0x0BFF]),
            ("Delina, Wild Mage", &[0x0C00]),
            ("Valduk, Keeper of the Flame", &[0x0C01]),
            ("Eris, Roar of the Storm", &[0x0C02]),
            ("Zabaz, the Glimmerwasp", &[0x0C03]),
            ("Killian, Ink Duelist", &[0x0C04]),
            ("Mathas, Fiend Seeker", &[0x0C05]),
            ("Pir, Imaginative Rascal and Toothy, Imaginary Friend", &[0x0C06]),
            ("Iroh, Tea Master", &[0x0C07]),
            ("Borborygmos Enraged", &[0x0C08]),
            ("Tyvar the Bellicose", &[0x0C09]),
            ("Avacyn, Angel of Hope", &[0x0C0A]),
            ("Ultima, Origin of Oblivion", &[0x0C0B]),
            ("Esix, Fractal Bloom", &[0x0C0C]),
            ("Teysa, Orzhov Scion", &[0x0C0D]),
            ("Soul of Windgrace", &[0x0C0E]),
            ("Urza, Prince of Kroog", &[0x0C0F]),
            ("The Goose Mother", &[0x0C10]),
            ("Toski, Bearer of Secrets", &[0x0C11]),
            ("Avacyn, Angel of Horror", &[0x0C12]),
            ("Tor Wauki the Younger", &[0x0C13]),
            ("Yisan, the Wanderer Bard", &[0x0C14]),
            ("Absolute Virtue", &[0x0C15]),
            ("Kirri, Talented Sprout", &[0x0C16]),
            ("Commissar Severina Raine", &[0x0C17]),
            ("Uro, Titan of Nature's Wrath", &[0x0C18]),
            ("Phylath, World Sculptor", &[0x0C19]),
            ("Pearl-Ear, Imperial Advisor", &[0x0C1A]),
            ("Feldon of the Third Path", &[0x0C1B]),
            ("Memnarch", &[0x0C1C]),
            ("Ishai, Ojutai Dragonspeaker and Reyhan, Last of the Abzan", &[0x0C1D]),
            ("Sliver Queen", &[0x0C1E]),
            ("Varragoth, Bloodsky Sire", &[0x0C1F]),
            ("Akul the Unrepentant", &[0x0C20]),
            ("Jenny Flint and Madame Vastra", &[0x0C21]),
            ("Jadzi, Oracle of Arcavios", &[0x0C22]),
            ("Scriv, the Obligator", &[0x0C23]),
            ("Sygg, River Cutthroat", &[0x0C24]),
            ("Klothys, God of Destiny", &[0x0C25]),
            ("Preston Garvey, Minuteman", &[0x0C26]),
            ("Omnath, Locus of the Void", &[0x0C27]),
            ("Zoyowa Lava-Tongue", &[0x0C28]),
            ("Khârn the Betrayer", &[0x0C29]),
            ("The Valeyard", &[0x0C2A]),
            ("Aclazotz, Deepest Betrayal", &[0x0C2B]),
            ("Ayli, Eternal Pilgrim", &[0x0C2C]),
            ("Celestine, the Living Saint", &[0x0C2D]),
            ("Momir Vig, Simic Visionary", &[0x0C2E]),
            ("Lotho, Corrupt Shirriff", &[0x0C2F]),
            ("Sram, Senior Edificer", &[0x0C30]),
            ("Ojer Taq, Deepest Foundation", &[0x0C31]),
            ("Saheeli, the Sun's Brilliance", &[0x0C32]),
            ("Vanille, Cheerful l'Cie", &[0x0C33]),
            ("Rith, Liberated Primeval", &[0x0C34]),
            ("Angus Mackenzie", &[0x0C35]),
            ("Braids, Cabal Minion", &[0x0C36]),
            ("Brokkos, Apex of Forever", &[0x0C37]),
            ("Venser, Corpse Puppet", &[0x0C38]),
            ("Bladewing, Deathless Tyrant", &[0x0C39]),
            ("Drana and Linvala", &[0x0C3A]),
            ("Totentanz, Swarm Piper", &[0x0C3B]),
            ("Ashad, the Lone Cyberman", &[0x0C3C]),
            ("Cromat", &[0x0C3D]),
            ("Kodama of the West Tree", &[0x0C3E]),
            ("Jegantha, the Wellspring", &[0x0C3F]),
            ("Malcolm, Alluring Scoundrel", &[0x0C40]),
            ("Vorel of the Hull Clade", &[0x0C41]),
            ("Firja, Judge of Valor", &[0x0C42]),
            ("The Reality Chip", &[0x0C43]),
            ("Shigeki, Jukai Visionary", &[0x0C44]),
            ("Ojer Kaslem, Deepest Growth", &[0x0C45]),
            ("Vincent, Vengeful Atoner", &[0x0C46]),
            ("Melek, Izzet Paragon", &[0x0C47]),
            ("Byrke, Long Ear of the Law", &[0x0C48]),
            ("Vohar, Vodalian Desecrator", &[0x0C49]),
            ("Gisa, Glorious Resurrector", &[0x0C4A]),
            ("Mina and Denn, Wildborn", &[0x0C4B]),
            ("Akiri, Line-Slinger and Silas Renn, Seeker Adept", &[0x0C4C]),
            ("Ulamog, the Defiler", &[0x0C4D]),
            ("Zellix, Sanity Flayer and Haunted One", &[0x0C4E]),
            ("Kaervek the Merciless", &[0x0C4F]),
            ("Vadrok, Apex of Thunder", &[0x0C50]),
            ("Aang, Swift Savior", &[0x0C51]),
            ("Hermes, Overseer of Elpis", &[0x0C52]),
            ("Aang and Katara", &[0x0C53]),
            ("Bruna, the Fading Light", &[0x0C54]),
            ("Erebos, God of the Dead", &[0x0C55]),
            ("Kefka, Dancing Mad", &[0x0C56]),
            ("Kodama of the East Tree and Toggo, Goblin Weaponsmith", &[0x0C57]),
            ("Nissa, Resurgent Animist", &[0x0C58]),
            ("Mm'menon, Uthros Exile", &[0x0C59]),
            ("Kodama of the East Tree and Sakashima of a Thousand Faces", &[0x0C5A]),
            ("Zimone, All-Questioning", &[0x0C5B]),
            ("Wasitora, Nekoru Queen", &[0x0C5C]),
            ("Belisarius Cawl", &[0x0C5D]),
            ("Yahenni, Undying Partisan", &[0x0C5E]),
            ("Ishai, Ojutai Dragonspeaker and Jeska, Thrice Reborn", &[0x0C5F]),
            ("Inga and Esika", &[0x0C60]),
            ("Sin, Unending Cataclysm", &[0x0C61]),
            ("Nath of the Gilt-Leaf", &[0x0C62]),
            ("Plargg and Nassari", &[0x0C63]),
            ("Zahur, Glory's Past", &[0x0C64]),
            ("Hugs, Grisly Guardian", &[0x0C65]),
            ("Alpharael, Stonechosen", &[0x0C66]),
            ("Cait, Cage Brawler", &[0x0C67]),
            ("Nikara, Lair Scavenger and Yannik, Scavenging Sentinel", &[0x0C68]),
            ("Bruse Tarl, Boorish Herder and Ikra Shidiqi, the Usurper", &[0x0C69]),
            ("Radagast the Brown", &[0x0C6A]),
            ("Rodolf Duskbringer", &[0x0C6B]),
            ("Locke, Treasure Hunter", &[0x0C6C]),
            ("Nezahal, Primal Tide", &[0x0C6D]),
            ("Sliver Legion", &[0x0C6E]),
            ("Sanar, Unfinished Genius", &[0x0C6F]),
            ("Exdeath, Void Warlock", &[0x0C70]),
            ("The Raven Man", &[0x0C71]),
            ("Abuelo, Ancestral Echo", &[0x0C72]),
            ("Malik, Grim Manipulator", &[0x0C73]),
            ("Etali, Primal Storm", &[0x0C74]),
            ("Rashmi, Eternities Crafter", &[0x0C75]),
            ("Sephara, Sky's Blade", &[0x0C76]),
            ("The Rani", &[0x0C77]),
            ("Traxos, Scourge of Kroog", &[0x0C78]),
            ("Momo, Friendly Flier", &[0x0C79]),
            ("Toph, Greatest Earthbender", &[0x0C7A]),
            ("Stiltzkin, Moogle Merchant", &[0x0C7B]),
            ("Surrak Dragonclaw", &[0x0C7C]),
            ("Mirri, Weatherlight Duelist", &[0x0C7D]),
            ("Kangee, Sky Warden", &[0x0C7E]),
            ("Laelia, the Blade Reforged", &[0x0C7F]),
            ("Gorma, the Gullet", &[0x0C80]),
            ("Berta, Wise Extrapolator", &[0x0C81]),
            ("Bess, Soul Nourisher", &[0x0C82]),
            ("MacCready, Lamplight Mayor", &[0x0C83]),
            ("The Notary Hobbits", &[0x0C84]),
            ("Samut, Voice of Dissent", &[0x0C85]),
            ("Shay Cormac", &[0x0C86]),
            ("Emiel the Blessed", &[0x0C87]),
            ("Bhaal, Lord of Murder", &[0x0C88]),
            ("Syr Ginger, the Meal Ender", &[0x0C89]),
            ("Wan Shi Tong, Librarian", &[0x0C8A]),
            ("Yeva, Nature's Herald", &[0x0C8B]),
            ("Chainer, Dementia Master", &[0x0C8C]),
            ("Moseo, Vein's New Dean", &[0x0C8D]),
            ("Kroxa and Kunoros", &[0x0C8E]),
            ("Prime Speaker Vannifar", &[0x0C8F]),
            ("Slogurk, the Overslime", &[0x0C90]),
            ("Hofri Ghostforge", &[0x0C91]),
            ("Shao Jun", &[0x0C92]),
            ("Jalira, Master Polymorphist", &[0x0C93]),
            ("Krenko, Tin Street Kingpin", &[0x0C94]),
            ("Kemba, Kha Regent", &[0x0C95]),
            ("Nymris, Oona's Trickster", &[0x0C96]),
            ("Tariel, Reckoner of Souls", &[0x0C97]),
            ("Greta, Sweettooth Scourge", &[0x0C98]),
            ("Zodiark, Umbral God", &[0x0C99]),
            ("The Cyber-Controller", &[0x0C9A]),
            ("Rune-Tail, Kitsune Ascendant", &[0x0C9B]),
            ("Lyra Dawnbringer", &[0x0C9C]),
            ("Appa, Steadfast Guardian", &[0x0C9D]),
            ("Venat, Heart of Hydaelyn", &[0x0C9E]),
            ("Ayara, Widow of the Realm", &[0x0C9F]),
            ("Duke Ulder Ravengard", &[0x0CA0]),
            ("Archangel Avacyn", &[0x0CA1]),
            ("Taigam, Ojutai Master", &[0x0CA2]),
            ("Mica, Reader of Ruins", &[0x0CA3]),
            ("Far Fortune, End Boss", &[0x0CA4]),
            ("The Odd Acorn Gang", &[0x0CA5]),
            ("Sarkhan, Dragon Ascendant", &[0x0CA6]),
            ("Cadric, Soul Kindler", &[0x0CA7]),
            ("Haliya, Guided by Light", &[0x0CA8]),
            ("Beza, the Bounding Spring", &[0x0CA9]),
            ("Katara, Water Tribe's Hope", &[0x0CAA]),
            ("Karlach, Fury of Avernus and Sword Coast Sailor", &[0x0CAB]),
            ("Breeches, the Blastmaker", &[0x0CAC]),
            ("Seizan, Perverter of Truth", &[0x0CAD]),
            ("Jaxis, the Troublemaker", &[0x0CAE]),
            ("Tellah, Great Sage", &[0x0CAF]),
            ("Garna, Bloodfist of Keld", &[0x0CB0]),
            ("Torens, Fist of the Angels", &[0x0CB1]),
            ("Rith, the Awakener", &[0x0CB2]),
            ("Longshot, Rebel Bowman", &[0x0CB3]),
            ("Cid, Timeless Artificer", &[0x0CB4]),
            ("Birgi, God of Storytelling", &[0x0CB5]),
            ("Snapdax, Apex of the Hunt", &[0x0CB6]),
            ("Monk Gyatso", &[0x0CB7]),
            ("Basim Ibn Ishaq", &[0x0CB8]),
            ("Iron Spider, Stark Upgrade", &[0x0CB9]),
            ("Piru, the Volatile", &[0x0CBA]),
            ("Mahadi, Emporium Master", &[0x0CBB]),
            ("Zurgo and Ojutai", &[0x0CBC]),
            ("Kokusho, the Evening Star", &[0x0CBD]),
            ("Lagomos, Hand of Hatred", &[0x0CBE]),
            ("Inquisitor Eisenhorn", &[0x0CBF]),
            ("Oswald Fiddlebender", &[0x0CC0]),
            ("Abomination of Llanowar", &[0x0CC1]),
            ("Skrelv, Defector Mite", &[0x0CC2]),
            ("Orthion, Hero of Lavabrink", &[0x0CC3]),
            ("Olag and Miau, New Friends", &[0x0CC4]),
            ("Lagrella, the Magpie", &[0x0CC5]),
            ("Caradora, Heart of Alacria", &[0x0CC6]),
            ("Ezuri, Stalker of Spheres", &[0x0CC7]),
            ("Toluz, Clever Conductor", &[0x0CC8]),
            ("Urianger Augurelt", &[0x0CC9]),
            ("Maelstrom Wanderer", &[0x0CCA]),
            ("Shirei, Shizo's Caretaker", &[0x0CCB]),
            ("Gluntch, the Bestower", &[0x0CCC]),
            ("Zoraline, Cosmos Caller", &[0x0CCD]),
            ("Raph & Mikey, Troublemakers", &[0x0CCE]),
            ("The Gitrog, Ravenous Ride", &[0x0CCF]),
            ("Thantis, the Warweaver", &[0x0CD0]),
            ("Pramikon, Sky Rampart", &[0x0CD1]),
            ("Ral, Monsoon Mage", &[0x0CD2]),
            ("Ruric Thar, the Unbowed", &[0x0CD3]),
            ("Ognis, the Dragon's Lash", &[0x0CD4]),
            ("Zethi, Arcane Blademaster", &[0x0CD5]),
            ("Karametra, God of Harvests", &[0x0CD6]),
            ("Heliod, the Radiant Dawn", &[0x0CD7]),
            ("Minn, Wily Illusionist", &[0x0CD8]),
            ("Karn, Legacy Reforged", &[0x0CD9]),
            ("Aeve, Progenitor Ooze", &[0x0CDA]),
            ("Kelsien, the Plague", &[0x0CDB]),
            ("Mister Negative", &[0x0CDC]),
            ("Imoti, Celebrant of Bounty", &[0x0CDD]),
            ("Averna, the Chaos Bloom", &[0x0CDE]),
            ("Ashling, Rekindled", &[0x0CDF]),
            ("Kenessos, Priest of Thassa", &[0x0CE0]),
            ("Aphelia, Viper Whisperer", &[0x0CE1]),
            ("Baba Lysaga, Night Witch", &[0x0CE2]),
            ("Kros, Defense Contractor", &[0x0CE3]),
            ("Ultron, Artificial Malevolence", &[0x0CE4]),
            ("The Council of Four", &[0x0CE5]),
            ("Odric, Lunarch Marshal", &[0x0CE6]),
            ("Obosh, the Preypiercer", &[0x0CE7]),
            ("Amareth, the Lustrous", &[0x0CE8]),
            ("Cecil, Dark Knight", &[0x0CE9]),
            ("Muxus, Goblin Grandee", &[0x0CEA]),
            ("Minwu, White Mage", &[0x0CEB]),
            ("Gylwain, Casting Director", &[0x0CEC]),
            ("Ghalta and Mavren", &[0x0CED]),
            ("King T'Challa", &[0x0CEE]),
            ("Mikaeus, the Unhallowed", &[0x0CEF]),
            ("Taborax, Hope's Demise", &[0x0CF0]),
            ("Satoru, the Infiltrator", &[0x0CF1]),
            ("Arjun, the Shifting Flame", &[0x0CF2]),
            ("Oona, Queen of the Fae", &[0x0CF3]),
            ("Gollum, Obsessed Stalker", &[0x0CF4]),
            ("Eruth, Tormented Prophet", &[0x0CF5]),
            ("Captain America, Living Legend", &[0x0CF6]),
            ("Gretchen Titchwillow", &[0x0CF7]),
            ("Super-Skrull", &[0x0CF8]),
            ("Godo, Bandit Warlord", &[0x0CF9]),
            ("Mortarion, Daemon Primarch", &[0x0CFA]),
            ("Sek'Kuar, Deathkeeper", &[0x0CFB]),
            ("Gallia of the Endless Dance", &[0x0CFC]),
            ("Anje, Maid of Dishonor", &[0x0CFD]),
            ("Edgar, Charmed Groom", &[0x0CFE]),
            ("Lazav, the Multifarious", &[0x0CFF]),
            ("Eight-and-a-Half-Tails", &[0x0D00]),
            ("Quintorius, Loremaster", &[0x0D01]),
            ("Tataru Taru", &[0x0D02]),
            ("Black Cat, Cunning Thief", &[0x0D03]),
            ("Dragonlord Ojutai", &[0x0D04]),
            ("Grumgully, the Generous", &[0x0D05]),
            ("Wylie Duke, Atiin Hero", &[0x0D06]),
            ("Yue, the Moon Spirit", &[0x0D07]),
            ("Velomachus Lorehold", &[0x0D08]),
            ("Akiri, Fearless Voyager", &[0x0D09]),
            ("Nicol Bolas", &[0x0D0A]),
            ("Thassa, Deep-Dwelling", &[0x0D0B]),
            ("Doctor Doom, Unrivaled", &[0x0D0C]),
            ("Toralf, God of Fury", &[0x0D0D]),
            ("Magda, the Hoardmaster", &[0x0D0E]),
            ("Ghalta, Stampede Tyrant", &[0x0D0F]),
            ("Kain, Traitorous Dragoon", &[0x0D10]),
            ("Anzrag, the Quake-Mole", &[0x0E00]),
            ("Ardbert, Warrior of Darkness", &[0x0E01]),
            ("Fire Lord Ozai", &[0x0E02]),
            ("Hinata, Dawn-Crowned", &[0x0E03]),
            ("Ian Malcolm, Chaotician", &[0x0E04]),
            ("Imodane, the Pyrohammer", &[0x0E05]),
            ("Ivy, Gleeful Spellthief", &[0x0E06]),
            ("Maarika, Brutal Gladiator", &[0x0E07]),
            ("Megatron, Tyrant", &[0x0E08]),
            ("Saruman of Many Colors", &[0x0E09]),
            ("Heartless Hidetsugu", &[0x0E0A]),
            ("Chromium, the Mutable", &[0x0E0B]),
            ("Themberchaud", &[0x0E0C]),
            ("Emet-Selch of the Third Seat", &[0x0E0D]),
            ("Erinis, Gloom Stalker and Street Urchin", &[0x0E0E]),
            ("Sarkhan, Soul Aflame", &[0x0E0F]),
            ("Fandaniel, Telophoroi Ascian", &[0x0E10]),
            ("Tawnos, the Toymaker", &[0x0E11]),
            ("Alistair, the Brigadier", &[0x0E12]),
            ("Rigo, Streetwise Mentor", &[0x0E13]),
            ("Krav, the Unredeemed and Regna, the Redeemer", &[0x0E14]),
            ("Queen Allenal of Ruadach", &[0x0E15]),
            ("Lo and Li, Royal Advisors", &[0x0E16]),
            ("Umori, the Collector", &[0x0E17]),
            ("Ingris Stingerquill", &[0x0E18]),
            ("Wulfgar of Icewind Dale", &[0x0E19]),
            ("Arbaaz Mir", &[0x0E1A]),
            ("Rip, Spawn Hunter", &[0x0E1B]),
            ("Greven, Predator Captain", &[0x0E1C]),
            ("Vraska, the Silencer", &[0x0E1D]),
            ("Karazikar, the Eye Tyrant", &[0x0E1E]),
            ("Ratonhnhaké꞉ton", &[0x0E1F]),
            ("Arcanis the Omnipotent", &[0x0E20]),
            ("Trostani, Three Whispers", &[0x0E21]),
            ("Runadi, Behemoth Caller", &[0x0E22]),
            ("Rakdos, the Showstopper", &[0x0E23]),
            ("Krang, Utrom Warlord", &[0x0E24]),
            ("Yes Man, Personal Securitron", &[0x0E25]),
            ("Nissa, Worldsoul Speaker", &[0x0E26]),
            ("Mazzy, Truesword Paladin", &[0x0E27]),
            ("Sedris, the Traitor King", &[0x0E28]),
            ("Starscream, Power Hungry", &[0x0E29]),
            ("Noyan Dar, Roil Shaper", &[0x0E2A]),
            ("Vaan, Street Thief", &[0x0E2B]),
            ("Magnus the Red", &[0x0E2C]),
            ("Yusri, Fortune's Flame", &[0x0E2D]),
            ("Nine-Fingers Keene", &[0x0E2E]),
            ("Xu-Ifit, Osteoharmonist", &[0x0E2F]),
            ("Duskana, the Rage Mother", &[0x0E30]),
            ("Hapatra, Vizier of Poisons", &[0x0E31]),
            ("Grenzo, Dungeon Warden", &[0x0E32]),
            ("Sergeant John Benton", &[0x0E33]),
            ("Magar of the Magic Strings", &[0x0E34]),
            ("Narci, Fable Singer", &[0x0E35]),
            ("Yennett, Cryptic Sovereign", &[0x0E36]),
            ("Maha, Its Feathers Night", &[0x0E37]),
            ("General Ferrous Rokiric", &[0x0E38]),
            ("Greasefang, Okiba Boss", &[0x0E39]),
            ("The Emperor of Palamecia", &[0x0E3A]),
            ("Owen Grady, Raptor Trainer", &[0x0E3B]),
            ("Rydia, Summoner of Mist", &[0x0E3C]),
            ("Sheoldred", &[0x0E3D]),
            ("Patron of the Moon", &[0x0E3E]),
            ("Pia Nalaar, Chief Mechanic", &[0x0E3F]),
            ("Bane, Lord of Darkness", &[0x0E40]),
            ("Nevinyrral, Urborg Tyrant", &[0x0E41]),
            ("Smaug, Wicked Worm", &[0x0E42]),
            ("Nikya of the Old Ways", &[0x0E43]),
            ("Phelddagrif", &[0x0E44]),
            ("Ashaya, Soul of the Wild", &[0x0E45]),
            ("Zidane, Tantalus Thief", &[0x0E46]),
            ("Shadrix Silverquill", &[0x0E47]),
            ("Gandalf the White", &[0x0E48]),
            ("Oskar, Rubbish Reclaimer", &[0x0E49]),
            ("Xanathar, Guild Kingpin", &[0x0E4A]),
            ("Y'shtola Rhul", &[0x0E4B]),
            ("Mass of Mysteries", &[0x0E4C]),
            ("Ozox, the Clattering King", &[0x0E4D]),
            ("The Sixth Doctor and Romana II", &[0x0E4E]),
            ("Electro, Assaulting Battery", &[0x0E4F]),
            ("Ozai, the Phoenix King", &[0x0E50]),
            ("Ruby, Daring Tracker", &[0x0E51]),
            ("Kami of the Crescent Moon", &[0x0E52]),
            ("Ashling, Flame Dancer", &[0x0E53]),
            ("Captain Sisay", &[0x0E54]),
            ("Kethis, the Hidden Hand", &[0x0E55]),
            ("Chevill, Bane of Monsters", &[0x0E56]),
            ("Nashi, Searcher in the Dark", &[0x0E57]),
            ("Mirko Vosk, Mind Drinker", &[0x0E58]),
            ("Purphoros, Bronze-Blooded", &[0x0E59]),
            ("Wilson, Refined Grizzly and Flaming Fist", &[0x0E5A]),
            ("Titania, Nature's Force", &[0x0E5B]),
            ("Titania, Voice of Gaea", &[0x0E5C]),
            ("Queen Kayla bin-Kroog", &[0x0E5D]),
            ("Jackal, Genius Geneticist", &[0x0E5E]),
            ("Lluwen, Imperfect Naturalist", &[0x0E5F]),
            ("Marvin, Murderous Mimic", &[0x0E60]),
            ("Tawnos, Solemn Survivor", &[0x0E61]),
            ("Inniaz, the Gale Force", &[0x0E62]),
            ("Vaevictis Asmadi, the Dire", &[0x0E63]),
            ("Cormela, Glamour Thief", &[0x0E64]),
            ("Pia Nalaar, Consul of Revival", &[0x0E65]),
            ("Smaug the Magnificent", &[0x0E66]),
            ("Omnath, Locus of the Roil", &[0x0E67]),
            ("Radha, Heir to Keld", &[0x0E68]),
            ("Kylox, Visionary Inventor", &[0x0E69]),
            ("Geralf, the Fleshwright", &[0x0E6A]),
            ("The Sentry, Golden Guardian", &[0x0E6B]),
            ("Taskmaster, Mercenary Mimic", &[0x0E6C]),
            ("Huatli, Poet of Unity", &[0x0E6D]),
            ("Nashi, Moon's Legacy", &[0x0E6E]),
            ("Tekuthal, Inquiry Dominus", &[0x0E6F]),
            ("The Serpent Society", &[0x0E70]),
            ("The Master, Multiplied", &[0x0E71]),
            ("Mayael the Anima", &[0x0E72]),
            ("Gix, Yawgmoth Praetor", &[0x0E73]),
            ("Arahbo, the First Fang", &[0x0E74]),
            ("Edric, Spymaster of Trest", &[0x0E75]),
            ("Six", &[0x0E76]),
            ("Thrun, Breaker of Silence", &[0x0E77]),
            ("Obyra, Dreaming Duelist", &[0x0E78]),
            ("Ajani, Nacatl Pariah", &[0x0E79]),
            ("Shattergang Brothers", &[0x0E7A]),
            ("Tinybones, the Pickpocket", &[0x0E7B]),
            ("Toshiro Umezawa", &[0x0E7C]),
            ("Aveline de Grandpré", &[0x0E7D]),
            ("Ganax, Astral Hunter and Feywild Visitor", &[0x0E7E]),
            ("Brion Stoutarm", &[0x0E7F]),
            ("Aerith Gainsborough", &[0x0E80]),
            ("Olivia, Crimson Bride", &[0x0E81]),
            ("Katilda and Lier", &[0x0E82]),
            ("Endrek Sahr, Master Breeder", &[0x0E83]),
            ("Avatar Roku, Firebender", &[0x0E84]),
            ("Kraven the Hunter", &[0x0E85]),
            ("Amarant Coral", &[0x0E86]),
            ("Inferno of the Star Mounts", &[0x0E87]),
            ("Commander Mustard", &[0x0E88]),
            ("Ashling the Pilgrim", &[0x0E89]),
            ("Tetsuko Umezawa, Fugitive", &[0x0E8A]),
            ("Blor the Impervious", &[0x0E8B]),
            ("Phlage, Titan of Fire's Fury", &[0x0E8C]),
            ("Parnesse, the Subtle Brush", &[0x0E8D]),
            ("Kassandra, Eagle Bearer", &[0x0E8E]),
            ("Minsc, Beloved Ranger", &[0x0E8F]),
            ("Sarulf, Realm Eater", &[0x0E90]),
            ("Svella, Ice Shaper", &[0x0E91]),
            ("Shanid, Sleepers' Scourge", &[0x0E92]),
            ("Mr. Orfeo, the Boulder", &[0x0E93]),
            ("Acererak the Archlich", &[0x0E94]),
            ("Neyith of the Dire Hunt", &[0x0E95]),
            ("Etrata, the Silencer", &[0x0E96]),
            ("Hidetsugu, Devouring Chaos", &[0x0E97]),
            ("Elesh Norn, Grand Cenobite", &[0x0E98]),
            ("Ria Ivor, Bane of Bladehold", &[0x0E99]),
            ("Bruna, Light of Alabaster", &[0x0E9A]),
            ("Samwise Gamgee", &[0x0E9B]),
            ("Gilgamesh, Master-at-Arms", &[0x0E9C]),
            ("Miles \"Tails\" Prower", &[0x0E9D]),
            ("Maralen of the Mornsong", &[0x0E9E]),
            ("Ojer Pakpatiq, Deepest Epoch", &[0x0E9F]),
            ("Eriette, the Beguiler", &[0x0EA0]),
            ("Gyruda, Doom of Depths", &[0x0EA1]),
            ("Charix, the Raging Isle", &[0x0EA2]),
            ("Zo-Zu the Punisher", &[0x0EA3]),
            ("Dion, Bahamut's Dominant", &[0x0EA4]),
            ("Zirda, the Dawnwaker", &[0x0EA5]),
            ("Redshift, Rocketeer Chief", &[0x0EA6]),
            ("Calamity, Galloping Inferno", &[0x0EA7]),
            ("The Speed Demon", &[0x0EA8]),
            ("Valki, God of Lies", &[0x0EA9]),
            ("Vorinclex", &[0x0EAA]),
            ("Eloise, Nephalia Sleuth", &[0x0EAB]),
            ("Genku, Future Shaper", &[0x0EAC]),
            ("Pharika, God of Affliction", &[0x0EAD]),
            ("Jacob Hauken, Inspector", &[0x0EAE]),
            ("Sokrates, Athenian Teacher", &[0x0EAF]),
            ("The Second Doctor and Vislor Turlough", &[0x0EB0]),
            ("Leonardo da Vinci", &[0x0EB1]),
            ("The Ancient One", &[0x0EB2]),
            ("Tameshi, Reality Architect", &[0x0EB3]),
            ("Lucy MacLean, Positively Armed", &[0x0EB4]),
            ("Sun Quan, Lord of Wu", &[0x0EB5]),
            ("Vorinclex, Monstrous Raider", &[0x0EB6]),
            ("Teysa, Opulent Oligarch", &[0x0EB7]),
            ("Ganax, Astral Hunter", &[0x0EB8]),
            ("Ganax, Astral Hunter and Acolyte of Bahamut", &[0x0EB9]),
            ("Aragorn, Hornburg Hero", &[0x0EBA]),
            ("Alisaie Leveilleur", &[0x0EBB]),
            ("Gor Muldrak, Amphinologist", &[0x0EBC]),
            ("The Capitoline Triad", &[0x0EBD]),
            ("Alisaie Leveilleur and Alphinaud Leveilleur", &[0x0EBE]),
            ("Belbe, Corrupted Observer", &[0x0EBF]),
            ("River Song", &[0x0EC0]),
            ("Zurzoth, Chaos Rider", &[0x0EC1]),
            ("Vannifar, Evolved Enigma", &[0x0EC2]),
            ("Thromok the Insatiable", &[0x0EC3]),
            ("Ellie and Alan, Paleontologists", &[0x0EC4]),
            ("Grothama, All-Devouring", &[0x0EC5]),
            ("Havi, the All-Father", &[0x0EC6]),
            ("Korvold, Gleeful Glutton", &[0x0EC7]),
            ("Omarthis, Ghostfire Initiate", &[0x0EC8]),
            ("Setzer, Wandering Gambler", &[0x0EC9]),
            ("Kaza, Roil Chaser", &[0x0ECA]),
            ("Atemsis, All-Seeing", &[0x0ECB]),
            ("Serah Farron", &[0x0ECC]),
            ("Lazav, Wearer of Faces", &[0x0ECD]),
            ("Niv-Mizzet Reborn", &[0x0ECE]),
            ("Horde of Notions", &[0x0ECF]),
            ("Trelasarra, Moon Dancer", &[0x0ED0]),
            ("Shanna, Purifying Blade", &[0x0ED1]),
            ("Niv-Mizzet, Supreme", &[0x0ED2]),
            ("Varolz, the Scar-Striped", &[0x0ED3]),
            ("Ramses, Assassin Lord", &[0x0ED4]),
            ("Orah, Skyclave Hierophant", &[0x0ED5]),
            ("Meria, Scholar of Antiquity", &[0x0ED6]),
            ("Trazyn the Infinite", &[0x0ED7]),
            ("Melek, Reforged Researcher", &[0x0ED8]),
            ("O-Kagachi, Vengeful Kami", &[0x0ED9]),
            ("Ekthi, Contaminator Priest", &[0x0EDA]),
            ("Cynette, Jelly Drover", &[0x0EDB]),
            ("Elda, Conjurer of Spectacle", &[0x0EDC]),
            ("Jared Carthalion, True Heir", &[0x0EDD]),
            ("Cleopatra, Exiled Pharaoh", &[0x0EDE]),
            ("Abigale, Poet Laureate", &[0x0EDF]),
            ("Grist, Voracious Larva", &[0x0EE0]),
            ("Gandalf the Grey", &[0x0EE1]),
            ("Braids, Conjurer Adept", &[0x0EE2]),
            ("Taigam, Master Opportunist", &[0x0EE3]),
            ("Carth the Lion", &[0x0EE4]),
            ("Loot, the Key to Everything", &[0x0EE5]),
            ("Uugguu, the Omniplasm", &[0x0EE6]),
            ("Edea, Possessed Sorceress", &[0x0EE7]),
            ("Gogo, Master of Mimicry", &[0x0EE8]),
            ("Raphael, Fiendish Savior", &[0x0EE9]),
            ("Mishra, Claimed by Gix", &[0x0EEA]),
            ("Tom, Bert, and William", &[0x0EEB]),
            ("Tsagan, Raider Warlord", &[0x0EEC]),
            ("The Balrog, Durin's Bane", &[0x0EED]),
            ("Kwia Vigorbloom", &[0x0EEE]),
            ("Kyodai, Soul of Kamigawa", &[0x0EEF]),
            ("Eivor, Wolf-Kissed", &[0x0EF0]),
            ("Ashaya's Enduring Bond", &[0x0EF1]),
            ("The Mighty Thor, Jane Foster", &[0x0EF2]),
            ("Azula, Cunning Usurper", &[0x0EF3]),
            ("King Macar, the Gold-Cursed", &[0x0EF4]),
            ("Hurska Sweet-Tooth", &[0x0EF5]),
            ("RMS Titanic", &[0x0EF6]),
            ("Mu Yanling, Wind Rider", &[0x0EF7]),
            ("Gale, Waterdeep Prodigy and Scion of Halaster", &[0x0EF8]),
            ("Jhoira, Ageless Innovator", &[0x0EF9]),
            ("Cecily, Haunted Mage and Othelm, Sigardian Outcast", &[0x0EFA]),
            ("Azami, Lady of Scrolls", &[0x0EFB]),
            ("Kolodin, Triumph Caster", &[0x0EFC]),
            ("Sokka and Suki", &[0x0EFD]),
            ("Samut, Vizier of Naktamun", &[0x0EFE]),
            ("The Walls of Ba Sing Se", &[0x0EFF]),
            ("Sasaya, Orochi Ascendant", &[0x0F00]),
            ("Rohgahh, Kher Keep Overlord", &[0x0F01]),
            ("Experiment Kraj", &[0x0F02]),
            ("Abigale, Eloquent First-Year", &[0x0F03]),
            ("Kaima, the Fractured Calm", &[0x0F04]),
            ("Verrak, Warped Sengir", &[0x0F05]),
            ("Zuko, Firebending Master", &[0x0F06]),
            ("Keleth, Sunmane Familiar and Yoshimaru, Ever Faithful", &[0x0F07]),
            ("Borborygmos and Fblthp", &[0x0F08]),
            ("Mister Fantastic", &[0x0F09]),
            ("The Fourteenth Doctor and Clara Oswald", &[0x0F0A]),
            ("Sheoldred, Whispering One", &[0x0F0B]),
            ("Cosima, God of the Voyage", &[0x0F0C]),
            ("Drivnod, Carnage Dominus", &[0x0F0D]),
            ("Gaddock Teeg", &[0x0F0E]),
            ("Soraya the Falconer", &[0x0F0F]),
            ("Niv-Mizzet, the Firemind", &[0x0F10]),
            ("Gyrus, Waker of Corpses", &[0x0F11]),
            ("Arvinox, the Mind Flail", &[0x0F12]),
            ("Seton, Krosan Protector", &[0x0F13]),
            ("Vilis, Broker of Blood", &[0x0F14]),
            ("Gahiji, Honored One", &[0x0F15]),
            ("Gonti, Lord of Luxury", &[0x0F16]),
            ("Phabine, Boss's Confidant", &[0x0F17]),
            ("Lonis, Genetics Expert", &[0x0F18]),
            ("Nin, the Pain Artist", &[0x0F19]),
            ("Kotis, Sibsig Champion", &[0x0F1A]),
            ("Yasharn, Implacable Earth", &[0x0F1B]),
            ("Gut, True Soul Zealot and Agent of the Iron Throne", &[0x0F1C]),
            ("Rakdos, Patron of Chaos", &[0x0F1D]),
            ("The Seriema", &[0x0F1E]),
            ("Kydele, Chosen of Kruphix and Vial Smasher the Fierce", &[0x0F1F]),
            ("Kestia, the Cultivator", &[0x0F20]),
            ("Gut, True Soul Zealot and Inspiring Leader", &[0x0F21]),
            ("Teneb, the Harvester", &[0x0F22]),
            ("Maja, Bretagard Protector", &[0x0F23]),
            ("Karn, Silver Golem", &[0x0F24]),
            ("The Regalia", &[0x0F25]),
            ("Willie Lumpkin, Postman", &[0x0F26]),
            ("The Thing", &[0x0F27]),
            ("Drafna, Founder of Lat-Nam", &[0x0F28]),
            ("Intet, the Dreamer", &[0x0F29]),
            ("Keranos, God of Storms", &[0x0F2A]),
            ("Prime Speaker Zegana", &[0x0F2B]),
            ("Craig Boone, Novac Guard", &[0x0F2C]),
            ("Florian, Voldaren Scion", &[0x0F2D]),
            ("Mowu, Loyal Companion", &[0x0F2E]),
            ("Avatar Kyoshi, Earthbender", &[0x0F2F]),
            ("Quina, Qu Gourmet", &[0x0F30]),
            ("Kimahri, Valiant Guardian", &[0x0F31]),
            ("Unctus, Grand Metatect", &[0x0F32]),
            ("Rankle, Master of Pranks", &[0x0F33]),
            ("Miriam, Herd Whisperer", &[0x0F34]),
            ("Teysa, Envoy of Ghosts", &[0x0F35]),
            ("Old Rutstein", &[0x0F36]),
            ("Elmar, Ulvenwald Informant and Hargilde, Kindly Runechanter", &[0x0F37]),
            ("Shalai, Voice of Plenty", &[0x0F38]),
            ("Honest Rutstein", &[0x0F39]),
            ("Kirol, Attentive First-Year", &[0x0F3A]),
            ("Tidus, Blitzball Star", &[0x0F3B]),
            ("Aang, Airbending Master", &[0x0F3C]),
            ("Reki, the History of Kamigawa", &[0x0F3D]),
            ("Omega, Heartless Evolution", &[0x0F3E]),
            ("Kethek, Crucible Goliath", &[0x0F3F]),
            ("Anrakyr the Traveller", &[0x0F40]),
            ("Vorinclex, Voice of Hunger", &[0x0F41]),
            ("Siona, Captain of the Pyleas", &[0x0F42]),
            ("Gríma, Saruman's Footman", &[0x0F43]),
            ("Ulamog, the Ceaseless Hunger", &[0x0F44]),
            ("Vito, Fanatic of Aclazotz", &[0x0F45]),
            ("Emrakul, the Promised End", &[0x0F46]),
            ("Balthor the Defiled", &[0x0F47]),
            ("Gladiolus Amicitia", &[0x0F48]),
            ("Djeru and Hazoret", &[0x0F49]),
            ("Ob Nixilis, the Fallen", &[0x0F4A]),
            ("Annie Flash, the Veteran", &[0x0F4B]),
            ("Winter, Cursed Rider", &[0x0F4C]),
            ("Obzedat, Ghost Council", &[0x0F4D]),
            ("Rose, Cutthroat Raider", &[0x0F4E]),
            ("Inti, Seneschal of the Sun", &[0x0F4F]),
            ("Feather, Radiant Arbiter", &[0x0F50]),
            ("Ravos, Soultender and Tana, the Bloodsower", &[0x0F51]),
            ("Long Feng, Grand Secretariat", &[0x0F52]),
            ("Durnan of the Yawning Portal and Passionate Archaeologist", &[0x0F53]),
            ("Mangara, the Diplomat", &[0x0F54]),
            ("Papalymo Totolymo", &[0x0F55]),
            ("Daxos, Blessed by the Sun", &[0x0F56]),
            ("Kaseto, Orochi Archmage", &[0x0F57]),
            ("Jill, Shiva's Dominant", &[0x0F58]),
            ("Odric, Master Tactician", &[0x0F59]),
            ("Circu, Dimir Lobotomist", &[0x0F5A]),
            ("Ardenn, Intrepid Archaeologist and Tana, the Bloodsower", &[0x0F5B]),
            ("Zirilan of the Claw", &[0x0F5C]),
            ("Tanazir Quandrix", &[0x0F5D]),
            ("Kianne, Corrupted Memory", &[0x0F5E]),
            ("Migloz, Maze Crusher", &[0x0F5F]),
            ("Troyan, Gutsy Explorer", &[0x0F60]),
            ("Sivriss, Nightmare Speaker and Cloakwood Hermit", &[0x0F61]),
            ("Zopandrel, Hunger Dominus", &[0x0F62]),
            ("Eladamri, Lord of Leaves", &[0x0F63]),
            ("Tyvar, the Pummeler", &[0x0F64]),
            ("Ob Nixilis, Unshackled", &[0x0F65]),
            ("Arwen, Weaver of Hope", &[0x0F66]),
            ("Vela the Night-Clad", &[0x0F67]),
            ("Baral and Kari Zev", &[0x0F68]),
            ("Cult of Skaro", &[0x0F69]),
            ("Combustion Man", &[0x0F6A]),
            ("Rasputin Dreamweaver", &[0x0F6B]),
            ("Toby, Beastie Befriender", &[0x0F6C]),
            ("Kozilek, Butcher of Truth", &[0x0F6D]),
            ("Lluwen, Exchange Student", &[0x0F6E]),
            ("Commander Liara Portyr", &[0x0F6F]),
            ("Grazilaxx, Illithid Scholar", &[0x0F70]),
            ("Kura, the Boundless Sky", &[0x0F71]),
            ("Ulasht, the Hate Seed", &[0x0F72]),
            ("The Master, Formed Anew", &[0x0F73]),
            ("Gilanra, Caller of Wirewood and Vial Smasher the Fierce", &[0x0F74]),
            ("Junji, the Midnight Sky", &[0x0F75]),
            ("Jor Kadeen, First Goldwarden", &[0x0F76]),
            ("Bosh, Iron Golem", &[0x0F77]),
            ("Nissa, Vastwood Seer", &[0x0F78]),
            ("Danitha, New Benalia's Light", &[0x0F79]),
            ("Gwenna, Eyes of Gaea", &[0x0F7A]),
            ("Blex, Vexing Pest", &[0x0F7B]),
            ("Jaheira, Friend of the Forest and Inspiring Leader", &[0x0F7C]),
            ("The Twelfth Doctor and Susan Foreman", &[0x0F7D]),
            ("Volrath the Fallen", &[0x0F7E]),
            ("Gran-Gran", &[0x0F7F]),
            ("Fblthp, the Lost", &[0x0F80]),
            ("Shantotto, Tactician Magician", &[0x0F81]),
            ("Hei Bai, Spirit of Balance", &[0x0F82]),
            ("Oji, the Exquisite Blade", &[0x0F83]),
            ("Kellan, Inquisitive Prodigy", &[0x0F84]),
            ("Gwafa Hazid, Profiteer", &[0x0F85]),
            ("Esika's Chariot", &[0x0F86]),
            ("Rhonas the Indomitable", &[0x0F87]),
            ("Ezrim, Agency Chief", &[0x0F88]),
            ("Kellogg, Dangerous Mind", &[0x0F89]),
            ("Ertai Resurrected", &[0x0F8A]),
            ("Belladonna Took", &[0x0F8B]),
            ("Arnyn, Deathbloom Botanist", &[0x0F8C]),
            ("Qala, Ajani's Pridemate", &[0x0F8D]),
            ("The War Doctor and Ryan Sinclair", &[0x0F8E]),
            ("Freya Crescent", &[0x0F8F]),
            ("Zimone, Quandrix Prodigy", &[0x0F90]),
            ("Eutropia the Twice-Favored", &[0x0F91]),
            ("Dragonlord Dromoka", &[0x0F92]),
            ("Uurg, Spawn of Turg", &[0x0F93]),
            ("Multani, Maro-Sorcerer", &[0x0F94]),
            ("Selvala, Eager Trailblazer", &[0x0F95]),
            ("Tajic, Blade of the Legion", &[0x0F96]),
            ("Kitsa, Otterball Elite", &[0x0F97]),
            ("Michiko Konda, Truth Seeker", &[0x0F98]),
            ("Drana, Liberator of Malakir", &[0x0F99]),
            ("Jackdaw", &[0x0F9A]),
            ("Isamaru, Hound of Konda", &[0x0F9B]),
            ("Colonel Autumn", &[0x0F9C]),
            ("Lily Bowen, Raging Grandma", &[0x0F9D]),
            ("Lutri, the Spellchaser", &[0x0F9E]),
            ("Garland, Knight of Cornelia", &[0x0F9F]),
            ("Thrasta, Tempest's Roar", &[0x0FA0]),
            ("King Darien XLVIII", &[0x0FA1]),
            ("Barret, Avalanche Leader", &[0x0FA2]),
            ("Wrexial, the Risen Deep", &[0x0FA3]),
            ("Izoni, Center of the Web", &[0x0FA4]),
            ("The Dawning Archaic", &[0x0FA5]),
            ("Excava, the Risen Past", &[0x0FA6]),
            ("The Earth King", &[0x0FA7]),
            ("The Muckslinger Gang", &[0x0FA8]),
            ("Lier, Disciple of the Drowned", &[0x0FA9]),
            ("The Queen of Dale", &[0x0FAA]),
            ("Zell Dincht", &[0x0FAB]),
            ("Gandalf, Westward Voyager", &[0x0FAC]),
            ("Khorvath Brightflame and Sylvia Brightspear", &[0x0FAD]),
            ("Lazav, Familiar Stranger", &[0x0FAE]),
            ("Kaervek, the Punisher", &[0x0FAF]),
            ("Rubinia Soulsinger", &[0x0FB0]),
            ("Donal, Herald of Wings", &[0x0FB1]),
            ("Olivia, Mobilized for War", &[0x0FB2]),
            ("Sauron, the Necromancer", &[0x0FB3]),
            ("Yorvo, Lord of Garenbrig", &[0x0FB4]),
            ("Lucius the Eternal", &[0x0FB5]),
            ("Rayami, First of the Fallen", &[0x0FB6]),
            ("Hokori, Dust Drinker", &[0x0FB7]),
            ("Malfegor", &[0x0FB8]),
            ("Grand Warlord Radha", &[0x0FB9]),
            ("Squee, the Immortal", &[0x0FBA]),
            ("Kels, Fight Fixer", &[0x0FBB]),
            ("Radha, Heart of Keld", &[0x0FBC]),
            ("Jenara, Asura of War", &[0x0FBD]),
            ("Sidisi, Regent of the Mire", &[0x0FBE]),
            ("Daxos of Meletis", &[0x0FBF]),
            ("Gregor, Shrewd Magistrate", &[0x0FC0]),
            ("Sol'kanar the Swamp King", &[0x0FC1]),
            ("Shadow, Mysterious Assassin", &[0x0FC2]),
            ("Hit-Monkey", &[0x0FC3]),
            ("Moraug, Fury of Akoum", &[0x0FC4]),
            ("Quintorius, Field Historian", &[0x0FC5]),
            ("Alquist Proft, Master Sleuth", &[0x0FC6]),
            ("Thrun, the Last Troll", &[0x0FC7]),
            ("Bugenhagen, Wise Elder", &[0x0FC8]),
            ("Diamond Weapon", &[0x0FC9]),
            ("Hazezon Tamar", &[0x0FCA]),
            ("The Gaffer", &[0x0FCB]),
            ("Gandalf, Goblins' Bane", &[0x0FCC]),
            ("Heliod, God of the Sun", &[0x0FCD]),
            ("Lord Skitter, Sewer King", &[0x0FCE]),
            ("Thrakkus the Butcher", &[0x0FCF]),
            ("Hawkeye, Young Avenger", &[0x0FD0]),
            ("Valentin, Dean of the Vein", &[0x0FD1]),
            ("Princess Yue", &[0x0FD2]),
            ("Etrata, Deadly Fugitive", &[0x0FD3]),
            ("Karn, Gilded Guardian", &[0x0FD4]),
            ("Astor, Bearer of Blades", &[0x0FD5]),
            ("Witch-king of Angmar", &[0x0FD6]),
            ("Questing Beast", &[0x0FD7]),
            ("Hildibrand Manderville", &[0x0FD8]),
            ("Casal, Lurkwood Pathfinder", &[0x0FD9]),
            ("Ivora, Insatiable Heir", &[0x0FDA]),
            ("Green Goblin, Nemesis", &[0x0FDB]),
            ("Jedit Ojanen, Mercenary", &[0x0FDC]),
            ("Shaun, Father of Synths", &[0x0FDD]),
            ("Linden, the Steadfast Queen", &[0x0FDE]),
            ("Jori En, Ruin Diver", &[0x0FDF]),
            ("Faramir, Steward of Gondor", &[0x0FE0]),
            ("Seshiro the Anointed", &[0x0FE1]),
            ("Stenn, Paranoid Partisan", &[0x0FE2]),
            ("Brimaz, King of Oreskos", &[0x0FE3]),
            ("Sidisi, Undead Vizier", &[0x0FE4]),
            ("Syr Elenora, the Discerning", &[0x0FE5]),
            ("Neyam Shai Murad", &[0x0FE6]),
            ("Vrestin, Menoptra Leader", &[0x0FE7]),
            ("Anafenza, the Foremost", &[0x0FE8]),
            ("Lulu, Stern Guardian", &[0x0FE9]),
            ("The Peregrine Dynamo", &[0x0FEA]),
            ("Adeliz, the Cinder Wind", &[0x0FEB]),
            ("Grenzo, Havoc Raiser", &[0x0FEC]),
            ("Rienne, Angel of Rebirth", &[0x0FED]),
            ("Ratchet, Field Medic", &[0x0FEE]),
            ("Rulik Mons, Warren Chief", &[0x0FEF]),
            ("Radagast, Wizard of Wilds", &[0x0FF0]),
            ("Liliana the Faultless", &[0x0FF1]),
            ("The Beast, Deathless Prince", &[0x0FF2]),
            ("Aragorn and Arwen, Wed", &[0x0FF3]),
            ("Immard, the Stormcleaver", &[0x0FF4]),
            ("Dalakos, Crafter of Wonders", &[0x0FF5]),
            ("Agrus Kos, Eternal Soldier", &[0x0FF6]),
            ("General Kudro of Drannith", &[0x0FF7]),
            ("Deathleaper, Terror Weapon", &[0x0FF8]),
            ("Atris, Oracle of Half-Truths", &[0x0FF9]),
            ("Grunn, the Lonely King", &[0x0FFA]),
            ("Moira Brown, Guide Author", &[0x0FFB]),
            ("Mole Man, Moloid Master", &[0x0FFC]),
            ("Haytham Kenway", &[0x0FFD]),
            ("Tishana, Voice of Thunder", &[0x0FFE]),
            ("Gandalf, Friend of the Shire", &[0x0FFF]),
            ("Kagha, Shadow Archdruid", &[0x1000]),
            ("Muzzio, Visionary Architect", &[0x1001]),
            ("Lavinia, Foil to Conspiracy", &[0x1002]),
            ("Rasputin, the Oneiromancer", &[0x1003]),
            ("Nylea, Keen-Eyed", &[0x1004]),
            ("Judge Magister Gabranth", &[0x1005]),
            ("Human Torch", &[0x1006]),
            ("Kamber, the Plunderer and Laurine, the Diversion", &[0x1007]),
            ("Kalakscion, Hunger Tyrant", &[0x1008]),
            ("Zaffai and the Tempests", &[0x1009]),
            ("The Red Terror", &[0x100A]),
            ("Tourach, Dread Cantor", &[0x100B]),
            ("Old Gnawbone", &[0x100C]),
            ("Jadar, Ghoulcaller of Nephalia", &[0x100D]),
            ("Kozilek, the Broken Reality", &[0x100E]),
            ("Kamahl, Fist of Krosa", &[0x100F]),
            ("Bast, Panther Goddess", &[0x1010]),
            ("Thalia, Guardian of Thraben", &[0x1011]),
            ("Urabrask, Heretic Praetor", &[0x1012]),
            ("Sierra, Nuka's Biggest Fan", &[0x1013]),
            ("Kiora, the Rising Tide", &[0x1014]),
            ("Silver Surfer, Galactus's Herald", &[0x1015]),
            ("Haliya, Ascendant Cadet", &[0x1016]),
            ("Tivash, Gloom Summoner", &[0x1017]),
            ("The Vision", &[0x1018]),
            ("Bladewing the Risen", &[0x1019]),
            ("Kaho, Minamo Historian", &[0x101A]),
            ("Izoni, Thousand-Eyed", &[0x101B]),
            ("Rona, Sheoldred's Faithful", &[0x101C]),
            ("Kalitas, Traitor of Ghet", &[0x101D]),
            ("God-Eternal Kefnet", &[0x101E]),
            ("Patron of the Orochi", &[0x101F]),
            ("Akim, the Soaring Wind", &[0x1020]),
            ("Syr Carah, the Bold", &[0x1021]),
            ("Drana, the Last Bloodchief", &[0x1022]),
            ("Subira, Tulzidi Caravanner", &[0x1023]),
            ("Illuminor Szeras", &[0x1024]),
            ("Sandman, Shifting Scoundrel", &[0x1025]),
            ("Pia, Aether Ascetic", &[0x1026]),
            ("Timothar, Baron of Bats", &[0x1027]),
            ("Ghost of Ramirez DePietro and Tormod, the Desecrator", &[0x1028]),
            ("Adelbert Steiner", &[0x1029]),
            ("Drana, Kalastria Bloodchief", &[0x102A]),
            ("Sita Varma, Masked Racer", &[0x102B]),
            ("Farmer Cotton", &[0x102C]),
            ("Nazahn, Revered Bladesmith", &[0x102D]),
            ("Ironheart, Clever Champion", &[0x102E]),
            ("Geth, Lord of the Vault", &[0x102F]),
            ("Gau, Feral Youth", &[0x1030]),
            ("Torsten, Founder of Benalia", &[0x1031]),
            ("Peregrin Took", &[0x1032]),
            ("Vial Smasher, Gleeful Grenadier", &[0x1033]),
            ("Teferi, Mage of Zhalfir", &[0x1034]),
            ("Surrak and Goreclaw", &[0x1035]),
            ("Grakmaw, Skyclave Ravager", &[0x1036]),
            ("Emissary Green", &[0x1037]),
            ("Drakuseth, Maw of Flames", &[0x1038]),
            ("Malcolm, the Eyes", &[0x1039]),
            ("Urabrask the Hidden", &[0x103A]),
            ("Kellan, Planar Trailblazer", &[0x103B]),
            ("Sarevok, Deathbringer and Raised by Giants", &[0x103C]),
            ("Mageta the Lion", &[0x103D]),
            ("Hazoret, Godseeker", &[0x103E]),
            ("Ginger, Queen of Sweets", &[0x103F]),
            ("Elrond of the White Council", &[0x1040]),
            ("Kangee, Aerie Keeper", &[0x1041]),
            ("Neheb, Dreadhorde Champion", &[0x1042]),
            ("Lavinia of the Tenth", &[0x1043]),
            ("Arcade Gannon", &[0x1044]),
            ("Moira and Teshar", &[0x1045]),
            ("Caparocti Sunborn", &[0x1046]),
            ("Professor Hojo", &[0x1047]),
            ("Vorosh, the Hunter", &[0x1048]),
            ("Padeem, Consul of Innovation", &[0x1049]),
            ("Iroh, Dragon of the West", &[0x104A]),
            ("Kefnet the Mindful", &[0x104B]),
            ("Dargo, the Shipwrecker and Tevesh Szat, Doom of Fools", &[0x104C]),
            ("Tamiyo, Upriser Crowned", &[0x104D]),
            ("Triad of Fates", &[0x104E]),
            ("Legate Lanius, Caesar's Ace", &[0x104F]),
            ("Asmodeus the Archfiend", &[0x1050]),
            ("The Unagi of Kyoshi Island", &[0x1051]),
            ("Surtr, Fiery Jötun", &[0x1052]),
            ("Treva, the Renewer", &[0x1053]),
            ("Thryx, the Sudden Storm", &[0x1054]),
            ("Thalia, Heretic Cathar", &[0x1055]),
            ("Erebos, Bleak-Hearted", &[0x1056]),
            ("Slash, Reptile Rampager", &[0x1057]),
            ("Tymaret, the Murder King", &[0x1058]),
            ("Fain, the Broker", &[0x1059]),
            ("Kraum, Violent Cacophony", &[0x105A]),
            ("Nogi, Draco-Zealot", &[0x105B]),
            ("Raubahn, Bull of Ala Mhigo", &[0x105C]),
            ("Saryth, the Viper's Fang", &[0x105D]),
            ("Baron Bertram Graywater", &[0x105E]),
            ("Vhati il-Dal", &[0x105F]),
            ("Raul, Trouble Shooter", &[0x1060]),
            ("Naru Meha, Master Wizard", &[0x1061]),
            ("Adun Oakenshield", &[0x1062]),
            ("Ink-Eyes, Servant of Oni", &[0x1063]),
            ("Halvar, God of Battle", &[0x1064]),
            ("Akroma, Vision of Ixidor and Kamahl, Heart of Krosa", &[0x1065]),
            ("Rootha, Mercurial Artist", &[0x1066]),
            ("Ultros, Obnoxious Octopus", &[0x1067]),
            ("Marcus, Mutant Mayor", &[0x1068]),
            ("Rinoa Heartilly", &[0x1069]),
            ("Bennie Bracks, Zoologist", &[0x106A]),
            ("Anowon, the Ruin Sage", &[0x106B]),
            ("Sentinel Sarah Lyons", &[0x106C]),
            ("Nita, Forum Conciliator", &[0x106D]),
            ("Page, Loose Leaf", &[0x106E]),
            ("Vaevictis Asmadi", &[0x106F]),
            ("Kemba, Kha Enduring", &[0x1070]),
            ("Iraxxa, Empress of Mars", &[0x1071]),
            ("Anara, Wolvid Familiar and Falthis, Shadowcat Familiar", &[0x1072]),
            ("Nashi, Moon Sage's Scion", &[0x1073]),
            ("The Haunt of Hightower", &[0x1074]),
            ("Oros, the Avenger", &[0x1075]),
            ("Anax, Hardened in the Forge", &[0x1076]),
            ("The Belligerent", &[0x1077]),
            ("Lorcan, Warlock Collector", &[0x1078]),
            ("Red XIII, Proud Warrior", &[0x1079]),
            ("Polukranos, Unchained", &[0x107A]),
            ("Cait Sith, Fortune Teller", &[0x107B]),
            ("Old One Eye", &[0x107C]),
            ("Tawnos, Urza's Apprentice", &[0x107D]),
            ("Iron Man, Bleeding Edge", &[0x107E]),
            ("Dwynen, Gilt-Leaf Daen", &[0x107F]),
            ("Kunoros, Hound of Athreos", &[0x1080]),
            ("Brothers Yamazaki", &[0x1081]),
            ("Wakka, Devoted Guardian", &[0x1082]),
            ("Kirol, History Buff", &[0x1083]),
            ("The Boulder, Ready to Rumble", &[0x1084]),
            ("Xande, Dark Mage", &[0x1085]),
            ("The Third Doctor and Dan Lewis", &[0x1086]),
            ("Sokka, Bold Boomeranger", &[0x1087]),
            ("Anafenza, Unyielding Lineage", &[0x1088]),
            ("Syr Vondam, the Lucent", &[0x1089]),
            ("Emrakul, the World Anew", &[0x108A]),
            ("Rishkar, Peema Renegade", &[0x108B]),
            ("Vish Kal, Blood Arbiter", &[0x108C]),
            ("Gadwick, the Wizened", &[0x108D]),
            ("Hraesvelgr of the First Brood", &[0x108E]),
            ("Razaketh, the Foulblooded", &[0x108F]),
            ("Itzquinth, Firstborn of Gishath", &[0x1090]),
            ("Baird, Argivian Recruiter", &[0x1091]),
            ("Deekah, Fractal Theorist", &[0x1092]),
            ("Sigarda, Champion of Light", &[0x1093]),
            ("Shang-Chi, Master of Kung Fu", &[0x1094]),
            ("Lyzolda, the Blood Witch", &[0x1095]),
            ("Multani, Yavimaya's Avatar", &[0x1096]),
            ("Pashalik Mons", &[0x1097]),
            ("Sabin, Master Monk", &[0x1098]),
            ("Rassilon, the War President", &[0x1099]),
            ("Tori D'Avenant, Fury Rider", &[0x109A]),
            ("Shanna, Sisay's Legacy", &[0x109B]),
            ("Márton Stromgald", &[0x109C]),
            ("Whisper, Blood Liturgist", &[0x109D]),
            ("Imaryll, Elfhame Elite", &[0x109E]),
            ("Braulios of Pheres Band", &[0x109F]),
            ("Jolrael, Empress of Beasts", &[0x10A0]),
            ("Frodo, Determined Hero", &[0x10A1]),
            ("Council of Reeds", &[0x10A2]),
            ("Emperor Mihail II", &[0x10A3]),
            ("Apothecary White", &[0x10A4]),
            ("Gorm the Great and Virtus the Veiled", &[0x10A5]),
            ("Loki, Lord of Misrule", &[0x10A6]),
            ("Kairi, the Swirling Sky", &[0x10A7]),
            ("Kogla, the Titan Ape", &[0x10A8]),
            ("Danitha Capashen, Paragon", &[0x10A9]),
            ("Kang Prime", &[0x10AA]),
            ("Roalesk, Apex Hybrid", &[0x10AB]),
            ("Nils, Discipline Enforcer", &[0x10AC]),
            ("Alena, Kessig Trapper and Halana, Kessig Ranger", &[0x10AD]),
            ("Ludevic, Necro-Alchemist and Sidar Kondo of Jamuraa", &[0x10AE]),
            ("Jaya Ballard, Task Mage", &[0x10AF]),
            ("Maximus, Knight Apparent", &[0x10B0]),
            ("Ben-Ben, Akki Hermit", &[0x10B1]),
            ("Tiana, Ship's Caretaker", &[0x10B2]),
            ("Gwendlyn Di Corci", &[0x10B3]),
            ("Zuko, Conflicted", &[0x10B4]),
            ("Dragonlord Silumgar", &[0x10B5]),
            ("Sigarda, Heron's Grace", &[0x10B6]),
            ("Black Widow, Agile Avenger", &[0x10B7]),
            ("Torgaar, Famine Incarnate", &[0x10B8]),
            ("Takeno, Samurai General", &[0x10B9]),
            ("Sekki, Seasons' Guide", &[0x10BA]),
            ("Taigam, Sidisi's Hand", &[0x10BB]),
            ("Kira, Great Glass-Spinner", &[0x10BC]),
            ("Goro-Goro, Disciple of Ryusei", &[0x10BD]),
            ("Tromokratis", &[0x10BE]),
            ("Captain Storm, Cosmium Raider", &[0x10BF]),
            ("Mishra, Tamer of Mak Fawa", &[0x10C0]),
            ("Harbin, Vanguard Aviator", &[0x10C1]),
            ("Mari, the Killing Quill", &[0x10C2]),
            ("Rosnakht, Heir of Rohgahh", &[0x10C3]),
            ("Bruse Tarl, Roving Rancher", &[0x10C4]),
            ("Kaalia, Zenith Seeker", &[0x10C5]),
            ("Farid, Enterprising Salvager", &[0x10C6]),
            ("Daretti, Rocketeer Engineer", &[0x10C7]),
            ("Krenko, Baron of Tin Street", &[0x10C8]),
            ("Kwende, Pride of Femeref", &[0x10C9]),
            ("Tibor and Lumia", &[0x10CA]),
            ("Mikaeus, the Lunarch", &[0x10CB]),
            ("Kurkesh, Onakke Ancient", &[0x10CC]),
            ("Butch DeLoria, Tunnel Snake", &[0x10CD]),
            ("Patron of the Kitsune", &[0x10CE]),
            ("Tinybones, Pocket Nuisance", &[0x10CF]),
            ("Evin, Waterdeep Opportunist", &[0x10D0]),
            ("Krang, the All-Powerful", &[0x10D1]),
            ("Danny Pink", &[0x10D2]),
            ("Shang-Chi and the Ten Rings", &[0x10D3]),
            ("Rikku, Resourceful Guardian", &[0x10D4]),
            ("Koll, the Forgemaster", &[0x10D5]),
            ("Crosis, the Purger", &[0x10D6]),
            ("Rashel, Fist of Torm", &[0x10D7]),
            ("Lyna, Veil of Vengeance", &[0x10D8]),
            ("Firion, Wild Rose Warrior", &[0x10D9]),
            ("Aurelia, Exemplar of Justice", &[0x10DA]),
            ("Enkira, Hostile Scavenger", &[0x10DB]),
            ("Lyra, Tolarian Archangel", &[0x10DC]),
            ("The Indomitable", &[0x10DD]),
            ("Haktos the Unscarred", &[0x10DE]),
            ("Amzu, Swarm's Hunger", &[0x10DF]),
            ("Evra, Halcyon Witness", &[0x10E0]),
            ("Ertai, the Corrupted", &[0x10E1]),
            ("Ilharg, the Raze-Boar", &[0x10E2]),
            ("Faramir, Prince of Ithilien", &[0x10E3]),
            ("Piper Wright, Publick Reporter", &[0x10E4]),
            ("Ultimecia, Time Sorceress", &[0x10E5]),
            ("Saffi Eriksdotter", &[0x10E6]),
            ("Geist of Saint Thalia", &[0x10E7]),
            ("Zask, Skittering Swarmlord", &[0x10E8]),
            ("Jin-Gitaxias", &[0x10E9]),
            ("Aatchik, Emerald Radian", &[0x10EA]),
            ("Jin-Gitaxias, Progress Tyrant", &[0x10EB]),
            ("Svyelun of Sea and Sky", &[0x10EC]),
            ("The Swarmweaver", &[0x10ED]),
            ("Jin-Gitaxias, Core Augur", &[0x10EE]),
            ("Grist, the Hunger Tide", &[0x10EF]),
            ("Jyoti, Moag Ancient", &[0x10F0]),
            ("Jolrael, Voice of Zhalfir", &[0x10F1]),
            ("Brigone, Soldier of Meletis", &[0x10F2]),
            ("Storvald, Frost Giant Jarl", &[0x10F3]),
            ("Naban, Dean of Iteration", &[0x10F4]),
            ("Matoya, Archon Elder", &[0x10F5]),
            ("Tatyova, Steward of Tides", &[0x10F6]),
            ("Thranduil the Strategist", &[0x10F7]),
            ("Karrthus, Tyrant of Jund", &[0x10F8]),
            ("Drizzt Do'Urden", &[0x10F9]),
            ("Anax and Cymede", &[0x10FA]),
            ("Fumiko the Lowblood", &[0x10FB]),
            ("Kataki, War's Wage", &[0x10FC]),
            ("Celestial Kirin", &[0x10FD]),
            ("Gandalf, Party Guest", &[0x10FE]),
            ("Ishkanah, Grafwidow", &[0x10FF]),
            ("Hope of Ghirapur", &[0x1100]),
            ("Istvan, Butcher of Eln", &[0x1101]),
            ("Darigaaz, the Igniter", &[0x1102]),
            ("Kinzu of the Bleak Coven", &[0x1104]),
            ("Tajic, Legion's Edge", &[0x1105]),
            ("Nick Valentine, Private Eye", &[0x1106]),
            ("Jor Kadeen, the Prevailer", &[0x1107]),
            ("Samut, Tyrant of Naktamun", &[0x1108]),
            ("Rakdos the Defiler", &[0x1109]),
            ("Anya, Merciless Angel", &[0x110A]),
            ("Vona, Butcher of Magan", &[0x110B]),
            ("Senator Peacock", &[0x110C]),
            ("Elder Arthur Maxson", &[0x110D]),
            ("Loran of the Third Path", &[0x110E]),
            ("Maga, Traitor to Mortals", &[0x110F]),
            ("Rosie Cotton of South Lane", &[0x1110]),
            ("Zack Fair", &[0x1111]),
            ("Edgar, Master Machinist", &[0x1112]),
            ("Akroma, Angel of Fury", &[0x1113]),
            ("Johann, Apprentice Sorcerer", &[0x1114]),
            ("Dosan the Falling Leaf", &[0x1115]),
            ("Sakiko, Mother of Summer", &[0x1116]),
            ("God-Eternal Bontu", &[0x1117]),
            ("Strago and Relm", &[0x1118]),
            ("Lyla, Holographic Assistant", &[0x1119]),
            ("Tuya Bearclaw", &[0x111A]),
            ("Ludevic, Necrogenius", &[0x111B]),
            ("Parhelion II", &[0x111C]),
            ("Henrika Domnathi", &[0x111D]),
            ("Sazh Katzroy", &[0x111E]),
            ("Slobad, Goblin Tinkerer", &[0x111F]),
            ("Pol Jamaar, Illusionist", &[0x1120]),
            ("Bontu the Glorified", &[0x1121]),
            ("Josu Vess, Lich Knight", &[0x1122]),
            ("Ultimecia, Temporal Threat", &[0x1123]),
            ("Caelorna, Coral Tyrant", &[0x1124]),
            ("Ignis Scientia", &[0x1125]),
            ("The Mechanist, Aerial Artisan", &[0x1126]),
            ("Ghost Council of Orzhova", &[0x1127]),
            ("Shuri, Wakandan Inventor", &[0x1128]),
            ("Sally Sparrow", &[0x1129]),
            ("Jecht, Reluctant Guardian", &[0x112A]),
            ("Smellerbee, Rebel Fighter", &[0x112B]),
            ("Akroma, Angel of Wrath", &[0x112C]),
            ("Shelinda, Yevon Acolyte", &[0x112D]),
            ("The Warring Triad", &[0x112E]),
            ("Shaile, Dean of Radiance", &[0x112F]),
            ("Power Pack", &[0x1130]),
            ("Garna, the Bloodflame", &[0x1131]),
            ("Quistis Trepe", &[0x1132]),
            ("Elrond, Moon-Reader", &[0x1133]),
            ("Okoye, Mighty and Adored", &[0x1134]),
            ("Beatrix, Loyal General", &[0x1135]),
            ("Trostani Discordant", &[0x1136]),
            ("Vendilion Clique", &[0x1137]),
            ("Commander Eesha", &[0x1138]),
            ("Lu Xun, Scholar General", &[0x1139]),
            ("Yuffie, Materia Hunter", &[0x113A]),
            ("ED-E, Lonesome Eyebot", &[0x113B]),
            ("Konda, Lord of Eiganjo", &[0x113C]),
            ("Storrev, Devkarin Lich", &[0x113D]),
            ("Gwaihir, Greatest of the Eagles", &[0x113E]),
            ("Molimo, Maro-Sorcerer", &[0x113F]),
            ("Strax, Sontaran Nurse", &[0x1140]),
            ("Memnarch, the Warden", &[0x1141]),
            ("Ash, Party Crasher", &[0x1142]),
            ("The Fugitive Doctor and Martha Jones", &[0x1143]),
            ("Jareth, Leonine Titan", &[0x1144]),
            ("Maester Seymour", &[0x1145]),
            ("Niv-Mizzet, Dracogenius", &[0x1146]),
            ("Oketra the True", &[0x1147]),
            ("Queen Brahne", &[0x1148]),
            ("Morlun, Devourer of Spiders", &[0x1149]),
            ("Tymaret, Chosen from Death", &[0x114A]),
            ("Vraan, Executioner Thane", &[0x114B]),
            ("Gadrak, the Crown-Scourge", &[0x114C]),
            ("Duggan, Private Detective", &[0x114D]),
            ("Katara, Bending Prodigy", &[0x114E]),
            ("Kuon, Ogre Ascendant", &[0x114F]),
            ("Danitha, Benalia's Hope", &[0x1150]),
            ("Surrak, Elusive Hunter", &[0x1151]),
            ("Bartz and Boko", &[0x1152]),
            ("Cho-Manno, Revolutionary", &[0x1153]),
            ("Sensei Golden-Tail", &[0x1154]),
            ("Isao, Enlightened Bushi", &[0x1155]),
            ("Venser, Shaper Savant", &[0x1156]),
            ("Ty Lee, Chi Blocker", &[0x1157]),
            ("Atsushi, the Blazing Sky", &[0x1158]),
            ("Goddric, Cloaked Reveler", &[0x1159]),
            ("Homura, Human Ascendant", &[0x115A]),
            ("Pippin, Guard of the Citadel", &[0x115B]),
            ("Keruga, the Macrosage", &[0x115C]),
            ("Haldir, Lórien Lieutenant", &[0x115D]),
            ("Shuri, the Black Panther", &[0x115E]),
            ("Ulamog, the Infinite Gyre", &[0x115F]),
            ("Rufus Shinra", &[0x1160]),
            ("Agrus Kos, Spirit of Justice", &[0x1161]),
            ("Ambassador Laquatus", &[0x1162]),
            ("Dragonlord Atarka", &[0x1163]),
            ("Edgar, King of Figaro", &[0x1164]),
            ("Chorus of the Conclave", &[0x1165]),
            ("Zegana, Utopian Speaker", &[0x1166]),
            ("Radiant, Archangel", &[0x1167]),
            ("Mabel, Valley Hero", &[0x1168]),
            ("Emmara Tandris", &[0x1169]),
            ("Arvad the Cursed", &[0x116A]),
            ("Éowyn, Fearless Knight", &[0x116B]),
            ("James, Wandering Dad", &[0x116C]),
            ("Lagorin, Soul of Alacria", &[0x116D]),
            ("Emil, Vastlands Roamer", &[0x116E]),
            ("Jazal Goldmane", &[0x116F]),
            ("Fortune, Loyal Steed", &[0x1170]),
            ("Shelob, Dread Weaver", &[0x1171]),
            ("Kiyomaro, First to Stand", &[0x1172]),
            ("Meloku the Clouded Mirror", &[0x1173]),
            ("Locke Cole", &[0x1174]),
            ("Irma, Part-Time Mutant", &[0x1175]),
            ("Ascendant Evincar", &[0x1176]),
            ("Kaysa", &[0x1177]),
            ("Reya Dawnbringer", &[0x1178]),
            ("Sami, Ship's Engineer", &[0x1179]),
            ("Alpharael, Dreaming Acolyte", &[0x117A]),
            ("Groundchuck & Dirtbag", &[0x117B]),
            ("Krond the Dawn-Clad", &[0x117C]),
            ("Alora, Merry Thief and Far Traveler", &[0x117D]),
            ("Bounteous Kirin", &[0x117E]),
            ("Barrin, Tolarian Archmage", &[0x117F]),
            ("Umaro, Raging Yeti", &[0x1180]),
            ("Banon, the Returners' Leader", &[0x1181]),
            ("Glissa Sunseeker", &[0x1182]),
            ("Squee, Goblin Nabob", &[0x1183]),
            ("Patron of the Nezumi", &[0x1184]),
            ("Linvala, Keeper of Silence", &[0x1185]),
            ("Jenny, Generated Anomaly", &[0x1186]),
            ("Kianne, Dean of Substance", &[0x1187]),
            ("Agent Venom", &[0x1188]),
            ("Greel, Mind Raker", &[0x1189]),
            ("Mangara of Corondor", &[0x118A]),
            ("Mirri the Cursed", &[0x118B]),
            ("Ashe, Princess of Dalmasca", &[0x118C]),
            ("Rosa, Resolute White Mage", &[0x118D]),
            ("Atalya, Samite Master", &[0x118E]),
            ("Idris, Soul of the TARDIS", &[0x118F]),
            ("Kamahl, Pit Fighter", &[0x1190]),
            ("Kothophed, Soul Hoarder", &[0x1191]),
            ("Veronica, Dissident Scribe", &[0x1192]),
            ("H.E.R.B.I.E., Lovable Robot", &[0x1193]),
            ("The Seventh Doctor and Ace, Fearless Rebel", &[0x1194]),
            ("Codsworth, Handy Helper", &[0x1195]),
            ("Ghalta the Unstoppable", &[0x1196]),
            ("Chandler", &[0x1197]),
            ("Lorthos, the Tidemaker", &[0x1198]),
            ("Kaervek, the Spiteful", &[0x1199]),
            ("Shadowheart, Dark Justiciar", &[0x119A]),
            ("Prompto Argentum", &[0x119B]),
            ("Galactus, Devourer of Worlds", &[0x119C]),
            ("Joven", &[0x119D]),
            ("Silvos, Rogue Elemental", &[0x119E]),
            ("Medusa, Inhuman Queen", &[0x119F]),
            ("Emrakul, the Exigent Doom", &[0x11A0]),
            ("Master Pakku", &[0x11A1]),
            ("Kurbis, Harvest Celebrant", &[0x11A2]),
            ("Cid, Freeflier Pilot", &[0x11A3]),
            ("Reno and Rude", &[0x11A4]),
            ("Surrak, the Hunt Caller", &[0x11A5]),
            ("Gilraen, Dúnedain Protector", &[0x11A6]),
            ("Rat King, Pale Piper", &[0x11A7]),
            ("Weatherlight", &[0x11A8]),
            ("Munda, Ambush Leader", &[0x11A9]),
            ("Ardoz, Cobbler of War", &[0x11AA]),
            ("Raksha Golden Cub", &[0x11AB]),
            ("God-Eternal Rhonas", &[0x11AC]),
            ("Moira, Urborg Haunt", &[0x11AD]),
            ("Skoa, Embermage", &[0x11AE]),
            ("Snow Villiers", &[0x11AF]),
            ("Latulla, Keldon Overseer", &[0x11B0]),
            ("Ayumi, the Last Visitor", &[0x11B1]),
            ("Kalitas, Bloodchief of Ghet", &[0x11B2]),
            ("Alicia Masters, Skilled Sculptor", &[0x11B3]),
            ("Commander Greven il-Vec", &[0x11B4]),
            ("Hancock, Ghoulish Mayor", &[0x11B5]),
            ("Yargle, Glutton of Urborg", &[0x11B6]),
            ("Professor Hulk", &[0x11B7]),
            ("Toph, the Blind Bandit", &[0x11B8]),
            ("Xiahou Dun, the One-Eyed", &[0x11B9]),
            ("Miara, Thorn of the Glade and Numa, Joraga Chieftain", &[0x11BA]),
            ("Ioreth of the Healing House", &[0x11BB]),
            ("Adéwalé, Breaker of Chains", &[0x11BC]),
            ("Akal Pakal, First Among Equals", &[0x11BD]),
            ("Dong Zhou, the Tyrant", &[0x11BE]),
            ("Auron, Venerated Guardian", &[0x11BF]),
            ("Myojin of Cryptic Dreams", &[0x11C0]),
            ("Vogar, Necropolis Tyrant", &[0x11C1]),
            ("Lyra, Archangel of Dawn", &[0x11C2]),
            ("Borborygmos", &[0x11C3]),
            ("Crovax, Ascendant Hero", &[0x11C4]),
            ("Red Ghost, Intangible Genius", &[0x11C5]),
            ("The Master, Gallifrey's End", &[0x11C6]),
            ("Nadier, Agent of the Duskenel and Numa, Joraga Chieftain", &[0x11C7]),
            ("Arni Metalbrow", &[0x11C8]),
            ("Jolene, Plundering Pugilist", &[0x11C9]),
            ("Jet, Rebel Leader", &[0x11CA]),
            ("Bell Borca, Spectral Sergeant", &[0x11CB]),
            ("Skanos Dragonheart and Dragon Cultist", &[0x11CC]),
            ("Uyo, Silent Prophet", &[0x11CD]),
            ("Orca, Siege Demon", &[0x11CE]),
            ("Sanwell, Avenger Ace", &[0x11CF]),
            ("Heiko Yamazaki, the General", &[0x11D0]),
            ("The Destined White Mage", &[0x11D1]),
            ("Zhao, Ruthless Admiral", &[0x11D2]),
            ("Rhys the Exiled", &[0x11D3]),
            ("Casey Jones, Vigilante", &[0x11D4]),
            ("Oyobi, Who Split the Heavens", &[0x11D5]),
            ("Vadmir, New Blood", &[0x11D6]),
            ("Ashling, the Extinguisher", &[0x11D7]),
            ("Sutina, Speaker of the Tajuru", &[0x11D8]),
            ("Misty Knight, Hero for Hire", &[0x11D9]),
            ("Kagemaro, First to Suffer", &[0x11DA]),
            ("Lu Bu, Master-at-Arms", &[0x11DB]),
            ("Éomer, Marshal of Rohan", &[0x11DC]),
            ("Alirios, Enraptured", &[0x11DD]),
            ("Professor Zei, Anthropologist", &[0x11DE]),
            ("Geth, Thane of Contracts", &[0x11DF]),
            ("Bumi, Eclectic Earthbender", &[0x11E0]),
            ("Shimatsu the Bloodcloaked", &[0x11E1]),
            ("Nev, the Practical Dean", &[0x11E2]),
            ("Lockjaw, Slobbering Teleporter", &[0x11E3]),
            ("Thriss, Nantuko Primus", &[0x11E4]),
            ("Saruman the White", &[0x11E5]),
            ("Crovax the Cursed", &[0x11E6]),
            ("Alharu, Solemn Ritualist and Slurrk, All-Ingesting", &[0x11E7]),
            ("Opal-Eye, Konda's Yojimbo", &[0x11E8]),
            ("Polukranos, World Eater", &[0x11E9]),
            ("Avacyn, Guardian Angel", &[0x11EA]),
            ("Ambrosia Whiteheart", &[0x11EB]),
            ("Flopsie, Bumi's Buddy", &[0x11EC]),
            ("Yosei, the Morning Star", &[0x11ED]),
            ("Sunastian Falconer", &[0x11EE]),
            ("Elanor Gardner", &[0x11EF]),
            ("Lady Zhurong, Warrior Queen", &[0x11F0]),
            ("Kid Loki", &[0x11F1]),
            ("Garland, Royal Kidnapper", &[0x11F2]),
            ("Hans Eriksson", &[0x11F3]),
            ("The Wandering Rescuer", &[0x11F4]),
            ("Denry Klin, Editor in Chief", &[0x11F5]),
            ("Ebondeath, Dracolich", &[0x11F6]),
            ("Molten Man, Inferno Incarnate", &[0x11F7]),
            ("Living Laser", &[0x11F8]),
            ("Stitcher Geralf", &[0x11F9]),
            ("Boromir, Gondor's Hope", &[0x11FA]),
            ("The Mouth of Sauron", &[0x11FB]),
            ("Baru, Fist of Krosa", &[0x11FC]),
            ("Nazar, the Velvet Fang", &[0x11FD]),
            ("Tsabo Tavoc", &[0x11FE]),
            ("Boromir, Warden of the Tower", &[0x11FF]),
            ("Kolvori, God of Kinship", &[0x1200]),
            ("Armix, Filigree Thrasher and Keskit, the Flesh Sculptor", &[0x1201]),
            ("Spirit of the Night", &[0x1202]),
            ("Volo, Itinerant Scholar and Popular Entertainer", &[0x1203]),
            ("Ertai, Wizard Adept", &[0x1204]),
            ("Kiku, Night's Flower", &[0x1205]),
            ("Hajar, Loyal Bodyguard", &[0x1206]),
            ("Jirina, Dauntless General", &[0x1207]),
            ("Gerrard Capashen", &[0x1208]),
            ("Overseer of Vault 76", &[0x1209]),
            ("Ka-Zar of the Savage Land", &[0x120A]),
            ("Ob Nixilis, the Ascended", &[0x120B]),
            ("Elder Owyn Lyons", &[0x120C]),
            ("Iron Man, Armored Avenger", &[0x120D]),
            ("Leatherhead, Iron Gator", &[0x120E]),
            ("Zahid, Djinn of the Lamp", &[0x120F]),
            ("Amber Gristle O'Maul and Agent of the Shadow Thieves", &[0x1210]),
            ("The Fifth Doctor and Donna Noble", &[0x1211]),
            ("Typhoid Mary, Fractured", &[0x1212]),
            ("The Sackville-Bagginses", &[0x1213]),
            ("Traxos, Academy Guardian", &[0x1214]),
            ("Paladin Elizabeth Taggerdy", &[0x1215]),
            ("Tolsimir Wolfblood", &[0x1216]),
            ("Sokka, Swordmaster", &[0x1217]),
            ("Harald, King of Skemfar", &[0x1218]),
            ("Kolaghan, the Storm's Fury", &[0x1219]),
            ("Avalanche of Sector 7", &[0x121A]),
            ("Hobgoblin, Mantled Marauder", &[0x121B]),
            ("Anthousa, Setessan Hero", &[0x121C]),
            ("Cao Cao, Lord of Wei", &[0x121D]),
            ("Old Flitterfang", &[0x121E]),
            ("Haru, Hidden Talent", &[0x121F]),
            ("Cloudhoof Kirin", &[0x1220]),
            ("Icingdeath, Frost Tyrant", &[0x1221]),
            ("Tetzimoc, Primal Death", &[0x1222]),
            ("The Lion-Turtle", &[0x1223]),
            ("Zuko, Exiled Prince", &[0x1224]),
            ("Strider, Ranger of the North", &[0x1225]),
            ("Purraj of Urborg", &[0x1226]),
            ("Agrus Kos, Wojek Veteran", &[0x1227]),
            ("Attuma, Atlantean Warlord", &[0x1228]),
            ("Leatherhead, Swamp Stalker", &[0x1229]),
            ("Ty Lee, Artful Acrobat", &[0x122A]),
            ("Casey Jones, Back Alley Brute", &[0x122B]),
            ("Edgar, Moonlit Sovereign", &[0x122C]),
            ("Aphemia, the Cacophony", &[0x122D]),
            ("Harold and Bob, First Numens", &[0x122E]),
            ("Cyan, Vengeful Samurai", &[0x122F]),
            ("Immortus, Master of Eternity", &[0x1230]),
            ("Kongming, \"Sleeping Dragon\"", &[0x1231]),
            ("Heidegger, Shinra Executive", &[0x1232]),
            ("Dragonlord Kolaghan", &[0x1233]),
            ("Syr Faren, the Hengehammer", &[0x1234]),
            ("Wydwen, the Biting Gale", &[0x1235]),
            ("Mister Fantastic, Reed Richards", &[0x1236]),
            ("Doc Samson, Super Psychiatrist", &[0x1237]),
            ("Savanti Romero, Time's Exile", &[0x1238]),
            ("Black Widow, Deadly Hunter", &[0x1239]),
            ("Szadek, Lord of Secrets", &[0x123A]),
            ("Lim-Dûl the Necromancer", &[0x123B]),
            ("Uvilda, Dean of Perfection", &[0x123C]),
            ("Blitzwing, Cruel Tormentor", &[0x123D]),
            ("Casey Jones, Asphalt Hooligan", &[0x123E]),
            ("April O'Neil, Human Element", &[0x123F]),
            ("Mizzix, Replica Rider", &[0x1240]),
            ("Ran and Shaw", &[0x1241]),
            ("Osgood, Operation Double", &[0x1242]),
            ("Momo, Playful Pet", &[0x1243]),
            ("Tomik, Distinguished Advokist", &[0x1244]),
            ("Iron Man, Tony Stark", &[0x1245]),
            ("Thor, Guardian of Midgard", &[0x1246]),
            ("Uncle Iroh", &[0x1247]),
            ("Karvanista, Loyal Lupari", &[0x1248]),
            ("Jeska, Warrior Adept", &[0x1249]),
            ("Tigra, Feline Fury", &[0x124A]),
            ("Denethor, Ruling Steward", &[0x124B]),
            ("Lulu, Loyal Hollyphant and Cultist of the Absolute", &[0x124C]),
            ("Astrid Peth", &[0x124D]),
            ("Lulu, Loyal Hollyphant and Guild Artisan", &[0x124E]),
            ("Starke of Rath", &[0x124F]),
            ("Skyfire Kirin", &[0x1250]),
            ("Nyla, Shirshu Sleuth", &[0x1251]),
            ("Ian the Reckless", &[0x1252]),
            ("Doctor Strange, Surgeon", &[0x1253]),
            ("Wiccan, Rising Magician", &[0x1254]),
            ("Devil Dinosaur", &[0x1255]),
            ("Vision, Synthezoid Avenger", &[0x1256]),
            ("Melira, the Living Cure", &[0x1257]),
            ("Barrin, Master Wizard", &[0x1258]),
            ("Lobelia, Defender of Bag End", &[0x1259]),
            ("Mishra, Excavation Prodigy", &[0x125A]),
            ("Rhuk, Hexgold Nabber", &[0x125B]),
            ("Koth of the Homestead", &[0x125C]),
            ("Elena, Turk Recruit", &[0x125D]),
            ("Barret Wallace", &[0x125E]),
            ("Infernal Kirin", &[0x125F]),
            ("Kodama of the Center Tree", &[0x1260]),
            ("Jason Bright, Glowing Prophet", &[0x1261]),
            ("Kodama of the South Tree", &[0x1262]),
            ("Kyoki, Sanity's Eclipse", &[0x1263]),
            ("Silver Surfer, Cosmic Voyager", &[0x1264]),
            ("MJ, Rising Star", &[0x1265]),
            ("Headliner Scarlett", &[0x1266]),
            ("Ruric Thar, Biomagus", &[0x1267]),
            ("Rinoa, Angel Wing", &[0x1268]),
            ("Raphael, Ninja Destroyer", &[0x1269]),
            ("Melira, Sylvok Outcast", &[0x126A]),
            ("Rona, Disciple of Gix", &[0x126B]),
            ("Seifer, Balamb Rival", &[0x126C]),
            ("Halfdane", &[0x126D]),
            ("Spider-Man, New Champion", &[0x126E]),
            ("Lady Loki, Agent of Chaos", &[0x126F]),
            ("Kentaro, the Smiling Cat", &[0x1270]),
            ("Jadzi, Steward of Fate", &[0x1271]),
            ("Visara the Dreadful", &[0x1272]),
            ("Ellie, Brick Master and Ellie, Vengeful Hunter", &[0x1273]),
            ("Bilbo, Fellow Conspirator", &[0x1274]),
            ("The Lunar Whale", &[0x1275]),
            ("Valeria Richards, Precocious", &[0x1276]),
            ("Boris Devilboon", &[0x1277]),
            ("Autumn Willow", &[0x1278]),
            ("Eron the Relentless", &[0x1279]),
            ("Myojin of Roaring Blades", &[0x127A]),
            ("Saradoc, Master of Buckland", &[0x127B]),
            ("Rohgahh of Kher Keep", &[0x127C]),
            ("Soramaro, First to Dream", &[0x127D]),
            ("Squee, Dubious Monarch", &[0x127E]),
            ("Éowyn, Lady of Rohan", &[0x127F]),
            ("Orysa, Tide Choreographer", &[0x1280]),
            ("Pia and Kiran Nalaar", &[0x1281]),
            ("Iname, Life Aspect", &[0x1282]),
            ("Lobelia Sackville-Baggins", &[0x1283]),
            ("April, Reporter of the Weird", &[0x1284]),
            ("Akuta, Born of Ash", &[0x1285]),
            ("Fang, Fearless l'Cie", &[0x1286]),
            ("Tahngarth, Talruum Hero", &[0x1287]),
            ("Myojin of Life's Web", &[0x1288]),
            ("Ennis, Debate Moderator", &[0x1289]),
            ("Livonya Silone", &[0x128A]),
            ("Jo Grant", &[0x128B]),
            ("Lena, Selfless Champion", &[0x128C]),
            ("Legolas Greenleaf", &[0x128D]),
            ("Thancred Waters", &[0x128E]),
            ("Baxter, Fly in the Ointment", &[0x128F]),
            ("Linvala, the Preserver", &[0x1290]),
            ("Gaius van Baelsar", &[0x1291]),
            ("Quicksilver, Speedster", &[0x1292]),
            ("Paladin Danse, Steel Maverick", &[0x1293]),
            ("Princess Lucrezia", &[0x1294]),
            ("Torsten Von Ursus", &[0x1295]),
            ("Duchess, Wayward Tavernkeep", &[0x1296]),
            ("Black Panther, Most Dangerous", &[0x1297]),
            ("Puppet Master, String Puller", &[0x1298]),
            ("Lieutenant Kirtar", &[0x1299]),
            ("Hikari, Twilight Guardian", &[0x129A]),
            ("Lord Magnus", &[0x129B]),
            ("Gatta and Luzzu", &[0x129C]),
            ("Heart of Kiran", &[0x129D]),
            ("Fang, Roku's Companion", &[0x129E]),
            ("Zuri, Warrior of Wakanda", &[0x129F]),
            ("Tomik, Izzet Sparkmage", &[0x12A0]),
            ("Batroc the Leaper", &[0x12A1]),
            ("Traxos, Scourge Eternal", &[0x12A2]),
            ("Gosta Dirk", &[0x12A3]),
            ("Iron Lad, Diverging Destiny", &[0x12A4]),
            ("Viv Vision, Teen Synthezoid", &[0x12A5]),
            ("Loki Laufeyson", &[0x12A6]),
            ("Esior, Wardwing Familiar and Sengir, the Dark Baron", &[0x12A7]),
            ("Rhys, the Evermore", &[0x12A8]),
            ("Kingpin, Wilson Fisk", &[0x12A9]),
            ("Sosuke, Son of Seshiro", &[0x12AA]),
            ("Vraska, the Cutting Glare", &[0x12AB]),
            ("Beregond of the Guard", &[0x12AC]),
            ("Pianna, Nomad Captain", &[0x12AD]),
            ("Zamriel, Seraph of Steel", &[0x12AE]),
            ("Samwise the Stouthearted", &[0x12AF]),
            ("Tuktuk the Explorer", &[0x12B0]),
            ("Reed Richards, Smartest Man", &[0x12B1]),
            ("Rescue Girl, First Responder", &[0x12B2]),
            ("Kiora of Fire and Ashes", &[0x12B3]),
            ("Arni, Humble Scribe", &[0x12B4]),
            ("Hazduhr the Abbot", &[0x12B5]),
            ("Syr Armont, the Redeemer", &[0x12B6]),
            ("Killmonger, Ruthless Usurper", &[0x12B7]),
            ("Marwyn, the Preserver", &[0x12B8]),
            ("Myojin of Infinite Rage", &[0x12B9]),
            ("White Widow, Yelena Belova", &[0x12BA]),
            ("Kang the Conqueror", &[0x12BB]),
            ("Jiang Yanggu, Never Alone", &[0x12BC]),
            ("Big Bertha", &[0x12BD]),
            ("Tempestra, Dame of Games", &[0x12BE]),
            ("Kasimir the Lone Wolf", &[0x12BF]),
            ("Nagao, Bound by Honor", &[0x12C0]),
            ("Joel, Resolute Survivor", &[0x12C1]),
            ("Hunding Gjornersen", &[0x12C2]),
            ("Zuo Ci, the Mocking Sage", &[0x12C3]),
            ("Ma Chao, Western Warrior", &[0x12C4]),
            ("Commander Sofia Daguerre", &[0x12C5]),
            ("Ishi-Ishi, Akki Crackshot", &[0x12C6]),
            ("Gandalf, Wandering Wizard", &[0x12C7]),
            ("The Eighth Doctor and Jamie McCrimmon", &[0x12C8]),
            ("The Fabulous Frog-Man", &[0x12C9]),
            ("Gallia, the Merrymaker", &[0x12CA]),
            ("The Unspeakable", &[0x12CB]),
            ("M'Baku, Jabari Chieftain", &[0x12CC]),
            ("Jedit Ojanen", &[0x12CD]),
            ("Desdemona, Freedom's Edge", &[0x12CE]),
            ("Halsin, Emerald Archdruid and Clan Crafter", &[0x12CF]),
            ("Dragon Man, Reformed Robot", &[0x12D0]),
            ("General Leo Cristophe", &[0x12D1]),
            ("Tarox Bladewing", &[0x12D2]),
            ("Jiang Yanggu, Alone", &[0x12D3]),
            ("Impossible Man", &[0x12D4]),
            ("Palladia-Mors", &[0x12D5]),
            ("Super-Adaptoid", &[0x12D6]),
            ("Stangg", &[0x12D7]),
            ("Patron of the Akki", &[0x12D8]),
            ("Living Brain, Mechanical Marvel", &[0x12D9]),
            ("Daughter of Autumn", &[0x12DA]),
            ("Kari Zev, Skyship Raider", &[0x12DB]),
            ("Ryusei, the Falling Star", &[0x12DC]),
            ("Mai, Jaded Edge", &[0x12DD]),
            ("Iron Lad, Young Avenger", &[0x12DE]),
            ("Mona Lisa, Ever Adaptable", &[0x12DF]),
            ("Spider-UK", &[0x12E0]),
            ("Yukora, the Prisoner", &[0x12E1]),
            ("Jugan, the Rising Star", &[0x12E2]),
            ("Appa, Loyal Sky Bison", &[0x12E3]),
            ("Rorix Bladewing", &[0x12E4]),
            ("Veldrane of Sengir", &[0x12E5]),
            ("Shocker, Unshakable", &[0x12E6]),
            ("Lita, Little Orphan Amphibian", &[0x12E7]),
            ("Ray Fillet, Wave Warrior", &[0x12E8]),
            ("Sophina, Spearsage Deserter", &[0x12E9]),
            ("Ur-Drago", &[0x12EA]),
            ("Agent Bishop, Man in Black", &[0x12EB]),
            ("Myojin of Grim Betrayal", &[0x12EC]),
            ("The First Doctor and Graham O'Brien", &[0x12ED]),
            ("G'raha Tia", &[0x12EE]),
            ("The First Doctor and Amy Pond", &[0x12EF]),
            ("Grandmother Sengir", &[0x12F0]),
            ("Bumi, King of Three Trials", &[0x12F1]),
            ("Vision, Spectral Synthezoid", &[0x12F2]),
            ("Viconia, Drow Apostate", &[0x12F3]),
            ("Jessica Jones, Private Eye", &[0x12F4]),
            ("Meriadoc Brandybuck", &[0x12F5]),
            ("Renet, Temporal Apprentice", &[0x12F6]),
            ("Jiwari, the Earth Aflame", &[0x12F7]),
            ("Ultron, Machine Overlord", &[0x12F8]),
            ("Appa, the Vigilant", &[0x12F9]),
            ("Winter, Team Player", &[0x12FA]),
            ("Hakoda, Selfless Commander", &[0x12FB]),
            ("Layla Hassan", &[0x12FC]),
            ("The Ninth Doctor", &[0x12FD]),
            ("Bilbo, Unexpected Adventurer", &[0x12FE]),
            ("Tor Wauki", &[0x12FF]),
            ("Arachne, Psionic Weaver", &[0x1300]),
            ("Captain Mar-Vell, Space-Born", &[0x1301]),
            ("Kíli the Resourceful", &[0x1302]),
            ("Monstrosity of the Lake", &[0x1303]),
            ("K-9, Mark I", &[0x1304]),
            ("Augusta, Order Returned", &[0x1305]),
            ("Dáin, Lord of the Iron Hills", &[0x1306]),
            ("Go-Shintai of Shared Purpose", &[0x1307]),
            ("Go-Shintai of Ancient Wars", &[0x1308]),
            ("Go-Shintai of Boundless Vigor", &[0x1309]),
            ("Karn, Argent Defender", &[0x130A]),
            ("Sigrid, God-Favored", &[0x130B]),
            ("The Fifteenth Doctor and Tegan Jovanka", &[0x130C]),
            ("Firebird, Blazing Ranger", &[0x130D]),
            ("Momo, Rambunctious Rascal", &[0x130E]),
            ("Photon, Mighty Marvel", &[0x130F]),
            ("Tokka & Rahzar, Unsupervised", &[0x1310]),
            ("The Fifteenth Doctor and Peri Brown", &[0x1311]),
            ("Valor's Flagship", &[0x1312]),
            ("Spider-Byte, Web Warden", &[0x1313]),
            ("Thalia, the Survivor", &[0x1314]),
            ("Ellyn Harbreeze, Busybody and Tavern Brawler", &[0x1315]),
            ("Ori, Plate Stacker", &[0x1316]),
            ("Green Goblin, Back for More", &[0x1317]),
            ("T'Chaka, Venerable King", &[0x1318]),
            ("W'Kabi, Shield of the Nation", &[0x1319]),
            ("The Frightful Four", &[0x131A]),
            ("Queen Mother Ramonda", &[0x131B]),
            ("Hapatra, the Desert Frost", &[0x131C]),
            ("Helmut Zemo, Mastermind", &[0x131D]),
            ("Nardole, Resourceful Cyborg", &[0x131E]),
            ("Prava of the Steel Legion", &[0x131F]),
            ("Landroval, Horizon Witness", &[0x1320]),
            ("Flash Thompson, Spider-Fan", &[0x1321]),
            ("Myojin of Night's Reach", &[0x1322]),
            ("Ruric Thar, Magecrusher", &[0x1323]),
            ("Appa, Aang's Companion", &[0x1324]),
            ("Rashka the Slayer", &[0x1325]),
            ("Zhang Liao, Hero of Hefei", &[0x1326]),
            ("Black Tom Cassidy", &[0x1327]),
            ("Katara, Heroic Healer", &[0x1328]),
            ("Hammerhead, Maggia Boss", &[0x1329]),
            ("Leela, Sevateem Warrior", &[0x132A]),
            ("Winter Soldier, Bucky Barnes", &[0x132B]),
            ("Gandalf, Spark Starter", &[0x132C]),
            ("Nyssa of Traken", &[0x132D]),
            ("Peri Brown", &[0x132E]),
            ("Ellyn Harbreeze, Busybody and Shameless Charlatan", &[0x132F]),
            ("Jeong Jeong, the Deserter", &[0x1330]),
            ("Danitha, Spear of Agony", &[0x1331]),
            ("Hivis of the Scale", &[0x1332]),
            ("War Machine, Avenging Arsenal", &[0x1333]),
            ("Sun Ce, Young Conquerer", &[0x1334]),
            ("Shuri, Vibranium Technologist", &[0x1335]),
            ("Titania, Proud Pummeler", &[0x1336]),
            ("Hulkling, Young Avenger", &[0x1337]),
            ("Night Nurse, Healer of Heroes", &[0x1338]),
            ("Yargle, Goliath of Otaria", &[0x1339]),
            ("General Thunderbolt Ross", &[0x133A]),
            ("Okoye, Dora Milaje Leader", &[0x133B]),
            ("Will Kenrith", &[0x133C]),
            ("Lady Spider, Maybelle Reilly", &[0x133D]),
            ("Pia, Determined Rebuilder", &[0x133E]),
            ("Chase Stein, Runaway", &[0x133F]),
            ("Franklin Richards, Ascendant", &[0x1340]),
            ("Interceptor, Shadow's Hound", &[0x1341]),
            ("Witch-king, Bringer of Ruin", &[0x1342]),
            ("Stick, Fearless Mentor", &[0x1343]),
            ("Go-Shintai of Hidden Cruelty", &[0x1344]),
            ("Huang Zhong, Shu General", &[0x1345]),
            ("Splinter, Aging Champion", &[0x1346]),
            ("Iron Man, Modern Marvel", &[0x1347]),
            ("Damocles Base, Sword of Kang", &[0x1348]),
            ("Namor, Scourge of the Seas", &[0x1349]),
            ("Hellcat, Undying Vigilante", &[0x134A]),
            ("Photon, Lady of Light", &[0x134B]),
            ("Jennika, Bad Apple Big Sister", &[0x134C]),
            ("Pipsqueak, Rebel Strongarm", &[0x134D]),
            ("Denethor, Stone Seer", &[0x134E]),
            ("Myojin of Seeing Winds", &[0x134F]),
            ("Kodama of the North Tree", &[0x1350]),
            ("The Duke, Rebel Sentry", &[0x1351]),
            ("Wiccan, Young Avenger", &[0x1352]),
            ("Donnie & April, Adorkable Duo", &[0x1353]),
            ("Nakia, Wakandan Operative", &[0x1354]),
            ("Ray Fillet, Man Ray", &[0x1355]),
            ("The Eleventh Doctor and Bill Potts", &[0x1356]),
            ("She-Hulk, Jennifer Walters", &[0x1357]),
            ("Tri-Sentinel, Act of Vengeance", &[0x1358]),
            ("Brinelin, the Moon Kraken and Francisco, Fowl Marauder", &[0x1359]),
            ("Red Guardian, Super-Soldier", &[0x135A]),
            ("Victor Mancha, Runaway", &[0x135B]),
            ("Yoshimaru, Scrappy Stray", &[0x135C]),
            ("The Eleventh Doctor and Adric, Mathematical Genius", &[0x135D]),
            ("Bebop, Skull & Crossbones", &[0x135E]),
            ("Jocasta, Automaton Avenger", &[0x135F]),
            ("Teyo, Lightshield Expert", &[0x1360]),
            ("White Tiger, Ava Ayala", &[0x1361]),
            ("Ant-Man, Scott Lang", &[0x1362]),
            ("Fixer, Techno Terror", &[0x1363]),
            ("Goliath, Mass Manipulator", &[0x1364]),
            ("White Widow, Free Agent", &[0x1365]),
            ("Rescue, Pepper Potts", &[0x1366]),
            ("Jack of Hearts, Volatile Hero", &[0x1367]),
            ("Namora, the Sea Queen", &[0x1368]),
            ("Spider-Slayer, Hatred Honed", &[0x1369]),
            ("Moku, Meandering Drummer", &[0x136A]),
            ("Pang Tong, \"Young Phoenix\"", &[0x136B]),
            ("Barbara Wright", &[0x136C]),
            ("Iron Fist, Hero for Hire", &[0x136D]),
            ("Bofur, Reliable Guardian", &[0x136E]),
            ("The Wondrous Wasp", &[0x136F]),
            ("Victor Timely, Wily Tycoon", &[0x1370]),
            ("Oriss, Samite Guardian", &[0x1371]),
            ("Doctor Jane Foster", &[0x1372]),
            ("Darwin, Adaptive Mutant", &[0x1373]),
            ("Hercules, Prince of Power", &[0x1374]),
            ("Everett K. Ross, Hapless Attaché", &[0x1375]),
            ("Hawkeye, Clint Barton", &[0x1376]),
            ("Zhao Zilong, Tiger General", &[0x1377]),
            ("Glóin the Mighty", &[0x1378]),
            ("Hulk, Always Angry", &[0x1379]),
            ("Éomer of the Riddermark", &[0x137A]),
            ("Mockingbird, Ace Agent", &[0x137B]),
            ("Zhao, the Seething Flame", &[0x137C]),
            ("Lu Su, Wu Advisor", &[0x137D]),
            ("Mister Hyde, Monster Within", &[0x137E]),
            ("Giant-Man, Gargantuan Genius", &[0x137F]),
            ("Xun Yu, Wei Advisor", &[0x1380]),
            ("Amazing Spider-Girl", &[0x1381]),
            ("Tetsuko Umezawa, Pursuer", &[0x1382]),
            ("Klaw, Master of Sound", &[0x1383]),
            ("Siani, Eye of the Storm", &[0x1384]),
            ("Black Widow, Super Spy", &[0x1385]),
            ("Arcades Sabboth", &[0x1386]),
            ("Namor the Sub-Mariner", &[0x1387]),
            ("Hidetsugu and Kairi", &[0x1388]),
            ("Suki, Kyoshi Warrior", &[0x1389]),
            ("Estinien Varlineau", &[0x138A]),
            ("Kiki-Jiki, Mirror Breaker", &[0x138B]),
            ("Gogo, Mysterious Mime", &[0x138C]),
            ("Sauron, Dino Devotee", &[0x138D]),
            ("The Lord of the Eagles", &[0x138E]),
            ("Nico Minoru, Runaway", &[0x138F]),
            ("Spider-Man, Peter Parker", &[0x1390]),
            ("The Dalek Emperor", &[0x1391]),
            ("Krang, Master Mind", &[0x1392]),
            ("Théoden, King of Rohan", &[0x1393]),
            ("Aunt May", &[0x1394]),
            ("Éomer, King of Rohan", &[0x1395]),
            ("Gwaihir the Windlord", &[0x1396]),
            ("June, Bounty Hunter", &[0x1397]),
            ("Tersa Lightshatter", &[0x1398]),
            ("Norika Yamazaki, the Poet", &[0x1399]),
            ("Palladia-Mors, the Ruiner", &[0x139A]),
            ("Fumulus, the Infestation", &[0x139B]),
            ("Massacre Girl", &[0x139C]),
            ("Scarlet Witch, Chaotic Avenger", &[0x139D]),
            ("Asmira, Holy Avenger", &[0x139E]),
            ("Cleon, Merry Champion", &[0x139F]),
            ("Seifer Almasy", &[0x13A0]),
            ("Mutagen Man, Living Ooze", &[0x13A1]),
            ("Anafenza, Kin-Tree Spirit", &[0x13A2]),
            ("Gandalf, Shadow's Foe", &[0x13A3]),
            ("Targ Nar, Demon-Fang Gnoll", &[0x13A4]),
            ("Gimli of the Glittering Caves", &[0x13A5]),
            ("The Vision and Scarlet Witch", &[0x13A6]),
            ("Davvol, Evincar of Rath", &[0x13A7]),
            ("Gargantos, the Endbringer", &[0x13A8]),
            ("Shauku, Endbringer", &[0x13A9]),
            ("Sally Pride, Lioness Leader", &[0x13AA]),
            ("Radiant, Serra Archangel and Rebbec, Architect of Ascension", &[0x13AB]),
            ("The Immortal Weapons", &[0x13AC]),
            ("Eligeth, Crossroads Augur and Rebbec, Architect of Ascension", &[0x13AD]),
            ("Livio, Oathsworn Sentinel and Rebbec, Architect of Ascension", &[0x13AE]),
            ("The Blue Spirit", &[0x13AF]),
            ("Hydro-Man, Fluid Felon", &[0x13B0]),
            ("Blue Marvel, Adam Brashear", &[0x13B1]),
            ("Renata, Called to the Hunt", &[0x13B2]),
            ("Nylea, God of the Hunt", &[0x13B3]),
            ("Shisato, Whispering Hunter", &[0x13B4]),
            ("Kei Takahashi", &[0x13B5]),
            ("Machine Man, Model X-51", &[0x13B6]),
            ("Evie Frye", &[0x13B7]),
            ("Xira, the Golden Sting", &[0x13B8]),
            ("Xira Arien", &[0x13B9]),
            ("Kalain, Reclusive Painter", &[0x13BA]),
            ("Mastermind Plum", &[0x13BB]),
            ("The Last Ride", &[0x13BC]),
            ("Morinfen", &[0x13BD]),
            ("Mikey & Mona, Mutant Sitters", &[0x13BE]),
            ("Shu Yun, the Silent Tempest", &[0x13BF]),
            ("Tokka & Rahzar, Terrible Twos", &[0x13C0]),
            ("Taeko, the Patient Avalanche", &[0x13C1]),
            ("Vikya, Scorching Stalwart", &[0x13C2]),
            ("The Tarrasque", &[0x13C3]),
            ("Gerrard, Weatherlight Hero", &[0x13C4]),
            ("Risona, Asari Commander", &[0x13C5]),
            ("Taniwha", &[0x13C6]),
            ("Weatherlight Compleated", &[0x13C7]),
            ("Najal, the Storm Runner", &[0x13C8]),
            ("Moon Girl and Devil Dinosaur", &[0x13C9]),
            ("Katilda, Dawnhart Martyr", &[0x13CA]),
            ("Aron, Benalia's Ruin", &[0x13CB]),
            ("Basandra, Battle Seraph", &[0x13CC]),
            ("Kitsune, Dragon's Daughter", &[0x13CD]),
            ("Wilfred Mott", &[0x13CE]),
            ("Hua Tuo, Honored Physician", &[0x13CF]),
            ("Thomil, the Destroyer", &[0x13D0]),
            ("Balefang the Unslayable", &[0x13D1]),
            ("Chief Magistrate of Mercadia", &[0x13D2]),
            ("Meatsqueak, Hoard Lord", &[0x13D3]),
            ("Bosco, Just a Bear", &[0x13D4]),
            ("Vulture, Feathered Fiend", &[0x13D5]),
            ("Captain Marvel, Shooting Star", &[0x13D6]),
            ("Senu, Keen-Eyed Protector", &[0x13D7]),
            ("Kazuul, Tyrant of the Cliffs", &[0x13D8]),
            ("Selenia, the Cursed Heart", &[0x13D9]),
            ("Rose Noble", &[0x13DA]),
            ("Dromoka, the Eternal", &[0x13DB]),
            ("Ormos, Archive Keeper", &[0x13DC]),
            ("Baird, Steward of Argive", &[0x13DD]),
            ("Vhal, Candlekeep Researcher", &[0x13DE]),
            ("Vhal, Candlekeep Researcher and Master Chef", &[0x13DF]),
            ("Nephilim Epochal", &[0x13E0]),
            ("The Meep", &[0x13E1]),
            ("Zagorka, Mother of Sanctum", &[0x13E2]),
            ("Mai, Scornful Striker", &[0x13E3]),
            ("Don & Leo, Problem Solvers", &[0x13E4]),
            ("Ultimate Green Goblin", &[0x13E5]),
            ("Speedball, New Warrior", &[0x13E6]),
            ("Kuroki, Thief of Talents", &[0x13E7]),
            ("Slobad, Iron Goblin", &[0x13E8]),
            ("Neva, Stalked by Nightmares", &[0x13E9]),
            ("Loki, God of Mischief", &[0x13EA]),
            ("Azula, Ruthless Firebender", &[0x13EB]),
            ("Flitwing, Lyev Detective", &[0x13EC]),
            ("Venser, Visionary Traveler", &[0x13ED]),
            ("Tuknir Deathlock", &[0x13EE]),
            ("Samut, Hazoret's Champion", &[0x13EF]),
            ("Razia, Boros Archangel", &[0x13F0]),
            ("Ayesha Tanaka, Armorer", &[0x13F1]),
            ("Tetsuo Umezawa", &[0x13F2]),
            ("Auntie Blyte, Bad Influence", &[0x13F3]),
            ("Saheeli, Jewel of Avishkar", &[0x13F4]),
            ("Dr. Beverly Crusher", &[0x13F5]),
            ("The Cabbage Merchant", &[0x13F6]),
            ("Varchild, Betrayer of Kjeldor", &[0x13F7]),
            ("The Weaver King", &[0x13F8]),
            ("Rikala, Homarid King", &[0x13F9]),
            ("Nivea, Beloved Battlemage", &[0x13FA]),
            ("Sifa Grent", &[0x13FB]),
            ("Gustha Ebbasdotter", &[0x13FC]),
            ("Dyfed, the Guiding Hand", &[0x13FD]),
            ("Kuro, Pitlord", &[0x13FE]),
            ("Urdnan, Dromoka Warrior", &[0x13FF]),
            ("Loran, Disciple of History", &[0x1400]),
            ("Boss Uramon, Shadow's Reach", &[0x1401]),
            ("Joven and Chandler", &[0x1402]),
            ("Autumn Willow, Harmony", &[0x1403]),
            ("Greensleeves", &[0x1404]),
            ("Captain James T. Kirk", &[0x1405]),
            ("Raiyuu, Storm's Edge", &[0x1406]),
            ("The Scarlet Witch", &[0x1407]),
            ("Thor, God of Thunder", &[0x1408]),
            ("Gollum, Scheming Guide", &[0x1409]),
            ("Shizuko, Caller of Autumn", &[0x140A]),
            ("The Thanos-Copter", &[0x140B]),
            ("Captain Lannery Storm", &[0x140C]),
            ("Gollum, Patient Plotter", &[0x140D]),
            ("Gallowbraid", &[0x140E]),
            ("Riven Turnbull", &[0x140F]),
            ("Myojin of Cleansing Fire", &[0x1410]),
            ("Captain Marvel, Earth's Protector", &[0x1411]),
            ("Rocksteady, Mutant Marauder", &[0x1412]),
            ("Hulk, Bruce Banner", &[0x1413]),
            ("Nighthawk, Dark Defender", &[0x1414]),
            ("Krydle of Baldur's Gate", &[0x1415]),
            ("Zareth San, the Trickster", &[0x1416]),
            ("Koth, the Geomancer", &[0x1417]),
            ("Marwyn, the Clearcutter", &[0x1418]),
            ("Hawkeye, Avenging Archer", &[0x1419]),
            ("Hawkeye, Master Marksman", &[0x141A]),
            ("The Prydwen, Steel Flagship", &[0x141B]),
            ("Losheel, Clockwork Scholar", &[0x141C]),
            ("Lita, Mechanical Engineer", &[0x141D]),
            ("Phage the Untouchable", &[0x141E]),
            ("Baron Helmut Zemo", &[0x141F]),
            ("The Master of Lake-town", &[0x1420]),
            ("M.O.D.O.K.", &[0x1421]),
            ("Ms. Marvel, Kamala Khan", &[0x1422]),
            ("Medomai the Ageless", &[0x1423]),
            ("Songbird, Sonic Screamer", &[0x1424]),
            ("The Falcon, Airship Restored", &[0x1425]),
            ("Lizard, Connors's Curse", &[0x1426]),
            ("Spider-Man, Brooklyn Visionary", &[0x1427]),
            ("Armaggon, Future Shark", &[0x1428]),
            ("Aang, the Last Airbender", &[0x1429]),
            ("Reptil, Dinomorpher", &[0x142A]),
            ("Balthier and Fran", &[0x142B]),
            ("Blaster, Combat DJ", &[0x142C]),
            ("Garnet, Princess of Alexandria", &[0x142D]),
            ("Ashnod, Flesh Mechanist", &[0x142E]),
            ("Stangg, Echo Warrior", &[0x142F]),
            ("Hansk, Slayer Zealot", &[0x1430]),
            ("Silk, Web Weaver", &[0x1431]),
            ("Donatello, Mutant Mechanic", &[0x1432]),
            ("Monica Rambeau", &[0x1433]),
            ("Donatello, Gadget Master", &[0x1434]),
            ("Sundial, Dawn Tyrant", &[0x1435]),
            ("Captain Marvel, Apex Avenger", &[0x1436]),
            ("Lord of Tresserhorn", &[0x1437]),
            ("Tahngarth, First Mate", &[0x1438]),
            ("Callaphe, Beloved of the Sea", &[0x1439]),
            ("Ghalta the Immovable", &[0x143A]),
            ("Kaheera, the Orphanguard", &[0x143B]),
            ("Gorex, the Tombshell", &[0x143C]),
            ("Stonebrow, Krosan Hero", &[0x143D]),
            ("Old Man Willow", &[0x143E]),
            ("Daghatar the Adamant", &[0x143F]),
            ("Verix Bladewing", &[0x1440]),
            ("Firesong and Sunspeaker", &[0x1441]),
            ("Rem Karolus, Stalwart Slayer", &[0x1442]),
            ("Koh, the Face Stealer", &[0x1443]),
            ("Iname as One", &[0x1444]),
            ("Thor Odinson", &[0x1445]),
            ("Exava, Rakdos Blood Witch", &[0x1446]),
            ("The Kingpin of Crime", &[0x1447]),
            ("Liliana the Repentant", &[0x1448]),
            ("Red Hulk", &[0x1449]),
            ("Mannichi, the Fevered Dream", &[0x144A]),
            ("Naomi, Pillar of Order", &[0x144B]),
            ("Basri, Tomorrow's Champion", &[0x144C]),
            ("Aang, A Lot to Learn", &[0x144D]),
            ("Zuko, Avatar Hunter", &[0x144E]),
            ("Morbius the Living Vampire", &[0x144F]),
            ("Gandalf, White Rider", &[0x1450]),
            ("Bayek of Siwa", &[0x1451]),
            ("Go-Shintai of Lost Wisdom", &[0x1452]),
            ("Aya of Alexandria", &[0x1453]),
            ("Sokka, Lateral Strategist", &[0x1454]),
            ("Thanos, Death's Consort", &[0x1455]),
            ("Lord Jyscal Guado", &[0x1456]),
            ("Mockingbird, Bobbi Morse", &[0x1457]),
            ("Jacob Frye", &[0x1458]),
            ("Dack Fayden, Helping Hand", &[0x1459]),
            ("Katsumasa, the Animator", &[0x145A]),
            ("Titanbones, Towering Heart", &[0x145B]),
            ("Mistform Ultimus", &[0x145C]),
            ("Leonardo, Cutting Edge", &[0x145D]),
            ("Katara, Seeking Revenge", &[0x145E]),
            ("Edgar, Ancient Bloodlord", &[0x145F]),
            ("Moonstone, Harsh Mistress", &[0x1460]),
            ("Stature, Size Shifter", &[0x1461]),
            ("Zhang Fei, Fierce Warrior", &[0x1462]),
            ("Wort, the Raidmother", &[0x1463]),
            ("Sigurd, Jarl of Ravensthorpe", &[0x1464]),
            ("Thada Adel, Acquisitor", &[0x1465]),
            ("Tromell, Seymour's Butler", &[0x1466]),
            ("Masako the Humorless", &[0x1467]),
            ("Goldberry, River-Daughter", &[0x1468]),
            ("Spider-Ham, Peter Porker", &[0x1469]),
            ("Egon, God of Death", &[0x146A]),
            ("Kumano, Master Yamabushi", &[0x146B]),
            ("Spider-Girl, Legacy Hero", &[0x146C]),
            ("Azor, the Lawbringer", &[0x146D]),
            ("Adamaro, First to Desire", &[0x146E]),
            ("Gimli, Mournful Avenger", &[0x146F]),
            ("Tam, Observant Sequencer", &[0x1470]),
            ("Mikey & Leo, Chaos & Order", &[0x1471]),
            ("The Fire Nation Drill", &[0x1472]),
            ("Yoshimaru, Beloved Companion", &[0x1473]),
            ("Iron Man, Futurist Paragon", &[0x1474]),
            ("Slinza, the Spiked Stampede", &[0x1475]),
            ("Zagras, Thief of Heartbeats", &[0x1476]),
            ("Feroz, Ulgrotha's Warden", &[0x1477]),
            ("Captain Ripley Vance", &[0x1478]),
            ("Prince Imrahil the Fair", &[0x1479]),
            ("The Spot, Living Portal", &[0x147A]),
            ("Azula, On the Hunt", &[0x147B]),
            ("Suki, Courageous Rescuer", &[0x147C]),
            ("Jarvis, Earth's Mightiest Butler", &[0x147D]),
            ("Agatha of the Vile Cauldron", &[0x147E]),
            ("Raff, Weatherlight Stalwart", &[0x147F]),
            ("Madame Null, Power Broker", &[0x1480]),
            ("Loki, God of Lies", &[0x1481]),
            ("Urza, Powerstone Prodigy", &[0x1482]),
            ("Astonishing Spider-Man", &[0x1483]),
            ("Jolrael, Mwonvuli Recluse", &[0x1484]),
            ("Bebop & Rocksteady", &[0x1485]),
            ("The Destined Black Mage", &[0x1486]),
            ("Sachi, Daughter of Seshiro", &[0x1487]),
            ("Tura Kennerüd, Skyknight", &[0x1488]),
            ("Iron Fist, Living Weapon", &[0x1489]),
            ("Adrestia", &[0x148A]),
            ("Bushmaster, Coiled Henchman", &[0x148B]),
            ("Tippy-Toe, Terrific Partner", &[0x148C]),
            ("Yomiji, Who Bars the Way", &[0x148D]),
            ("The Astonishing Ant-Man", &[0x148E]),
            ("The Fantastic Four", &[0x148F]),
            ("Geist of Saint Traft", &[0x1490]),
            ("Erestor of the Council", &[0x1491]),
            ("Zetalpa, Primal Dawn", &[0x1492]),
            ("Niambi, Esteemed Speaker", &[0x1493]),
            ("Storm, Queen of Wakanda", &[0x1494]),
            ("M.O.D.O.K., Evil Intellect", &[0x1495]),
            ("Kirk, Enterprising Captain", &[0x1496]),
            ("Christine Chapel, Combat Medic", &[0x1497]),
            ("Trelane, Squire of Gothos", &[0x1498]),
            ("Breeches, Brazen Plunderer and Ich-Tekik, Salvage Splicer", &[0x1499]),
            ("Glissa Sunslayer", &[0x149A]),
            ("Saint Traft and Rem Karolus", &[0x149B]),
            ("Storm, Windrider", &[0x149C]),
            ("Raff Capashen, Ship's Mage", &[0x149D]),
            ("Zuko, Seeking Honor", &[0x149E]),
            ("Master Piandao", &[0x149F]),
            ("Myojin of Towering Might", &[0x14A0]),
            ("Happy Hogan, Bodyguard", &[0x14A1]),
            ("Pelia, Immortal Innovator", &[0x14A2]),
            ("Lyse Hext", &[0x14A3]),
            ("Colfenor, the Last Yew", &[0x14A4]),
            ("Iceman and Firestar", &[0x14A5]),
            ("Chameleon, Master of Disguise", &[0x14A6]),
            ("Bebop, Warthog Warrior", &[0x14A7]),
            ("Gollum, Riddle Master", &[0x14A8]),
            ("Diaochan, Artful Beauty", &[0x14A9]),
            ("Reyav, Master Smith", &[0x14AA]),
            ("Alrund, God of the Cosmos", &[0x14AB]),
            ("Rayne, Academy Chancellor", &[0x14AC]),
            ("Merry, Esquire of Rohan", &[0x14AD]),
            ("Black Bolt, Inhuman King", &[0x14AE]),
            ("Ant-Man, Reformed Rogue", &[0x14AF]),
            ("Katerina of Myra's Marvels", &[0x14B0]),
            ("Picard, Leading by Example", &[0x14B1]),
            ("Dynaheir, Invoker Adept", &[0x14B2]),
            ("Moritte of the Frost", &[0x14B3]),
            ("Plargg, Dean of Chaos", &[0x14B4]),
            ("Aisha of Sparks and Smoke", &[0x14B5]),
            ("Witch-king, Sky Scourge", &[0x14B6]),
            ("Beorn the Fierce", &[0x14B7]),
            ("Bruenor Battlehammer", &[0x14B8]),
            ("Jennifer Walters", &[0x14B9]),
            ("Lucky the Pizza Dog", &[0x14BA]),
            ("Iymrith, Desert Doom", &[0x14BB]),
            ("Madame Hydra, Reanimated", &[0x14BC]),
            ("Bard, King of Dale", &[0x14BD]),
            ("Jhoira, Weatherlight Corsair", &[0x14BE]),
            ("Teshar, Ancestor's Apostle", &[0x14BF]),
            ("Ib Halfheart, Goblin Tactician", &[0x14C0]),
            ("Goldbug, Humanity's Ally", &[0x14C1]),
            ("Ao, the Dawn Sky", &[0x14C2]),
            ("Gnostro, Voice of the Crags", &[0x14C3]),
            ("Catti-brie of Mithral Hall", &[0x14C4]),
            ("Sapling of Colfenor", &[0x14C5]),
            ("Terrian, World Tyrant", &[0x14C6]),
            ("He Who Hungers", &[0x14C7]),
            ("Livaan, Cultist of Tiamat and Hardy Outlander", &[0x14C8]),
            ("Axelrod Gunnarson", &[0x14C9]),
            ("Massacre Girl, Most Wanted", &[0x14CA]),
            ("Sivitri Scarzam", &[0x14CB]),
            ("Aang, Air Nomad", &[0x14CC]),
            ("Sir Shandlar of Eberyn", &[0x14CD]),
            ("Ayula, Queen Among Bears", &[0x14CE]),
            ("Wayta, Trainer Prodigy", &[0x14CF]),
            ("Sophia, Dogged Detective", &[0x14D0]),
            ("Tocasia, Dig Site Mentor", &[0x14D1]),
            ("Sisters of Stone Death", &[0x14D2]),
            ("Bard, Heir of Girion", &[0x14D3]),
            ("Siegfried, Famed Swordsman", &[0x14D4]),
            ("Mister Immortal", &[0x14D5]),
            ("Faramir, Field Commander", &[0x14D6]),
            ("Ruxa, Patient Professor", &[0x14D7]),
            ("Empress Galina", &[0x14D8]),
            ("Mirri, Cat Warrior", &[0x14D9]),
            ("Masumaro, First to Live", &[0x14DA]),
            ("Jedit Ojanen of Efrava", &[0x14DB]),
            ("Kopala, Warden of Waves", &[0x14DC]),
            ("Lo and Li, Twin Tutors", &[0x14DD]),
            ("Lady Orca", &[0x14DE]),
            ("Casey Jones, Jury-Rig Justiciar", &[0x14DF]),
            ("The Terror of Serpent's Pass", &[0x14E0]),
            ("Mishra, Artificer Prodigy", &[0x14E1]),
            ("Arwen, Mortal Queen", &[0x14E2]),
            ("Frodo Baggins", &[0x14E3]),
            ("Arasta of the Endless Web", &[0x14E4]),
            ("Jacques le Vert", &[0x14E5]),
            ("Ihsan's Shade", &[0x14E6]),
            ("The Lady of the Mountain", &[0x14E7]),
            ("Syr Alin, the Lion's Claw", &[0x14E8]),
            ("Flatman", &[0x14E9]),
            ("Guan Yu, Sainted Warrior", &[0x14EA]),
            ("Iroh, Firebending Instructor", &[0x14EB]),
            ("Lu Meng, Wu General", &[0x14EC]),
            ("Smaug, the Great Calamity", &[0x14ED]),
            ("Dori, Bearer of Friends", &[0x14EE]),
            ("Admiral Beckett Brass", &[0x14EF]),
            ("Horobi, Death's Wail", &[0x14F0]),
            ("General Marhault Elsdragon", &[0x14F1]),
            ("Aryel, Knight of Windgrace", &[0x14F2]),
            ("Bill the Pony", &[0x14F3]),
            ("Baldin, Century Herdmaster", &[0x14F4]),
            ("Butterbur, Bree Innkeeper", &[0x14F5]),
            ("Swarm, Being of Bees", &[0x14F6]),
            ("Thurid, Mare of Destiny", &[0x14F7]),
            ("Zeriam, Golden Wind", &[0x14F8]),
            ("Breeches, Eager Pillager", &[0x14F9]),
            ("Yuriko, Blade of the Mighty", &[0x14FA]),
            ("Zar Ojanen, Scion of Efrava", &[0x14FB]),
            ("Arashi, the Sky Asunder", &[0x14FC]),
            ("Cao Ren, Wei Commander", &[0x14FD]),
            ("Zhao, the Moon Slayer", &[0x14FE]),
            ("Kazarov, Sengir Pureblood", &[0x14FF]),
            ("Spider-Man, Miles Morales", &[0x1500]),
            ("Ghost-Spider, Gwen Stacy", &[0x1501]),
            ("Myojin of Blooming Dawn", &[0x1502]),
            ("Spider-Man 2099, Miguel O'Hara", &[0x1503]),
            ("Dakkon Blackblade", &[0x1504]),
            ("Maular, the Next Evolution", &[0x1505]),
            ("Seluma, Light of Aysen", &[0x1506]),
            ("The Everforger", &[0x1507]),
            ("Dralnu, Lich Lord", &[0x1508]),
            ("Shredder, Shadow Master", &[0x1509]),
            ("Shark Shredder, Killer Clone", &[0x150A]),
            ("Orcus, Prince of Undeath", &[0x150B]),
            ("Baron Sengir", &[0x150C]),
            ("Nemata, Primeval Warden", &[0x150D]),
            ("Strong, the Brutish Thespian", &[0x150E]),
            ("Oviya Pashiri, Sage Lifecrafter", &[0x150F]),
            ("Curie, Emergent Intelligence", &[0x1510]),
            ("Absorbing Man and Titania", &[0x1511]),
            ("Tobias, Doomed Conqueror", &[0x1512]),
            ("Jet, Freedom Fighter", &[0x1513]),
            ("Hercules, Olympian Hero", &[0x1514]),
            ("Quake, Agent of S.H.I.E.L.D.", &[0x1515]),
            ("Spider-Gwen, Free Spirit", &[0x1516]),
            ("Badgey, Malicious Glitch", &[0x1517]),
            ("Lady Caleria", &[0x1518]),
            ("Shang-Chi, Martial Mentor", &[0x1519]),
            ("The Mary Janes", &[0x151A]),
            ("Picard, Steadfast Captain", &[0x151B]),
            ("General Chang, Cold Warrior", &[0x151C]),
            ("Patriot, Young Avenger", &[0x151D]),
            ("Mary Read and Anne Bonny", &[0x151E]),
            ("Krile Baldesion", &[0x151F]),
            ("Ramirez DePietro, Pillager", &[0x1520]),
            ("Psemilla, Meletian Poet", &[0x1521]),
            ("Stature, Young Avenger", &[0x1522]),
            ("Shadowfax, Lord of Horses", &[0x1523]),
            ("Eivor, Battle-Ready", &[0x1524]),
            ("Spider-Punk", &[0x1525]),
            ("Ferrafor, Young Yew", &[0x1526]),
            ("Jerrard of the Closed Fist", &[0x1527]),
            ("Spinneret and Spiderling", &[0x1528]),
            ("Spider-Man, Web-Spinner", &[0x1529]),
            ("Silver Sable, Mercenary Leader", &[0x152A]),
            ("Titanium Man", &[0x152B]),
            ("Rafiq of the Many", &[0x152C]),
            ("The Scorpion God", &[0x152D]),
            ("Iname, Death Aspect", &[0x152E]),
            ("The Master, Mesmerist", &[0x152F]),
            ("Haakon, Stromgald Scourge", &[0x1530]),
            ("Araña, Heart of the Spider", &[0x1531]),
            ("Leonardo, Sewer Samurai", &[0x1532]),
            ("Spider-Rex, Daring Dino", &[0x1533]),
            ("Zuberi, Golden Feather", &[0x1534]),
            ("Arni Brokenbrow", &[0x1535]),
            ("Erkenbrand, Lord of Westfold", &[0x1536]),
            ("Saheeli, Consul of Oversight", &[0x1537]),
            ("Teo, Spirited Glider", &[0x1538]),
            ("Danitha, Sword of Hope", &[0x1539]),
            ("Hawkeye, Bowslinger", &[0x153A]),
            ("Fíli the Pathfinder", &[0x153B]),
            ("Falcon, Joaquin Torres", &[0x153C]),
            ("Bartolomé del Presidio", &[0x153D]),
            ("Akawalli, the Seething Tower", &[0x153E]),
            ("Venser, Fervent Forger", &[0x153F]),
            ("Colleen Wing, Street Samurai", &[0x1540]),
            ("Winter, Tormented Loner", &[0x1541]),
            ("Pavel Maliki", &[0x1542]),
            ("Ori, Keeper of Songs", &[0x1543]),
            ("Desmond Miles", &[0x1544]),
            ("Marhault Elsdragon", &[0x1545]),
            ("Spiders-Man, Heroic Horde", &[0x1546]),
            ("Sivitri, Dragon Master", &[0x1547]),
            ("Silumgar, the Drifting Death", &[0x1548]),
            ("Korlessa, Scale Singer", &[0x1549]),
            ("Galadriel of Lothlórien", &[0x154A]),
            ("Elrond, Master of Healing", &[0x154B]),
            ("Arwen Undómiel", &[0x154C]),
            ("Michelangelo, Weirdness to 11", &[0x154D]),
            ("Michelangelo, On the Scene", &[0x154E]),
            ("Michelangelo, Improviser", &[0x154F]),
            ("Donatello, the Brains and Splinter, the Mentor", &[0x1550]),
            ("Iwamori of the Open Fist", &[0x1551]),
            ("Kogla and Yidaro", &[0x1552]),
            ("Ezio, Brash Novice", &[0x1553]),
            ("Raphael, the Muscle and Splinter, the Mentor", &[0x1554]),
            ("Ramirez DePietro", &[0x1555]),
            ("Elektra, Daughter of the Hand", &[0x1556]),
            ("Koya, Death from Above", &[0x1557]),
            ("Legolas, Counter of Kills", &[0x1558]),
            ("Wolverine, Claws Out", &[0x1559]),
            ("Leonardo, Big Brother", &[0x155A]),
            ("Arno Dorian", &[0x155B]),
            ("Hawkeye, Trick Shot", &[0x155C]),
            ("Colossus, Steel Stalwart", &[0x155D]),
            ("Aragorn, Company Leader", &[0x155E]),
            ("Nemata, Grove Guardian", &[0x155F]),
            ("Verdeloth the Ancient", &[0x1560]),
            ("Slimefoot, the Stowaway", &[0x1561]),
            ("Gimli, Counter of Kills", &[0x1562]),
            ("Lozhan, Dragons' Legacy", &[0x1563]),
            ("Spider-Man India", &[0x1564]),
            ("Lydia Frye", &[0x1565]),
            ("Spectacular Spider-Man", &[0x1566]),
            ("Bortuk Bonerattle", &[0x1567]),
            ("Michelangelo, Mutant BFF", &[0x1568]),
            ("Jasmine Boreal of the Seven", &[0x1569]),
            ("Superior Spider-Man", &[0x156A]),
            ("Jasmine Boreal", &[0x156B]),
            ("Balin, Loremaster", &[0x156C]),
            ("Mary Jane Watson", &[0x156D]),
            ("Galadriel, Gift-Giver", &[0x156E]),
            ("Gollum the Abandoned", &[0x156F]),
            ("Human Torch, Johnny Storm", &[0x1570]),
            ("Glorfindel, Dauntless Rescuer", &[0x1571]),
            ("Shaun & Rebecca, Agents", &[0x1572]),
            ("Lady Evangela", &[0x1573]),
            ("Ian Chesterton", &[0x1574]),
            ("Doran, the Siege Tower", &[0x1575]),
            ("Polukranos Reborn", &[0x1576]),
            ("Korlash, Heir to Blackblade", &[0x1577]),
            ("Gríma Wormtongue", &[0x1578]),
            ("Celeborn the Wise", &[0x1579]),
            ("Sméagol, Helpful Guide", &[0x157A]),
            ("Wolverine, Fierce Fighter", &[0x157B]),
            ("The Destined Thief", &[0x157C]),
            ("King of the Oathbreakers", &[0x157D]),
            ("Tresserhorn's Lord, Returned", &[0x157E]),
            ("Aboshan, Cephalid Emperor", &[0x157F]),
            ("Skeleton Ship", &[0x1580]),
            ("Ezio, Blade of Vengeance", &[0x1581]),
            ("Demonlord Belzenlok", &[0x1582]),
            ("Reveka, Wizard Savant", &[0x1583]),
            ("Achilles Davenport", &[0x1584]),
            ("Altanak, the Thrice-Called", &[0x1585]),
            ("Beorn, Reluctant Host", &[0x1586]),
            ("Galion, Elvenking's Butler", &[0x1587]),
            ("Three Dog, Galaxy News DJ", &[0x1588]),
            ("Ohabi Caleria", &[0x1589]),
            ("Cass, Hand of Vengeance", &[0x158A]),
            ("Sima Yi, Wei Field Marshal", &[0x158B]),
            ("Quicksilver, Brash Blur", &[0x158C]),
            ("Arni, Renowned Champion", &[0x158D]),
            ("Blind Seer", &[0x158E]),
            ("Llawan, Cephalid Empress", &[0x158F]),
            ("Bullseye, Death Dealer", &[0x1590]),
            ("Gallia, Tragic Host", &[0x1591]),
            ("Nefarox, Overlord of Grixis", &[0x1592]),
            ("Hythonia the Cruel", &[0x1593]),
            ("Telim'Tor", &[0x1594]),
            ("Depala, Pilot Exemplar", &[0x1595]),
            ("Doc Ock, Evil Inventor", &[0x1596]),
            ("Lord Dregg, Insect Invader", &[0x1597]),
            ("Roshan, Hidden Magister", &[0x1598]),
            ("Marvel Boy, Noh-Varr", &[0x1599]),
            ("Ghen, Arcanum Weaver", &[0x159A]),
            ("The Howling Abomination", &[0x159B]),
            ("X-23, Deadly Weapon", &[0x159C]),
            ("Radioactive Man", &[0x159D]),
            ("Black Widow, Natasha Romanoff", &[0x159E]),
            ("Fin Fang Foom", &[0x159F]),
            ("Ant-Man, Elusive Avenger", &[0x15A0]),
            ("Venom, Deadly Devourer", &[0x15A1]),
            ("Wraith, Vicious Vigilante", &[0x15A2]),
            ("SP//dr, Piloted by Peni", &[0x15A3]),
            ("Symbiote Spider-Man", &[0x15A4]),
            ("Nadaar, Selfless Paladin", &[0x15A5]),
            ("Sun-Spider, Nimble Webber", &[0x15A6]),
            ("Spider-Woman, Stunning Savior", &[0x15A7]),
            ("Invisible Woman, Sue Storm", &[0x15A8]),
            ("War Machine, Legacy of Iron", &[0x15A9]),
            ("Abomination, Irradiated Brute", &[0x15AA]),
            ("Matt Murdock, Justice Seeker", &[0x15AB]),
            ("Speed, Young Avenger", &[0x15AC]),
            ("Rhino, Terrible Trampler", &[0x15AD]),
            ("The Wasp, Janet Van Dyne", &[0x15AE]),
            ("Patriot, Shield Wielder", &[0x15AF]),
            ("Mondo Gecko", &[0x15B0]),
            ("Renari, Merchant of Marvels", &[0x15B1]),
            ("Doctor Spectrum", &[0x15B2]),
            ("Arcum Dagsson", &[0x15B3]),
            ("Seymour Flux", &[0x15B4]),
            ("Lady Sun", &[0x15B5]),
            ("Lovisa Coldeyes", &[0x15B6]),
            ("Barktooth Warbeard", &[0x15B7]),
            ("Tyrox, Saurid Tyrant", &[0x15B8]),
            ("Agent Phil Coulson", &[0x15B9]),
            ("Hyperion, Supreme Hero", &[0x15BA]),
            ("Atogatog", &[0x15BB]),
            ("Black Widow, Intel Expert", &[0x15BC]),
            ("Justice, Vance Astrovik", &[0x15BD]),
            ("Vadrik, Astral Archmage", &[0x15BE]),
            ("Spider-Man Noir", &[0x15BF]),
            ("Gornog, the Red Reaper", &[0x15C0]),
            ("Ojutai, Soul of Winter", &[0x15C1]),
            ("Hixus, Prison Warden", &[0x15C2]),
            ("Director Nick Fury", &[0x15C3]),
            ("Gothmog, Morgul Lieutenant", &[0x15C4]),
            ("Happy Hogan, Dauntless Driver", &[0x15C5]),
            ("Abomination, World Ravager", &[0x15C6]),
            ("Yasova Dragonclaw", &[0x15C7]),
            ("Reidane, God of the Worthy", &[0x15C8]),
            ("Alexi, Zephyr Mage", &[0x15C9]),
            ("Orim, Samite Healer", &[0x15CA]),
            ("Hisoka, Minamo Sensei", &[0x15CB]),
            ("Anep, Vizier of Hazoret", &[0x15CC]),
            ("Grim Reaper, Lethal Legionnaire", &[0x15CD]),
            ("Wonder Man, Hollywood Hero", &[0x15CE]),
            ("Raphael, Tough Turtle", &[0x15CF]),
            ("Raphael, the Nightwatcher", &[0x15D0]),
            ("Aerid Konstrari", &[0x15D1]),
            ("Linvala, Shield of Sea Gate", &[0x15D2]),
            ("Yuan Shao, the Indecisive", &[0x15D3]),
            ("Elrond, Lord of Rivendell", &[0x15D4]),
            ("Captain America, Wings of Freedom", &[0x15D5]),
            ("Captain America, Super-Soldier", &[0x15D6]),
            ("Captain America, Skybound", &[0x15D7]),
            ("Denzilore Fatehold", &[0x15D8]),
            ("Rosheen, Roaring Prophet", &[0x15D9]),
            ("Rosheen Meanderer", &[0x15DA]),
            ("Shessra, Death's Whisper", &[0x15DB]),
            ("Rhino, Barreling Brute", &[0x15DC]),
            ("Thranduil, Sindarin Liege", &[0x15DD]),
            ("Uchbenbak, the Great Mistake", &[0x15DE]),
            ("Proft, Consulting Detective", &[0x15DF]),
            ("Sethron, Hurloon General", &[0x15E0]),
            ("Captain Vargus Wrath", &[0x15E1]),
            ("Hapatra, the Desert Fang", &[0x15E2]),
            ("Neheb, the Worthy", &[0x15E3]),
            ("Aradesh, the Founder", &[0x15E4]),
            ("The Archimandrite", &[0x15E5]),
            ("Iizuka the Ruthless", &[0x15E6]),
            ("Shagrat, Loot Bearer", &[0x15E7]),
            ("Winter Soldier, Reborn Avenger", &[0x15E8]),
            ("Luke Cage, Hero for Hire", &[0x15E9]),
            ("Captain America, Liberator", &[0x15EA]),
            ("Doorman", &[0x15EB]),
            ("Pia Nalaar", &[0x15EC]),
            ("Kraven, Proud Predator", &[0x15ED]),
            ("Ghost, Spectral Saboteur", &[0x15EE]),
            ("Boomerang, Blade Flinger", &[0x15EF]),
            ("The Prismatic Piper", &[0x15F0]),
            ("Kydele, Chosen of Kruphix and The Prismatic Piper", &[0x15F1]),
            ("Renari, Merchant of Marvels and Faceless One", &[0x15F2]),
            ("The Prismatic Piper and Yoshimaru, Ever Faithful", &[0x15F3]),
            ("Volo, Itinerant Scholar and Faceless One", &[0x15F4]),
            ("Rasaad yn Bashir", &[0x15F5]),
            ("Rasaad yn Bashir and Veteran Soldier", &[0x15F6]),
            ("Rasaad yn Bashir and Far Traveler", &[0x15F7]),
            ("Rasaad yn Bashir and Inspiring Leader", &[0x15F8]),
            ("Rasaad yn Bashir and Noble Heritage", &[0x15F9]),
            ("Faceless One and Criminal Past", &[0x15FA]),
            ("Akiri, Line-Slinger and Glacian, Powerstone Engineer", &[0x15FB]),
            ("Akroma, Vision of Ixidor and Sakashima of a Thousand Faces", &[0x15FC]),
            ("Alena, Kessig Trapper and Sidar Kondo of Jamuraa", &[0x15FD]),
            ("Alora, Merry Thief and Shameless Charlatan", &[0x15FE]),
            ("Armix, Filigree Thrasher and Glacian, Powerstone Engineer", &[0x15FF]),
            ("Breeches, Brazen Plunderer and Sakashima of a Thousand Faces", &[0x1600]),
            ("Breeches, Brazen Plunderer and Thrasios, Triton Hero", &[0x1601]),
            ("Brinelin, the Moon Kraken and Glacian, Powerstone Engineer", &[0x1602]),
            ("Dargo, the Shipwrecker and Ishai, Ojutai Dragonspeaker", &[0x1603]),
            ("Durnan of the Yawning Portal and Street Urchin", &[0x1604]),
            ("Esior, Wardwing Familiar and Glacian, Powerstone Engineer", &[0x1605]),
            ("Esior, Wardwing Familiar and Sakashima of a Thousand Faces", &[0x1606]),
            ("Faceless One and Shameless Charlatan", &[0x1607]),
            ("Francisco, Fowl Marauder and Glacian, Powerstone Engineer", &[0x1608]),
            ("Ghost of Ramirez DePietro and Ravos, Soultender", &[0x1609]),
            ("Glacian, Powerstone Engineer and Jeska, Thrice Reborn", &[0x160A]),
            ("Glacian, Powerstone Engineer and Keskit, the Flesh Sculptor", &[0x160B]),
            ("Glacian, Powerstone Engineer and Kodama of the East Tree", &[0x160C]),
            ("Glacian, Powerstone Engineer and Ravos, Soultender", &[0x160D]),
            ("Glacian, Powerstone Engineer and Reyhan, Last of the Abzan", &[0x160E]),
            ("Glacian, Powerstone Engineer and Rograkh, Son of Rohgahh", &[0x160F]),
            ("Glacian, Powerstone Engineer and Sakashima of a Thousand Faces", &[0x1610]),
            ("Glacian, Powerstone Engineer and The Prismatic Piper", &[0x1611]),
            ("Glacian, Powerstone Engineer and Toggo, Goblin Weaponsmith", &[0x1612]),
            ("Glacian, Powerstone Engineer and Vial Smasher the Fierce", &[0x1613]),
            ("Jaheira, Friend of the Forest and Clan Crafter", &[0x1614]),
            ("Kamahl, Heart of Krosa and Sakashima of a Thousand Faces", &[0x1615]),
            ("Malcolm, Keen-Eyed Navigator and Sidar Kondo of Jamuraa", &[0x1616]),
            ("Rograkh, Son of Rohgahh and Thrasios, Triton Hero", &[0x1617]),
            ("Sakashima of a Thousand Faces and Sidar Kondo of Jamuraa", &[0x7EFE43]),
            ("Sakashima of a Thousand Faces and Tevesh Szat, Doom of Fools", &[0x1619]),
            ("Siani, Eye of the Storm and Toggo, Goblin Weaponsmith", &[0x161A]),
            ("The Eighth Doctor and Jo Grant", &[0x161B]),
            ("The Eighth Doctor and Rose Noble", &[0x161C]),
            ("The Fifteenth Doctor and Barbara Wright", &[0x161D]),
            ("The Fifteenth Doctor and Graham O'Brien", &[0x161E]),
            ("The First Doctor and Adric, Mathematical Genius", &[0x161F]),
            ("The Fourteenth Doctor and K-9, Mark I", &[0x1620]),
            ("The Sixth Doctor and Jo Grant", &[0x1621]),
            ("The Third Doctor and Jo Grant", &[0x1622]),
            ("The Third Doctor and Romana II", &[0x1623]),
            ("Volo, Itinerant Scholar and Shameless Charlatan", &[0x1624]),
            ("Sakashima the Impostor", &[0x1625]),
            ("Rory Williams", &[0x1626]),
            ("Akiri, Line-Slinger and Miara, Thorn of the Glade", &[0x1627]),
            ("Akroma, Vision of Ixidor and Gilanra, Caller of Wirewood", &[0x1628]),
            ("Akroma, Vision of Ixidor and Radiant, Serra Archangel", &[0x1629]),
            ("Alena, Kessig Trapper and Bruse Tarl, Boorish Herder", &[0x162A]),
            ("Alena, Kessig Trapper and Radiant, Serra Archangel", &[0x162B]),
            ("Alora, Merry Thief and Acolyte of Bahamut", &[0x162C]),
            ("Amber Gristle O'Maul and Shameless Charlatan", &[0x162D]),
            ("Anara, Wolvid Familiar and Silas Renn, Seeker Adept", &[0x162E]),
            ("Armix, Filigree Thrasher and Ishai, Ojutai Dragonspeaker", &[0x162F]),
            ("Dargo, the Shipwrecker and Falthis, Shadowcat Familiar", &[0x1630]),
            ("Dargo, the Shipwrecker and Sengir, the Dark Baron", &[0x1631]),
            ("Eligeth, Crossroads Augur and Gilanra, Caller of Wirewood", &[0x1632]),
            ("Eligeth, Crossroads Augur and Kodama of the East Tree", &[0x1633]),
            ("Eligeth, Crossroads Augur and Kydele, Chosen of Kruphix", &[0x1634]),
            ("Eligeth, Crossroads Augur and Ravos, Soultender", &[0x1635]),
            ("Eligeth, Crossroads Augur and Sengir, the Dark Baron", &[0x1636]),
            ("Eligeth, Crossroads Augur and Thrasios, Triton Hero", &[0x1637]),
            ("Ganax, Astral Hunter and Inspiring Leader", &[0x1638]),
            ("Gilanra, Caller of Wirewood and Nadier, Agent of the Duskenel", &[0x1639]),
            ("Glacian, Powerstone Engineer and Rebbec, Architect of Ascension", &[0x163A]),
            ("Glacian, Powerstone Engineer and Silas Renn, Seeker Adept", &[0x163B]),
            ("Ishai, Ojutai Dragonspeaker and Nadier, Agent of the Duskenel", &[0x163C]),
            ("Ishai, Ojutai Dragonspeaker and Radiant, Serra Archangel", &[0x163D]),
            ("Jeska, Thrice Reborn and Livio, Oathsworn Sentinel", &[0x163E]),
            ("Kamahl, Heart of Krosa and Miara, Thorn of the Glade", &[0x163F]),
            ("Kamahl, Heart of Krosa and Radiant, Serra Archangel", &[0x1640]),
            ("Kediss, Emberclaw Familiar and Sengir, the Dark Baron", &[0x1641]),
            ("Keleth, Sunmane Familiar and Malcolm, Keen-Eyed Navigator", &[0x1642]),
            ("Keskit, the Flesh Sculptor and Numa, Joraga Chieftain", &[0x1643]),
            ("Kodama of the East Tree and Miara, Thorn of the Glade", &[0x1644]),
            ("Kodama of the East Tree and Sengir, the Dark Baron", &[0x1645]),
            ("Livaan, Cultist of Tiamat and Agent of the Iron Throne", &[0x1646]),
            ("Malcolm, Keen-Eyed Navigator and Yoshimaru, Ever Faithful", &[0x1647]),
            ("Miara, Thorn of the Glade and Rograkh, Son of Rohgahh", &[0x1648]),
            ("Miara, Thorn of the Glade and Yoshimaru, Ever Faithful", &[0x1649]),
            ("Nadier, Agent of the Duskenel and Sakashima of a Thousand Faces", &[0x164A]),
            ("Rasaad yn Bashir and Raised by Giants", &[0x164B]),
            ("Sengir, the Dark Baron and Silas Renn, Seeker Adept", &[0x164C]),
            ("Shadowheart, Dark Justiciar and Tavern Brawler", &[0x164D]),
            ("Skanos Dragonheart and Cloakwood Hermit", &[0x164E]),
            ("The Second Doctor and Graham O'Brien", &[0x164F]),
            ("The Seventh Doctor and Peri Brown", &[0x1650]),
            ("The Sixth Doctor and Amy Pond", &[0x1651]),
            ("The Sixth Doctor and Martha Jones", &[0x1652]),
            ("The Third Doctor and Nardole, Resourceful Cyborg", &[0x1653]),
            ("Toggo, Goblin Weaponsmith and Tormod, the Desecrator", &[0x1654]),
            ("Anara, Wolvid Familiar and Livio, Oathsworn Sentinel", &[0x1655]),
            ("Bruse Tarl, Boorish Herder and Glacian, Powerstone Engineer", &[0x1656]),
            ("Burakos, Party Leader and Feywild Visitor", &[0x1657]),
            ("Durnan of the Yawning Portal and Scion of Halaster", &[0x1658]),
            ("Eligeth, Crossroads Augur and Ikra Shidiqi, the Usurper", &[0x1659]),
            ("Erinis, Gloom Stalker and Noble Heritage", &[0x165A]),
            ("Ghost of Ramirez DePietro and Glacian, Powerstone Engineer", &[0x165B]),
            ("Gilanra, Caller of Wirewood and Tormod, the Desecrator", &[0x165C]),
            ("Glacian, Powerstone Engineer and Ich-Tekik, Salvage Splicer", &[0x165D]),
            ("Jeska, Thrice Reborn and Sakashima of a Thousand Faces", &[0x165E]),
            ("Kamahl, Heart of Krosa and Rograkh, Son of Rohgahh", &[0x165F]),
            ("Kamahl, Heart of Krosa and Sidar Kondo of Jamuraa", &[0x1660]),
            ("Karlach, Fury of Avernus and Scion of Halaster", &[0x1661]),
            ("Keskit, the Flesh Sculptor and Vial Smasher the Fierce", &[0x1662]),
            ("Krark, the Thumbless and Sidar Kondo of Jamuraa", &[0x1663]),
            ("Livaan, Cultist of Tiamat and Master Chef", &[0x1664]),
            ("Ludevic, Necro-Alchemist and Ravos, Soultender", &[0x1665]),
            ("Malcolm, Keen-Eyed Navigator and Tana, the Bloodsower", &[0x1666]),
            ("Malcolm, Keen-Eyed Navigator and Vial Smasher the Fierce", &[0x1667]),
            ("Nadier, Agent of the Duskenel and Vial Smasher the Fierce", &[0x1668]),
            ("Numa, Joraga Chieftain and Thrasios, Triton Hero", &[0x1669]),
            ("Rasaad yn Bashir and Candlekeep Sage", &[0x166A]),
            ("Rasaad yn Bashir and Clan Crafter", &[0x166B]),
            ("Sarevok, Deathbringer and Cultist of the Absolute", &[0x166C]),
            ("Sarevok, Deathbringer and Far Traveler", &[0x166D]),
            ("Sarevok, Deathbringer and Street Urchin", &[0x166E]),
            ("Sengir, the Dark Baron and Thrasios, Triton Hero", &[0x166F]),
            ("Skanos Dragonheart and Popular Entertainer", &[0x1670]),
            ("The Fourth Doctor and Susan Foreman", &[0x1671]),
            ("The Second Doctor and Sarah Jane Smith", &[0x1672]),
            ("Tormod, the Desecrator and Vial Smasher the Fierce", &[0x1673]),
            ("Viconia, Drow Apostate and Sword Coast Sailor", &[0x1674]),
            ("Volo, Itinerant Scholar and Street Urchin", &[0x1675]),
            ("Abby, Merciless Soldier and Ellie, Brick Master", &[0x1676]),
            ("Abby, Merciless Soldier and Ellie, Vengeful Hunter", &[0x1677]),
            ("Abby, Merciless Soldier and Joel, Resolute Survivor", &[0x1678]),
            ("Brinelin, the Moon Kraken and Rograkh, Son of Rohgahh", &[0x1679]),
            ("Durnan of the Yawning Portal and Shameless Charlatan", &[0x167A]),
            ("Ellie, Brick Master and Joel, Resolute Survivor", &[0x167B]),
            ("Ellie, Vengeful Hunter and Joel, Resolute Survivor", &[0x167C]),
            ("Esior, Wardwing Familiar and Rograkh, Son of Rohgahh", &[0x167D]),
            ("Gale, Waterdeep Prodigy and Agent of the Iron Throne", &[0x167E]),
            ("Gale, Waterdeep Prodigy and Agent of the Shadow Thieves", &[0x167F]),
            ("Gale, Waterdeep Prodigy and Clan Crafter", &[0x1680]),
            ("Gale, Waterdeep Prodigy and Passionate Archaeologist", &[0x1681]),
            ("Gilanra, Caller of Wirewood and Rograkh, Son of Rohgahh", &[0x1682]),
            ("Glacian, Powerstone Engineer and Tormod, the Desecrator", &[0x1683]),
            ("Kediss, Emberclaw Familiar and Thrasios, Triton Hero", &[0x1684]),
            ("Kydele, Chosen of Kruphix and Rograkh, Son of Rohgahh", &[0x1685]),
            ("Ludevic, Necro-Alchemist and Rograkh, Son of Rohgahh", &[0x1686]),
            ("Malcolm, Keen-Eyed Navigator and Rograkh, Son of Rohgahh", &[0x1687]),
            ("Rograkh, Son of Rohgahh and Tevesh Szat, Doom of Fools", &[0x1688]),
            ("The Eighth Doctor and Clara Oswald", &[0x1689]),
            ("The Fourth Doctor and Graham O'Brien", &[0x168A]),
            ("Akiri, Line-Slinger and Ich-Tekik, Salvage Splicer", &[0x168B]),
            ("Armix, Filigree Thrasher and Ich-Tekik, Salvage Splicer", &[0x168C]),
            ("Armix, Filigree Thrasher and Ikra Shidiqi, the Usurper", &[0x168D]),
            ("Gilanra, Caller of Wirewood and Ich-Tekik, Salvage Splicer", &[0x168E]),
            ("Gilanra, Caller of Wirewood and Malcolm, Keen-Eyed Navigator", &[0x168F]),
            ("Ich-Tekik, Salvage Splicer and Keskit, the Flesh Sculptor", &[0x1690]),
            ("Ich-Tekik, Salvage Splicer and Reyhan, Last of the Abzan", &[0x1691]),
            ("Ich-Tekik, Salvage Splicer and Sakashima of a Thousand Faces", &[0x1692]),
            ("Ich-Tekik, Salvage Splicer and Silas Renn, Seeker Adept", &[0x1693]),
            ("Ich-Tekik, Salvage Splicer and Toggo, Goblin Weaponsmith", &[0x1694]),
            ("Ishai, Ojutai Dragonspeaker and Malcolm, Keen-Eyed Navigator", &[0x1695]),
            ("Kamahl, Heart of Krosa and Malcolm, Keen-Eyed Navigator", &[0x1696]),
            ("Kodama of the East Tree and Rebbec, Architect of Ascension", &[0x1697]),
            ("Malcolm, Keen-Eyed Navigator and Radiant, Serra Archangel", &[0x1698]),
            ("Skysovereign, Consul Flagship", &[0x1699]),
            ("Bruse Tarl, Boorish Herder and Ghost of Ramirez DePietro", &[0x169A]),
            ("The Fifteenth Doctor and Jo Grant", &[0x169B]),
            ("The Fourteenth Doctor and Jo Grant", &[0x169C]),
            ("The Fugitive Doctor and Jo Grant", &[0x169D]),
            ("The Ninth Doctor and Jo Grant", &[0x169E]),
            ("The Twelfth Doctor and Jo Grant", &[0x169F]),
            ("Ardenn, Intrepid Archaeologist and Kamahl, Heart of Krosa", &[0x16A0]),
            ("Durnan of the Yawning Portal and Flaming Fist", &[0x16A1]),
            ("Gale, Waterdeep Prodigy and Hardy Outlander", &[0x16A2]),
            ("Halana, Kessig Ranger and Tana, the Bloodsower", &[0x16A3]),
            ("April O'Neil, Live on the Scene and Leonardo, the Balance", &[0x16A4]),
            ("Armix, Filigree Thrasher and Krark, the Thumbless", &[0x16A5]),
            ("Bruse Tarl, Boorish Herder and Radiant, Serra Archangel", &[0x16A6]),
            ("Durnan of the Yawning Portal and Master Chef", &[0x16A7]),
            ("Erinis, Gloom Stalker and Candlekeep Sage", &[0x16A8]),
            ("Ghost of Ramirez DePietro and Kraum, Ludevic's Opus", &[0x16A9]),
            ("Gilanra, Caller of Wirewood and Jeska, Thrice Reborn", &[0x16AA]),
            ("Keskit, the Flesh Sculptor and Siani, Eye of the Storm", &[0x16AB]),
            ("Kodama of the East Tree and Vial Smasher the Fierce", &[0x16AC]),
            ("Kraum, Ludevic's Opus and Sidar Kondo of Jamuraa", &[0x16AD]),
            ("Leonardo, the Balance and Raphael, the Muscle", &[0x16AE]),
            ("Malcolm, Keen-Eyed Navigator and Tormod, the Desecrator", &[0x16AF]),
            ("Sarevok, Deathbringer and Candlekeep Sage", &[0x16B0]),
            ("Siani, Eye of the Storm and Vial Smasher the Fierce", &[0x16B1]),
            ("Skanos Dragonheart and Shameless Charlatan", &[0x16B2]),
            ("The Eighth Doctor and Nyssa of Traken", &[0x16B3]),
            ("The Fugitive Doctor and Nardole, Resourceful Cyborg", &[0x16B4]),
            ("The Sixth Doctor and Donna Noble", &[0x16B5]),
            ("The Third Doctor and Jamie McCrimmon", &[0x16B6]),
            ("Vhal, Candlekeep Researcher and Folk Hero", &[0x16B7]),
            ("Zellix, Sanity Flayer and Criminal Past", &[0x16B8]),
            ("Loot, the Nexus", &[0x16B9]),
            ("Abdel Adrian, Gorion's Ward and Shameless Charlatan", &[0x16BA]),
            ("Akiri, Line-Slinger and Rebbec, Architect of Ascension", &[0x16BB]),
            ("Anara, Wolvid Familiar and Brinelin, the Moon Kraken", &[0x16BC]),
            ("Ardenn, Intrepid Archaeologist and Glacian, Powerstone Engineer", &[0x16BD]),
            ("Ardenn, Intrepid Archaeologist and Kydele, Chosen of Kruphix", &[0x16BE]),
            ("Breeches, Brazen Plunderer and Krark, the Thumbless", &[0x16BF]),
            ("Brinelin, the Moon Kraken and Eligeth, Crossroads Augur", &[0x16C0]),
            ("Brinelin, the Moon Kraken and Ich-Tekik, Salvage Splicer", &[0x16C1]),
            ("Dargo, the Shipwrecker and Ich-Tekik, Salvage Splicer", &[0x16C2]),
            ("Eligeth, Crossroads Augur and Malcolm, Keen-Eyed Navigator", &[0x16C3]),
            ("Eligeth, Crossroads Augur and Prava of the Steel Legion", &[0x16C4]),
            ("Ellyn Harbreeze, Busybody and Candlekeep Sage", &[0x16C5]),
            ("Erinis, Gloom Stalker and Raised by Giants", &[0x16C6]),
            ("Esior, Wardwing Familiar and Katerina of Myra's Marvels", &[0x16C7]),
            ("Falthis, Shadowcat Familiar and Halana, Kessig Ranger", &[0x16C8]),
            ("Falthis, Shadowcat Familiar and Ikra Shidiqi, the Usurper", &[0x16C9]),
            ("Ghost of Ramirez DePietro and Miara, Thorn of the Glade", &[0x16CA]),
            ("Glacian, Powerstone Engineer and Malcolm, Keen-Eyed Navigator", &[0x16CB]),
            ("Glacian, Powerstone Engineer and Tana, the Bloodsower", &[0x16CC]),
            ("Gut, True Soul Zealot and Cloakwood Hermit", &[0x16CD]),
            ("Gut, True Soul Zealot and Master Chef", &[0x16CE]),
            ("Gut, True Soul Zealot and Shameless Charlatan", &[0x16CF]),
            ("Ich-Tekik, Salvage Splicer and Ishai, Ojutai Dragonspeaker", &[0x16D0]),
            ("Ich-Tekik, Salvage Splicer and Kodama of the East Tree", &[0x16D1]),
            ("Ich-Tekik, Salvage Splicer and Kydele, Chosen of Kruphix", &[0x16D2]),
            ("Ich-Tekik, Salvage Splicer and Prava of the Steel Legion", &[0x16D3]),
            ("Ich-Tekik, Salvage Splicer and Ravos, Soultender", &[0x16D4]),
            ("Ich-Tekik, Salvage Splicer and Rebbec, Architect of Ascension", &[0x16D5]),
            ("Ich-Tekik, Salvage Splicer and Slurrk, All-Ingesting", &[0x16D6]),
            ("Ich-Tekik, Salvage Splicer and Tymna the Weaver", &[0x16D7]),
            ("Ishai, Ojutai Dragonspeaker and Livio, Oathsworn Sentinel", &[0x16D8]),
            ("Jaheira, Friend of the Forest and Raised by Giants", &[0x16D9]),
            ("Keleth, Sunmane Familiar and Slurrk, All-Ingesting", &[0x16DA]),
            ("Krark, the Thumbless and Toggo, Goblin Weaponsmith", &[0x16DB]),
            ("Ludevic, Necro-Alchemist and Silas Renn, Seeker Adept", &[0x16DC]),
            ("Numa, Joraga Chieftain and Slurrk, All-Ingesting", &[0x16DD]),
            ("Sengir, the Dark Baron and Slurrk, All-Ingesting", &[0x16DE]),
            ("Shadowheart, Dark Justiciar and Street Urchin", &[0x16DF]),
            ("Sivriss, Nightmare Speaker and Raised by Giants", &[0x16E0]),
            ("The Thirteenth Doctor and Sarah Jane Smith", &[0x16E1]),
            ("Brinelin, the Moon Kraken and Jeska, Thrice Reborn", &[0x16E2]),
            ("Burakos, Party Leader and Master Chef", &[0x16E3]),
            ("Burakos, Party Leader and Raised by Giants", &[0x16E4]),
            ("Halsin, Emerald Archdruid and Criminal Past", &[0x16E5]),
            ("Ikra Shidiqi, the Usurper and Tana, the Bloodsower", &[0x16E6]),
            ("Jaheira, Friend of the Forest and Candlekeep Sage", &[0x16E7]),
            ("Kydele, Chosen of Kruphix and Numa, Joraga Chieftain", &[0x16E8]),
            ("Malcolm, Keen-Eyed Navigator and Nadier, Agent of the Duskenel", &[0x16E9]),
            ("Prava of the Steel Legion and Siani, Eye of the Storm", &[0x16EA]),
            ("Rebbec, Architect of Ascension and Sengir, the Dark Baron", &[0x16EB]),
            ("Renari, Merchant of Marvels and Cultist of the Absolute", &[0x16EC]),
            ("Renari, Merchant of Marvels and Haunted One", &[0x16ED]),
            ("Shadowheart, Dark Justiciar and Acolyte of Bahamut", &[0x16EE]),
            ("Shadowheart, Dark Justiciar and Criminal Past", &[0x16EF]),
            ("Shadowheart, Dark Justiciar and Sword Coast Sailor", &[0x16F0]),
            ("Sivriss, Nightmare Speaker and Popular Entertainer", &[0x16F1]),
            ("Skanos Dragonheart and Agent of the Shadow Thieves", &[0x16F2]),
            ("The Fifth Doctor and K-9, Mark I", &[0x16F3]),
            ("The Fourteenth Doctor and Martha Jones", &[0x16F4]),
            ("Viconia, Drow Apostate and Acolyte of Bahamut", &[0x16F5]),
            ("Viconia, Drow Apostate and Criminal Past", &[0x16F6]),
            ("Viconia, Drow Apostate and Passionate Archaeologist", &[0x16F7]),
            ("Viconia, Drow Apostate and Scion of Halaster", &[0x16F8]),
            ("Zellix, Sanity Flayer and Tavern Brawler", &[0x16F9]),
            ("Zellix, Sanity Flayer and Veteran Soldier", &[0x16FA]),
            ("Cloud of Darkness", &[0x16FB]),
            ("Akiri, Line-Slinger and Sidar Kondo of Jamuraa", &[0x16FC]),
            ("Alora, Merry Thief and Agent of the Shadow Thieves", &[0x16FD]),
            ("Alora, Merry Thief and Master Chef", &[0x16FE]),
            ("Keskit, the Flesh Sculptor and Radiant, Serra Archangel", &[0x16FF]),
            ("The Fugitive Doctor and Donna Noble", &[0x1700]),
            ("The Fugitive Doctor and Yasmin Khan", &[0x1701]),
            ("The Ninth Doctor and Martha Jones", &[0x1702]),
            ("The Tenth Doctor and Martha Jones", &[0x1703]),
            ("Eligeth, Crossroads Augur", &[0x1704]),
            ("The Third Doctor", &[0x1705]),
            ("Ghost of Ramirez DePietro and Keleth, Sunmane Familiar", &[0x1706]),
            ("Akiri, Line-Slinger and Gilanra, Caller of Wirewood", &[0x1707]),
            ("Halana, Kessig Ranger and Ich-Tekik, Salvage Splicer", &[0x1708]),
            ("Eligeth, Crossroads Augur and The Prismatic Piper", &[0x1709]),
            ("Kediss, Emberclaw Familiar and The Prismatic Piper", &[0x170A]),
            ("Ganax, Astral Hunter and Flaming Fist", &[0x170B]),
            ("Reyhan, Last of the Abzan and The Prismatic Piper", &[0x170C]),
            ("The Twelfth Doctor and Vislor Turlough", &[0x170D]),
            ("The Twelfth Doctor and Romana II", &[0x170E]),
            ("Vhal, Candlekeep Researcher and Passionate Archaeologist", &[0x170F]),
            ("The Twelfth Doctor and Yasmin Khan", &[0x1710]),
            ("The Twelfth Doctor", &[0x1711]),
            ("Francisco, Fowl Marauder and Toggo, Goblin Weaponsmith", &[0x1712]),
            ("The Twelfth Doctor and Peri Brown", &[0x1713]),
            ("Gale, Waterdeep Prodigy and Shameless Charlatan", &[0x1714]),
            ("The Twelfth Doctor and Leela, Sevateem Warrior", &[0x1715]),
            ("Akroma, Vision of Ixidor and Malcolm, Keen-Eyed Navigator", &[0x1716]),
            ("Gilanra, Caller of Wirewood and Halana, Kessig Ranger", &[0x1717]),
            ("Erinis, Gloom Stalker and Criminal Past", &[0x1718]),
            ("Rasaad yn Bashir and Guild Artisan", &[0x1719]),
            ("Skanos Dragonheart and Flaming Fist", &[0x171A]),
            ("The Fourth Doctor and Vislor Turlough", &[0x171B]),
            ("Gut, True Soul Zealot and Tavern Brawler", &[0x171C]),
            ("Kamahl, Heart of Krosa and Reyhan, Last of the Abzan", &[0x171D]),
            ("Anara, Wolvid Familiar and Gilanra, Caller of Wirewood", &[0x171E]),
            ("Zellix, Sanity Flayer and Shameless Charlatan", &[0x171F]),
            ("Eligeth, Crossroads Augur and Reyhan, Last of the Abzan", &[0x1720]),
            ("Abdel Adrian, Gorion's Ward and Dragon Cultist", &[0x1721]),
            ("Akiri, Line-Slinger and Keleth, Sunmane Familiar", &[0x1722]),
            ("Akiri, Line-Slinger and Ravos, Soultender", &[0x1723]),
            ("Akiri, Line-Slinger and Siani, Eye of the Storm", &[0x1724]),
            ("Alena, Kessig Trapper and Numa, Joraga Chieftain", &[0x1725]),
            ("Alharu, Solemn Ritualist and Keleth, Sunmane Familiar", &[0x1726]),
            ("Alharu, Solemn Ritualist and Tymna the Weaver", &[0x1727]),
            ("Alora, Merry Thief and Inspiring Leader", &[0x1728]),
            ("Alora, Merry Thief and Popular Entertainer", &[0x1729]),
            ("Amber Gristle O'Maul and Acolyte of Bahamut", &[0x172A]),
            ("Amber Gristle O'Maul and Clan Crafter", &[0x172B]),
            ("Anara, Wolvid Familiar and Dargo, the Shipwrecker", &[0x172C]),
            ("Anara, Wolvid Familiar and Ikra Shidiqi, the Usurper", &[0x172D]),
            ("Anara, Wolvid Familiar and Jeska, Thrice Reborn", &[0x172E]),
            ("Anara, Wolvid Familiar and Kodama of the East Tree", &[0x172F]),
            ("Anara, Wolvid Familiar and Kraum, Ludevic's Opus", &[0x1730]),
            ("Anara, Wolvid Familiar and Numa, Joraga Chieftain", &[0x1731]),
            ("April O'Neil, Live on the Scene and Michelangelo, the Heart", &[0x1732]),
            ("Ardenn, Intrepid Archaeologist and Francisco, Fowl Marauder", &[0x1733]),
            ("Ardenn, Intrepid Archaeologist and Sidar Kondo of Jamuraa", &[0x1734]),
            ("Armix, Filigree Thrasher and Reyhan, Last of the Abzan", &[0x1735]),
            ("Armix, Filigree Thrasher and Sidar Kondo of Jamuraa", &[0x1736]),
            ("Baeloth Barrityl, Entertainer and Scion of Halaster", &[0x1737]),
            ("Breeches, Brazen Plunderer and Dargo, the Shipwrecker", &[0x1738]),
            ("Breeches, Brazen Plunderer and Sidar Kondo of Jamuraa", &[0x1739]),
            ("Breeches, Brazen Plunderer and Tana, the Bloodsower", &[0x173A]),
            ("Brinelin, the Moon Kraken and Tana, the Bloodsower", &[0x173B]),
            ("Brinelin, the Moon Kraken and Yoshimaru, Ever Faithful", &[0x173C]),
            ("Bruse Tarl, Boorish Herder and Dargo, the Shipwrecker", &[0x173D]),
            ("Bruse Tarl, Boorish Herder and Esior, Wardwing Familiar", &[0x173E]),
            ("Bruse Tarl, Boorish Herder and Halana, Kessig Ranger", &[0x173F]),
            ("Bruse Tarl, Boorish Herder and Krark, the Thumbless", &[0x1740]),
            ("Burakos, Party Leader and Acolyte of Bahamut", &[0x1741]),
            ("Dargo, the Shipwrecker and Ghost of Ramirez DePietro", &[0x1742]),
            ("Dargo, the Shipwrecker and Rograkh, Son of Rohgahh", &[0x1743]),
            ("Dargo, the Shipwrecker and Sakashima of a Thousand Faces", &[0x1744]),
            ("Eligeth, Crossroads Augur and Ludevic, Necro-Alchemist", &[0x1745]),
            ("Eligeth, Crossroads Augur and Numa, Joraga Chieftain", &[0x1746]),
            ("Eligeth, Crossroads Augur and Tana, the Bloodsower", &[0x1747]),
            ("Ellyn Harbreeze, Busybody and Flaming Fist", &[0x1748]),
            ("Ellyn Harbreeze, Busybody and Guild Artisan", &[0x1749]),
            ("Erinis, Gloom Stalker and Master Chef", &[0x174A]),
            ("Ertha Jo, Frontier Mentor", &[0x174B]),
            ("Falthis, Shadowcat Familiar and Glacian, Powerstone Engineer", &[0x174C]),
            ("Falthis, Shadowcat Familiar and Livio, Oathsworn Sentinel", &[0x174D]),
            ("Falthis, Shadowcat Familiar and Ludevic, Necro-Alchemist", &[0x174E]),
            ("Francisco, Fowl Marauder and Malcolm, Keen-Eyed Navigator", &[0x174F]),
            ("Francisco, Fowl Marauder and Sidar Kondo of Jamuraa", &[0x1750]),
            ("Gale, Waterdeep Prodigy and Folk Hero", &[0x1751]),
            ("Gale, Waterdeep Prodigy and Haunted One", &[0x1752]),
            ("Gale, Waterdeep Prodigy and Inspiring Leader", &[0x1753]),
            ("Ganax, Astral Hunter and Cultist of the Absolute", &[0x1754]),
            ("General Traag, Heart of Stone", &[0x1755]),
            ("Ghost of Ramirez DePietro and Gilanra, Caller of Wirewood", &[0x1756]),
            ("Ghost of Ramirez DePietro and Kodama of the East Tree", &[0x1757]),
            ("Ghost of Ramirez DePietro and Sidar Kondo of Jamuraa", &[0x1758]),
            ("Ghost of Ramirez DePietro and Thrasios, Triton Hero", &[0x1759]),
            ("Gilanra, Caller of Wirewood and Sidar Kondo of Jamuraa", &[0x175A]),
            ("Glacian, Powerstone Engineer and Radiant, Serra Archangel", &[0x175B]),
            ("Gut, True Soul Zealot and Candlekeep Sage", &[0x175C]),
            ("Gut, True Soul Zealot and Clan Crafter", &[0x175D]),
            ("Gut, True Soul Zealot and Folk Hero", &[0x175E]),
            ("Halana, Kessig Ranger and Kamahl, Heart of Krosa", &[0x175F]),
            ("Halana, Kessig Ranger and Kydele, Chosen of Kruphix", &[0x1760]),
            ("Halana, Kessig Ranger and Rograkh, Son of Rohgahh", &[0x1761]),
            ("Halana, Kessig Ranger and Tormod, the Desecrator", &[0x1762]),
            ("Hoshi Sato, Exolinguist", &[0x1763]),
            ("Ich-Tekik, Salvage Splicer and Ikra Shidiqi, the Usurper", &[0x1764]),
            ("Ich-Tekik, Salvage Splicer and Kediss, Emberclaw Familiar", &[0x1765]),
            ("Ich-Tekik, Salvage Splicer and Siani, Eye of the Storm", &[0x1766]),
            ("Ikra Shidiqi, the Usurper and Malcolm, Keen-Eyed Navigator", &[0x1767]),
            ("Ikra Shidiqi, the Usurper and Nadier, Agent of the Duskenel", &[0x1768]),
            ("Ishai, Ojutai Dragonspeaker and Numa, Joraga Chieftain", &[0x1769]),
            ("Jaheira, Friend of the Forest and Sword Coast Sailor", &[0x176A]),
            ("Jeska, Thrice Reborn and Prava of the Steel Legion", &[0x176B]),
            ("Jeska, Thrice Reborn and Radiant, Serra Archangel", &[0x176C]),
            ("Jeska, Thrice Reborn and Rebbec, Architect of Ascension", &[0x176D]),
            ("Kamahl, Heart of Krosa and Ravos, Soultender", &[0x176E]),
            ("Kamahl, Heart of Krosa and Siani, Eye of the Storm", &[0x176F]),
            ("Kediss, Emberclaw Familiar and Ravos, Soultender", &[0x1770]),
            ("Kediss, Emberclaw Familiar and Siani, Eye of the Storm", &[0x1771]),
            ("Keleth, Sunmane Familiar and Sengir, the Dark Baron", &[0x1772]),
            ("Keleth, Sunmane Familiar and Toggo, Goblin Weaponsmith", &[0x1773]),
            ("Keleth, Sunmane Familiar and Vial Smasher the Fierce", &[0x1774]),
            ("Keskit, the Flesh Sculptor and Slurrk, All-Ingesting", &[0x1775]),
            ("Kodama of the East Tree and Prava of the Steel Legion", &[0x1776]),
            ("Kraum, Ludevic's Opus and Miara, Thorn of the Glade", &[0x1777]),
            ("Legolas, Master Archer", &[0x1778]),
            ("Linessa, Zephyr Mage", &[0x1779]),
            ("Livaan, Cultist of Tiamat and Veteran Soldier", &[0x177A]),
            ("Ludevic, Necro-Alchemist and Siani, Eye of the Storm", &[0x177B]),
            ("Nadier, Agent of the Duskenel and Ravos, Soultender", &[0x177C]),
            ("Nadier, Agent of the Duskenel and Sengir, the Dark Baron", &[0x177D]),
            ("Numa, Joraga Chieftain and Tana, the Bloodsower", &[0x177E]),
            ("Prava of the Steel Legion and Toggo, Goblin Weaponsmith", &[0x177F]),
            ("Radiant, Serra Archangel and Slurrk, All-Ingesting", &[0x1780]),
            ("Rasaad yn Bashir and Folk Hero", &[0x1781]),
            ("Rasaad yn Bashir and Master Chef", &[0x1782]),
            ("Ravos, Soultender and Yoshimaru, Ever Faithful", &[0x1783]),
            ("Rebbec, Architect of Ascension and Tormod, the Desecrator", &[0x1784]),
            ("Rebbec, Architect of Ascension and Yoshimaru, Ever Faithful", &[0x1785]),
            ("Renari, Merchant of Marvels and Far Traveler", &[0x1786]),
            ("Rick Jones, Destined Sidekick", &[0x1787]),
            ("Sarevok, Deathbringer and Criminal Past", &[0x1788]),
            ("Sarevok, Deathbringer and Guild Artisan", &[0x1789]),
            ("Sarevok, Deathbringer and Inspiring Leader", &[0x178A]),
            ("Sarevok, Deathbringer and Shameless Charlatan", &[0x178B]),
            ("Sengir, the Dark Baron and Sidar Kondo of Jamuraa", &[0x178C]),
            ("Siani, Eye of the Storm and Tevesh Szat, Doom of Fools", &[0x178D]),
            ("Sivriss, Nightmare Speaker and Criminal Past", &[0x178E]),
            ("Sivriss, Nightmare Speaker and Feywild Visitor", &[0x178F]),
            ("Skanos Dragonheart and Cultist of the Absolute", &[0x1790]),
            ("Slurrk, All-Ingesting and Thrasios, Triton Hero", &[0x1791]),
            ("Tana, the Bloodsower and Thrasios, Triton Hero", &[0x1792]),
            ("The Eleventh Doctor and Ryan Sinclair", &[0x1793]),
            ("The Eleventh Doctor and Tegan Jovanka", &[0x1794]),
            ("The Fifteenth Doctor and Jamie McCrimmon", &[0x1795]),
            ("The Fifteenth Doctor and Vislor Turlough", &[0x1796]),
            ("The Fifth Doctor and Jo Grant", &[0x1797]),
            ("The Fifth Doctor and Sarah Jane Smith", &[0x1798]),
            ("The Fourth Doctor and Rose Noble", &[0x1799]),
            ("The Fugitive Doctor and Bill Potts", &[0x179A]),
            ("The Fugitive Doctor and Leela, Sevateem Warrior", &[0x179B]),
            ("The Sixth Doctor and Rose Noble", &[0x179C]),
            ("The Third Doctor and Martha Jones", &[0x179D]),
            ("The Third Doctor and Rose Tyler", &[0x179E]),
            ("The Thirteenth Doctor and Vislor Turlough", &[0x179F]),
            ("The Twelfth Doctor and Jamie McCrimmon", &[0x17A0]),
            ("The War Doctor and Jamie McCrimmon", &[0x17A1]),
            ("The War Doctor and Nyssa of Traken", &[0x17A2]),
            ("Tormod, the Desecrator and Yoshimaru, Ever Faithful", &[0x17A3]),
            ("Vhal, Candlekeep Researcher and Dragon Cultist", &[0x17A4]),
            ("Viconia, Drow Apostate and Dragon Cultist", &[0x17A5]),
            ("Viconia, Drow Apostate and Far Traveler", &[0x17A6]),
            ("Viconia, Drow Apostate and Guild Artisan", &[0x17A7]),
            ("Volo, Itinerant Scholar and Agent of the Shadow Thieves", &[0x17A8]),
            ("Volo, Itinerant Scholar and Haunted One", &[0x17A9]),
            ("Wilson, Refined Grizzly and Agent of the Iron Throne", &[0x17AA]),
            ("Wilson, Refined Grizzly and Cloakwood Hermit", &[0x17AB]),
            ("Wilson, Refined Grizzly and Criminal Past", &[0x17AC]),
            ("Wilson, Refined Grizzly and Folk Hero", &[0x17AD]),
            ("Wilson, Refined Grizzly and Veteran Soldier", &[0x17AE]),
            ("Yidaro, Wandering Monster", &[0x17AF]),
            ("Yuriko, Hope from the Shadows", &[0x17B0]),
            ("Zara, Renegade Recruiter", &[0x17B1]),
            ("Zellix, Sanity Flayer and Feywild Visitor", &[0x17B2]),
            ("Zellix, Sanity Flayer and Inspiring Leader", &[0x17B3]),
            ("Baeloth Barrityl, Entertainer and Popular Entertainer", &[0x17B4]),
            ("Esior, Wardwing Familiar and Livio, Oathsworn Sentinel", &[0x17B5]),
            ("Laurine, the Diversion", &[0x17B6]),
            ("Gut, True Soul Zealot and Dungeon Delver", &[0x17B7]),
            ("Imoen, Mystic Trickster and Veteran Soldier", &[0x17B8]),
            ("Renari, Merchant of Marvels and Acolyte of Bahamut", &[0x17B9]),
            ("Skanos Dragonheart and Raised by Giants", &[0x17BA]),
            ("Erinis, Gloom Stalker and Acolyte of Bahamut", &[0x17BB]),
            ("Erinis, Gloom Stalker and Folk Hero", &[0x17BC]),
            ("The Fourth Doctor and Nardole, Resourceful Cyborg", &[0x17BD]),
            ("Ich-Tekik, Salvage Splicer and Livio, Oathsworn Sentinel", &[0x17BE]),
            ("The Thirteenth Doctor and Donna Noble", &[0x17BF]),
            ("The Twelfth Doctor and Ryan Sinclair", &[0x17C0]),
            ("Bruse Tarl, Boorish Herder and Ich-Tekik, Salvage Splicer", &[0x17C1]),
            ("Ich-Tekik, Salvage Splicer and Tormod, the Desecrator", &[0x17C2]),
            ("Ich-Tekik, Salvage Splicer and Keleth, Sunmane Familiar", &[0x17C3]),
            ("Bruse Tarl, Boorish Herder and Rebbec, Architect of Ascension", &[0x17C4]),
            ("Ich-Tekik, Salvage Splicer and Krark, the Thumbless", &[0x17C5]),
            ("Spider-Man 2099", &[0x17C6]),
            ("Bohn, Beguiling Balladeer", &[0x17C7]),
            ("Keiga, the Tide Star", &[0x17C8]),
            ("Golden Argosy", &[0x17C9]),
            ("Mavinda, Students' Advocate", &[0x17CA]),
            ("Esior, Wardwing Familiar and Sidar Kondo of Jamuraa", &[0x17CB]),
            ("Dargo, the Shipwrecker and Yoshimaru, Ever Faithful", &[0x17CC]),
            ("Alora, Merry Thief and Feywild Visitor", &[0x17CD]),
            ("Alora, Merry Thief and Folk Hero", &[0x17CE]),
            ("Gut, True Soul Zealot and Hardy Outlander", &[0x17CF]),
            ("Bilbo, Thief in the Night", &[0x17D0]),
            ("Bilbo, Retired Burglar", &[0x17D1]),
            ("Zurgo Bellstriker", &[0x17D2]),
            ("Bilbo Baggins, Burglar", &[0x17D3]),
            ("J. Jonah Jameson", &[0x17D4]),
            ("Frodo, Sauron's Bane", &[0x17D5]),
            ("Krark, the Thumbless and Kraum, Ludevic's Opus", &[0x17D6]),
            ("Falthis, Shadowcat Familiar and Prava of the Steel Legion", &[0x17D7]),
            ("Alena, Kessig Trapper and Ardenn, Intrepid Archaeologist", &[0x17D8]),
            ("Bruse Tarl, Boorish Herder and Ludevic, Necro-Alchemist", &[0x17D9]),
            ("Armix, Filigree Thrasher and Tana, the Bloodsower", &[0x17DA]),
            ("Esior, Wardwing Familiar and Ghost of Ramirez DePietro", &[0x17DB]),
            ("Rasaad yn Bashir and Dragon Cultist", &[0x17DC]),
            ("Ich-Tekik, Salvage Splicer and Kamahl, Heart of Krosa", &[0x17DD]),
            ("Rasaad yn Bashir and Shameless Charlatan", &[0x17DE]),
            ("Breeches, Brazen Plunderer and Vial Smasher the Fierce", &[0x17DF]),
            ("Armix, Filigree Thrasher and Slurrk, All-Ingesting", &[0x17E0]),
            ("Gilanra, Caller of Wirewood and Glacian, Powerstone Engineer", &[0x17E1]),
            ("Ich-Tekik, Salvage Splicer and Radiant, Serra Archangel", &[0x17E2]),
            ("Dargo, the Shipwrecker and Radiant, Serra Archangel", &[0x17E3]),
            ("Ardenn, Intrepid Archaeologist and Slurrk, All-Ingesting", &[0x17E4]),
            ("Dargo, the Shipwrecker and Siani, Eye of the Storm", &[0x17E5]),
            ("Lulu, Loyal Hollyphant and Far Traveler", &[0x17E6]),
            ("Rasaad yn Bashir and Flaming Fist", &[0x17E7]),
            ("Wilson, Refined Grizzly and Haunted One", &[0x17E8]),
            ("Amber Gristle O'Maul and Sword Coast Sailor", &[0x17E9]),
            ("Sarevok, Deathbringer and Agent of the Iron Throne", &[0x17EA]),
            ("Keskit, the Flesh Sculptor and Kydele, Chosen of Kruphix", &[0x17EB]),
            ("Kediss, Emberclaw Familiar and Radiant, Serra Archangel", &[0x17EC]),
            ("Vhal, Candlekeep Researcher and Far Traveler", &[0x17ED]),
            ("Erinis, Gloom Stalker and Haunted One", &[0x17EE]),
            ("Armix, Filigree Thrasher and Sakashima of a Thousand Faces", &[0x17EF]),
            ("Abdel Adrian, Gorion's Ward and Feywild Visitor", &[0x17F0]),
            ("Abdel Adrian, Gorion's Ward and Raised by Giants", &[0x17F1]),
            ("Radiant, Serra Archangel and Sengir, the Dark Baron", &[0x17F2]),
            ("Vhal, Candlekeep Researcher and Agent of the Iron Throne", &[0x17F3]),
            ("Brinelin, the Moon Kraken and Ghost of Ramirez DePietro", &[0x17F4]),
            ("Ellyn Harbreeze, Busybody and Scion of Halaster", &[0x17F5]),
            ("Gilanra, Caller of Wirewood and Reyhan, Last of the Abzan", &[0x17F6]),
            ("Akiri, Line-Slinger and Prava of the Steel Legion", &[0x17F7]),
            ("Alharu, Solemn Ritualist and Numa, Joraga Chieftain", &[0x17F8]),
            ("Breeches, Brazen Plunderer and Yoshimaru, Ever Faithful", &[0x17F9]),
            ("Sivriss, Nightmare Speaker and Veteran Soldier", &[0x17FA]),
            ("Breeches, Brazen Plunderer and Rograkh, Son of Rohgahh", &[0x17FB]),
            ("Esior, Wardwing Familiar and Ich-Tekik, Salvage Splicer", &[0x17FC]),
            ("Esior, Wardwing Familiar and Keskit, the Flesh Sculptor", &[0x17FD]),
            ("Livio, Oathsworn Sentinel and Radiant, Serra Archangel", &[0x17FE]),
            ("Halsin, Emerald Archdruid and Candlekeep Sage", &[0x17FF]),
            ("Alharu, Solemn Ritualist and Sakashima of a Thousand Faces", &[0x1800]),
            ("Eligeth, Crossroads Augur and Radiant, Serra Archangel", &[0x1801]),
            ("The Fugitive Doctor and Ace, Fearless Rebel", &[0x1802]),
            ("Ardenn, Intrepid Archaeologist and Numa, Joraga Chieftain", &[0x1803]),
            ("Armix, Filigree Thrasher and Livio, Oathsworn Sentinel", &[0x1804]),
            ("Ghost of Ramirez DePietro and Sengir, the Dark Baron", &[0x1805]),
            ("Keleth, Sunmane Familiar and Krark, the Thumbless", &[0x1806]),
            ("Numa, Joraga Chieftain and Rebbec, Architect of Ascension", &[0x1807]),
            ("Rebbec, Architect of Ascension and Siani, Eye of the Storm", &[0x1808]),
            ("Zellix, Sanity Flayer and Guild Artisan", &[0x1809]),
            ("Jaheira, Friend of the Forest and Criminal Past", &[0x180A]),
            ("Breeches, Brazen Plunderer and Kydele, Chosen of Kruphix", &[0x180B]),
            ("Alharu, Solemn Ritualist and Kediss, Emberclaw Familiar", &[0x180C]),
            ("Brinelin, the Moon Kraken and Slurrk, All-Ingesting", &[0x180D]),
            ("Zellix, Sanity Flayer and Acolyte of Bahamut", &[0x180E]),
            ("The Ninth Doctor and Nyssa of Traken", &[0x180F]),
            ("Mona Lisa, Science Geek", &[0x1810]),
            ("Alena, Kessig Trapper and Brinelin, the Moon Kraken", &[0x1811]),
            ("Akiri, Line-Slinger and Kraum, Ludevic's Opus", &[0x1812]),
            ("Tana, the Bloodsower and Vial Smasher the Fierce", &[0x1813]),
            ("Akroma, Vision of Ixidor and Siani, Eye of the Storm", &[0x1814]),
            ("Rasaad yn Bashir and Popular Entertainer", &[0x1815]),
            ("The Seventh Doctor and Vislor Turlough", &[0x1816]),
            ("Esior, Wardwing Familiar and Slurrk, All-Ingesting", &[0x1817]),
            ("Viconia, Drow Apostate and Inspiring Leader", &[0x1818]),
            ("Lulu, Loyal Hollyphant and Sword Coast Sailor", &[0x1819]),
            ("Falthis, Shadowcat Familiar and Ravos, Soultender", &[0x181A]),
            ("The Eighth Doctor and Peri Brown", &[0x181B]),
            ("Ardenn, Intrepid Archaeologist and Gilanra, Caller of Wirewood", &[0x181C]),
            ("Dargo, the Shipwrecker and Glacian, Powerstone Engineer", &[0x181D]),
            ("Alharu, Solemn Ritualist and Ich-Tekik, Salvage Splicer", &[0x181E]),
            ("The Third Doctor and Graham O'Brien", &[0x181F]),
            ("Alharu, Solemn Ritualist and Rebbec, Architect of Ascension", &[0x1820]),
            ("Armix, Filigree Thrasher and Eligeth, Crossroads Augur", &[0x1821]),
            ("Ich-Tekik, Salvage Splicer and Rograkh, Son of Rohgahh", &[0x1822]),
            ("Durnan of the Yawning Portal and Inspiring Leader", &[0x1823]),
            ("Anara, Wolvid Familiar and Siani, Eye of the Storm", &[0x1824]),
            ("Ardenn, Intrepid Archaeologist and Halana, Kessig Ranger", &[0x1825]),
            ("Rograkh, Son of Rohgahh and Siani, Eye of the Storm", &[0x1826]),
            ("Akroma, Vision of Ixidor and Krark, the Thumbless", &[0x1827]),
            ("Keskit, the Flesh Sculptor and Yoshimaru, Ever Faithful", &[0x1828]),
            ("Krark, the Thumbless and Numa, Joraga Chieftain", &[0x1829]),
            ("Malcolm, Keen-Eyed Navigator and Numa, Joraga Chieftain", &[0x182A]),
            ("Jaheira, Friend of the Forest and Hardy Outlander", &[0x182B]),
            ("The Ninth Doctor and Rose Noble", &[0x182C]),
            ("Neerdiv, Devious Diver", &[0x182D]),
            ("Daredevil, Fearless Fighter", &[0x182E]),
            ("Rhoda, Geist Avenger and Timin, Youthful Geist", &[0x182F]),
            ("Zalto, Fire Giant Duke", &[0x1830]),
            ("Venus, Torn Between Worlds", &[0x1831]),
            ("April O'Neil, Kunoichi Trainee", &[0x1832]),
            ("White Tiger, Amulet Keeper", &[0x1833]),
            ("Jurin, Leading the Charge", &[0x1834]),
            ("Bilbo, Luckwearer", &[0x1835]),
            ("Bard the Bowman", &[0x1836]),
            ("Guru Pathik", &[0x1837]),
            ("Hulk, Strongest There Is", &[0x1838]),
            ("Hulk, Brutal Brawler", &[0x1839]),
            ("Doc Aurlock, Grizzled Genius", &[0x183A]),
            ("Meneldor, Swift Savior", &[0x183B]),
            ("Leonardo, Leader in Blue", &[0x183C]),
            ("Higure, the Still Wind", &[0x183D]),
            ("Unesh, Criosphinx Sovereign", &[0x183E]),
            ("Zhuge Jin, Wu Strategist", &[0x183F]),
            ("Lightning, Security Sergeant", &[0x1840]),
            ("Dragon's Smile", &[0x1841]),
            ("Torgal, A Fine Hound", &[0x1842]),
            ("Olinda the Oblivious", &[0x1843]),
            ("Thassa, God of the Sea", &[0x1844]),
            ("The Neutrinos", &[0x1845]),
            ("Falcon and Redwing", &[0x1846]),
            ("Scarlet Spider, Ben Reilly", &[0x1847]),
            ("Darigaaz Reincarnated", &[0x1848]),
            ("Magik, Illyana Rasputin", &[0x1849]),
            ("Raph & Leo, Sibling Rivals", &[0x184A]),
            ("Nihiloor", &[0x184B]),
            ("The Ever-Changing 'Dane", &[0x184C]),
            ("Anara, Wolvid Familiar and Bruse Tarl, Boorish Herder", &[0x184D]),
            ("Anara, Wolvid Familiar and Esior, Wardwing Familiar", &[0x184E]),
            ("Anara, Wolvid Familiar and Ludevic, Necro-Alchemist", &[0x184F]),
            ("Anara, Wolvid Familiar and Slurrk, All-Ingesting", &[0x1850]),
            ("Ardenn, Intrepid Archaeologist and Katerina of Myra's Marvels", &[0x1851]),
            ("Ardenn, Intrepid Archaeologist and Sakashima of a Thousand Faces", &[0x1852]),
            ("Ardenn, Intrepid Archaeologist and Tormod, the Desecrator", &[0x1853]),
            ("Breeches, Brazen Plunderer and Slurrk, All-Ingesting", &[0x1854]),
            ("Brinelin, the Moon Kraken and Livio, Oathsworn Sentinel", &[0x1855]),
            ("Burakos, Party Leader and Passionate Archaeologist", &[0x1856]),
            ("Burakos, Party Leader and Shameless Charlatan", &[0x1857]),
            ("Dargo, the Shipwrecker and Keskit, the Flesh Sculptor", &[0x1858]),
            ("Falthis, Shadowcat Familiar and Kydele, Chosen of Kruphix", &[0x1859]),
            ("Gilanra, Caller of Wirewood and Slurrk, All-Ingesting", &[0x185A]),
            ("Halana, Kessig Ranger and Slurrk, All-Ingesting", &[0x185B]),
            ("Ikra Shidiqi, the Usurper and Radiant, Serra Archangel", &[0x185C]),
            ("Imoen, Mystic Trickster and Folk Hero", &[0x185D]),
            ("Imoen, Mystic Trickster and Guild Artisan", &[0x185E]),
            ("Kamahl, Heart of Krosa and Slurrk, All-Ingesting", &[0x185F]),
            ("Livio, Oathsworn Sentinel and Vial Smasher the Fierce", &[0x1860]),
            ("Lulu, Loyal Hollyphant and Tavern Brawler", &[0x1861]),
            ("Rasaad yn Bashir and Dungeon Delver", &[0x1862]),
            ("Silas Renn, Seeker Adept and Slurrk, All-Ingesting", &[0x1863]),
            ("Slurrk, All-Ingesting and Tevesh Szat, Doom of Fools", &[0x1864]),
            ("Slurrk, All-Ingesting and Vial Smasher the Fierce", &[0x1865]),
            ("The Eleventh Doctor and Martha Jones", &[0x1866]),
            ("The Fourth Doctor and Ian Chesterton", &[0x1867]),
            ("Abdel Adrian, Gorion's Ward and Dungeon Delver", &[0x1868]),
            ("Alora, Merry Thief and Dungeon Delver", &[0x1869]),
            ("Baeloth Barrityl, Entertainer and Dungeon Delver", &[0x186A]),
            ("Eligeth, Crossroads Augur and Kraum, Ludevic's Opus", &[0x186B]),
            ("Eligeth, Crossroads Augur and Vial Smasher the Fierce", &[0x186C]),
            ("Gale, Waterdeep Prodigy and Dungeon Delver", &[0x186D]),
            ("Ganax, Astral Hunter and Dungeon Delver", &[0x186E]),
            ("Imoen, Mystic Trickster and Candlekeep Sage", &[0x186F]),
            ("Imoen, Mystic Trickster and Clan Crafter", &[0x1870]),
            ("Imoen, Mystic Trickster and Dungeon Delver", &[0x1871]),
            ("Imoen, Mystic Trickster and Far Traveler", &[0x1872]),
            ("Imoen, Mystic Trickster and Noble Heritage", &[0x1873]),
            ("Imoen, Mystic Trickster and Passionate Archaeologist", &[0x1874]),
            ("Imoen, Mystic Trickster and Popular Entertainer", &[0x1875]),
            ("Karlach, Fury of Avernus and Dungeon Delver", &[0x1876]),
            ("Lulu, Loyal Hollyphant and Dungeon Delver", &[0x1877]),
            ("Skanos Dragonheart and Inspiring Leader", &[0x1878]),
            ("The Fourteenth Doctor and Ian Chesterton", &[0x1879]),
            ("The War Doctor and Ian Chesterton", &[0x187A]),
            ("Volo, Itinerant Scholar and Dungeon Delver", &[0x187B]),
            ("Wilson, Refined Grizzly and Acolyte of Bahamut", &[0x187C]),
            ("Alena, Kessig Trapper and Tana, the Bloodsower", &[0x187D]),
            ("Alora, Merry Thief and Clan Crafter", &[0x187E]),
            ("Anara, Wolvid Familiar and Armix, Filigree Thrasher", &[0x187F]),
            ("Armix, Filigree Thrasher and Malcolm, Keen-Eyed Navigator", &[0x1880]),
            ("Breeches, Brazen Plunderer and Keskit, the Flesh Sculptor", &[0x1881]),
            ("Breeches, Brazen Plunderer and Tevesh Szat, Doom of Fools", &[0x1882]),
            ("Erinis, Gloom Stalker and Agent of the Iron Throne", &[0x1883]),
            ("Erinis, Gloom Stalker and Cloakwood Hermit", &[0x1884]),
            ("Falthis, Shadowcat Familiar and Kodama of the East Tree", &[0x1885]),
            ("Falthis, Shadowcat Familiar and Slurrk, All-Ingesting", &[0x1886]),
            ("Ghost of Ramirez DePietro and Halana, Kessig Ranger", &[0x1887]),
            ("Ghost of Ramirez DePietro and Yoshimaru, Ever Faithful", &[0x1888]),
            ("Ikra Shidiqi, the Usurper and Kediss, Emberclaw Familiar", &[0x1889]),
            ("Kodama of the East Tree and Slurrk, All-Ingesting", &[0x188A]),
            ("Ludevic, Necro-Alchemist and Numa, Joraga Chieftain", &[0x188B]),
            ("The Ninth Doctor and Barbara Wright", &[0x188C]),
            ("The Seventh Doctor and Romana II", &[0x188D]),
            ("The Third Doctor and Ace, Fearless Rebel", &[0x188E]),
            ("Alena, Kessig Trapper and Slurrk, All-Ingesting", &[0x188F]),
            ("Halana, Kessig Ranger and Krark, the Thumbless", &[0x1890]),
            ("Halsin, Emerald Archdruid and Tavern Brawler", &[0x1891]),
            ("Krark, the Thumbless and Slurrk, All-Ingesting", &[0x1892]),
            ("Kraum, Ludevic's Opus and Slurrk, All-Ingesting", &[0x1893]),
            ("Ludevic, Necro-Alchemist and Slurrk, All-Ingesting", &[0x1894]),
            ("Lulu, Loyal Hollyphant and Candlekeep Sage", &[0x1895]),
            ("Lulu, Loyal Hollyphant and Veteran Soldier", &[0x1896]),
            ("Sivriss, Nightmare Speaker and Inspiring Leader", &[0x1897]),
            ("The Fifth Doctor and Graham O'Brien", &[0x1898]),
            ("The Fugitive Doctor and Nyssa of Traken", &[0x1899]),
            ("The Second Doctor and Bill Potts", &[0x189A]),
            ("The Third Doctor and Donna Noble", &[0x189B]),
            ("Brinelin, the Moon Kraken and Ishai, Ojutai Dragonspeaker", &[0x189C]),
            ("Brinelin, the Moon Kraken and Kamahl, Heart of Krosa", &[0x189D]),
            ("Brinelin, the Moon Kraken and Toggo, Goblin Weaponsmith", &[0x189E]),
            ("Ellyn Harbreeze, Busybody and Haunted One", &[0x189F]),
            ("Glacian, Powerstone Engineer and Nadier, Agent of the Duskenel", &[0x18A0]),
            ("Keleth, Sunmane Familiar and Kodama of the East Tree", &[0x18A1]),
            ("Nadier, Agent of the Duskenel and Rebbec, Architect of Ascension", &[0x18A2]),
            ("Shadowheart, Dark Justiciar and Haunted One", &[0x18A3]),
            ("The Ninth Doctor and K-9, Mark I", &[0x18A4]),
            ("Vhal, Candlekeep Researcher and Dungeon Delver", &[0x18A5]),
            ("Zellix, Sanity Flayer and Dragon Cultist", &[0x18A6]),
            ("Prowler, Misguided Mentor", &[0x18A7]),
            ("Bruse Tarl, Boorish Herder and Yoshimaru, Ever Faithful", &[0x18A8]),
            ("Bruse Tarl, Boorish Herder and Kydele, Chosen of Kruphix", &[0x18A9]),
            ("The Ninth Doctor and Rose Tyler", &[0x18AA]),
            ("The Ninth Doctor and Susan Foreman", &[0x18AB]),
            ("Bruse Tarl, Boorish Herder and Gilanra, Caller of Wirewood", &[0x18AC]),
            ("Jaheira, Friend of the Forest and Passionate Archaeologist", &[0x18AD]),
            ("Gilanra, Caller of Wirewood and Numa, Joraga Chieftain", &[0x18AE]),
            ("Miara, Thorn of the Glade and Tevesh Szat, Doom of Fools", &[0x18AF]),
            ("The Tenth Doctor and Sarah Jane Smith", &[0x18B0]),
            ("The Twelfth Doctor and Barbara Wright", &[0x18B1]),
            ("The Eleventh Doctor and K-9, Mark I", &[0x18B2]),
            ("The Fourteenth Doctor and Amy Pond", &[0x18B3]),
            ("Breeches, Brazen Plunderer and Kodama of the East Tree", &[0x18B4]),
            ("Halsin, Emerald Archdruid and Folk Hero", &[0x18B5]),
            ("The Ninth Doctor and Sarah Jane Smith", &[0x18B6]),
            ("Erinis, Gloom Stalker and Passionate Archaeologist", &[0x18B7]),
            ("Halsin, Emerald Archdruid and Shameless Charlatan", &[0x18B8]),
            ("Halana, Kessig Ranger and Miara, Thorn of the Glade", &[0x18B9]),
            ("The Fifteenth Doctor and Ryan Sinclair", &[0x18BA]),
            ("The War Doctor and Barbara Wright", &[0x18BB]),
            ("Prava of the Steel Legion and Radiant, Serra Archangel", &[0x18BC]),
            ("Ich-Tekik, Salvage Splicer and Tevesh Szat, Doom of Fools", &[0x18BD]),
            ("Gut, True Soul Zealot and Passionate Archaeologist", &[0x18BE]),
            ("Livaan, Cultist of Tiamat and Dungeon Delver", &[0x18BF]),
            ("Breeches, Brazen Plunderer and Bruse Tarl, Boorish Herder", &[0x18C0]),
            ("The Fifth Doctor and Nyssa of Traken", &[0x18C1]),
            ("Gilanra, Caller of Wirewood and Kediss, Emberclaw Familiar", &[0x18C2]),
            ("Katerina of Myra's Marvels and Radiant, Serra Archangel", &[0x18C3]),
            ("Breeches, Brazen Plunderer and Livio, Oathsworn Sentinel", &[0x18C4]),
            ("Ghost of Ramirez DePietro and Toggo, Goblin Weaponsmith", &[0x18C5]),
            ("Numa, Joraga Chieftain and Silas Renn, Seeker Adept", &[0x18C6]),
            ("Hazoret the Fervent", &[0x18C7]),
            ("Ludevic, Necro-Alchemist and Vial Smasher the Fierce", &[0x18C8]),
            ("Vhal, Candlekeep Researcher and Raised by Giants", &[0x18C9]),
            ("Esior, Wardwing Familiar and Falthis, Shadowcat Familiar", &[0x18CA]),
            ("Burakos, Party Leader and Agent of the Iron Throne", &[0x18CB]),
            ("Shadowheart, Dark Justiciar and Candlekeep Sage", &[0x18CC]),
            ("Skanos Dragonheart and Hardy Outlander", &[0x18CD]),
            ("The Ninth Doctor and Tegan Jovanka", &[0x18CE]),
            ("Abdel Adrian, Gorion's Ward and Sword Coast Sailor", &[0x18CF]),
            ("Ghost of Ramirez DePietro and Tana, the Bloodsower", &[0x18D0]),
            ("Abdel Adrian, Gorion's Ward and Guild Artisan", &[0x18D1]),
            ("Gale, Waterdeep Prodigy and Street Urchin", &[0x18D2]),
            ("The Ninth Doctor and Peri Brown", &[0x18D3]),
            ("The Ninth Doctor and Romana II", &[0x18D4]),
            ("Katerina of Myra's Marvels and Siani, Eye of the Storm", &[0x18D5]),
            ("Imoen, Mystic Trickster and Dragon Cultist", &[0x18D6]),
            ("Ellyn Harbreeze, Busybody and Passionate Archaeologist", &[0x18D7]),
            ("Shadowheart, Dark Justiciar and Dragon Cultist", &[0x18D8]),
            ("Francisco, Fowl Marauder and Ludevic, Necro-Alchemist", &[0x18D9]),
            ("Kediss, Emberclaw Familiar and Kraum, Ludevic's Opus", &[0x18DA]),
            ("Ellyn Harbreeze, Busybody and Far Traveler", &[0x18DB]),
            ("Akroma, Vision of Ixidor and Francisco, Fowl Marauder", &[0x18DC]),
            ("Imoen, Mystic Trickster and Street Urchin", &[0x18DD]),
            ("Sivriss, Nightmare Speaker and Tavern Brawler", &[0x18DE]),
            ("Chromium", &[0x18DF]),
            ("Ikra Shidiqi, the Usurper and Livio, Oathsworn Sentinel", &[0x18E0]),
            ("Abdel Adrian, Gorion's Ward and Folk Hero", &[0x18E1]),
            ("Kediss, Emberclaw Familiar and Toggo, Goblin Weaponsmith", &[0x18E2]),
            ("Anara, Wolvid Familiar and Sakashima of a Thousand Faces", &[0x18E3]),
            ("Viconia, Drow Apostate and Shameless Charlatan", &[0x18E4]),
            ("Kraum, Ludevic's Opus and Prava of the Steel Legion", &[0x18E5]),
            ("Rograkh, Son of Rohgahh and Slurrk, All-Ingesting", &[0x18E6]),
            ("Alena, Kessig Trapper and Krark, the Thumbless", &[0x18E7]),
            ("Durnan of the Yawning Portal and Cultist of the Absolute", &[0x18E8]),
            ("Viconia, Drow Apostate and Haunted One", &[0x18E9]),
            ("Francisco, Fowl Marauder and Siani, Eye of the Storm", &[0x18EA]),
            ("Lulu, Loyal Hollyphant and Passionate Archaeologist", &[0x18EB]),
            ("Alora, Merry Thief and Cultist of the Absolute", &[0x18EC]),
            ("Keleth, Sunmane Familiar and Livio, Oathsworn Sentinel", &[0x18ED]),
            ("Viconia, Drow Apostate and Noble Heritage", &[0x18EE]),
            ("Brinelin, the Moon Kraken and Tymna the Weaver", &[0x18EF]),
            ("Bruse Tarl, Boorish Herder and Livio, Oathsworn Sentinel", &[0x18F0]),
            ("Sivriss, Nightmare Speaker and Candlekeep Sage", &[0x18F1]),
            ("The Thirteenth Doctor and Graham O'Brien", &[0x18F2]),
            ("Keleth, Sunmane Familiar and Radiant, Serra Archangel", &[0x18F3]),
            ("Falthis, Shadowcat Familiar and Reyhan, Last of the Abzan", &[0x18F4]),
            ("Alharu, Solemn Ritualist and Ikra Shidiqi, the Usurper", &[0x18F5]),
            ("Brinelin, the Moon Kraken and Sengir, the Dark Baron", &[0x18F6]),
            ("The Seventh Doctor and Tegan Jovanka", &[0x18F7]),
            ("The First Doctor and K-9, Mark I", &[0x18F8]),
            ("The Second Doctor and Jo Grant", &[0x18F9]),
            ("Miara, Thorn of the Glade and Reyhan, Last of the Abzan", &[0x18FA]),
            ("Keleth, Sunmane Familiar and Siani, Eye of the Storm", &[0x18FB]),
            ("Alena, Kessig Trapper and Breeches, Brazen Plunderer", &[0x18FC]),
            ("Anara, Wolvid Familiar and Tormod, the Desecrator", &[0x18FD]),
            ("Ellyn Harbreeze, Busybody and Veteran Soldier", &[0x18FE]),
            ("The First Doctor and Ace, Fearless Rebel", &[0x18FF]),
            ("Alena, Kessig Trapper and Eligeth, Crossroads Augur", &[0x1900]),
            ("Dargo, the Shipwrecker and Livio, Oathsworn Sentinel", &[0x1901]),
            ("Eligeth, Crossroads Augur and Silas Renn, Seeker Adept", &[0x1902]),
            ("Ludevic, Necro-Alchemist and Radiant, Serra Archangel", &[0x1903]),
            ("Numa, Joraga Chieftain and Vial Smasher the Fierce", &[0x1904]),
            ("Gilanra, Caller of Wirewood and Siani, Eye of the Storm", &[0x1905]),
            ("Alena, Kessig Trapper and Keskit, the Flesh Sculptor", &[0x1906]),
            ("Breeches, Brazen Plunderer and Brinelin, the Moon Kraken", &[0x1907]),
            ("Halana, Kessig Ranger and Prava of the Steel Legion", &[0x1908]),
            ("Alena, Kessig Trapper and Keleth, Sunmane Familiar", &[0x1909]),
            ("Brinelin, the Moon Kraken and Rebbec, Architect of Ascension", &[0x190A]),
            ("Nadier, Agent of the Duskenel and Yoshimaru, Ever Faithful", &[0x190B]),
            ("Ardenn, Intrepid Archaeologist and Eligeth, Crossroads Augur", &[0x190C]),
            ("Zellix, Sanity Flayer and Dungeon Delver", &[0x190D]),
            ("The Ninth Doctor and Yasmin Khan", &[0x190E]),
            ("Alena, Kessig Trapper and Yoshimaru, Ever Faithful", &[0x190F]),
            ("Kediss, Emberclaw Familiar and Livio, Oathsworn Sentinel", &[0x1910]),
            ("Akroma, Vision of Ixidor and Breeches, Brazen Plunderer", &[0x1911]),
            ("Vhal, Candlekeep Researcher and Popular Entertainer", &[0x1912]),
            ("Siani, Eye of the Storm and Tana, the Bloodsower", &[0x1913]),
            ("Numa, Joraga Chieftain and Sakashima of a Thousand Faces", &[0x1914]),
            ("Glacian, Powerstone Engineer and Ishai, Ojutai Dragonspeaker", &[0x1915]),
            ("Glacian, Powerstone Engineer and Prava of the Steel Legion", &[0x1916]),
            ("Imoen, Mystic Trickster and Sword Coast Sailor", &[0x1917]),
            ("Skanos Dragonheart and Far Traveler", &[0x1918]),
            ("The Eleventh Doctor and Romana II", &[0x1919]),
            ("Rebbec, Architect of Ascension and Sidar Kondo of Jamuraa", &[0x191A]),
            ("Ghost of Ramirez DePietro and Livio, Oathsworn Sentinel", &[0x191B]),
            ("Hama Pashar, Ruin Seeker", &[0x191C]),
            ("Moon-Boy, Dino Rider", &[0x191D]),
            ("Francisco, Fowl Marauder and Ghost of Ramirez DePietro", &[0x191E]),
            ("Halana, Kessig Ranger and Silas Renn, Seeker Adept", &[0x191F]),
            ("Rograkh, Son of Rohgahh and Tormod, the Desecrator", &[0x1920]),
            ("Falthis, Shadowcat Familiar and Sidar Kondo of Jamuraa", &[0x1921]),
            ("Alora, Merry Thief and Street Urchin", &[0x1922]),
            ("Sarevok, Deathbringer and Scion of Halaster", &[0x1923]),
            ("Akroma, Vision of Ixidor and Ludevic, Necro-Alchemist", &[0x1924]),
            ("Vhal, Candlekeep Researcher and Shameless Charlatan", &[0x1925]),
            ("Katerina of Myra's Marvels and Tevesh Szat, Doom of Fools", &[0x1926]),
            ("Kediss, Emberclaw Familiar and Miara, Thorn of the Glade", &[0x1927]),
            ("Slinn Voda, the Rising Deep", &[0x1928]),
            ("Rilsa Rael, Kingpin", &[0x1929]),
            ("Akroma, Vision of Ixidor and Rograkh, Son of Rohgahh", &[0x192A]),
            ("Akroma, Vision of Ixidor and Falthis, Shadowcat Familiar", &[0x192B]),
            ("Imoen, Mystic Trickster and Haunted One", &[0x192C]),
            ("The Second Doctor and Amy Pond", &[0x192D]),
            ("Ishai, Ojutai Dragonspeaker and Miara, Thorn of the Glade", &[0x192E]),
            ("Nadier, Agent of the Duskenel and Rograkh, Son of Rohgahh", &[0x192F]),
            ("The Twelfth Doctor and Adric, Mathematical Genius", &[0x1930]),
            ("Rasaad yn Bashir and Agent of the Shadow Thieves", &[0x1931]),
            ("The Twelfth Doctor and Sarah Jane Smith", &[0x1932]),
            ("Rasaad yn Bashir and Cultist of the Absolute", &[0x1933]),
            ("Safana, Calimport Cutthroat and Passionate Archaeologist", &[0x1934]),
            ("Safana, Calimport Cutthroat and Dragon Cultist", &[0x1935]),
            ("Safana, Calimport Cutthroat and Dungeon Delver", &[0x1936]),
            ("Safana, Calimport Cutthroat and Guild Artisan", &[0x1937]),
            ("Imoen, Mystic Trickster and Scion of Halaster", &[0x1938]),
            ("Safana, Calimport Cutthroat and Clan Crafter", &[0x1939]),
            ("Safana, Calimport Cutthroat and Street Urchin", &[0x193A]),
            ("Safana, Calimport Cutthroat and Folk Hero", &[0x193B]),
            ("Imoen, Mystic Trickster and Cultist of the Absolute", &[0x193C]),
            ("Safana, Calimport Cutthroat and Flaming Fist", &[0x193D]),
            ("The Second Doctor and Dan Lewis", &[0x193E]),
            ("Sivriss, Nightmare Speaker and Street Urchin", &[0x193F]),
            ("The Eighth Doctor and Vislor Turlough", &[0x1940]),
            ("Ardenn, Intrepid Archaeologist and Nadier, Agent of the Duskenel", &[0x1941]),
            ("Erinis, Gloom Stalker and Cultist of the Absolute", &[0x1942]),
            ("Akroma, Vision of Ixidor and Halana, Kessig Ranger", &[0x1943]),
            ("Ardenn, Intrepid Archaeologist and Ravos, Soultender", &[0x1944]),
            ("Alharu, Solemn Ritualist and Gilanra, Caller of Wirewood", &[0x1945]),
            ("Gwen Stacy", &[0x1946]),
            ("Malcator, Purity Overseer", &[0x1947]),
            ("Jerren, Corrupted Bishop", &[0x1948]),
            ("Hama, the Bloodbender", &[0x1949]),
            ("O'aka, Traveling Merchant", &[0x194A]),
            ("Gale, Waterdeep Prodigy and Noble Heritage", &[0x194B]),
            ("The Eighth Doctor and Ian Chesterton", &[0x194C]),
            ("The Eighth Doctor and Barbara Wright", &[0x194D]),
            ("Alharu, Solemn Ritualist and Ghost of Ramirez DePietro", &[0x194E]),
            ("Vhal, Candlekeep Researcher and Acolyte of Bahamut", &[0x194F]),
            ("The First Doctor and Ian Chesterton", &[0x1950]),
            ("Jem Lightfoote, Sky Explorer", &[0x1951]),
            ("The Second Doctor and Donna Noble", &[0x1952]),
            ("Ghost of Ramirez DePietro and Ishai, Ojutai Dragonspeaker", &[0x1953]),
            ("Vega, the Watcher", &[0x1954]),
            ("Winter Soldier, Icy Assassin", &[0x1955]),
            ("Isareth the Awakener", &[0x1956]),
            ("Barrowin of Clan Undurr", &[0x1957]),
            ("Vhal, Candlekeep Researcher and Noble Heritage", &[0x1958]),
            ("Shadowheart, Dark Justiciar and Dungeon Delver", &[0x1959]),
            ("Safana, Calimport Cutthroat and Far Traveler", &[0x195A]),
            ("Ghost of Ramirez DePietro and Ikra Shidiqi, the Usurper", &[0x195B]),
            ("Imoen, Mystic Trickster and Agent of the Shadow Thieves", &[0x195C]),
            ("Safana, Calimport Cutthroat and Agent of the Iron Throne", &[0x195D]),
            ("Safana, Calimport Cutthroat and Noble Heritage", &[0x195E]),
            ("Safana, Calimport Cutthroat and Sword Coast Sailor", &[0x195F]),
            ("Gilanra, Caller of Wirewood and Silas Renn, Seeker Adept", &[0x1960]),
            ("Baeloth Barrityl, Entertainer and Feywild Visitor", &[0x1961]),
            ("The Tenth Doctor and Ryan Sinclair", &[0x1962]),
            ("Ghost of Ramirez DePietro and Silas Renn, Seeker Adept", &[0x1963]),
            ("Burakos, Party Leader and Criminal Past", &[0x1964]),
            ("Lae'zel, Vlaakith's Champion and Cloakwood Hermit", &[0x1965]),
            ("Imoen, Mystic Trickster and Agent of the Iron Throne", &[0x1966]),
            ("The Eighth Doctor and Ryan Sinclair", &[0x1967]),
            ("The War Doctor and Sarah Jane Smith", &[0x1968]),
            ("Skanos Dragonheart and Passionate Archaeologist", &[0x1969]),
            ("Amber Gristle O'Maul and Haunted One", &[0x196A]),
            ("Durnan of the Yawning Portal and Veteran Soldier", &[0x196B]),
            ("Pizza Face, Gastromancer", &[0x196C]),
            ("Varis, Silverymoon Ranger", &[0x196D]),
            ("Michelangelo, the Heart and Splinter, the Mentor", &[0x196E]),
            ("Jaheira, Friend of the Forest and Dungeon Delver", &[0x196F]),
            ("Safana, Calimport Cutthroat and Acolyte of Bahamut", &[0x1970]),
            ("The War Doctor and Bill Potts", &[0x1971]),
            ("Safana, Calimport Cutthroat and Raised by Giants", &[0x1972]),
            ("Wilson, Refined Grizzly and Dungeon Delver", &[0x1973]),
            ("The War Doctor and Rose Tyler", &[0x1974]),
            ("The Twelfth Doctor and Rose Tyler", &[0x1975]),
            ("Imoen, Mystic Trickster and Master Chef", &[0x1976]),
            ("Imoen, Mystic Trickster and Raised by Giants", &[0x1977]),
            ("Safana, Calimport Cutthroat and Master Chef", &[0x1978]),
            ("April O'Neil, Live on the Scene and Splinter, the Mentor", &[0x1979]),
            ("Alora, Merry Thief and Tavern Brawler", &[0x197A]),
            ("Safana, Calimport Cutthroat and Agent of the Shadow Thieves", &[0x197B]),
            ("The First Doctor and Barbara Wright", &[0x197C]),
            ("Armix, Filigree Thrasher and Breeches, Brazen Plunderer", &[0x197D]),
            ("Eligeth, Crossroads Augur and Yoshimaru, Ever Faithful", &[0x197E]),
            ("The Fugitive Doctor and Ian Chesterton", &[0x197F]),
            ("The Ur-Sphinx", &[0x1980]),
            ("Ultron the Annihilator", &[0x1981]),
            ("Uldaros Theorix", &[0x1982]),
            ("Ith, High Arcanist", &[0x1983]),
            ("Alaundo the Seer", &[0x1984]),
            ("The Ninth Doctor and Graham O'Brien", &[0x1985]),
            ("The Thirteenth Doctor and K-9, Mark I", &[0x1986]),
            ("Radiant, Serra Archangel and Rograkh, Son of Rohgahh", &[0x1987]),
            ("The Eleventh Doctor and Leela, Sevateem Warrior", &[0x1988]),
            ("Glacian, Powerstone Engineer and Tevesh Szat, Doom of Fools", &[0x1989]),
            ("Halsin, Emerald Archdruid and Scion of Halaster", &[0x198A]),
            ("Siani, Eye of the Storm and Thrasios, Triton Hero", &[0x198B]),
            ("The Twelfth Doctor and Amy Pond", &[0x198C]),
            ("Glóin, Dwarf Emissary", &[0x198D]),
            ("The Sixth Doctor and Dan Lewis", &[0x198E]),
            ("Durnan of the Yawning Portal and Dungeon Delver", &[0x198F]),
            ("The Fifteenth Doctor and Ian Chesterton", &[0x1990]),
            ("Lae'zel, Vlaakith's Champion and Flaming Fist", &[0x1991]),
            ("Ardenn, Intrepid Archaeologist and Breeches, Brazen Plunderer", &[0x1992]),
            ("Dargo, the Shipwrecker and Slurrk, All-Ingesting", &[0x1993]),
            ("The Fifteenth Doctor and Romana II", &[0x1994]),
            ("Skanos Dragonheart and Acolyte of Bahamut", &[0x1995]),
            ("Skanos Dragonheart and Candlekeep Sage", &[0x1996]),
            ("Abdel Adrian, Gorion's Ward and Veteran Soldier", &[0x1997]),
            ("Alena, Kessig Trapper and Tymna the Weaver", &[0x1998]),
            ("Alora, Merry Thief and Noble Heritage", &[0x1999]),
            ("Falthis, Shadowcat Familiar and Tormod, the Desecrator", &[0x199A]),
            ("Gilanra, Caller of Wirewood and Radiant, Serra Archangel", &[0x199B]),
            ("Glacian, Powerstone Engineer and Siani, Eye of the Storm", &[0x199C]),
            ("Halana, Kessig Ranger and Nadier, Agent of the Duskenel", &[0x199D]),
            ("Halana, Kessig Ranger and Radiant, Serra Archangel", &[0x199E]),
            ("Ich-Tekik, Salvage Splicer and Vial Smasher the Fierce", &[0x199F]),
            ("Jeska, Thrice Reborn and Vial Smasher the Fierce", &[0x19A0]),
            ("Kydele, Chosen of Kruphix and Radiant, Serra Archangel", &[0x19A1]),
            ("Sarevok, Deathbringer and Cloakwood Hermit", &[0x19A2]),
            ("The Thirteenth Doctor and Jo Grant", &[0x19A3]),
            ("Viconia, Drow Apostate and Street Urchin", &[0x19A4]),
            ("Anara, Wolvid Familiar and Eligeth, Crossroads Augur", &[0x19A5]),
            ("Breeches, Brazen Plunderer and Nadier, Agent of the Duskenel", &[0x19A6]),
            ("Brinelin, the Moon Kraken and Ravos, Soultender", &[0x19A7]),
            ("Eligeth, Crossroads Augur and Keleth, Sunmane Familiar", &[0x19A8]),
            ("Eligeth, Crossroads Augur and Miara, Thorn of the Glade", &[0x19A9]),
            ("Francisco, Fowl Marauder and Miara, Thorn of the Glade", &[0x19AA]),
            ("Halana, Kessig Ranger and Kediss, Emberclaw Familiar", &[0x19AB]),
            ("Halsin, Emerald Archdruid and Dungeon Delver", &[0x19AC]),
            ("Halsin, Emerald Archdruid and Sword Coast Sailor", &[0x19AD]),
            ("Imoen, Mystic Trickster and Acolyte of Bahamut", &[0x19AE]),
            ("Imoen, Mystic Trickster and Criminal Past", &[0x19AF]),
            ("Imoen, Mystic Trickster and Feywild Visitor", &[0x19B0]),
            ("Kodama of the East Tree and Siani, Eye of the Storm", &[0x19B1]),
            ("Lulu, Loyal Hollyphant and Dragon Cultist", &[0x19B2]),
            ("Rasaad yn Bashir and Agent of the Iron Throne", &[0x19B3]),
            ("Sarevok, Deathbringer and Acolyte of Bahamut", &[0x19B4]),
            ("The Fifteenth Doctor and Martha Jones", &[0x19B5]),
            ("The First Doctor and Jo Grant", &[0x19B6]),
            ("The First Doctor and Romana II", &[0x19B7]),
            ("The Fugitive Doctor and Rose Noble", &[0x19B8]),
            ("The Second Doctor and Ian Chesterton", &[0x19B9]),
            ("Viconia, Drow Apostate and Popular Entertainer", &[0x19BA]),
            ("Akroma, Vision of Ixidor and Keskit, the Flesh Sculptor", &[0x19BB]),
            ("Alharu, Solemn Ritualist and Ardenn, Intrepid Archaeologist", &[0x19BC]),
            ("Amber Gristle O'Maul and Candlekeep Sage", &[0x19BD]),
            ("Eligeth, Crossroads Augur and Toggo, Goblin Weaponsmith", &[0x19BE]),
            ("Erinis, Gloom Stalker and Dungeon Delver", &[0x19BF]),
            ("Falthis, Shadowcat Familiar and Siani, Eye of the Storm", &[0x19C0]),
            ("Ghost of Ramirez DePietro and Nadier, Agent of the Duskenel", &[0x19C1]),
            ("Metalhead", &[0x19C2]),
            ("Radiant, Serra Archangel and Silas Renn, Seeker Adept", &[0x19C3]),
            ("Rebbec, Architect of Ascension and Tana, the Bloodsower", &[0x19C4]),
            ("Ronin, Shadow Stalker", &[0x19C5]),
            ("Safana, Calimport Cutthroat and Veteran Soldier", &[0x19C6]),
            ("Sarevok, Deathbringer and Hardy Outlander", &[0x19C7]),
            ("Sengir, the Dark Baron and Toggo, Goblin Weaponsmith", &[0x19C8]),
            ("Shadowheart, Dark Justiciar and Agent of the Shadow Thieves", &[0x19C9]),
            ("Siani, Eye of the Storm and Sidar Kondo of Jamuraa", &[0x19CA]),
            ("Skanos Dragonheart and Dungeon Delver", &[0x19CB]),
            ("The Ninth Doctor and Dan Lewis", &[0x19CC]),
            ("The Tenth Doctor and Nardole, Resourceful Cyborg", &[0x19CD]),
            ("The Thirteenth Doctor and Tegan Jovanka", &[0x19CE]),
            ("U.S.Agent, John Walker", &[0x19CF]),
            ("Viconia, Drow Apostate and Dungeon Delver", &[0x19D0]),
            ("Bruse Tarl, Boorish Herder and Siani, Eye of the Storm", &[0x19D1]),
            ("Dargo, the Shipwrecker and Keleth, Sunmane Familiar", &[0x19D2]),
            ("Ellyn Harbreeze, Busybody and Dungeon Delver", &[0x19D3]),
            ("Francisco, Fowl Marauder and Silas Renn, Seeker Adept", &[0x19D4]),
            ("Gale, Waterdeep Prodigy and Veteran Soldier", &[0x19D5]),
            ("Ganax, Astral Hunter and Hardy Outlander", &[0x19D6]),
            ("Keleth, Sunmane Familiar and Kraum, Ludevic's Opus", &[0x19D7]),
            ("Ms. Marvel, Elastic Ally", &[0x19D8]),
            ("The Eleventh Doctor and Ian Chesterton", &[0x19D9]),
            ("The Ninth Doctor and Ian Chesterton", &[0x19DA]),
            ("The Second Doctor and Barbara Wright", &[0x19DB]),
            ("The Third Doctor and Ian Chesterton", &[0x19DC]),
            ("Carnage, Crimson Chaos", &[0x19DD]),
            ("Esior, Wardwing Familiar and Tevesh Szat, Doom of Fools", &[0x19DE]),
            ("Falthis, Shadowcat Familiar and Malcolm, Keen-Eyed Navigator", &[0x19DF]),
            ("Ganax, Astral Hunter and Shameless Charlatan", &[0x19E0]),
            ("Green Goblin, Revenant", &[0x19E1]),
            ("Lae'zel, Vlaakith's Champion and Shameless Charlatan", &[0x19E2]),
            ("Lulu, Loyal Hollyphant and Shameless Charlatan", &[0x19E3]),
            ("Rowan Kenrith and Will Kenrith", &[0x19E4]),
            ("The Twelfth Doctor and Ian Chesterton", &[0x19E5]),
            ("Ant-Man, Colony Commander", &[0x19E6]),
            ("Baeloth Barrityl, Entertainer and Street Urchin", &[0x19E7]),
            ("Beast, Erudite Aerialist", &[0x19E8]),
            ("Keskit, the Flesh Sculptor and Reyhan, Last of the Abzan", &[0x19E9]),
            ("Safana, Calimport Cutthroat and Scion of Halaster", &[0x19EA]),
            ("The Eighth Doctor and Nardole, Resourceful Cyborg", &[0x19EB]),
            ("The Fifth Doctor and Barbara Wright", &[0x19EC]),
            ("Akroma, Vision of Ixidor and Glacian, Powerstone Engineer", &[0x19ED]),
            ("Alena, Kessig Trapper and Ghost of Ramirez DePietro", &[0x19EE]),
            ("Amy Pond and Rory Williams", &[0x19EF]),
            ("Glacian, Powerstone Engineer and Kydele, Chosen of Kruphix", &[0x19F0]),
            ("Halsin, Emerald Archdruid and Far Traveler", &[0x19F1]),
            ("Jhoira of the Ghitu", &[0x19F2]),
            ("Miara, Thorn of the Glade and The Prismatic Piper", &[0x19F3]),
            ("The Eleventh Doctor and Amy Pond", &[0x19F4]),
            ("The Tenth Doctor and Adric, Mathematical Genius", &[0x19F5]),
            ("The Tenth Doctor and Amy Pond", &[0x19F6]),
            ("The Tenth Doctor and Donna Noble", &[0x19F7]),
            ("The Tenth Doctor and Graham O'Brien", &[0x19F8]),
            ("The Tenth Doctor and Jamie McCrimmon", &[0x19F9]),
            ("The Tenth Doctor and K-9, Mark I", &[0x19FA]),
            ("The Tenth Doctor and Romana II", &[0x19FB]),
            ("The Tenth Doctor and Tegan Jovanka", &[0x19FC]),
            ("Alena, Kessig Trapper and Rograkh, Son of Rohgahh", &[0x19FD]),
            ("Brinelin, the Moon Kraken and Reyhan, Last of the Abzan", &[0x19FE]),
            ("Gale, Waterdeep Prodigy and Guild Artisan", &[0x19FF]),
            ("Rograkh, Son of Rohgahh and Sakashima of a Thousand Faces", &[0x1A00]),
            ("The Eighth Doctor and Ace, Fearless Rebel", &[0x1A01]),
            ("The Eleventh Doctor and Rose Tyler", &[0x1A02]),
            ("The Ninth Doctor and Amy Pond", &[0x1A03]),
            ("The Thirteenth Doctor and Rose Tyler", &[0x1A04]),
            ("Tui and La, Moon and Ocean", &[0x1A05]),
            ("Viconia, Drow Apostate and Candlekeep Sage", &[0x1A06]),
            ("Volo, Itinerant Scholar and Guild Artisan", &[0x1A07]),
            ("Don & Raph, Hard Science", &[0x1A08]),
            ("Donatello, the Brains and Raphael, the Muscle", &[0x1A09]),
            ("The Fifteenth Doctor and Donna Noble", &[0x1A0A]),
            ("Akiri, Line-Slinger and Slurrk, All-Ingesting", &[0x1A0B]),
            ("Durnan of the Yawning Portal and Haunted One", &[0x1A0C]),
            ("Francisco, Fowl Marauder and Kodama of the East Tree", &[0x1A0D]),
            ("Francisco, Fowl Marauder and Kydele, Chosen of Kruphix", &[0x1A0E]),
            ("Francisco, Fowl Marauder and Reyhan, Last of the Abzan", &[0x1A0F]),
            ("Kraum, Ludevic's Opus and Silas Renn, Seeker Adept", &[0x1A10]),
            ("The Fourteenth Doctor and Peri Brown", &[0x1A11]),
            ("The Sixth Doctor and Vislor Turlough", &[0x1A12]),
            ("Tony Stark", &[0x1A13]),
            ("Nicanzil, Current Conductor", &[0x1A14]),
            ("Rankle and Torbran", &[0x1A15]),
            ("Kellan, Daring Traveler", &[0x1A16]),
            ("Odric, Blood-Cursed", &[0x1A17]),
            ("Yedora, Grave Gardener", &[0x1A18]),
            ("Dwalin, Weaponmaster", &[0x1A19]),
            ("Thorin, Mountain-king", &[0x1A1A]),
            ("Cyclonus, the Saboteur", &[0x1A1B]),
            ("Dáin Ironfoot", &[0x1A1C]),
            ("Thorin, Company's Leader", &[0x1A1D]),
            ("Bombur, Gentle Dreamer", &[0x1A1E]),
            ("Tetsuo, Imperial Champion", &[0x1A1F]),
            ("Graviton, Fundamental Force", &[0x1A20]),
            ("Breeches, Brazen Plunderer and Halana, Kessig Ranger", &[0x1A21]),
            ("Keskit, the Flesh Sculptor and Malcolm, Keen-Eyed Navigator", &[0x1A22]),
            ("Livio, Oathsworn Sentinel and Miara, Thorn of the Glade", &[0x1A23]),
            ("Mabel, Bitter Recluse", &[0x1A24]),
            ("Malcolm, Keen-Eyed Navigator and Slurrk, All-Ingesting", &[0x1A25]),
            ("Miara, Thorn of the Glade and Nadier, Agent of the Duskenel", &[0x1A26]),
            ("Sivriss, Nightmare Speaker and Haunted One", &[0x1A27]),
            ("The Eighth Doctor and Adric, Mathematical Genius", &[0x1A28]),
            ("Wyll, Blade of Frontiers and Haunted One", &[0x1A29]),
            ("Obeka, Brute Chronologist", &[0x1A2A]),
            ("Araumi of the Dead Tide", &[0x1A2B]),
            ("Gandalf of the Secret Fire", &[0x1A2C]),
            ("Giott, King of the Dwarves", &[0x1A2D]),
            ("Absorbing Man", &[0x1A2E]),
            ("Halana, Kessig Ranger and Kraum, Ludevic's Opus", &[0x1A2F]),
            ("The First Doctor and Jamie McCrimmon", &[0x1A30]),
            ("Siani, Eye of the Storm and Yoshimaru, Ever Faithful", &[0x1A31]),
            ("The Fifth Doctor and Rose Noble", &[0x1A32]),
            ("Numot, the Devastator", &[0x1A33]),
            ("Whiplash, Vengeful Engineer", &[0x1A34]),
            ("Krang & Shredder", &[0x1A35]),
            ("Arcee, Sharpshooter", &[0x1A36]),
            ("The Prima Vista", &[0x1A37]),
            ("Donald Blake, Guise of Thor", &[0x1A38]),
            ("Thorin, King of Durin's Folk", &[0x1A39]),
            ("Dáin of the Ancient Halls", &[0x1A3A]),
            ("Thorin Oakenshield", &[0x1A3B]),
            ("Iron Man, Master of Machines", &[0x1A3C]),
            ("Bifur, Melodic Rider", &[0x1A3D]),
            ("Nori, Teller of Tales", &[0x1A3E]),
            ("Michelangelo, Game Master", &[0x1A3F]),
            ("Hurkyl, Master Wizard", &[0x1A40]),
            ("The Fourth Doctor and Adric, Mathematical Genius", &[0x1A41]),
            ("Cloak and Dagger, Entwined", &[0x1A42]),
            ("Akroma, Vision of Ixidor and Miara, Thorn of the Glade", &[0x1A43]),
            ("Rasaad yn Bashir and Tavern Brawler", &[0x1A44]),
            ("Renari, Merchant of Marvels and Flaming Fist", &[0x1A45]),
            ("Ardenn, Intrepid Archaeologist and Ludevic, Necro-Alchemist", &[0x1A46]),
            ("Esior, Wardwing Familiar and Tormod, the Desecrator", &[0x1A47]),
            ("Lilah, Undefeated Slickshot", &[0x1A48]),
            ("Geralf, Visionary Stitcher", &[0x1A49]),
            ("The Face of Boe", &[0x1A4A]),
            ("Feldon, Ronom Excavator", &[0x1A4B]),
            ("Bartel Runeaxe", &[0x1A4C]),
            ("Grishnákh, Brash Instigator", &[0x1A4D]),
            ("Tadeas, Juniper Ascendant", &[0x1A4E]),
            ("Norin, Swift Survivalist", &[0x1A4F]),
            ("The Thing, Ben Grimm", &[0x1A50]),
            ("Tolsimir, Friend to Wolves", &[0x1A51]),
            ("Tolsimir, Midnight's Light", &[0x1A52]),
            ("Beetle, Legacy Criminal", &[0x1A53]),
            ("Whirlwind, Killer Cyclone", &[0x1A54]),
            ("Durnan of the Yawning Portal and Hardy Outlander", &[0x1A55]),
            ("Sakashima of a Thousand Faces and Siani, Eye of the Storm", &[0x1A56]),
            ("The Fourth Doctor and Amy Pond", &[0x1A57]),
            ("The Thirteenth Doctor and Jamie McCrimmon", &[0x1A58]),
            ("Lae'zel, Vlaakith's Champion and Scion of Halaster", &[0x1A59]),
            ("Lae'zel, Vlaakith's Champion and Sword Coast Sailor", &[0x1A5A]),
            ("Hulk, Gamma Goliath", &[0x1A5B]),
            ("Abomination, Terrifying Titan", &[0x1A5C]),
            ("Alhammarret, High Arbiter", &[0x1A5D]),
            ("Madame Web, Clairvoyant", &[0x1A5E]),
            ("Jetfire, Ingenious Scientist", &[0x1A5F]),
            ("Spider-Man, Web-Slinger", &[0x1A60]),
            ("Alex Wilder, Runaway", &[0x1A61]),
            ("Hulkling, Burgeoning Bruiser", &[0x1A62]),
            ("The Twelfth Doctor and Ace, Fearless Rebel", &[0x1A63]),
            ("Balthor the Stout", &[0x1A64]),
            ("Karlach, Fury of Avernus and Haunted One", &[0x1A65]),
            ("The Sixth Doctor and Bill Potts", &[0x1A66]),
            ("The Twelfth Doctor and Bill Potts", &[0x1A67]),
            ("Esior, Wardwing Familiar and Gilanra, Caller of Wirewood", &[0x1A68]),
            ("Gilanra, Caller of Wirewood and Keleth, Sunmane Familiar", &[0x1A69]),
            ("Alharu, Solemn Ritualist and Siani, Eye of the Storm", &[0x1A6A]),
            ("Dorothea, Vengeful Victim", &[0x1A6B]),
            ("The Lady of Otaria", &[0x1A6C]),
            ("Chisei, Heart of Oceans", &[0x1A6D]),
            ("Maraxus of Keld", &[0x1A6E]),
            ("Bessie, the Doctor's Roadster", &[0x1A6F]),
            ("April O'Neil, Hacktivist", &[0x1A70]),
            ("Bruce Banner", &[0x1A71]),
            ("Peter Parker", &[0x1A72]),
            ("Ramses Overdark", &[0x1A73]),
            ("Prowl, Stoic Strategist", &[0x1A74]),
            ("Codie, Ravenous Codex", &[0x1A75]),
            ("Nick Fury, Agent of S.H.I.E.L.D.", &[0x1A76]),
            ("Miles Morales", &[0x1A77]),
            ("Falco Spara, Pactweaver", &[0x1A78]),
            ("Evelyn, the Covetous", &[0x1A79]),
            ("Garza Zol, Plague Queen", &[0x1A7A]),
            ("Scientist Supreme of A.I.M.", &[0x1A7B]),
            ("Silas Renn, Seeker Adept and Tevesh Szat, Doom of Fools", &[0x1A7C]),
            ("Optimus Prime, Hero", &[0x1A7D]),
            ("Ultra Magnus, Tactician", &[0x1A7E]),
            ("The Third Doctor and Bill Potts", &[0x1A7F]),
            ("The Twelfth Doctor and Nyssa of Traken", &[0x1A80]),
            ("Gale, Waterdeep Prodigy and Candlekeep Sage", &[0x1A81]),
            ("Gale, Waterdeep Prodigy and Sword Coast Sailor", &[0x1A82]),
            ("Fblthp, Knows the Way", &[0x1A83]),
            ("Mai and Zuko", &[0x1A84]),
            ("Ghost of Ramirez DePietro and Prava of the Steel Legion", &[0x1A85]),
            ("Tomorrow, Azami's Familiar", &[0x1A86]),
            ("Durnan of the Yawning Portal and Acolyte of Bahamut", &[0x1A87]),
            ("Rielle, the Everwise", &[0x1A88]),
            ("Nathan Drake, Treasure Hunter", &[0x1A89]),
            ("Kotose, the Silent Spider", &[0x1A8A]),
            ("Flamewar, Brash Veteran", &[0x1A8B]),
            ("Soundwave, Sonic Spy", &[0x1A8C]),
            ("Cosmic Spider-Man", &[0x1A8D]),
            ("Raphael, Most Attitude", &[0x1A8E]),
            ("Doctor Doom", &[0x1A8F]),
            ("Ultron, Unlimited", &[0x1A90]),
            ("The Fantasticar", &[0x1A91]),
            ("Tazri, Stalwart Survivor", &[0x1A92]),
            ("Sensational Spider-Man", &[0x1A93]),
            ("Fblthp, Lost on the Range", &[0x1A94]),
            ("Merieke Ri Berit", &[0x1A95]),
            ("Isperia the Inscrutable", &[0x1A96]),
            ("Ragnar", &[0x1A97]),
            ("Urgoros, the Empty One", &[0x1A98]),
            ("Raphael, Tag Team Tough", &[0x1A99]),
            ("Wingnut, Bat on the Belfry", &[0x1A9A]),
            ("Nebuchadnezzar", &[0x1A9B]),
            ("Mathise, Surge Channeler", &[0x1A9C]),
            ("Maeve, Insidious Singer", &[0x1A9D]),
            ("Dennick, Pious Apprentice", &[0x1A9E]),
            ("Shriek, Treblemaker", &[0x1A9F]),
            ("Minotaur, Roxxon CEO", &[0x1AA0]),
            ("Splinter, Radical Rat", &[0x1AA1]),
            ("Loki, the Deceiver", &[0x1AA2]),
            ("Daredevil, Man Without Fear", &[0x1AA3]),
            ("Gabriel Angelfire", &[0x1AA4]),
            ("Venom, Eddie Brock", &[0x1AA5]),
            ("Bob, Reluctant HYDRA Agent", &[0x1AA6]),
            ("Baron Strucker, HYDRA Overlord", &[0x1AA7]),
            ("Citizen V, Helmut Zemo", &[0x1AA8]),
            ("Crimson Cowl, Master of Evil", &[0x1AA9]),
            ("Tombstone, Career Criminal", &[0x1AAA]),
            ("Scorpion, Seething Striker", &[0x1AAB]),
            ("Casey & Raph, Hotheads", &[0x1AAC]),
            ("Viper, Cruel Conspirator", &[0x1AAD]),
            ("Swordsman, Sharp Scoundrel", &[0x1AAE]),
            ("Doc Ock, Sinister Scientist", &[0x1AAF]),
            ("Scarlet Spider, Kaine", &[0x1AB0]),
            ("Venom, Evil Unleashed", &[0x1AB1]),
            ("Iron Monger, Sadistic Tycoon", &[0x1AB2]),
            ("Titania, Rugged Rumbler", &[0x1AB3]),
            ("Grendel, Spawn of Knull", &[0x1AB4]),
            ("Uglúk of the White Hand", &[0x1AB5]),
            ("Grond, the Gatebreaker", &[0x1AB6]),
            ("Killmonger, Scourge of Wakanda", &[0x1AB7]),
            ("Azog, Moria's Ruin", &[0x1AB8]),
            ("Crossbones, Malicious Mercenary", &[0x1AB9]),
            ("Stilt-Man, Towering Terror", &[0x1ABA]),
            ("Yellowjacket, Heartless Marauder", &[0x1ABB]),
            ("Doctor Octopus, Master Planner", &[0x1ABC]),
            ("Karolina Dean, Runaway", &[0x1ABD]),
            ("Mauhúr, Uruk-hai Captain", &[0x1ABE]),
            ("Prowler, Clawed Thief", &[0x1ABF]),
            ("Mysterio, Master of Illusion", &[0x1AC0]),
            ("Leader, Super-Genius", &[0x1AC1]),
            ("The Balrog of Moria", &[0x1AC2]),
            ("Atlas, Sizable Stooge", &[0x1AC3]),
            ("The Masters of Evil", &[0x1AC4]),
            ("The Squadron Sinister", &[0x1AC5]),
            ("Madame Masque", &[0x1AC6]),
            ("Bolg, Erebor's Reckoning", &[0x1AC7]),
            ("Great Goblin, Foul-Hearted", &[0x1AC8]),
            ("Tiger Shark, Abyssal Hunter", &[0x1AC9]),
            ("Taranika, Akroan Veteran", &[0x1ACA]),
            ("Thor, Asgard's Avenger", &[0x1ACB]),
            ("Gert and Old Lace, Runaways", &[0x1ACC]),
            ("She-Hulk, Wallbreaker", &[0x1ACD]),
            ("Wolfsbane, Highland Hero", &[0x1ACE]),
            ("Zog, Triceraton Castaway", &[0x1ACF]),
            ("Mikey & Don, Party Planners", &[0x1AD0]),
            ("Genghis Frog", &[0x1AD1]),
            ("Vulture, Scheming Scavenger", &[0x1AD2]),
            ("Oroku Saki, Shredder Rising", &[0x1AD3]),
            ("Spider-Man, To the Rescue", &[0x1AD4]),
            ("MACH-1, Swooping Scoundrel", &[0x1AD5]),
            ("Splinter, Hamato Yoshi", &[0x1AD6]),
            ("Elektra, Femme Fatale", &[0x1AD7]),
            ("Dark Leo & Shredder", &[0x1AD8]),
            ("Karai, Future of the Foot", &[0x1AD9]),
            ("Kate Stewart", &[0x1ADA]),
            ("Chong and Lily, Nomads", &[0x1ADB]),
            ("Bolg of the North", &[0x1ADC]),
            ("Shredder, Unrelenting", &[0x1ADD]),
            ("Rocksteady, Crash Courser", &[0x1ADE]),
            ("Spider-Woman, Secret Agent", &[0x1ADF]),
            ("Foggy Nelson, On Retainer", &[0x1AE0]),
            ("Fangorn, Tree Shepherd", &[0x1AE1]),
            ("Agent Maria Hill", &[0x1AE2]),
            ("She-Hulk, Jade Defender", &[0x1AE3]),
            ("Namor, Atlantean King", &[0x1AE4]),
            ("Inga Rune-Eyes", &[0x1AE5]),
            ("Gollum, Silent Slinker", &[0x1AE6]),
            ("Valentina Allegra de Fontaine", &[0x1AE7]),
            ("Temmet, Vizier of Naktamun", &[0x1AE8]),
            ("Splinter & Leo, Father & Son", &[0x1AE9]),
            ("Tomik, Wielder of Law", &[0x1AEA]),
            ("Mila, Crafty Companion", &[0x1AEB]),
            ("Kang, Temporal Tyrant", &[0x1AEC]),
            ("Old Hob, Alleycat Blues", &[0x1AED]),
            ("Ultimo, Civilization's End", &[0x1AEE]),
            ("Elesh Norn", &[0x1AEF]),
            ("She-Hulk, Attorney-at-Law", &[0x1AF0]),
            ("Elminster", &[0x1AF1]),
            ("Djeru, With Eyes Open", &[0x1AF2]),
            ("Quickbeam, Upstart Ent", &[0x1AF3]),
            ("Tobias Andrion", &[0x1AF4]),
            ("Tomik, Orzhov Lawmage", &[0x1AF5]),
            ("Óin the Brave", &[0x1AF6]),
            ("Lin Sivvi, Defiant Hero", &[0x1AF7]),
            ("Bucky Barnes, Eager Ally", &[0x1AF8]),
            ("Kytheon, Hero of Akros", &[0x1AF9]),
            ("Klaw, Sonic Subjugator", &[0x1AFA]),
            ("Donatello, Way with Machines", &[0x1AFB]),
            ("Fíli and Kíli, Joyous", &[0x1AFC]),
            ("Black Panther, Vanguard", &[0x1AFD]),
            ("Donatello, Rad Scientist", &[0x1AFE]),
            ("Black Widow, Double Agent", &[0x1AFF]),
            ("Nick Fury, Spymaster", &[0x1B00]),
            ("Zarda, the Power Princess", &[0x1B01]),
            ("Luke Cage, Power Man", &[0x1B02]),
            ("Agent 13, Sharon Carter", &[0x1B03]),
            ("Black Panther, Claws of Bast", &[0x1B04]),
            ("Peggy Carter, Secret Agent", &[0x1B05]),
            ("Glissa, Herald of Predation", &[0x1B06]),
            ("Chief of the Wilds", &[0x1B07]),
            ("The Chief Warg", &[0x1B08]),
            ("Sharae of Numbing Depths", &[0x1B09]),
            ("Worzel, the Protector", &[0x1B0A]),
            ("Captain Kathryn Janeway", &[0x1B0B]),
            ("Donatello, Turtle Techie", &[0x1B0C]),
            ("The Destined Warrior", &[0x1B0D]),
            ("Tazri, Beacon of Unity", &[0x1B0E]),
            ("Captain America, Unbowed", &[0x1B0F]),
            ("Rakka Mar", &[0x1B10]),
            ("Sidar Jabari", &[0x1B11]),
            ("Starling, Aerial Ally", &[0x1B12]),
            ("Falcon, Winged Wonder", &[0x1B13]),
            ("Tesak, Judith's Hellhound", &[0x1B14]),
            ("Zhang He, Wei General", &[0x1B15]),
            ("Arzakon", &[0x1B16]),
            ("U.S.S. Enterprise-D, Galaxy-Class", &[0x1B17]),
            ("T'Pol, Vulcan Representative", &[0x1B18]),
            ("Thelon of Havenwood", &[0x1B19]),
            ("Teyo, Diamondblade Mage", &[0x1B1A]),
            ("Tam, the Possibility", &[0x1B1B]),
            ("Baxter Stockman", &[0x1B1C]),
            ("Captain America, Steve Rogers", &[0x1B1D]),
            ("Arnim Zola, Bio-Fanatic", &[0x1B1E]),
            ("V'Ger, the Intruder", &[0x1B1F]),
            ("Rex, Cyber-Hound", &[0x1B20]),
            ("Ezekiel Sims, Spider-Totem", &[0x1B21]),
            ("Storm, Shaker of Skies", &[0x1B22]),
            ("Pharaoh Rama-Tut", &[0x1B23]),
            ("Trystan, Callous Cultivator", &[0x1B24]),
            ("Hei Bai, Forest Guardian", &[0x1B25]),
            ("The Great Goblin", &[0x1B26]),
            ("Vazi, Keen Negotiator", &[0x1B27]),
            ("Wort, Boggart Auntie", &[0x1B28]),
            ("Sanar, Innovative First-Year", &[0x1B29]),
            ("Madame Hydra", &[0x1B2A]),
            ("The Whizzer, Classic Speedster", &[0x1B2B]),
            ("The Balrog, Flame of Udûn", &[0x1B2C]),
            ("The Ruinous Wrecking Crew", &[0x1B2D]),
            ("Ulrich of the Krallenhorde", &[0x1B2E]),
            ("Cabal Patriarch", &[0x1B2F]),
            ("Grub, Storied Matriarch", &[0x1B30]),
            ("Noctis, Heir Apparent", &[0x1B31]),
            ("Gorbag of Minas Morgul", &[0x1B32]),
            ("The Motherlode, Excavator", &[0x1B33]),
            ("Gorion, Wise Mentor", &[0x1B34]),
            ("War Machine, James Rhodes", &[0x1B35]),
            ("Zhou Yu, Chief Commander", &[0x1B36]),
            ("Beluna Grandsquall", &[0x1B37]),
            ("Syrix, Carrier of the Flame", &[0x1B38]),
            ("Meng Huo, Barbarian King", &[0x1B39]),
            ("Jandor, Fortuned Traveler", &[0x1B3A]),
            ("Lynde, Cheerful Tormentor", &[0x1B3B]),
            ("The Unluckiest Planeswalker", &[0x1B3C]),
            ("Narfi, Betrayer King", &[0x1B3D]),
            ("Heidar, Rimewind Master", &[0x1B3E]),
            ("Ayesha Tanaka", &[0x1B3F]),
            ("General Jarkeld", &[0x1B40]),
            ("The Space Family Goblinson", &[0x1B41]),
            ("Echo, Perceptive Prodigy", &[0x1B42]),
            ("Wan Shi Tong, All-Knowing", &[0x1B43]),
            ("Farideh, Devil's Chosen", &[0x1B44]),
            ("Monoxa, Midway Manager", &[0x1B45]),
            ("Henry Wu, InGen Geneticist", &[0x1B46]),
            ("Sygg, River Guide", &[0x1B47]),
            ("Fblthp, Impossibly Lost", &[0x1B48]),
            ("Errant, Street Artist", &[0x1B49]),
            ("Hakim, Loreweaver", &[0x1B4A]),
            ("Proft, Sinister Mastermind", &[0x1B4B]),
            ("Selenia, Dark Angel", &[0x1B4C]),
            ("Sol'Kanar the Tainted", &[0x1B4D]),
            ("Leori, Sparktouched Hunter", &[0x1B4E]),
            ("Bill Ferny, Bree Swindler", &[0x1B4F]),
            ("Sygg, Wanderwine Wisdom", &[0x1B50]),
            ("Tam, Mindful First-Year", &[0x1B51]),
            ("Baru, Wurmspeaker", &[0x1B52]),
            ("Blim, Comedic Genius", &[0x1B53]),
            ("Dromar, the Banisher", &[0x1B54]),
            ("The Celestial Toymaker", &[0x1B55]),
            ("Wyll, Blade of Frontiers and Noble Heritage", &[0x1B56]),
            ("Wyll, Blade of Frontiers and Guild Artisan", &[0x1B57]),
            ("Wyll, Blade of Frontiers and Tavern Brawler", &[0x1B58]),
            ("Esior, Wardwing Familiar and Siani, Eye of the Storm", &[0x1B59]),
            ("Lulu, Loyal Hollyphant and Flaming Fist", &[0x1B5A]),
            ("Volo, Itinerant Scholar and Cultist of the Absolute", &[0x1B5B]),
            ("Lulu, Loyal Hollyphant and Scion of Halaster", &[0x1B5C]),
            ("Kediss, Emberclaw Familiar and Kydele, Chosen of Kruphix", &[0x1B5D]),
            ("Wilson, Refined Grizzly and Street Urchin", &[0x1B5E]),
            ("Shadowheart, Dark Justiciar and Guild Artisan", &[0x1B5F]),
            ("Wyll, Blade of Frontiers and Popular Entertainer", &[0x1B60]),
            ("Miara, Thorn of the Glade and Tormod, the Desecrator", &[0x1B61]),
            ("Amber Gristle O'Maul and Far Traveler", &[0x1B62]),
            ("Sivriss, Nightmare Speaker and Flaming Fist", &[0x1B63]),
            ("Wyll, Blade of Frontiers and Criminal Past", &[0x1B64]),
            ("Wyll, Blade of Frontiers and Cloakwood Hermit", &[0x1B65]),
            ("Alena, Kessig Trapper and Kraum, Ludevic's Opus", &[0x1B66]),
            ("Francisco, Fowl Marauder and Slurrk, All-Ingesting", &[0x1B67]),
            ("Wyll, Blade of Frontiers and Faceless One", &[0x1B68]),
            ("The Fifth Doctor and Romana II", &[0x1B69]),
            ("Francisco, Fowl Marauder and Keskit, the Flesh Sculptor", &[0x1B6A]),
            ("Rasaad yn Bashir and Hardy Outlander", &[0x1B6B]),
            ("The Seventh Doctor and Amy Pond", &[0x1B6C]),
            ("Krark, the Thumbless and Miara, Thorn of the Glade", &[0x1B6D]),
            ("Radiant, Serra Archangel and Toggo, Goblin Weaponsmith", &[0x1B6E]),
            ("Wyll, Blade of Frontiers and Raised by Giants", &[0x1B6F]),
            ("Burakos, Party Leader and Dungeon Delver", &[0x1B70]),
            ("Shadowheart, Dark Justiciar and Scion of Halaster", &[0x1B71]),
            ("Wyll, Blade of Frontiers and Hardy Outlander", &[0x1B72]),
            ("Lae'zel, Vlaakith's Champion and Tavern Brawler", &[0x1B73]),
            ("Wyll, Blade of Frontiers and Inspiring Leader", &[0x1B74]),
            ("Burakos, Party Leader and Flaming Fist", &[0x1B75]),
            ("Lulu, Loyal Hollyphant and Agent of the Shadow Thieves", &[0x1B76]),
            ("Wyll, Blade of Frontiers and Veteran Soldier", &[0x1B77]),
            ("Akiri, Line-Slinger and Brinelin, the Moon Kraken", &[0x1B78]),
            ("Halana, Kessig Ranger and Jeska, Thrice Reborn", &[0x1B79]),
            ("Miara, Thorn of the Glade and Ravos, Soultender", &[0x1B7A]),
            ("Amber Gristle O'Maul and Inspiring Leader", &[0x1B7B]),
            ("Armix, Filigree Thrasher and Sengir, the Dark Baron", &[0x1B7C]),
            ("Esior, Wardwing Familiar and Numa, Joraga Chieftain", &[0x1B7D]),
            ("Krark, the Thumbless and Rebbec, Architect of Ascension", &[0x1B7E]),
            ("The First Doctor and Tegan Jovanka", &[0x1B7F]),
            ("Alena, Kessig Trapper and Kediss, Emberclaw Familiar", &[0x1B80]),
            ("Esior, Wardwing Familiar and Miara, Thorn of the Glade", &[0x1B81]),
            ("Falthis, Shadowcat Familiar and Krark, the Thumbless", &[0x1B82]),
            ("The Fifteenth Doctor and Rose Tyler", &[0x1B83]),
            ("April O'Neil, Live on the Scene and Raphael, the Muscle", &[0x1B84]),
            ("The War Doctor and Rose Noble", &[0x1B85]),
            ("Malcolm, Keen-Eyed Navigator and Sengir, the Dark Baron", &[0x1B86]),
            ("The Fourth Doctor and Bill Potts", &[0x1B87]),
            ("The Fourth Doctor and Rose Tyler", &[0x1B88]),
            ("Alena, Kessig Trapper and Alharu, Solemn Ritualist", &[0x1B89]),
            ("Falthis, Shadowcat Familiar and Vial Smasher the Fierce", &[0x1B8A]),
            ("Nadier, Agent of the Duskenel and Slurrk, All-Ingesting", &[0x1B8B]),
            ("Alora, Merry Thief and Hardy Outlander", &[0x1B8C]),
            ("Zellix, Sanity Flayer and Folk Hero", &[0x1B8D]),
            ("Livio, Oathsworn Sentinel and Ravos, Soultender", &[0x1B8E]),
            ("Alharu, Solemn Ritualist and Ludevic, Necro-Alchemist", &[0x1B8F]),
            ("The Fugitive Doctor and Amy Pond", &[0x1B90]),
            ("Imoen, Mystic Trickster and Flaming Fist", &[0x1B91]),
            ("Falthis, Shadowcat Familiar and Rebbec, Architect of Ascension", &[0x1B92]),
            ("Reyhan, Last of the Abzan and Tana, the Bloodsower", &[0x1B93]),
            ("Burakos, Party Leader and Tavern Brawler", &[0x1B94]),
            ("The Seventh Doctor and Yasmin Khan", &[0x1B95]),
            ("Burakos, Party Leader and Dragon Cultist", &[0x1B96]),
            ("Alharu, Solemn Ritualist and Eligeth, Crossroads Augur", &[0x1B97]),
            ("Miara, Thorn of the Glade and Tymna the Weaver", &[0x1B98]),
            ("Bruse Tarl, Boorish Herder and Ravos, Soultender", &[0x1B99]),
            ("Alena, Kessig Trapper and Ravos, Soultender", &[0x1B9A]),
            ("Jeska, Thrice Reborn and Ravos, Soultender", &[0x1B9B]),
            ("Prava of the Steel Legion and Reyhan, Last of the Abzan", &[0x1B9C]),
            ("Francisco, Fowl Marauder and Tormod, the Desecrator", &[0x1B9D]),
            ("Lae'zel, Vlaakith's Champion and Criminal Past", &[0x1B9E]),
            ("The Fugitive Doctor and Romana II", &[0x1B9F]),
            ("Brinelin, the Moon Kraken and Falthis, Shadowcat Familiar", &[0x1BA0]),
            ("Kodama of the East Tree and Numa, Joraga Chieftain", &[0x1BA1]),
            ("Amber Gristle O'Maul and Popular Entertainer", &[0x1BA2]),
            ("The Ninth Doctor and Donna Noble", &[0x1BA3]),
            ("Akiri, Line-Slinger and Alena, Kessig Trapper", &[0x1BA4]),
            ("Halana, Kessig Ranger and Sidar Kondo of Jamuraa", &[0x1BA5]),
            ("Miara, Thorn of the Glade and Sengir, the Dark Baron", &[0x1BA6]),
            ("Radiant, Serra Archangel and Tymna the Weaver", &[0x1BA7]),
            ("Francisco, Fowl Marauder and Livio, Oathsworn Sentinel", &[0x1BA8]),
            ("Alharu, Solemn Ritualist and Tana, the Bloodsower", &[0x1BA9]),
            ("Miara, Thorn of the Glade and Silas Renn, Seeker Adept", &[0x1BAA]),
            ("Skanos Dragonheart and Agent of the Iron Throne", &[0x1BAB]),
            ("Kydele, Chosen of Kruphix and Sengir, the Dark Baron", &[0x1BAC]),
            ("The Eleventh Doctor and Vislor Turlough", &[0x1BAD]),
            ("The First Doctor and Bill Potts", &[0x1BAE]),
            ("Kamahl, Heart of Krosa and Keleth, Sunmane Familiar", &[0x1BAF]),
            ("Zellix, Sanity Flayer and Agent of the Shadow Thieves", &[0x1BB0]),
            ("Gut, True Soul Zealot and Flaming Fist", &[0x1BB1]),
            ("Akroma, Vision of Ixidor and Sidar Kondo of Jamuraa", &[0x1BB2]),
            ("Kamahl, Heart of Krosa and Sengir, the Dark Baron", &[0x1BB3]),
            ("Vhal, Candlekeep Researcher and Inspiring Leader", &[0x1BB4]),
            ("Lae'zel, Vlaakith's Champion and Dungeon Delver", &[0x1BB5]),
            ("Livaan, Cultist of Tiamat and Criminal Past", &[0x1BB6]),
            ("Bruse Tarl, Boorish Herder and Slurrk, All-Ingesting", &[0x1BB7]),
            ("Rebbec, Architect of Ascension and The Prismatic Piper", &[0x1BB8]),
            ("Safana, Calimport Cutthroat and Inspiring Leader", &[0x1BB9]),
            ("Breeches, Brazen Plunderer and Gilanra, Caller of Wirewood", &[0x1BBA]),
            ("Lae'zel, Vlaakith's Champion and Candlekeep Sage", &[0x1BBB]),
            ("Lae'zel, Vlaakith's Champion and Feywild Visitor", &[0x1BBC]),
            ("Keskit, the Flesh Sculptor and Sakashima of a Thousand Faces", &[0x1BBD]),
            ("Ellyn Harbreeze, Busybody and Acolyte of Bahamut", &[0x1BBE]),
            ("Vhal, Candlekeep Researcher and Feywild Visitor", &[0x1BBF]),
            ("Francisco, Fowl Marauder and Ich-Tekik, Salvage Splicer", &[0x1BC0]),
            ("Francisco, Fowl Marauder and Rebbec, Architect of Ascension", &[0x1BC1]),
            ("Francisco, Fowl Marauder and Nadier, Agent of the Duskenel", &[0x1BC2]),
            ("Ardenn, Intrepid Archaeologist and Silas Renn, Seeker Adept", &[0x1BC3]),
            ("Ludevic, Necro-Alchemist and Sengir, the Dark Baron", &[0x1BC4]),
            ("Sivriss, Nightmare Speaker and Dragon Cultist", &[0x1BC5]),
            ("Armix, Filigree Thrasher and Francisco, Fowl Marauder", &[0x1BC6]),
            ("Eligeth, Crossroads Augur and Keskit, the Flesh Sculptor", &[0x1BC7]),
            ("Volo, Itinerant Scholar and Acolyte of Bahamut", &[0x1BC8]),
            ("Esior, Wardwing Familiar and Jeska, Thrice Reborn", &[0x1BC9]),
            ("Falthis, Shadowcat Familiar and Francisco, Fowl Marauder", &[0x1BCA]),
            ("Jaheira, Friend of the Forest and Acolyte of Bahamut", &[0x1BCB]),
            ("Akroma, Vision of Ixidor and Brinelin, the Moon Kraken", &[0x1BCC]),
            ("Alharu, Solemn Ritualist and Ishai, Ojutai Dragonspeaker", &[0x1BCD]),
            ("Brinelin, the Moon Kraken and Nadier, Agent of the Duskenel", &[0x1BCE]),
            ("Halsin, Emerald Archdruid and Dragon Cultist", &[0x1BCF]),
            ("Alharu, Solemn Ritualist and Brinelin, the Moon Kraken", &[0x1BD0]),
            ("Eligeth, Crossroads Augur and Nadier, Agent of the Duskenel", &[0x1BD1]),
            ("Keskit, the Flesh Sculptor and Miara, Thorn of the Glade", &[0x1BD2]),
            ("Alharu, Solemn Ritualist and Jeska, Thrice Reborn", &[0x1BD3]),
            ("Imoen, Mystic Trickster and Cloakwood Hermit", &[0x1BD4]),
            ("Halsin, Emerald Archdruid and Acolyte of Bahamut", &[0x1BD5]),
            ("Francisco, Fowl Marauder and Kediss, Emberclaw Familiar", &[0x1BD6]),
            ("Wilson, Refined Grizzly and Far Traveler", &[0x1BD7]),
            ("Eligeth, Crossroads Augur and Tevesh Szat, Doom of Fools", &[0x1BD8]),
            ("Keleth, Sunmane Familiar and Prava of the Steel Legion", &[0x1BD9]),
            ("Skanos Dragonheart and Noble Heritage", &[0x1BDA]),
            ("Esior, Wardwing Familiar and Nadier, Agent of the Duskenel", &[0x1BDB]),
            ("Ravos, Soultender and Rebbec, Architect of Ascension", &[0x1BDC]),
            ("Eligeth, Crossroads Augur and Halana, Kessig Ranger", &[0x1BDD]),
            ("Rasaad yn Bashir and Haunted One", &[0x1BDE]),
            ("Skanos Dragonheart and Master Chef", &[0x1BDF]),
            ("Gilanra, Caller of Wirewood and Prava of the Steel Legion", &[0x1BE0]),
            ("Halsin, Emerald Archdruid and Flaming Fist", &[0x1BE1]),
            ("Safana, Calimport Cutthroat and Cloakwood Hermit", &[0x1BE2]),
            ("Vhal, Candlekeep Researcher and Veteran Soldier", &[0x1BE3]),
            ("Alharu, Solemn Ritualist and Malcolm, Keen-Eyed Navigator", &[0x1BE4]),
            ("Armix, Filigree Thrasher and Miara, Thorn of the Glade", &[0x1BE5]),
            ("The Twelfth Doctor and K-9, Mark I", &[0x1BE6]),
            ("Rasaad yn Bashir and Street Urchin", &[0x1BE7]),
            ("Ravos, Soultender and Vial Smasher the Fierce", &[0x1BE8]),
            ("Zellix, Sanity Flayer and Far Traveler", &[0x1BE9]),
            ("The Fugitive Doctor and Rose Tyler", &[0x1BEA]),
            ("Rasaad yn Bashir and Scion of Halaster", &[0x1BEB]),
            ("Francisco, Fowl Marauder and Kamahl, Heart of Krosa", &[0x1BEC]),
            ("Zellix, Sanity Flayer and Hardy Outlander", &[0x1BED]),
            ("Alena, Kessig Trapper and Rebbec, Architect of Ascension", &[0x1BEE]),
            ("Anara, Wolvid Familiar and Francisco, Fowl Marauder", &[0x1BEF]),
            ("Lulu, Loyal Hollyphant and Master Chef", &[0x1BF0]),
            ("Lulu, Loyal Hollyphant and Raised by Giants", &[0x1BF1]),
            ("Vhal, Candlekeep Researcher and Candlekeep Sage", &[0x1BF2]),
            ("Keleth, Sunmane Familiar and Sidar Kondo of Jamuraa", &[0x1BF3]),
            ("Halsin, Emerald Archdruid and Noble Heritage", &[0x1BF4]),
            ("Keleth, Sunmane Familiar and Miara, Thorn of the Glade", &[0x1BF5]),
            ("The Fourteenth Doctor and Bill Potts", &[0x1BF6]),
            ("Ikra Shidiqi, the Usurper and Keskit, the Flesh Sculptor", &[0x1BF7]),
            ("Gale, Waterdeep Prodigy and Flaming Fist", &[0x1BF8]),
            ("Keleth, Sunmane Familiar and Numa, Joraga Chieftain", &[0x1BF9]),
            ("Numa, Joraga Chieftain and Toggo, Goblin Weaponsmith", &[0x1BFA]),
            ("Ellyn Harbreeze, Busybody and Cultist of the Absolute", &[0x1BFB]),
            ("Anara, Wolvid Familiar and Keskit, the Flesh Sculptor", &[0x1BFC]),
            ("Sidar Kondo of Jamuraa and Slurrk, All-Ingesting", &[0x1BFD]),
            ("Eligeth, Crossroads Augur and Ich-Tekik, Salvage Splicer", &[0x1BFE]),
            ("Francisco, Fowl Marauder and Numa, Joraga Chieftain", &[0x1BFF]),
            ("Keleth, Sunmane Familiar and Silas Renn, Seeker Adept", &[0x1C00]),
            ("Anara, Wolvid Familiar and Ghost of Ramirez DePietro", &[0x1C01]),
            ("Alharu, Solemn Ritualist and Halana, Kessig Ranger", &[0x1C02]),
            ("The Thirteenth Doctor and Amy Pond", &[0x1C03]),
            ("Wyll, Blade of Frontiers and Acolyte of Bahamut", &[0x1C04]),
            ("Alena, Kessig Trapper and Kamahl, Heart of Krosa", &[0x1C05]),
            ("Halsin, Emerald Archdruid and Haunted One", &[0x1C06]),
            ("Halsin, Emerald Archdruid and Agent of the Shadow Thieves", &[0x1C07]),
            ("Reyhan, Last of the Abzan and Rograkh, Son of Rohgahh", &[0x1C08]),
            ("Kydele, Chosen of Kruphix and Ravos, Soultender", &[0x1C09]),
            ("Anara, Wolvid Familiar and Kamahl, Heart of Krosa", &[0x1C0A]),
            ("Anara, Wolvid Familiar and Halana, Kessig Ranger", &[0x1C0B]),
            ("Lulu, Loyal Hollyphant and Hardy Outlander", &[0x1C0C]),
            ("Alena, Kessig Trapper and Armix, Filigree Thrasher", &[0x1C0D]),
            ("Miara, Thorn of the Glade and Slurrk, All-Ingesting", &[0x1C0E]),
            ("Kediss, Emberclaw Familiar and Ludevic, Necro-Alchemist", &[0x1C0F]),
            ("Alharu, Solemn Ritualist and Miara, Thorn of the Glade", &[0x1C10]),
            ("Falthis, Shadowcat Familiar and Nadier, Agent of the Duskenel", &[0x1C11]),
            ("Skanos Dragonheart and Veteran Soldier", &[0x1C12]),
            ("Viconia, Drow Apostate and Tavern Brawler", &[0x1C13]),
            ("Alena, Kessig Trapper and Anara, Wolvid Familiar", &[0x1C14]),
            ("Brinelin, the Moon Kraken and Tormod, the Desecrator", &[0x1C15]),
            ("Ludevic, Necro-Alchemist and Nadier, Agent of the Duskenel", &[0x1C16]),
            ("Sivriss, Nightmare Speaker and Guild Artisan", &[0x1C17]),
            ("Ghost of Ramirez DePietro and Kydele, Chosen of Kruphix", &[0x1C18]),
            ("Alena, Kessig Trapper and Ich-Tekik, Salvage Splicer", &[0x1C19]),
            ("The Seventh Doctor and Bill Potts", &[0x1C1A]),
            ("Breeches, Brazen Plunderer and Ludevic, Necro-Alchemist", &[0x1C1B]),
            ("Shadowheart, Dark Justiciar and Hardy Outlander", &[0x1C1C]),
            ("Falthis, Shadowcat Familiar and Radiant, Serra Archangel", &[0x1C1D]),
            ("Ludevic, Necro-Alchemist and Miara, Thorn of the Glade", &[0x1C1E]),
            ("Malcolm, Keen-Eyed Navigator and Miara, Thorn of the Glade", &[0x1C1F]),
            ("Viconia, Drow Apostate and Veteran Soldier", &[0x1C20]),
            ("Glacian, Powerstone Engineer and Sidar Kondo of Jamuraa", &[0x1C21]),
            ("Francisco, Fowl Marauder and Ikra Shidiqi, the Usurper", &[0x1C22]),
            ("Kydele, Chosen of Kruphix and Siani, Eye of the Storm", &[0x1C23]),
            ("Alena, Kessig Trapper and Sengir, the Dark Baron", &[0x1C24]),
            ("The Third Doctor and Amy Pond", &[0x1C25]),
            ("Breeches, Brazen Plunderer and Esior, Wardwing Familiar", &[0x1C26]),
            ("Dargo, the Shipwrecker and Numa, Joraga Chieftain", &[0x1C27]),
            ("Halsin, Emerald Archdruid and Raised by Giants", &[0x1C28]),
            ("Jaheira, Friend of the Forest and Flaming Fist", &[0x1C29]),
            ("Alharu, Solemn Ritualist and Kamahl, Heart of Krosa", &[0x1C2A]),
            ("Imoen, Mystic Trickster and Tavern Brawler", &[0x1C2B]),
            ("Falthis, Shadowcat Familiar and Kraum, Ludevic's Opus", &[0x1C2C]),
            ("Livio, Oathsworn Sentinel and Sengir, the Dark Baron", &[0x1C2D]),
            ("Jeska, Thrice Reborn and Slurrk, All-Ingesting", &[0x1C2E]),
            ("Ellyn Harbreeze, Busybody and Hardy Outlander", &[0x1C2F]),
            ("The Tenth Doctor and Ian Chesterton", &[0x1C30]),
            ("Alora, Merry Thief and Veteran Soldier", &[0x1C31]),
            ("Armix, Filigree Thrasher and Keleth, Sunmane Familiar", &[0x1C32]),
            ("Abdel Adrian, Gorion's Ward and Flaming Fist", &[0x1C33]),
            ("Alharu, Solemn Ritualist and Falthis, Shadowcat Familiar", &[0x1C34]),
            ("Ghost of Ramirez DePietro and Radiant, Serra Archangel", &[0x1C35]),
            ("Numa, Joraga Chieftain and Tormod, the Desecrator", &[0x1C36]),
            ("The Fugitive Doctor and Ryan Sinclair", &[0x1C37]),
            ("Amber Gristle O'Maul and Raised by Giants", &[0x1C38]),
            ("Kamahl, Heart of Krosa and Rebbec, Architect of Ascension", &[0x1C39]),
            ("The Fifth Doctor and Rose Tyler", &[0x1C3A]),
            ("Falthis, Shadowcat Familiar and Ich-Tekik, Salvage Splicer", &[0x1C3B]),
            ("Halana, Kessig Ranger and Numa, Joraga Chieftain", &[0x1C3C]),
            ("Burakos, Party Leader and Scion of Halaster", &[0x1C3D]),
            ("Alharu, Solemn Ritualist and Vial Smasher the Fierce", &[0x1C3E]),
            ("Ghost of Ramirez DePietro and Ludevic, Necro-Alchemist", &[0x1C3F]),
            ("Burakos, Party Leader and Inspiring Leader", &[0x1C40]),
            ("Bruse Tarl, Boorish Herder and Prava of the Steel Legion", &[0x1C41]),
            ("Livio, Oathsworn Sentinel and Malcolm, Keen-Eyed Navigator", &[0x1C42]),
            ("The Tenth Doctor and Yasmin Khan", &[0x1C43]),
            ("Durnan of the Yawning Portal and Feywild Visitor", &[0x1C44]),
            ("Livaan, Cultist of Tiamat and Folk Hero", &[0x1C45]),
            ("Nadier, Agent of the Duskenel and Radiant, Serra Archangel", &[0x1C46]),
            ("Livio, Oathsworn Sentinel and Numa, Joraga Chieftain", &[0x1C47]),
            ("Krark, the Thumbless and Nadier, Agent of the Duskenel", &[0x1C48]),
            ("Falthis, Shadowcat Familiar and Miara, Thorn of the Glade", &[0x1C49]),
            ("Safana, Calimport Cutthroat and Haunted One", &[0x1C4A]),
            ("Safana, Calimport Cutthroat and Hardy Outlander", &[0x1C4B]),
            ("Alharu, Solemn Ritualist and Glacian, Powerstone Engineer", &[0x1C4C]),
            ("Alora, Merry Thief and Guild Artisan", &[0x1C4D]),
            ("Gale, Waterdeep Prodigy and Far Traveler", &[0x1C4E]),
            ("Alena, Kessig Trapper and Prava of the Steel Legion", &[0x1C4F]),
            ("Ikra Shidiqi, the Usurper and Siani, Eye of the Storm", &[0x1C50]),
            ("The First Doctor and Sarah Jane Smith", &[0x1C51]),
            ("Bruse Tarl, Boorish Herder and Eligeth, Crossroads Augur", &[0x1C52]),
            ("Livaan, Cultist of Tiamat and Far Traveler", &[0x1C53]),
            ("The Thirteenth Doctor and Ace, Fearless Rebel", &[0x1C54]),
            ("Glacian, Powerstone Engineer and Krark, the Thumbless", &[0x1C55]),
            ("Zellix, Sanity Flayer and Passionate Archaeologist", &[0x1C56]),
            ("Livio, Oathsworn Sentinel and Tymna the Weaver", &[0x1C57]),
            ("Livaan, Cultist of Tiamat and Candlekeep Sage", &[0x1C58]),
            ("Faceless One and Clan Crafter", &[0x1C59]),
            ("Eligeth, Crossroads Augur and Falthis, Shadowcat Familiar", &[0x1C5A]),
            ("Keleth, Sunmane Familiar and Rebbec, Architect of Ascension", &[0x1C5B]),
            ("Imoen, Mystic Trickster and Shameless Charlatan", &[0x1C5C]),
            ("Breeches, Brazen Plunderer and Tormod, the Desecrator", &[0x1C5D]),
            ("Brinelin, the Moon Kraken and Kediss, Emberclaw Familiar", &[0x1C5E]),
            ("Abdel Adrian, Gorion's Ward and Clan Crafter", &[0x1C5F]),
            ("Alora, Merry Thief and Cloakwood Hermit", &[0x1C60]),
            ("Ravos, Soultender and Tevesh Szat, Doom of Fools", &[0x1C61]),
            ("Reyhan, Last of the Abzan and Sidar Kondo of Jamuraa", &[0x1C62]),
            ("Akiri, Line-Slinger and Sengir, the Dark Baron", &[0x1C63]),
            ("Keleth, Sunmane Familiar and Ravos, Soultender", &[0x1C64]),
            ("Miara, Thorn of the Glade and Vial Smasher the Fierce", &[0x1C65]),
            ("Breeches, Brazen Plunderer and Falthis, Shadowcat Familiar", &[0x1C66]),
            ("Wyll, Blade of Frontiers and Street Urchin", &[0x1C67]),
            ("Ich-Tekik, Salvage Splicer and Jeska, Thrice Reborn", &[0x1C68]),
            ("The War Doctor and Nardole, Resourceful Cyborg", &[0x1C69]),
            ("Ishai, Ojutai Dragonspeaker and Prava of the Steel Legion", &[0x1C6A]),
            ("Keleth, Sunmane Familiar and Sakashima of a Thousand Faces", &[0x1C6B]),
            ("Alena, Kessig Trapper and Esior, Wardwing Familiar", &[0x1C6C]),
            ("Esior, Wardwing Familiar and Kydele, Chosen of Kruphix", &[0x1C6D]),
            ("The Sixth Doctor and Tegan Jovanka", &[0x1C6E]),
            ("Sivriss, Nightmare Speaker and Dungeon Delver", &[0x1C6F]),
            ("Livaan, Cultist of Tiamat and Haunted One", &[0x1C70]),
            ("The Fugitive Doctor and Jamie McCrimmon", &[0x1C71]),
            ("Alharu, Solemn Ritualist and Radiant, Serra Archangel", &[0x1C72]),
            ("Ghost of Ramirez DePietro and Krark, the Thumbless", &[0x1C73]),
            ("Dargo, the Shipwrecker and Eligeth, Crossroads Augur", &[0x1C74]),
            ("Glacian, Powerstone Engineer and Ikra Shidiqi, the Usurper", &[0x1C75]),
            ("Keleth, Sunmane Familiar and Kydele, Chosen of Kruphix", &[0x1C76]),
            ("Glacian, Powerstone Engineer and Kraum, Ludevic's Opus", &[0x1C77]),
            ("Erinis, Gloom Stalker and Hardy Outlander", &[0x1C78]),
            ("Livaan, Cultist of Tiamat and Popular Entertainer", &[0x1C79]),
            ("Amber Gristle O'Maul and Street Urchin", &[0x1C7A]),
            ("Halana, Kessig Ranger and Keleth, Sunmane Familiar", &[0x1C7B]),
            ("Halana, Kessig Ranger and Siani, Eye of the Storm", &[0x1C7C]),
            ("The Fifth Doctor and Amy Pond", &[0x1C7D]),
            ("Akroma, Vision of Ixidor and Dargo, the Shipwrecker", &[0x1C7E]),
            ("Alora, Merry Thief and Sword Coast Sailor", &[0x1C7F]),
            ("Anara, Wolvid Familiar and Sidar Kondo of Jamuraa", &[0x1C80]),
            ("Ardenn, Intrepid Archaeologist and Siani, Eye of the Storm", &[0x1C81]),
            ("The Fugitive Doctor and Peri Brown", &[0x1C82]),
            ("Vhal, Candlekeep Researcher and Criminal Past", &[0x1C83]),
            ("Burakos, Party Leader and Cultist of the Absolute", &[0x1C84]),
            ("Gale, Waterdeep Prodigy and Criminal Past", &[0x1C85]),
            ("Anara, Wolvid Familiar and Ich-Tekik, Salvage Splicer", &[0x1C86]),
            ("Imoen, Mystic Trickster and Inspiring Leader", &[0x1C87]),
            ("Livio, Oathsworn Sentinel and Slurrk, All-Ingesting", &[0x1C88]),
            ("Breeches, Brazen Plunderer and Jeska, Thrice Reborn", &[0x1C89]),
            ("Akroma, Vision of Ixidor and Slurrk, All-Ingesting", &[0x1C8A]),
            ("Glacian, Powerstone Engineer and Sengir, the Dark Baron", &[0x1C8B]),
            ("Numa, Joraga Chieftain and Rograkh, Son of Rohgahh", &[0x1C8C]),
            ("Safana, Calimport Cutthroat and Candlekeep Sage", &[0x1C8D]),
            ("The Twelfth Doctor and Donna Noble", &[0x1C8E]),
            ("Ganax, Astral Hunter and Criminal Past", &[0x1C8F]),
            ("Lae'zel, Vlaakith's Champion and Raised by Giants", &[0x1C90]),
            ("Radiant, Serra Archangel and Sakashima of a Thousand Faces", &[0x1C91]),
            ("Sivriss, Nightmare Speaker and Shameless Charlatan", &[0x1C92]),
            ("Vhal, Candlekeep Researcher and Guild Artisan", &[0x1C93]),
            ("Thanos, the Mad Titan", &[0x1C94]),
            ("Jace, Vryn's Prodigy", &[0x1C95]),
            ("Hallar, the Firefletcher", &[0x1C96]),
            ("Kiora of Salt and Sand", &[0x1C97]),
            ("Gideon the Oathless", &[0x1C98]),
            ("Kediss, Emberclaw Familiar and Nadier, Agent of the Duskenel", &[0x1C99]),
            ("The Twelfth Doctor and Tegan Jovanka", &[0x1C9A]),
            ("Halsin, Emerald Archdruid and Hardy Outlander", &[0x1C9B]),
            ("Livio, Oathsworn Sentinel and Siani, Eye of the Storm", &[0x1C9C]),
            ("Ardenn, Intrepid Archaeologist and Brinelin, the Moon Kraken", &[0x1C9D]),
            ("Breeches, Brazen Plunderer and Glacian, Powerstone Engineer", &[0x1C9E]),
            ("Rashida Scalebane", &[0x1C9F]),
            ("Lae'zel, Vlaakith's Champion and Acolyte of Bahamut", &[0x1CA0]),
            ("Rasaad yn Bashir and Acolyte of Bahamut", &[0x1CA1]),
            ("Durnan of the Yawning Portal and Raised by Giants", &[0x1CA2]),
            ("Mairsil, the Pretender", &[0x1CA3]),
            ("Ich-Tekik, Salvage Splicer and Miara, Thorn of the Glade", &[0x1CA4]),
            ("Francisco, Fowl Marauder and Vial Smasher the Fierce", &[0x1CA5]),
            ("Alena, Kessig Trapper and Glacian, Powerstone Engineer", &[0x1CA6]),
            ("Brinelin, the Moon Kraken and Prava of the Steel Legion", &[0x1CA7]),
            ("Jeska, Thrice Reborn and Siani, Eye of the Storm", &[0x1CA8]),
            ("Brigid, Clachan's Heart", &[0x1CA9]),
            ("Abdel Adrian, Gorion's Ward and Acolyte of Bahamut", &[0x1CAA]),
            ("Sengir, the Dark Baron and Siani, Eye of the Storm", &[0x1CAB]),
            ("Safana, Calimport Cutthroat and Cultist of the Absolute", &[0x1CAC]),
            ("Krark, the Thumbless and Radiant, Serra Archangel", &[0x1CAD]),
            ("Breeches, Brazen Plunderer and Kraum, Ludevic's Opus", &[0x1CAE]),
            ("Kediss, Emberclaw Familiar and Slurrk, All-Ingesting", &[0x1CAF]),
            ("Akroma, Vision of Ixidor and Ich-Tekik, Salvage Splicer", &[0x1CB0]),
            ("Rasaad yn Bashir and Cloakwood Hermit", &[0x1CB1]),
            ("Ich-Tekik, Salvage Splicer and Sidar Kondo of Jamuraa", &[0x1CB2]),
            ("Falthis, Shadowcat Familiar and Gilanra, Caller of Wirewood", &[0x1CB3]),
            ("Rasaad yn Bashir and Criminal Past", &[0x1CB4]),
            ("Ich-Tekik, Salvage Splicer and Sengir, the Dark Baron", &[0x1CB5]),
            ("Brinelin, the Moon Kraken and Numa, Joraga Chieftain", &[0x1CB6]),
            ("Alharu, Solemn Ritualist and Kydele, Chosen of Kruphix", &[0x1CB7]),
            ("Anara, Wolvid Familiar and Radiant, Serra Archangel", &[0x1CB8]),
            ("Imoen, Mystic Trickster and Hardy Outlander", &[0x1CB9]),
            ("The Twelfth Doctor and Dan Lewis", &[0x1CBA]),
            ("Alharu, Solemn Ritualist and Sidar Kondo of Jamuraa", &[0x1CBB]),
            ("Radiant, Serra Archangel and Sidar Kondo of Jamuraa", &[0x1CBC]),
            ("Ellyn Harbreeze, Busybody and Sword Coast Sailor", &[0x1CBD]),
            ("The Fifteenth Doctor and K-9, Mark I", &[0x1CBE]),
            ("Brinelin, the Moon Kraken and Sidar Kondo of Jamuraa", &[0x1CBF]),
            ("Brinelin, the Moon Kraken and Siani, Eye of the Storm", &[0x1CC0]),
            ("Ishai, Ojutai Dragonspeaker and Sidar Kondo of Jamuraa", &[0x1CC1]),
            ("The War Doctor and Jo Grant", &[0x1CC2]),
            ("The War Doctor and Amy Pond", &[0x1CC3]),
            ("The Thirteenth Doctor and Rose Noble", &[0x1CC4]),
            ("Alena, Kessig Trapper and Ludevic, Necro-Alchemist", &[0x1CC5]),
            ("Amber Gristle O'Maul and Passionate Archaeologist", &[0x1CC6]),
            ("Falthis, Shadowcat Familiar and Numa, Joraga Chieftain", &[0x1CC7]),
            ("Siani, Eye of the Storm and Tormod, the Desecrator", &[0x1CC8]),
            ("Akroma, Vision of Ixidor and Ghost of Ramirez DePietro", &[0x1CC9]),
            ("Armix, Filigree Thrasher and Kamahl, Heart of Krosa", &[0x1CCA]),
            ("Numa, Joraga Chieftain and Prava of the Steel Legion", &[0x1CCB]),
            ("Wyll, Blade of Frontiers and Shameless Charlatan", &[0x1CCC]),
            ("Wyll, Blade of Frontiers and Feywild Visitor", &[0x1CCD]),
            ("The Fourteenth Doctor and Yasmin Khan", &[0x1CCE]),
            ("The Fifth Doctor and Martha Jones", &[0x1CCF]),
            ("Vhal, Candlekeep Researcher and Cloakwood Hermit", &[0x1CD0]),
            ("Alena, Kessig Trapper and Falthis, Shadowcat Familiar", &[0x1CD1]),
            ("Kediss, Emberclaw Familiar and Tormod, the Desecrator", &[0x1CD2]),
            ("Alharu, Solemn Ritualist and Kraum, Ludevic's Opus", &[0x1CD3]),
            ("Ich-Tekik, Salvage Splicer and Numa, Joraga Chieftain", &[0x1CD4]),
            ("Glacian, Powerstone Engineer and Numa, Joraga Chieftain", &[0x1CD5]),
            ("Akroma, Vision of Ixidor and Nadier, Agent of the Duskenel", &[0x1CD6]),
            ("Ruhan of the Fomori", &[0x1CD7]),
            ("Aegar, the Freezing Flame", &[0x1CD8]),
            ("Sauron, the Lidless Eye", &[0x1CD9]),
            ("Sharkey, Tyrant of the Shire", &[0x1CDA]),
            ("Brinelin, the Moon Kraken and Keleth, Sunmane Familiar", &[0x1CDB]),
            ("Glacian, Powerstone Engineer and Kediss, Emberclaw Familiar", &[0x1CDC]),
            ("Armix, Filigree Thrasher and Radiant, Serra Archangel", &[0x1CDD]),
            ("Armix, Filigree Thrasher and Siani, Eye of the Storm", &[0x1CDE]),
            ("Dargo, the Shipwrecker and Ludevic, Necro-Alchemist", &[0x1CDF]),
            ("Eligeth, Crossroads Augur and Kediss, Emberclaw Familiar", &[0x1CE0]),
            ("The Ninth Doctor and Ace, Fearless Rebel", &[0x1CE1]),
            ("Safana, Calimport Cutthroat and Shameless Charlatan", &[0x1CE2]),
            ("The Eighth Doctor and Amy Pond", &[0x1CE3]),
            ("Amber Gristle O'Maul and Dungeon Delver", &[0x1CE4]),
            ("Breeches, Brazen Plunderer and Radiant, Serra Archangel", &[0x1CE5]),
            ("Glacian, Powerstone Engineer and Ludevic, Necro-Alchemist", &[0x1CE6]),
            ("Alharu, Solemn Ritualist and Bruse Tarl, Boorish Herder", &[0x1CE7]),
            ("Anara, Wolvid Familiar and Rebbec, Architect of Ascension", &[0x1CE8]),
            ("Abdel Adrian, Gorion's Ward and Criminal Past", &[0x1CE9]),
            ("Akroma, Vision of Ixidor and Numa, Joraga Chieftain", &[0x1CEA]),
            ("Squall, Gunblade Duelist", &[0x1CEB]),
            ("Captain Rex Nebula", &[0x1CEC]),
            ("Tetzin, Gnome Champion", &[0x1CED]),
            ("Satsuki, the Living Lore", &[0x1CEE]),
            ("The Seventh Doctor and Graham O'Brien", &[0x1CEF]),
            ("Loot, the Anomaly", &[0x1CF0]),
            ("Suki, Kyoshi Captain", &[0x1CF1]),
            ("Sokka, Wolf Cove's Protector", &[0x1CF2]),
            ("Brawn, Amadeus Cho", &[0x1CF3]),
            ("The Wasp, Winsome Avenger", &[0x1CF4]),
            ("Count Nefaria", &[0x1CF5]),
            ("Niambi, Faithful Healer", &[0x1CF6]),
            ("Wasp, Shrinking Savior", &[0x1CF7]),
            ("Zevlor, Elturel Exile", &[0x1CF8]),
            ("Keleth, Sunmane Familiar and Thrasios, Triton Hero", &[0x1CF9]),
            ("Tivadar of Thorn", &[0x1CFA]),
            ("Myra the Magnificent", &[0x1CFB]),
            ("The Howling Commandos", &[0x1CFC]),
            ("The Falcon, Sam Wilson", &[0x1CFD]),
            ("Black Widow, Daring Operative", &[0x1CFE]),
            ("Lae'zel, Vlaakith's Champion and Haunted One", &[0x1CFF]),
            ("Amber Gristle O'Maul and Flaming Fist", &[0x1D00]),
            ("The Fifteenth Doctor and Yasmin Khan", &[0x1D01]),
            ("The Most Dangerous Gamer", &[0x1D02]),
            ("Dee Kay, Finder of the Lost", &[0x1D03]),
            ("Spinnerette, Arachnobat", &[0x1D04]),
            ("Jorn, God of Winter", &[0x1D05]),
            ("Hogaak, Arisen Necropolis", &[0x1D06]),
            ("Quicksilver, Pietro Maximoff", &[0x1D07]),
            ("Leonardo, Worldly Warrior", &[0x1D08]),
            ("Anara, Wolvid Familiar and Glacian, Powerstone Engineer", &[0x1D09]),
            ("Alena, Kessig Trapper and Francisco, Fowl Marauder", &[0x1D0A]),
            ("Anara, Wolvid Familiar and Malcolm, Keen-Eyed Navigator", &[0x1D0B]),
            ("Owen Grady, Raptor Trainer and Blue, Loyal Raptor", &[0x1D0C]),
            ("Nahiri, the Lithomancer", &[0x1D0D]),
            ("Freyalise, Llanowar's Fury", &[0x1D0E]),
            ("Ob Nixilis of the Black Oath", &[0x1D0F]),
            ("Yennett, Cryptic Sovereign", &[0x1D10]),
            ("Ardenn, Intrepid Archaeologist and Rograkh, Son of Rohgahh", &[0x1D11]),
            ("Krark, the Thumbless and Sakashima of a Thousand Faces", &[0x1D12]),
            ("Thrasios, Triton Hero and Vial Smasher the Fierce", &[0x1D13]),
            ("Breeches, Brazen Plunderer and Malcolm, Keen-Eyed Navigator", &[0x1D14]),
            ("Alena, Kessig Trapper and Gilanra, Caller of Wirewood", &[0x1D15]),
            ("Tana, the Bloodsower and Tymna the Weaver", &[0x1D16]),
            ("Wyll, Blade of Frontiers and Sword Coast Sailor", &[0x1D17]),
            ("Sakashima of a Thousand Faces and Vial Smasher the Fierce", &[0x1D18]),
            ("Tevesh Szat, Doom of Fools and Thrasios, Triton Hero", &[0x1D19]),
            ("Malcolm, Keen-Eyed Navigator and Tymna the Weaver", &[0x1D1A]),
            ("Shadowheart, Dark Justiciar and Master Chef", &[0x1D1B]),
            ("Wilson, Refined Grizzly and Raised by Giants", &[0x1D1C]),
            ("Eligeth, Crossroads Augur and Siani, Eye of the Storm", &[0x1D1D]),
            ("Wilson, Refined Grizzly and Noble Heritage", &[0x1D1E]),
            ("Kediss, Emberclaw Familiar and Rograkh, Son of Rohgahh", &[0x1D1F]),
            ("Rograkh, Son of Rohgahh and Tymna the Weaver", &[0x1D20]),
            ("Elmar, Ulvenwald Informant and Wernog, Rider's Chaplain", &[0x1D21]),
            ("Rebbec, Architect of Ascension and Silas Renn, Seeker Adept", &[0x1D22]),
            ("The Fourteenth Doctor and Rose Noble", &[0x1D23]),
            ("Abdel Adrian, Gorion's Ward and Far Traveler", &[0x1D24]),
            ("Othelm, Sigardian Outcast and Wernog, Rider's Chaplain", &[0x1D25]),
            ("Cecily, Haunted Mage and Elmar, Ulvenwald Informant", &[0x1D26]),
            ("The Tenth Doctor and Susan Foreman", &[0x1D27]),
            ("Akiri, Line-Slinger and Thrasios, Triton Hero", &[0x1D28]),
            ("Jeska, Thrice Reborn and Tymna the Weaver", &[0x1D29]),
            ("Hargilde, Kindly Runechanter and Wernog, Rider's Chaplain", &[0x1D2A]),
            ("Ikra Shidiqi, the Usurper and Prava of the Steel Legion", &[0x1D2B]),
            ("Krark, the Thumbless and Thrasios, Triton Hero", &[0x1D2C]),
            ("Gilanra, Caller of Wirewood and Kodama of the East Tree", &[0x1D2D]),
            ("Cecily, Haunted Mage and Wernog, Rider's Chaplain", &[0x1D2E]),
            ("Francisco, Fowl Marauder and Thrasios, Triton Hero", &[0x1D2F]),
            ("Kydele, Chosen of Kruphix and Tymna the Weaver", &[0x1D30]),
            ("Bruse Tarl, Boorish Herder and Thrasios, Triton Hero", &[0x1D31]),
            ("Esior, Wardwing Familiar and Ishai, Ojutai Dragonspeaker", &[0x1D32]),
            ("Thrasios, Triton Hero and Toggo, Goblin Weaponsmith", &[0x1D33]),
            ("Ikra Shidiqi, the Usurper and Ishai, Ojutai Dragonspeaker", &[0x1D34]),
            ("Volo, Itinerant Scholar and Master Chef", &[0x1D35]),
            ("Ikra Shidiqi, the Usurper and Tymna the Weaver", &[0x1D36]),
            ("Ishai, Ojutai Dragonspeaker and Vial Smasher the Fierce", &[0x1D37]),
            ("Krark, the Thumbless and Silas Renn, Seeker Adept", &[0x1D38]),
            ("Wilson, Refined Grizzly and Cultist of the Absolute", &[0x1D39]),
            ("Krark, the Thumbless and Vial Smasher the Fierce", &[0x1D3A]),
            ("Sakashima of a Thousand Faces and Tymna the Weaver", &[0x1D3B]),
            ("Kodama of the East Tree and Tymna the Weaver", &[0x1D3C]),
            ("Dargo, the Shipwrecker and Jeska, Thrice Reborn", &[0x1D3D]),
            ("Bebop, Skull & Crossbones and Rocksteady, Mutant Marauder", &[0x1D3E]),
            ("Cecily, Haunted Mage and Sophina, Spearsage Deserter", &[0x1D3F]),
            ("Ishai, Ojutai Dragonspeaker and Kediss, Emberclaw Familiar", &[0x1D40]),
            ("Sidar Kondo of Jamuraa and Tymna the Weaver", &[0x1D41]),
            ("Erinis, Gloom Stalker and Scion of Halaster", &[0x1D42]),
            ("Dargo, the Shipwrecker and Reyhan, Last of the Abzan", &[0x1D43]),
            ("Dargo, the Shipwrecker and Malcolm, Keen-Eyed Navigator", &[0x1D44]),
            ("Krark, the Thumbless and Tymna the Weaver", &[0x1D45]),
            ("Gut, True Soul Zealot and Haunted One", &[0x1D46]),
            ("Ardenn, Intrepid Archaeologist and Kediss, Emberclaw Familiar", &[0x1D47]),
            ("The Second Doctor and Leela, Sevateem Warrior", &[0x1D48]),
            ("Ravos, Soultender and Tymna the Weaver", &[0x1D49]),
            ("Keleth, Sunmane Familiar and Rograkh, Son of Rohgahh", &[0x1D4A]),
            ("Sophina, Spearsage Deserter and Wernog, Rider's Chaplain", &[0x1D4B]),
            ("Armix, Filigree Thrasher and Silas Renn, Seeker Adept", &[0x1D4C]),
            ("Akiri, Line-Slinger and Ardenn, Intrepid Archaeologist", &[0x1D4D]),
            ("The Third Doctor and Sarah Jane Smith", &[0x1D4E]),
            ("Evie Frye and Jacob Frye", &[0x1D4F]),
            ("Kraum, Ludevic's Opus and Vial Smasher the Fierce", &[0x1D50]),
            ("Wilson, Refined Grizzly and Agent of the Shadow Thieves", &[0x1D51]),
            ("Bjorna, Nightfall Alchemist and Elmar, Ulvenwald Informant", &[0x1D52]),
            ("Burakos, Party Leader and Haunted One", &[0x1D53]),
            ("Dargo, the Shipwrecker and Thrasios, Triton Hero", &[0x1D54]),
            ("Reyhan, Last of the Abzan and Slurrk, All-Ingesting", &[0x1D55]),
            ("Kodama of the East Tree and Thrasios, Triton Hero", &[0x1D56]),
            ("Dargo, the Shipwrecker and Silas Renn, Seeker Adept", &[0x1D57]),
            ("Jaheira, Friend of the Forest and Street Urchin", &[0x1D58]),
            ("Jeska, Thrice Reborn and Rograkh, Son of Rohgahh", &[0x1D59]),
            ("Volo, Itinerant Scholar and Folk Hero", &[0x1D5A]),
            ("The Thirteenth Doctor and Ryan Sinclair", &[0x1D5B]),
            ("Ishai, Ojutai Dragonspeaker and Kraum, Ludevic's Opus", &[0x1D5C]),
            ("Ikra Shidiqi, the Usurper and Sidar Kondo of Jamuraa", &[0x1D5D]),
            ("Tana, the Bloodsower and Tevesh Szat, Doom of Fools", &[0x1D5E]),
            ("Ravos, Soultender and Thrasios, Triton Hero", &[0x1D5F]),
            ("Abdel Adrian, Gorion's Ward and Agent of the Iron Throne", &[0x1D60]),
            ("Ravos, Soultender and Tormod, the Desecrator", &[0x1D61]),
            ("Shadowheart, Dark Justiciar and Cloakwood Hermit", &[0x1D62]),
            ("Ardenn, Intrepid Archaeologist and Esior, Wardwing Familiar", &[0x1D63]),
            ("Brinelin, the Moon Kraken and Gilanra, Caller of Wirewood", &[0x1D64]),
            ("The Sixth Doctor and Peri Brown", &[0x1D65]),
            ("Burakos, Party Leader and Guild Artisan", &[0x1D66]),
            ("Kydele, Chosen of Kruphix and Thrasios, Triton Hero", &[0x1D67]),
            ("Ishai, Ojutai Dragonspeaker and Tana, the Bloodsower", &[0x1D68]),
            ("Ludevic, Necro-Alchemist and Tymna the Weaver", &[0x1D69]),
            ("Ardenn, Intrepid Archaeologist and Kraum, Ludevic's Opus", &[0x1D6A]),
            ("Sidar Kondo of Jamuraa and Silas Renn, Seeker Adept", &[0x1D6B]),
            ("Jaheira, Friend of the Forest and Agent of the Iron Throne", &[0x1D6C]),
            ("Livaan, Cultist of Tiamat and Sword Coast Sailor", &[0x1D6D]),
            ("Kodama of the East Tree and Kraum, Ludevic's Opus", &[0x1D6E]),
            ("Burakos, Party Leader and Sword Coast Sailor", &[0x1D6F]),
            ("Halsin, Emerald Archdruid and Inspiring Leader", &[0x1D70]),
            ("Zellix, Sanity Flayer and Scion of Halaster", &[0x1D71]),
            ("Ishai, Ojutai Dragonspeaker and Kodama of the East Tree", &[0x1D72]),
            ("Shadowheart, Dark Justiciar and Noble Heritage", &[0x1D73]),
            ("Jeska, Thrice Reborn and Tevesh Szat, Doom of Fools", &[0x1D74]),
            ("The Fifth Doctor and Susan Foreman", &[0x1D75]),
            ("Sakashima of a Thousand Faces and Tormod, the Desecrator", &[0x1D76]),
            ("Kamahl, Heart of Krosa and Tymna the Weaver", &[0x1D77]),
            ("Gale, Waterdeep Prodigy and Master Chef", &[0x1D78]),
            ("The War Doctor and K-9, Mark I", &[0x1D79]),
            ("Falthis, Shadowcat Familiar and Kediss, Emberclaw Familiar", &[0x1D7A]),
            ("Kraum, Ludevic's Opus and Tevesh Szat, Doom of Fools", &[0x1D7B]),
            ("Shadowheart, Dark Justiciar and Inspiring Leader", &[0x1D7C]),
            ("Esior, Wardwing Familiar and Tymna the Weaver", &[0x1D7D]),
            ("Ishai, Ojutai Dragonspeaker and Thrasios, Triton Hero", &[0x1D7E]),
            ("Sidar Kondo of Jamuraa and Tana, the Bloodsower", &[0x1D7F]),
            ("Sidar Kondo of Jamuraa and Vial Smasher the Fierce", &[0x1D80]),
            ("Lae'zel, Vlaakith's Champion and Noble Heritage", &[0x1D81]),
            ("Zellix, Sanity Flayer and Agent of the Iron Throne", &[0x1D82]),
            ("Krark, the Thumbless and Kydele, Chosen of Kruphix", &[0x1D83]),
            ("Ardenn, Intrepid Archaeologist and Toggo, Goblin Weaponsmith", &[0x1D84]),
            ("Ikra Shidiqi, the Usurper and Sakashima of a Thousand Faces", &[0x1D85]),
            ("Ganax, Astral Hunter and Haunted One", &[0x1D86]),
            ("Ardenn, Intrepid Archaeologist and Vial Smasher the Fierce", &[0x1D87]),
            ("Malcolm, Keen-Eyed Navigator and Sakashima of a Thousand Faces", &[0x1D88]),
            ("Wilson, Refined Grizzly and Tavern Brawler", &[0x1D89]),
            ("Kraum, Ludevic's Opus and Tormod, the Desecrator", &[0x1D8A]),
            ("Bjorna, Nightfall Alchemist and Othelm, Sigardian Outcast", &[0x1D8B]),
            ("Ravos, Soultender and Reyhan, Last of the Abzan", &[0x1D8C]),
            ("Wyll, Blade of Frontiers and Dungeon Delver", &[0x1D8D]),
            ("Bruse Tarl, Boorish Herder and Tymna the Weaver", &[0x1D8E]),
            ("Kydele, Chosen of Kruphix and Tevesh Szat, Doom of Fools", &[0x1D8F]),
            ("Ganax, Astral Hunter and Dragon Cultist", &[0x1D90]),
            ("Ikra Shidiqi, the Usurper and Ludevic, Necro-Alchemist", &[0x1D91]),
            ("Ikra Shidiqi, the Usurper and Rograkh, Son of Rohgahh", &[0x1D92]),
            ("Abdel Adrian, Gorion's Ward and Street Urchin", &[0x1D93]),
            ("Ishai, Ojutai Dragonspeaker and Tevesh Szat, Doom of Fools", &[0x1D94]),
            ("Alharu, Solemn Ritualist and Reyhan, Last of the Abzan", &[0x1D95]),
            ("Keskit, the Flesh Sculptor and Toggo, Goblin Weaponsmith", &[0x1D96]),
            ("Leonardo, the Balance and Splinter, the Mentor", &[0x1D97]),
            ("Ishai, Ojutai Dragonspeaker and Krark, the Thumbless", &[0x1D98]),
            ("Sengir, the Dark Baron and Tevesh Szat, Doom of Fools", &[0x1D99]),
            ("Falthis, Shadowcat Familiar and Tana, the Bloodsower", &[0x1D9A]),
            ("Jeska, Thrice Reborn and Thrasios, Triton Hero", &[0x1D9B]),
            ("Thrasios, Triton Hero and Tormod, the Desecrator", &[0x1D9C]),
            ("Ganax, Astral Hunter and Guild Artisan", &[0x1D9D]),
            ("Breeches, Brazen Plunderer and Francisco, Fowl Marauder", &[0x1D9E]),
            ("Bruse Tarl, Boorish Herder and Malcolm, Keen-Eyed Navigator", &[0x1D9F]),
            ("Kraum, Ludevic's Opus and Ravos, Soultender", &[0x1DA0]),
            ("Ganax, Astral Hunter and Agent of the Iron Throne", &[0x1DA1]),
            ("Dargo, the Shipwrecker and Ikra Shidiqi, the Usurper", &[0x1DA2]),
            ("Ganax, Astral Hunter and Far Traveler", &[0x1DA3]),
            ("Shadowheart, Dark Justiciar and Folk Hero", &[0x1DA4]),
            ("Akroma, Vision of Ixidor and Ikra Shidiqi, the Usurper", &[0x1DA5]),
            ("Shadowheart, Dark Justiciar and Agent of the Iron Throne", &[0x1DA6]),
            ("Jeska, Thrice Reborn and Kediss, Emberclaw Familiar", &[0x1DA7]),
            ("Tymna the Weaver and Vial Smasher the Fierce", &[0x1DA8]),
            ("Bruse Tarl, Boorish Herder and Silas Renn, Seeker Adept", &[0x1DA9]),
            ("Durnan of the Yawning Portal and Sword Coast Sailor", &[0x1DAA]),
            ("The Second Doctor and Susan Foreman", &[0x1DAB]),
            ("Rasaad yn Bashir and Sword Coast Sailor", &[0x1DAC]),
            ("Nadier, Agent of the Duskenel and Tana, the Bloodsower", &[0x1DAD]),
            ("Akiri, Line-Slinger and Malcolm, Keen-Eyed Navigator", &[0x1DAE]),
            ("Silas Renn, Seeker Adept and Toggo, Goblin Weaponsmith", &[0x1DAF]),
            ("Silas Renn, Seeker Adept and Tana, the Bloodsower", &[0x1DB0]),
            ("Jaheira, Friend of the Forest and Guild Artisan", &[0x1DB1]),
            ("Sakashima of a Thousand Faces and Tana, the Bloodsower", &[0x1DB2]),
            ("Bruse Tarl, Boorish Herder and Ishai, Ojutai Dragonspeaker", &[0x1DB3]),
            ("Kraum, Ludevic's Opus and Thrasios, Triton Hero", &[0x1DB4]),
            ("Akiri, Line-Slinger and Armix, Filigree Thrasher", &[0x1DB5]),
            ("Ishai, Ojutai Dragonspeaker and Tymna the Weaver", &[0x1DB6]),
            ("Francisco, Fowl Marauder and Kraum, Ludevic's Opus", &[0x1DB7]),
            ("Kraum, Ludevic's Opus and Ludevic, Necro-Alchemist", &[0x1DB8]),
            ("Francisco, Fowl Marauder and Rograkh, Son of Rohgahh", &[0x1DB9]),
            ("Eligeth, Crossroads Augur and Esior, Wardwing Familiar", &[0x1DBA]),
            ("Sidar Kondo of Jamuraa and Tormod, the Desecrator", &[0x1DBB]),
            ("Akiri, Line-Slinger and Reyhan, Last of the Abzan", &[0x1DBC]),
            ("Falthis, Shadowcat Familiar and Jeska, Thrice Reborn", &[0x1DBD]),
            ("Ardenn, Intrepid Archaeologist and Jeska, Thrice Reborn", &[0x1DBE]),
            ("Wilson, Refined Grizzly and Sword Coast Sailor", &[0x1DBF]),
            ("Keleth, Sunmane Familiar and Reyhan, Last of the Abzan", &[0x1DC0]),
            ("Brinelin, the Moon Kraken and Ikra Shidiqi, the Usurper", &[0x1DC1]),
            ("Akiri, Line-Slinger and Toggo, Goblin Weaponsmith", &[0x1DC2]),
            ("Abdel Adrian, Gorion's Ward and Master Chef", &[0x1DC3]),
            ("Elmar, Ulvenwald Informant and Sophina, Spearsage Deserter", &[0x1DC4]),
            ("Tevesh Szat, Doom of Fools and Tymna the Weaver", &[0x1DC5]),
            ("Jeska, Thrice Reborn and Tana, the Bloodsower", &[0x1DC6]),
            ("Gale, Waterdeep Prodigy and Raised by Giants", &[0x1DC7]),
            ("Francisco, Fowl Marauder and Ishai, Ojutai Dragonspeaker", &[0x1DC8]),
            ("Livio, Oathsworn Sentinel and Thrasios, Triton Hero", &[0x1DC9]),
            ("Alena, Kessig Trapper and Kodama of the East Tree", &[0x1DCA]),
            ("Bruse Tarl, Boorish Herder and Tana, the Bloodsower", &[0x1DCB]),
            ("Vhal, Candlekeep Researcher and Clan Crafter", &[0x1DCC]),
            ("Ganax, Astral Hunter and Candlekeep Sage", &[0x1DCD]),
            ("Sidar Kondo of Jamuraa and Tevesh Szat, Doom of Fools", &[0x1DCE]),
            ("Kamahl, Heart of Krosa and Kodama of the East Tree", &[0x1DCF]),
            ("Durnan of the Yawning Portal and Agent of the Shadow Thieves", &[0x1DD0]),
            ("Sivriss, Nightmare Speaker and Agent of the Iron Throne", &[0x1DD1]),
            ("Sakashima of a Thousand Faces and Toggo, Goblin Weaponsmith", &[0x1DD2]),
            ("Bjorna, Nightfall Alchemist and Hargilde, Kindly Runechanter", &[0x1DD3]),
            ("Kediss, Emberclaw Familiar and Tymna the Weaver", &[0x1DD4]),
            ("The Fourteenth Doctor and Susan Foreman", &[0x1DD5]),
            ("Gilanra, Caller of Wirewood and Kamahl, Heart of Krosa", &[0x1DD6]),
            ("Gilanra, Caller of Wirewood and Kraum, Ludevic's Opus", &[0x1DD7]),
            ("The Sixth Doctor and Sarah Jane Smith", &[0x1DD8]),
            ("Keleth, Sunmane Familiar and Tana, the Bloodsower", &[0x1DD9]),
            ("Bjorna, Nightfall Alchemist and Sophina, Spearsage Deserter", &[0x1DDA]),
            ("Akiri, Line-Slinger and Kydele, Chosen of Kruphix", &[0x1DDB]),
            ("Akroma, Vision of Ixidor and Tana, the Bloodsower", &[0x1DDC]),
            ("Ardenn, Intrepid Archaeologist and Thrasios, Triton Hero", &[0x1DDD]),
            ("Sidar Kondo of Jamuraa and Toggo, Goblin Weaponsmith", &[0x1DDE]),
            ("Wilson, Refined Grizzly and Master Chef", &[0x1DDF]),
            ("Gut, True Soul Zealot and Agent of the Shadow Thieves", &[0x1DE0]),
            ("Akiri, Line-Slinger and Francisco, Fowl Marauder", &[0x1DE1]),
            ("Krark, the Thumbless and Reyhan, Last of the Abzan", &[0x1DE2]),
            ("Silas Renn, Seeker Adept and Tymna the Weaver", &[0x1DE3]),
            ("Gale, Waterdeep Prodigy and Dragon Cultist", &[0x1DE4]),
            ("The Sixth Doctor and Ian Chesterton", &[0x1DE5]),
            ("Abdel Adrian, Gorion's Ward and Inspiring Leader", &[0x1DE6]),
            ("Lae'zel, Vlaakith's Champion and Agent of the Shadow Thieves", &[0x1DE7]),
            ("Brinelin, the Moon Kraken and Kodama of the East Tree", &[0x1DE8]),
            ("The Twelfth Doctor and Graham O'Brien", &[0x1DE9]),
            ("Bruse Tarl, Boorish Herder and Kodama of the East Tree", &[0x1DEA]),
            ("Nadier, Agent of the Duskenel and Tevesh Szat, Doom of Fools", &[0x1DEB]),
            ("Akiri, Line-Slinger and Tymna the Weaver", &[0x1DEC]),
            ("Hargilde, Kindly Runechanter and Sophina, Spearsage Deserter", &[0x1DED]),
            ("Akiri, Line-Slinger and Falthis, Shadowcat Familiar", &[0x1DEE]),
            ("Jeska, Thrice Reborn and Kamahl, Heart of Krosa", &[0x1DEF]),
            ("Zellix, Sanity Flayer and Cloakwood Hermit", &[0x1DF0]),
            ("Kodama of the East Tree and Tormod, the Desecrator", &[0x1DF1]),
            ("Halsin, Emerald Archdruid and Feywild Visitor", &[0x1DF2]),
            ("Lae'zel, Vlaakith's Champion and Clan Crafter", &[0x1DF3]),
            ("Wyll, Blade of Frontiers and Master Chef", &[0x1DF4]),
            ("Amber Gristle O'Maul and Veteran Soldier", &[0x1DF5]),
            ("Bruse Tarl, Boorish Herder and Falthis, Shadowcat Familiar", &[0x1DF6]),
            ("The Sixth Doctor and Barbara Wright", &[0x1DF7]),
            ("Kediss, Emberclaw Familiar and Reyhan, Last of the Abzan", &[0x1DF8]),
            ("The Fifteenth Doctor and Sarah Jane Smith", &[0x1DF9]),
            ("Kydele, Chosen of Kruphix and Ludevic, Necro-Alchemist", &[0x1DFA]),
            ("Prava of the Steel Legion and Thrasios, Triton Hero", &[0x1DFB]),
            ("Sakashima of a Thousand Faces and Thrasios, Triton Hero", &[0x1DFC]),
            ("Elmar, Ulvenwald Informant and Othelm, Sigardian Outcast", &[0x1DFD]),
            ("The War Doctor and Adric, Mathematical Genius", &[0x1DFE]),
            ("Falthis, Shadowcat Familiar and Toggo, Goblin Weaponsmith", &[0x1DFF]),
            ("Gut, True Soul Zealot and Cultist of the Absolute", &[0x1E00]),
            ("Ravos, Soultender and Rograkh, Son of Rohgahh", &[0x1E01]),
            ("Esior, Wardwing Familiar and Krark, the Thumbless", &[0x1E02]),
            ("Dargo, the Shipwrecker and Francisco, Fowl Marauder", &[0x1E03]),
            ("Rograkh, Son of Rohgahh and Sidar Kondo of Jamuraa", &[0x1E04]),
            ("Dargo, the Shipwrecker and Kodama of the East Tree", &[0x1E05]),
            ("Anara, Wolvid Familiar and Rograkh, Son of Rohgahh", &[0x1E06]),
            ("Kamahl, Heart of Krosa and Tormod, the Desecrator", &[0x1E07]),
            ("Tevesh Szat, Doom of Fools and Tormod, the Desecrator", &[0x1E08]),
            ("Kraum, Ludevic's Opus and Kydele, Chosen of Kruphix", &[0x1E09]),
            ("Dargo, the Shipwrecker and Kediss, Emberclaw Familiar", &[0x1E0A]),
            ("The Fifth Doctor and Adric, Mathematical Genius", &[0x1E0B]),
            ("Keskit, the Flesh Sculptor and Silas Renn, Seeker Adept", &[0x1E0C]),
            ("Esior, Wardwing Familiar and Kediss, Emberclaw Familiar", &[0x1E0D]),
            ("Jaheira, Friend of the Forest and Folk Hero", &[0x1E0E]),
            ("Volo, Itinerant Scholar and Noble Heritage", &[0x1E0F]),
            ("Prava of the Steel Legion and Tana, the Bloodsower", &[0x1E10]),
            ("Wilson, Refined Grizzly and Shameless Charlatan", &[0x1E11]),
            ("Anara, Wolvid Familiar and Ishai, Ojutai Dragonspeaker", &[0x1E12]),
            ("Volo, Itinerant Scholar and Scion of Halaster", &[0x1E13]),
            ("Wyll, Blade of Frontiers and Clan Crafter", &[0x1E14]),
            ("Kediss, Emberclaw Familiar and Tana, the Bloodsower", &[0x1E15]),
            ("Lae'zel, Vlaakith's Champion and Inspiring Leader", &[0x1E16]),
            ("Armix, Filigree Thrasher and Thrasios, Triton Hero", &[0x1E17]),
            ("Vhal, Candlekeep Researcher and Haunted One", &[0x1E18]),
            ("Francisco, Fowl Marauder and Keleth, Sunmane Familiar", &[0x1E19]),
            ("Toggo, Goblin Weaponsmith and Vial Smasher the Fierce", &[0x1E1A]),
            ("Kydele, Chosen of Kruphix and Toggo, Goblin Weaponsmith", &[0x1E1B]),
            ("Keskit, the Flesh Sculptor and Tormod, the Desecrator", &[0x1E1C]),
            ("Cecily, Haunted Mage and Hargilde, Kindly Runechanter", &[0x1E1D]),
            ("Amber Gristle O'Maul and Criminal Past", &[0x1E1E]),
            ("Jaheira, Friend of the Forest and Cloakwood Hermit", &[0x1E1F]),
            ("Akiri, Line-Slinger and Ikra Shidiqi, the Usurper", &[0x1E20]),
            ("Volo, Itinerant Scholar and Far Traveler", &[0x1E21]),
            ("Keskit, the Flesh Sculptor and Tana, the Bloodsower", &[0x1E22]),
            ("Ellyn Harbreeze, Busybody and Master Chef", &[0x1E23]),
            ("Ludevic, Necro-Alchemist and Tevesh Szat, Doom of Fools", &[0x1E24]),
            ("Burakos, Party Leader and Clan Crafter", &[0x1E25]),
            ("Lulu, Loyal Hollyphant and Cloakwood Hermit", &[0x1E26]),
            ("Ludevic, Necro-Alchemist and Reyhan, Last of the Abzan", &[0x1E27]),
            ("Ganax, Astral Hunter and Folk Hero", &[0x1E28]),
            ("Kediss, Emberclaw Familiar and Keleth, Sunmane Familiar", &[0x1E29]),
            ("Alena, Kessig Trapper and Livio, Oathsworn Sentinel", &[0x1E2A]),
            ("Bjorna, Nightfall Alchemist and Cecily, Haunted Mage", &[0x1E2B]),
            ("Jaheira, Friend of the Forest and Feywild Visitor", &[0x1E2C]),
            ("Vhal, Candlekeep Researcher and Tavern Brawler", &[0x1E2D]),
            ("Alena, Kessig Trapper and Kydele, Chosen of Kruphix", &[0x1E2E]),
            ("Falthis, Shadowcat Familiar and Rograkh, Son of Rohgahh", &[0x1E2F]),
            ("Rebbec, Architect of Ascension and Sakashima of a Thousand Faces", &[0x1E30]),
            ("The Fourteenth Doctor and Dan Lewis", &[0x1E31]),
            ("Ikra Shidiqi, the Usurper and Ravos, Soultender", &[0x1E32]),
            ("Akiri, Line-Slinger and Bruse Tarl, Boorish Herder", &[0x1E33]),
            ("Akiri, Line-Slinger and Kediss, Emberclaw Familiar", &[0x1E34]),
            ("Rograkh, Son of Rohgahh and Toggo, Goblin Weaponsmith", &[0x1E35]),
            ("Abdel Adrian, Gorion's Ward and Cultist of the Absolute", &[0x1E36]),
            ("Erinis, Gloom Stalker and Agent of the Shadow Thieves", &[0x1E37]),
            ("Wilson, Refined Grizzly and Scion of Halaster", &[0x1E38]),
            ("Ardenn, Intrepid Archaeologist and Rebbec, Architect of Ascension", &[0x1E39]),
            ("Erinis, Gloom Stalker and Sword Coast Sailor", &[0x1E3A]),
            ("Silas Renn, Seeker Adept and Thrasios, Triton Hero", &[0x1E3B]),
            ("Kodama of the East Tree and Rograkh, Son of Rohgahh", &[0x1E3C]),
            ("Ikra Shidiqi, the Usurper and Reyhan, Last of the Abzan", &[0x1E3D]),
            ("Ich-Tekik, Salvage Splicer and Malcolm, Keen-Eyed Navigator", &[0x1E3E]),
            ("Brinelin, the Moon Kraken and Vial Smasher the Fierce", &[0x1E3F]),
            ("Ikra Shidiqi, the Usurper and Vial Smasher the Fierce", &[0x1E40]),
            ("Miara, Thorn of the Glade and Tana, the Bloodsower", &[0x1E41]),
            ("Halana, Kessig Ranger and Kodama of the East Tree", &[0x1E42]),
            ("Falthis, Shadowcat Familiar and Ishai, Ojutai Dragonspeaker", &[0x1E43]),
            ("Kodama of the East Tree and Ludevic, Necro-Alchemist", &[0x1E44]),
            ("Akroma, Vision of Ixidor and Kodama of the East Tree", &[0x1E45]),
            ("Jaheira, Friend of the Forest and Master Chef", &[0x1E46]),
            ("Ishai, Ojutai Dragonspeaker and Sakashima of a Thousand Faces", &[0x1E47]),
            ("Anara, Wolvid Familiar and Keleth, Sunmane Familiar", &[0x1E48]),
            ("Livaan, Cultist of Tiamat and Acolyte of Bahamut", &[0x1E49]),
            ("Silas Renn, Seeker Adept and Vial Smasher the Fierce", &[0x1E4A]),
            ("Kediss, Emberclaw Familiar and Sakashima of a Thousand Faces", &[0x1E4B]),
            ("Gale, Waterdeep Prodigy and Tavern Brawler", &[0x1E4C]),
            ("Viconia, Drow Apostate and Cloakwood Hermit", &[0x1E4D]),
            ("Siani, Eye of the Storm and Tymna the Weaver", &[0x1E4E]),
            ("Esior, Wardwing Familiar and Keleth, Sunmane Familiar", &[0x1E4F]),
            ("The Seventh Doctor and Dan Lewis", &[0x1E50]),
            ("Akiri, Line-Slinger and Esior, Wardwing Familiar", &[0x1E51]),
            ("The Fourteenth Doctor and Adric, Mathematical Genius", &[0x1E52]),
            ("The First Doctor and Ryan Sinclair", &[0x1E53]),
            ("Livaan, Cultist of Tiamat and Tavern Brawler", &[0x1E54]),
            ("Krark, the Thumbless and Tana, the Bloodsower", &[0x1E55]),
            ("Silas Renn, Seeker Adept and Tormod, the Desecrator", &[0x1E56]),
            ("Bruse Tarl, Boorish Herder and Kediss, Emberclaw Familiar", &[0x1E57]),
            ("Kamahl, Heart of Krosa and Thrasios, Triton Hero", &[0x1E58]),
            ("Akroma, Vision of Ixidor and Kraum, Ludevic's Opus", &[0x1E59]),
            ("Kamahl, Heart of Krosa and Tana, the Bloodsower", &[0x1E5A]),
            ("Tevesh Szat, Doom of Fools and Vial Smasher the Fierce", &[0x1E5B]),
            ("Halsin, Emerald Archdruid and Agent of the Iron Throne", &[0x1E5C]),
            ("Wyll, Blade of Frontiers and Agent of the Shadow Thieves", &[0x1E5D]),
            ("Akroma, Vision of Ixidor and Ravos, Soultender", &[0x1E5E]),
            ("Ardenn, Intrepid Archaeologist and Ishai, Ojutai Dragonspeaker", &[0x1E5F]),
            ("Ikra Shidiqi, the Usurper and Krark, the Thumbless", &[0x1E60]),
            ("Shadowheart, Dark Justiciar and Popular Entertainer", &[0x1E61]),
            ("Armix, Filigree Thrasher and Toggo, Goblin Weaponsmith", &[0x1E62]),
            ("Anara, Wolvid Familiar and Ardenn, Intrepid Archaeologist", &[0x1E63]),
            ("Dargo, the Shipwrecker and Tormod, the Desecrator", &[0x1E64]),
            ("Falthis, Shadowcat Familiar and Sengir, the Dark Baron", &[0x1E65]),
            ("Zellix, Sanity Flayer and Cultist of the Absolute", &[0x1E66]),
            ("Ikra Shidiqi, the Usurper and Thrasios, Triton Hero", &[0x1E67]),
            ("The Fourteenth Doctor and Sarah Jane Smith", &[0x1E68]),
            ("Alena, Kessig Trapper and Thrasios, Triton Hero", &[0x1E69]),
            ("Ardenn, Intrepid Archaeologist and Ikra Shidiqi, the Usurper", &[0x1E6A]),
            ("Armix, Filigree Thrasher and Ghost of Ramirez DePietro", &[0x1E6B]),
            ("Ikra Shidiqi, the Usurper and Jeska, Thrice Reborn", &[0x1E6C]),
            ("Armix, Filigree Thrasher and Kraum, Ludevic's Opus", &[0x1E6D]),
            ("Sengir, the Dark Baron and Tana, the Bloodsower", &[0x1E6E]),
            ("Lulu, Loyal Hollyphant and Feywild Visitor", &[0x1E6F]),
            ("Akiri, Line-Slinger and Sakashima of a Thousand Faces", &[0x1E70]),
            ("Skanos Dragonheart and Criminal Past", &[0x1E71]),
            ("The Fourteenth Doctor and Donna Noble", &[0x1E72]),
            ("Bruse Tarl, Boorish Herder and Sengir, the Dark Baron", &[0x1E73]),
            ("Reyhan, Last of the Abzan and Silas Renn, Seeker Adept", &[0x1E74]),
            ("Anara, Wolvid Familiar and Kediss, Emberclaw Familiar", &[0x1E75]),
            ("Krark, the Thumbless and Malcolm, Keen-Eyed Navigator", &[0x1E76]),
            ("Othelm, Sigardian Outcast and Sophina, Spearsage Deserter", &[0x1E77]),
            ("Vhal, Candlekeep Researcher and Agent of the Shadow Thieves", &[0x1E78]),
            ("The Second Doctor and Jamie McCrimmon", &[0x1E79]),
            ("Akiri, Line-Slinger and Rograkh, Son of Rohgahh", &[0x1E7A]),
            ("Dargo, the Shipwrecker and Sidar Kondo of Jamuraa", &[0x1E7B]),
            ("Ardenn, Intrepid Archaeologist and Bruse Tarl, Boorish Herder", &[0x1E7C]),
            ("Bruse Tarl, Boorish Herder and Jeska, Thrice Reborn", &[0x1E7D]),
            ("Ishai, Ojutai Dragonspeaker and Kamahl, Heart of Krosa", &[0x1E7E]),
            ("Kediss, Emberclaw Familiar and Vial Smasher the Fierce", &[0x1E7F]),
            ("Ardenn, Intrepid Archaeologist and Armix, Filigree Thrasher", &[0x1E80]),
            ("Gilanra, Caller of Wirewood and Tevesh Szat, Doom of Fools", &[0x1E81]),
            ("Jeska, Thrice Reborn and Malcolm, Keen-Eyed Navigator", &[0x1E82]),
            ("The War Doctor and Vislor Turlough", &[0x1E83]),
            ("Akroma, Vision of Ixidor and Tymna the Weaver", &[0x1E84]),
            ("Ishai, Ojutai Dragonspeaker and Slurrk, All-Ingesting", &[0x1E85]),
            ("Alora, Merry Thief and Candlekeep Sage", &[0x1E86]),
            ("Gut, True Soul Zealot and Guild Artisan", &[0x1E87]),
            ("Akiri, Line-Slinger and Keskit, the Flesh Sculptor", &[0x1E88]),
            ("Hargilde, Kindly Runechanter and Othelm, Sigardian Outcast", &[0x1E89]),
            ("Wilson, Refined Grizzly and Clan Crafter", &[0x1E8A]),
            ("Ishai, Ojutai Dragonspeaker and Ludevic, Necro-Alchemist", &[0x1E8B]),
            ("Jeska, Thrice Reborn and Silas Renn, Seeker Adept", &[0x1E8C]),
            ("Prava of the Steel Legion and Tormod, the Desecrator", &[0x1E8D]),
            ("Esior, Wardwing Familiar and Kodama of the East Tree", &[0x1E8E]),
            ("Keskit, the Flesh Sculptor and Tevesh Szat, Doom of Fools", &[0x1E8F]),
            ("Sivriss, Nightmare Speaker and Scion of Halaster", &[0x1E90]),
            ("Halana, Kessig Ranger and Ravos, Soultender", &[0x1E91]),
            ("Ikra Shidiqi, the Usurper and Toggo, Goblin Weaponsmith", &[0x1E92]),
            ("Halana, Kessig Ranger and Vial Smasher the Fierce", &[0x1E93]),
            ("The Seventh Doctor and Jamie McCrimmon", &[0x1E94]),
            ("Jeska, Thrice Reborn and Sidar Kondo of Jamuraa", &[0x1E95]),
            ("Kydele, Chosen of Kruphix and Miara, Thorn of the Glade", &[0x1E96]),
            ("Bruse Tarl, Boorish Herder and Vial Smasher the Fierce", &[0x1E97]),
            ("Gut, True Soul Zealot and Scion of Halaster", &[0x1E98]),
            ("Esior, Wardwing Familiar and Ikra Shidiqi, the Usurper", &[0x1E99]),
            ("Falthis, Shadowcat Familiar and Keleth, Sunmane Familiar", &[0x1E9A]),
            ("Erinis, Gloom Stalker and Flaming Fist", &[0x1E9B]),
            ("Livaan, Cultist of Tiamat and Dragon Cultist", &[0x1E9C]),
            ("Dargo, the Shipwrecker and Kydele, Chosen of Kruphix", &[0x1E9D]),
            ("Rograkh, Son of Rohgahh and Vial Smasher the Fierce", &[0x1E9E]),
            ("Esior, Wardwing Familiar and Radiant, Serra Archangel", &[0x1E9F]),
            ("Radiant, Serra Archangel and Siani, Eye of the Storm", &[0x1EA0]),
            ("Akroma, Vision of Ixidor and Vial Smasher the Fierce", &[0x1EA1]),
            ("Esior, Wardwing Familiar and Tana, the Bloodsower", &[0x1EA2]),
            ("Ludevic, Necro-Alchemist and Thrasios, Triton Hero", &[0x1EA3]),
            ("Nadier, Agent of the Duskenel and Reyhan, Last of the Abzan", &[0x1EA4]),
            ("Toggo, Goblin Weaponsmith and Tymna the Weaver", &[0x1EA5]),
            ("Zellix, Sanity Flayer and Street Urchin", &[0x1EA6]),
            ("The Fifth Doctor and Nardole, Resourceful Cyborg", &[0x1EA7]),
            ("Jeska, Thrice Reborn and Kydele, Chosen of Kruphix", &[0x1EA8]),
            ("Akroma, Vision of Ixidor and Anara, Wolvid Familiar", &[0x1EA9]),
            ("Akroma, Vision of Ixidor and Ardenn, Intrepid Archaeologist", &[0x1EAA]),
            ("Jeska, Thrice Reborn and Kodama of the East Tree", &[0x1EAB]),
            ("Volo, Itinerant Scholar and Feywild Visitor", &[0x1EAC]),
            ("Ishai, Ojutai Dragonspeaker and Ravos, Soultender", &[0x1EAD]),
            ("Reyhan, Last of the Abzan and Vial Smasher the Fierce", &[0x1EAE]),
            ("Krark, the Thumbless and Tevesh Szat, Doom of Fools", &[0x1EAF]),
            ("Ellyn Harbreeze, Busybody and Feywild Visitor", &[0x1EB0]),
            ("The Third Doctor and Tegan Jovanka", &[0x1EB1]),
            ("Kraum, Ludevic's Opus and Sakashima of a Thousand Faces", &[0x1EB2]),
            ("Ludevic, Necro-Alchemist and Tormod, the Desecrator", &[0x1EB3]),
            ("Ravos, Soultender and Silas Renn, Seeker Adept", &[0x1EB4]),
            ("Burakos, Party Leader and Agent of the Shadow Thieves", &[0x1EB5]),
            ("Ganax, Astral Hunter and Clan Crafter", &[0x1EB6]),
            ("Akiri, Line-Slinger and Jeska, Thrice Reborn", &[0x1EB7]),
            ("Kamahl, Heart of Krosa and Vial Smasher the Fierce", &[0x1EB8]),
            ("Kodama of the East Tree and Kydele, Chosen of Kruphix", &[0x1EB9]),
            ("Ghost of Ramirez DePietro and Malcolm, Keen-Eyed Navigator", &[0x1EBA]),
            ("Halsin, Emerald Archdruid and Cloakwood Hermit", &[0x1EBB]),
            ("Livaan, Cultist of Tiamat and Noble Heritage", &[0x1EBC]),
            ("Vhal, Candlekeep Researcher and Cultist of the Absolute", &[0x1EBD]),
            ("Zellix, Sanity Flayer and Master Chef", &[0x1EBE]),
            ("Ishai, Ojutai Dragonspeaker and Kydele, Chosen of Kruphix", &[0x1EBF]),
            ("Ganax, Astral Hunter and Tavern Brawler", &[0x1EC0]),
            ("The War Doctor and Graham O'Brien", &[0x1EC1]),
            ("Anara, Wolvid Familiar and Ravos, Soultender", &[0x1EC2]),
            ("Kydele, Chosen of Kruphix and Livio, Oathsworn Sentinel", &[0x1EC3]),
            ("Kydele, Chosen of Kruphix and Tormod, the Desecrator", &[0x1EC4]),
            ("Halana, Kessig Ranger and Sengir, the Dark Baron", &[0x1EC5]),
            ("Gut, True Soul Zealot and Veteran Soldier", &[0x1EC6]),
            ("Livaan, Cultist of Tiamat and Raised by Giants", &[0x1EC7]),
            ("Lulu, Loyal Hollyphant and Clan Crafter", &[0x1EC8]),
            ("The Fourth Doctor and Dan Lewis", &[0x1EC9]),
            ("The Seventh Doctor and Nyssa of Traken", &[0x1ECA]),
            ("Ardenn, Intrepid Archaeologist and Kodama of the East Tree", &[0x1ECB]),
            ("Esior, Wardwing Familiar and Rebbec, Architect of Ascension", &[0x1ECC]),
            ("The Eighth Doctor and Susan Foreman", &[0x1ECD]),
            ("Dargo, the Shipwrecker and Vial Smasher the Fierce", &[0x1ECE]),
            ("Esior, Wardwing Familiar and Reyhan, Last of the Abzan", &[0x1ECF]),
            ("Kediss, Emberclaw Familiar and Sidar Kondo of Jamuraa", &[0x1ED0]),
            ("Reyhan, Last of the Abzan and Tevesh Szat, Doom of Fools", &[0x1ED1]),
            ("Gilanra, Caller of Wirewood and Kydele, Chosen of Kruphix", &[0x1ED2]),
            ("Reyhan, Last of the Abzan and Thrasios, Triton Hero", &[0x1ED3]),
            ("Durnan of the Yawning Portal and Folk Hero", &[0x1ED4]),
            ("Skanos Dragonheart and Haunted One", &[0x1ED5]),
            ("Ardenn, Intrepid Archaeologist and Tymna the Weaver", &[0x1ED6]),
            ("Bruse Tarl, Boorish Herder and Kraum, Ludevic's Opus", &[0x1ED7]),
            ("Nadier, Agent of the Duskenel and Sidar Kondo of Jamuraa", &[0x1ED8]),
            ("Anara, Wolvid Familiar and Prava of the Steel Legion", &[0x1ED9]),
            ("Kamahl, Heart of Krosa and Tevesh Szat, Doom of Fools", &[0x1EDA]),
            ("Malcolm, Keen-Eyed Navigator and Tevesh Szat, Doom of Fools", &[0x1EDB]),
            ("Sakashima of a Thousand Faces and Slurrk, All-Ingesting", &[0x1EDC]),
            ("Livaan, Cultist of Tiamat and Flaming Fist", &[0x1EDD]),
            ("Wyll, Blade of Frontiers and Candlekeep Sage", &[0x1EDE]),
            ("The War Doctor and Donna Noble", &[0x1EDF]),
            ("Esior, Wardwing Familiar and Ravos, Soultender", &[0x1EE0]),
            ("Jeska, Thrice Reborn and Krark, the Thumbless", &[0x1EE1]),
            ("Shadowheart, Dark Justiciar and Far Traveler", &[0x1EE2]),
            ("Wilson, Refined Grizzly and Passionate Archaeologist", &[0x1EE3]),
            ("Akroma, Vision of Ixidor and Reyhan, Last of the Abzan", &[0x1EE4]),
            ("Durnan of the Yawning Portal and Guild Artisan", &[0x1EE5]),
            ("Halsin, Emerald Archdruid and Guild Artisan", &[0x1EE6]),
            ("The Second Doctor and Adric, Mathematical Genius", &[0x1EE7]),
            ("Kamahl, Heart of Krosa and Toggo, Goblin Weaponsmith", &[0x1EE8]),
            ("Sengir, the Dark Baron and Tormod, the Desecrator", &[0x1EE9]),
            ("Halsin, Emerald Archdruid and Veteran Soldier", &[0x1EEA]),
            ("Volo, Itinerant Scholar and Agent of the Iron Throne", &[0x1EEB]),
            ("Volo, Itinerant Scholar and Raised by Giants", &[0x1EEC]),
            ("Malcolm, Keen-Eyed Navigator and Thrasios, Triton Hero", &[0x1EED]),
            ("Kamahl, Heart of Krosa and Prava of the Steel Legion", &[0x1EEE]),
            ("Kodama of the East Tree and Krark, the Thumbless", &[0x1EEF]),
            ("Lae'zel, Vlaakith's Champion and Street Urchin", &[0x1EF0]),
            ("Akiri, Line-Slinger and Tevesh Szat, Doom of Fools", &[0x1EF1]),
            ("Kydele, Chosen of Kruphix and Sakashima of a Thousand Faces", &[0x1EF2]),
            ("Ravos, Soultender and Toggo, Goblin Weaponsmith", &[0x1EF3]),
            ("Reyhan, Last of the Abzan and Sengir, the Dark Baron", &[0x1EF4]),
            ("Lae'zel, Vlaakith's Champion and Guild Artisan", &[0x1EF5]),
            ("Sivriss, Nightmare Speaker and Master Chef", &[0x1EF6]),
            ("Skanos Dragonheart and Sword Coast Sailor", &[0x1EF7]),
            ("The Sixth Doctor and Yasmin Khan", &[0x1EF8]),
            ("Alena, Kessig Trapper and Reyhan, Last of the Abzan", &[0x1EF9]),
            ("Livio, Oathsworn Sentinel and Ludevic, Necro-Alchemist", &[0x1EFA]),
            ("Reyhan, Last of the Abzan and Toggo, Goblin Weaponsmith", &[0x1EFB]),
            ("Sidar Kondo of Jamuraa and Thrasios, Triton Hero", &[0x1EFC]),
            ("Nadier, Agent of the Duskenel and Prava of the Steel Legion", &[0x1EFD]),
            ("Jaheira, Friend of the Forest and Far Traveler", &[0x1EFE]),
            ("Lae'zel, Vlaakith's Champion and Dragon Cultist", &[0x1EFF]),
            ("Shadowheart, Dark Justiciar and Shameless Charlatan", &[0x1F00]),
            ("Skanos Dragonheart and Tavern Brawler", &[0x1F01]),
            ("Bruse Tarl, Boorish Herder and Tevesh Szat, Doom of Fools", &[0x1F02]),
            ("Ishai, Ojutai Dragonspeaker and Sengir, the Dark Baron", &[0x1F03]),
            ("Livio, Oathsworn Sentinel and Nadier, Agent of the Duskenel", &[0x1F04]),
            ("Livio, Oathsworn Sentinel and Sakashima of a Thousand Faces", &[0x1F05]),
            ("Ellyn Harbreeze, Busybody and Agent of the Iron Throne", &[0x1F06]),
            ("Gale, Waterdeep Prodigy and Acolyte of Bahamut", &[0x1F07]),
            ("Jaheira, Friend of the Forest and Scion of Halaster", &[0x1F08]),
            ("Shadowheart, Dark Justiciar and Cultist of the Absolute", &[0x1F09]),
            ("Krark, the Thumbless and Ludevic, Necro-Alchemist", &[0x1F0A]),
            ("Falthis, Shadowcat Familiar and Sakashima of a Thousand Faces", &[0x1F0B]),
            ("Francisco, Fowl Marauder and Sakashima of a Thousand Faces", &[0x1F0C]),
            ("Gilanra, Caller of Wirewood and Miara, Thorn of the Glade", &[0x1F0D]),
            ("Abdel Adrian, Gorion's Ward and Scion of Halaster", &[0x1F0E]),
            ("Jaheira, Friend of the Forest and Veteran Soldier", &[0x1F0F]),
            ("The Fifth Doctor and Yasmin Khan", &[0x1F10]),
            ("Prava of the Steel Legion and Sidar Kondo of Jamuraa", &[0x1F11]),
            ("Ravos, Soultender and Sengir, the Dark Baron", &[0x1F12]),
            ("Akroma, Vision of Ixidor and Kediss, Emberclaw Familiar", &[0x1F13]),
            ("Malcolm, Keen-Eyed Navigator and Toggo, Goblin Weaponsmith", &[0x1F14]),
            ("Nadier, Agent of the Duskenel and Toggo, Goblin Weaponsmith", &[0x1F15]),
            ("Prava of the Steel Legion and Sakashima of a Thousand Faces", &[0x1F16]),
            ("Livaan, Cultist of Tiamat and Passionate Archaeologist", &[0x1F17]),
            ("Livaan, Cultist of Tiamat and Scion of Halaster", &[0x1F18]),
            ("Volo, Itinerant Scholar and Candlekeep Sage", &[0x1F19]),
            ("Kamahl, Heart of Krosa and Kraum, Ludevic's Opus", &[0x1F1A]),
            ("Akroma, Vision of Ixidor and Jeska, Thrice Reborn", &[0x1F1B]),
            ("Sivriss, Nightmare Speaker and Folk Hero", &[0x1F1C]),
            ("Skanos Dragonheart and Scion of Halaster", &[0x1F1D]),
            ("Wyll, Blade of Frontiers and Agent of the Iron Throne", &[0x1F1E]),
            ("The Fourteenth Doctor and Rose Tyler", &[0x1F1F]),
            ("The Sixth Doctor and Adric, Mathematical Genius", &[0x1F20]),
            ("Bruse Tarl, Boorish Herder and Tormod, the Desecrator", &[0x1F21]),
            ("Ravos, Soultender and Siani, Eye of the Storm", &[0x1F22]),
            ("Alena, Kessig Trapper and Dargo, the Shipwrecker", &[0x1F23]),
            ("Nadier, Agent of the Duskenel and Tormod, the Desecrator", &[0x1F24]),
            ("Shadowheart, Dark Justiciar and Passionate Archaeologist", &[0x1F25]),
            ("The First Doctor and Dan Lewis", &[0x1F26]),
            ("The Fourth Doctor and Peri Brown", &[0x1F27]),
            ("Akroma, Vision of Ixidor and Bruse Tarl, Boorish Herder", &[0x1F28]),
            ("Anara, Wolvid Familiar and Vial Smasher the Fierce", &[0x1F29]),
            ("Ishai, Ojutai Dragonspeaker and Toggo, Goblin Weaponsmith", &[0x1F2A]),
            ("Abdel Adrian, Gorion's Ward and Tavern Brawler", &[0x1F2B]),
            ("Alora, Merry Thief and Scion of Halaster", &[0x1F2C]),
            ("Burakos, Party Leader and Noble Heritage", &[0x1F2D]),
            ("Gut, True Soul Zealot and Sword Coast Sailor", &[0x1F2E]),
            ("Shadowheart, Dark Justiciar and Feywild Visitor", &[0x1F2F]),
            ("Bruse Tarl, Boorish Herder and Rograkh, Son of Rohgahh", &[0x1F30]),
            ("Falthis, Shadowcat Familiar and Tymna the Weaver", &[0x1F31]),
            ("Francisco, Fowl Marauder and Tymna the Weaver", &[0x1F32]),
            ("Keskit, the Flesh Sculptor and Rograkh, Son of Rohgahh", &[0x1F33]),
            ("Akiri, Line-Slinger and Kodama of the East Tree", &[0x1F34]),
            ("Keskit, the Flesh Sculptor and Sidar Kondo of Jamuraa", &[0x1F35]),
            ("Sakashima of a Thousand Faces and Silas Renn, Seeker Adept", &[0x1F36]),
            ("Amber Gristle O'Maul and Cloakwood Hermit", &[0x1F37]),
            ("Gale, Waterdeep Prodigy and Popular Entertainer", &[0x1F38]),
            ("Akiri, Line-Slinger and Anara, Wolvid Familiar", &[0x1F39]),
            ("Alena, Kessig Trapper and Ikra Shidiqi, the Usurper", &[0x1F3A]),
            ("Anara, Wolvid Familiar and Tymna the Weaver", &[0x1F3B]),
            ("Ikra Shidiqi, the Usurper and Kodama of the East Tree", &[0x1F3C]),
            ("Ishai, Ojutai Dragonspeaker and Tormod, the Desecrator", &[0x1F3D]),
            ("Jeska, Thrice Reborn and Kraum, Ludevic's Opus", &[0x1F3E]),
            ("Keskit, the Flesh Sculptor and Thrasios, Triton Hero", &[0x1F3F]),
            ("Ravos, Soultender and Slurrk, All-Ingesting", &[0x1F40]),
            ("Armix, Filigree Thrasher and Rograkh, Son of Rohgahh", &[0x1F41]),
            ("Breeches, Brazen Plunderer and Ghost of Ramirez DePietro", &[0x1F42]),
            ("Brinelin, the Moon Kraken and Sakashima of a Thousand Faces", &[0x1F43]),
            ("Gut, True Soul Zealot and Popular Entertainer", &[0x1F44]),
            ("Rebbec, Architect of Ascension and Thrasios, Triton Hero", &[0x1F45]),
            ("Alena, Kessig Trapper and Jeska, Thrice Reborn", &[0x1F46]),
            ("Ardenn, Intrepid Archaeologist and Keleth, Sunmane Familiar", &[0x1F47]),
            ("Halana, Kessig Ranger and Toggo, Goblin Weaponsmith", &[0x1F48]),
            ("Ellyn Harbreeze, Busybody and Cloakwood Hermit", &[0x1F49]),
            ("The Sixth Doctor and Ryan Sinclair", &[0x1F4A]),
            ("Breeches, Brazen Plunderer and Toggo, Goblin Weaponsmith", &[0x1F4B]),
            ("Shadowheart, Dark Justiciar and Raised by Giants", &[0x1F4C]),
            ("The Fifth Doctor and Peri Brown", &[0x1F4D]),
            ("Ghost of Ramirez DePietro and Tymna the Weaver", &[0x1F4E]),
            ("Ghost of Ramirez DePietro and Vial Smasher the Fierce", &[0x1F4F]),
            ("Kraum, Ludevic's Opus and Malcolm, Keen-Eyed Navigator", &[0x1F50]),
            ("Armix, Filigree Thrasher and Dargo, the Shipwrecker", &[0x1F51]),
            ("Kamahl, Heart of Krosa and Krark, the Thumbless", &[0x1F52]),
            ("Krark, the Thumbless and Tormod, the Desecrator", &[0x1F53]),
            ("The Fugitive Doctor and Susan Foreman", &[0x1F54]),
            ("The War Doctor and Tegan Jovanka", &[0x1F55]),
            ("Akroma, Vision of Ixidor and Ishai, Ojutai Dragonspeaker", &[0x1F56]),
            ("Dargo, the Shipwrecker and Ravos, Soultender", &[0x1F57]),
            ("Kediss, Emberclaw Familiar and Silas Renn, Seeker Adept", &[0x1F58]),
            ("Kraum, Ludevic's Opus and Livio, Oathsworn Sentinel", &[0x1F59]),
            ("Miara, Thorn of the Glade and Sidar Kondo of Jamuraa", &[0x1F5A]),
            ("Falthis, Shadowcat Familiar and Tevesh Szat, Doom of Fools", &[0x1F5B]),
            ("Abdel Adrian, Gorion's Ward and Haunted One", &[0x1F5C]),
            ("Lae'zel, Vlaakith's Champion and Passionate Archaeologist", &[0x1F5D]),
            ("Lulu, Loyal Hollyphant and Agent of the Iron Throne", &[0x1F5E]),
            ("Akiri, Line-Slinger and Ishai, Ojutai Dragonspeaker", &[0x1F5F]),
            ("Esior, Wardwing Familiar and Thrasios, Triton Hero", &[0x1F60]),
            ("Akroma, Vision of Ixidor and Sengir, the Dark Baron", &[0x1F61]),
            ("Eligeth, Crossroads Augur and Krark, the Thumbless", &[0x1F62]),
            ("Jaheira, Friend of the Forest and Haunted One", &[0x1F63]),
            ("Livaan, Cultist of Tiamat and Cultist of the Absolute", &[0x1F64]),
            ("Sivriss, Nightmare Speaker and Far Traveler", &[0x1F65]),
            ("Ikra Shidiqi, the Usurper and Kamahl, Heart of Krosa", &[0x1F66]),
            ("Krark, the Thumbless and Ravos, Soultender", &[0x1F67]),
            ("Kydele, Chosen of Kruphix and Prava of the Steel Legion", &[0x1F68]),
            ("Akroma, Vision of Ixidor and Prava of the Steel Legion", &[0x1F69]),
            ("Kediss, Emberclaw Familiar and Krark, the Thumbless", &[0x1F6A]),
            ("Livaan, Cultist of Tiamat and Feywild Visitor", &[0x1F6B]),
            ("Viconia, Drow Apostate and Folk Hero", &[0x1F6C]),
            ("Wilson, Refined Grizzly and Candlekeep Sage", &[0x1F6D]),
            ("The War Doctor and Yasmin Khan", &[0x1F6E]),
            ("Bruse Tarl, Boorish Herder and Sidar Kondo of Jamuraa", &[0x1F6F]),
            ("Kraum, Ludevic's Opus and Rograkh, Son of Rohgahh", &[0x1F70]),
            ("Ardenn, Intrepid Archaeologist and Falthis, Shadowcat Familiar", &[0x1F71]),
            ("Abdel Adrian, Gorion's Ward and Popular Entertainer", &[0x1F72]),
            ("Lulu, Loyal Hollyphant and Haunted One", &[0x1F73]),
            ("Sivriss, Nightmare Speaker and Noble Heritage", &[0x1F74]),
            ("Viconia, Drow Apostate and Agent of the Iron Throne", &[0x1F75]),
            ("Viconia, Drow Apostate and Cultist of the Absolute", &[0x1F76]),
            ("The Eleventh Doctor and Dan Lewis", &[0x1F77]),
            ("Anara, Wolvid Familiar and Tana, the Bloodsower", &[0x1F78]),
            ("Ishai, Ojutai Dragonspeaker and Siani, Eye of the Storm", &[0x1F79]),
            ("Keskit, the Flesh Sculptor and Kraum, Ludevic's Opus", &[0x1F7A]),
            ("Gilanra, Caller of Wirewood and Sengir, the Dark Baron", &[0x1F7B]),
            ("Kodama of the East Tree and Malcolm, Keen-Eyed Navigator", &[0x1F7C]),
            ("Burakos, Party Leader and Street Urchin", &[0x1F7D]),
            ("Gut, True Soul Zealot and Dragon Cultist", &[0x1F7E]),
            ("Sivriss, Nightmare Speaker and Clan Crafter", &[0x1F7F]),
            ("Volo, Itinerant Scholar and Cloakwood Hermit", &[0x1F80]),
            ("Volo, Itinerant Scholar and Passionate Archaeologist", &[0x1F81]),
            ("The War Doctor and Martha Jones", &[0x1F82]),
            ("Kraum, Ludevic's Opus and Rebbec, Architect of Ascension", &[0x1F83]),
            ("Ellyn Harbreeze, Busybody and Street Urchin", &[0x1F84]),
            ("Lulu, Loyal Hollyphant and Street Urchin", &[0x1F85]),
            ("The Second Doctor and K-9, Mark I", &[0x1F86]),
            ("Gilanra, Caller of Wirewood and Tymna the Weaver", &[0x1F87]),
            ("Ikra Shidiqi, the Usurper and Kydele, Chosen of Kruphix", &[0x1F88]),
            ("Burakos, Party Leader and Far Traveler", &[0x1F89]),
            ("Erinis, Gloom Stalker and Far Traveler", &[0x1F8A]),
            ("Halsin, Emerald Archdruid and Master Chef", &[0x1F8B]),
            ("Vhal, Candlekeep Researcher and Scion of Halaster", &[0x1F8C]),
            ("Wilson, Refined Grizzly and Inspiring Leader", &[0x1F8D]),
            ("Wyll, Blade of Frontiers and Folk Hero", &[0x1F8E]),
            ("The Fourth Doctor and Barbara Wright", &[0x1F8F]),
            ("Breeches, Brazen Plunderer and Silas Renn, Seeker Adept", &[0x1F90]),
            ("Brinelin, the Moon Kraken and Thrasios, Triton Hero", &[0x1F91]),
            ("Gilanra, Caller of Wirewood and Thrasios, Triton Hero", &[0x1F92]),
            ("Ardenn, Intrepid Archaeologist and Tevesh Szat, Doom of Fools", &[0x1F93]),
            ("Armix, Filigree Thrasher and Tevesh Szat, Doom of Fools", &[0x1F94]),
            ("Sakashima of a Thousand Faces and Sengir, the Dark Baron", &[0x1F95]),
            ("Erinis, Gloom Stalker and Shameless Charlatan", &[0x1F96]),
            ("Skanos Dragonheart and Guild Artisan", &[0x1F97]),
            ("Wilson, Refined Grizzly and Dragon Cultist", &[0x1F98]),
            ("Kamahl, Heart of Krosa and Ludevic, Necro-Alchemist", &[0x1F99]),
            ("Ravos, Soultender and Sidar Kondo of Jamuraa", &[0x1F9A]),
            ("Akroma, Vision of Ixidor and Esior, Wardwing Familiar", &[0x1F9B]),
            ("Breeches, Brazen Plunderer and Kediss, Emberclaw Familiar", &[0x1F9C]),
            ("Brinelin, the Moon Kraken and Dargo, the Shipwrecker", &[0x1F9D]),
            ("Halana, Kessig Ranger and Livio, Oathsworn Sentinel", &[0x1F9E]),
            ("Rebbec, Architect of Ascension and Rograkh, Son of Rohgahh", &[0x1F9F]),
            ("Alora, Merry Thief and Dragon Cultist", &[0x1FA0]),
            ("Wilson, Refined Grizzly and Feywild Visitor", &[0x1FA1]),
            ("Wilson, Refined Grizzly and Hardy Outlander", &[0x1FA2]),
            ("The Fugitive Doctor and Vislor Turlough", &[0x1FA3]),
            ("Alena, Kessig Trapper and Vial Smasher the Fierce", &[0x1FA4]),
            ("Ikra Shidiqi, the Usurper and Keleth, Sunmane Familiar", &[0x1FA5]),
            ("Kydele, Chosen of Kruphix and Silas Renn, Seeker Adept", &[0x1FA6]),
            ("Ludevic, Necro-Alchemist and Rebbec, Architect of Ascension", &[0x1FA7]),
            ("Akroma, Vision of Ixidor and Tevesh Szat, Doom of Fools", &[0x1FA8]),
            ("Dargo, the Shipwrecker and Gilanra, Caller of Wirewood", &[0x1FA9]),
            ("Esior, Wardwing Familiar and Francisco, Fowl Marauder", &[0x1FAA]),
            ("Esior, Wardwing Familiar and Malcolm, Keen-Eyed Navigator", &[0x1FAB]),
            ("Abdel Adrian, Gorion's Ward and Noble Heritage", &[0x1FAC]),
            ("Lulu, Loyal Hollyphant and Folk Hero", &[0x1FAD]),
            ("Zellix, Sanity Flayer and Candlekeep Sage", &[0x1FAE]),
            ("The First Doctor and Vislor Turlough", &[0x1FAF]),
            ("The Seventh Doctor and Sarah Jane Smith", &[0x1FB0]),
            ("The Seventh Doctor and Susan Foreman", &[0x1FB1]),
            ("Ardenn, Intrepid Archaeologist and Reyhan, Last of the Abzan", &[0x1FB2]),
            ("Keskit, the Flesh Sculptor and Ravos, Soultender", &[0x1FB3]),
            ("Kydele, Chosen of Kruphix and Reyhan, Last of the Abzan", &[0x1FB4]),
            ("Alena, Kessig Trapper and Sakashima of a Thousand Faces", &[0x1FB5]),
            ("Anara, Wolvid Familiar and Sengir, the Dark Baron", &[0x1FB6]),
            ("Ardenn, Intrepid Archaeologist and Malcolm, Keen-Eyed Navigator", &[0x1FB7]),
            ("Dargo, the Shipwrecker and Nadier, Agent of the Duskenel", &[0x1FB8]),
            ("Amber Gristle O'Maul and Scion of Halaster", &[0x1FB9]),
            ("Gut, True Soul Zealot and Feywild Visitor", &[0x1FBA]),
            ("The Fugitive Doctor and Sarah Jane Smith", &[0x1FBB]),
            ("The Seventh Doctor and Martha Jones", &[0x1FBC]),
            ("Gilanra, Caller of Wirewood and Ludevic, Necro-Alchemist", &[0x1FBD]),
            ("Kydele, Chosen of Kruphix and Rebbec, Architect of Ascension", &[0x1FBE]),
            ("Keskit, the Flesh Sculptor and Kodama of the East Tree", &[0x1FBF]),
            ("Gut, True Soul Zealot and Street Urchin", &[0x1FC0]),
            ("Lae'zel, Vlaakith's Champion and Far Traveler", &[0x1FC1]),
            ("Wyll, Blade of Frontiers and Scion of Halaster", &[0x1FC2]),
            ("The Fourth Doctor and Jo Grant", &[0x1FC3]),
            ("The Sixth Doctor and Jamie McCrimmon", &[0x1FC4]),
            ("Akroma, Vision of Ixidor and Silas Renn, Seeker Adept", &[0x1FC5]),
            ("Armix, Filigree Thrasher and Tymna the Weaver", &[0x1FC6]),
            ("Numa, Joraga Chieftain and Ravos, Soultender", &[0x1FC7]),
            ("Francisco, Fowl Marauder and Tevesh Szat, Doom of Fools", &[0x1FC8]),
            ("Halana, Kessig Ranger and Sakashima of a Thousand Faces", &[0x1FC9]),
            ("Jeska, Thrice Reborn and Toggo, Goblin Weaponsmith", &[0x1FCA]),
            ("Alora, Merry Thief and Raised by Giants", &[0x1FCB]),
            ("Durnan of the Yawning Portal and Far Traveler", &[0x1FCC]),
            ("Jaheira, Friend of the Forest and Shameless Charlatan", &[0x1FCD]),
            ("The Third Doctor and Vislor Turlough", &[0x1FCE]),
            ("Ikra Shidiqi, the Usurper and Sengir, the Dark Baron", &[0x1FCF]),
            ("Jeska, Thrice Reborn and Ludevic, Necro-Alchemist", &[0x1FD0]),
            ("Prava of the Steel Legion and Vial Smasher the Fierce", &[0x1FD1]),
            ("Akroma, Vision of Ixidor and Keleth, Sunmane Familiar", &[0x1FD2]),
            ("Alharu, Solemn Ritualist and Prava of the Steel Legion", &[0x1FD3]),
            ("Kamahl, Heart of Krosa and Kediss, Emberclaw Familiar", &[0x1FD4]),
            ("Erinis, Gloom Stalker and Clan Crafter", &[0x1FD5]),
            ("The Tenth Doctor and Vislor Turlough", &[0x1FD6]),
            ("Akiri, Line-Slinger and Nadier, Agent of the Duskenel", &[0x1FD7]),
            ("Bruse Tarl, Boorish Herder and Keleth, Sunmane Familiar", &[0x1FD8]),
            ("Kodama of the East Tree and Reyhan, Last of the Abzan", &[0x1FD9]),
            ("Kodama of the East Tree and Tana, the Bloodsower", &[0x1FDA]),
            ("Akroma, Vision of Ixidor and Alena, Kessig Trapper", &[0x1FDB]),
            ("Amber Gristle O'Maul and Guild Artisan", &[0x1FDC]),
            ("Durnan of the Yawning Portal and Noble Heritage", &[0x1FDD]),
            ("Lae'zel, Vlaakith's Champion and Veteran Soldier", &[0x1FDE]),
            ("The First Doctor and Donna Noble", &[0x1FDF]),
            ("Bruse Tarl, Boorish Herder and Francisco, Fowl Marauder", &[0x1FE0]),
            ("Eligeth, Crossroads Augur and Tymna the Weaver", &[0x1FE1]),
            ("Ikra Shidiqi, the Usurper and Tevesh Szat, Doom of Fools", &[0x1FE2]),
            ("Keleth, Sunmane Familiar and Tymna the Weaver", &[0x1FE3]),
            ("Ludevic, Necro-Alchemist and Toggo, Goblin Weaponsmith", &[0x1FE4]),
            ("Akroma, Vision of Ixidor and Livio, Oathsworn Sentinel", &[0x1FE5]),
            ("Anara, Wolvid Familiar and Nadier, Agent of the Duskenel", &[0x1FE6]),
            ("Ghost of Ramirez DePietro and Kediss, Emberclaw Familiar", &[0x1FE7]),
            ("Keskit, the Flesh Sculptor and Nadier, Agent of the Duskenel", &[0x1FE8]),
            ("Ganax, Astral Hunter and Scion of Halaster", &[0x1FE9]),
            ("Rasaad yn Bashir and Feywild Visitor", &[0x1FEA]),
            ("Shadowheart, Dark Justiciar and Clan Crafter", &[0x1FEB]),
            ("Viconia, Drow Apostate and Master Chef", &[0x1FEC]),
            ("The Fifth Doctor and Vislor Turlough", &[0x1FED]),
            ("The First Doctor and Yasmin Khan", &[0x1FEE]),
            ("The Fourteenth Doctor and Barbara Wright", &[0x1FEF]),
            ("Eligeth, Crossroads Augur and Sidar Kondo of Jamuraa", &[0x1FF0]),
            ("Livio, Oathsworn Sentinel and Silas Renn, Seeker Adept", &[0x1FF1]),
            ("Malcolm, Keen-Eyed Navigator and Ravos, Soultender", &[0x1FF2]),
            ("Francisco, Fowl Marauder and Jeska, Thrice Reborn", &[0x1FF3]),
            ("Amber Gristle O'Maul and Feywild Visitor", &[0x1FF4]),
            ("Erinis, Gloom Stalker and Veteran Soldier", &[0x1FF5]),
            ("Ganax, Astral Hunter and Master Chef", &[0x1FF6]),
            ("Ganax, Astral Hunter and Raised by Giants", &[0x1FF7]),
            ("Gut, True Soul Zealot and Noble Heritage", &[0x1FF8]),
            ("Jaheira, Friend of the Forest and Dragon Cultist", &[0x1FF9]),
            ("Lulu, Loyal Hollyphant and Noble Heritage", &[0x1FFA]),
            ("Skanos Dragonheart and Folk Hero", &[0x1FFB]),
            ("Wilson, Refined Grizzly and Popular Entertainer", &[0x1FFC]),
            ("Wyll, Blade of Frontiers and Cultist of the Absolute", &[0x1FFD]),
            ("The Fifteenth Doctor and Susan Foreman", &[0x1FFE]),
            ("The Fifth Doctor and Leela, Sevateem Warrior", &[0x1FFF]),
            ("The Fourth Doctor and K-9, Mark I", &[0x2000]),
            ("Akiri, Line-Slinger and Tormod, the Desecrator", &[0x2001]),
            ("Brinelin, the Moon Kraken and Kydele, Chosen of Kruphix", &[0x2002]),
            ("Ikra Shidiqi, the Usurper and Slurrk, All-Ingesting", &[0x2003]),
            ("Kydele, Chosen of Kruphix and Sidar Kondo of Jamuraa", &[0x2004]),
            ("Alharu, Solemn Ritualist and Kodama of the East Tree", &[0x2005]),
            ("Anara, Wolvid Familiar and Tevesh Szat, Doom of Fools", &[0x2006]),
            ("Ghost of Ramirez DePietro and Keskit, the Flesh Sculptor", &[0x2007]),
            ("Alora, Merry Thief and Passionate Archaeologist", &[0x2008]),
            ("Ganax, Astral Hunter and Noble Heritage", &[0x2009]),
            ("Lae'zel, Vlaakith's Champion and Agent of the Iron Throne", &[0x200A]),
            ("Lulu, Loyal Hollyphant and Inspiring Leader", &[0x200B]),
            ("Skanos Dragonheart and Feywild Visitor", &[0x200C]),
            ("Vhal, Candlekeep Researcher and Street Urchin", &[0x200D]),
            ("Viconia, Drow Apostate and Clan Crafter", &[0x200E]),
            ("The Fourth Doctor and Nyssa of Traken", &[0x200F]),
            ("Gilanra, Caller of Wirewood and Ikra Shidiqi, the Usurper", &[0x2010]),
            ("Kraum, Ludevic's Opus and Tana, the Bloodsower", &[0x2011]),
            ("Prava of the Steel Legion and Ravos, Soultender", &[0x2012]),
            ("Rograkh, Son of Rohgahh and Tana, the Bloodsower", &[0x2013]),
            ("Armix, Filigree Thrasher and Jeska, Thrice Reborn", &[0x2014]),
            ("Amber Gristle O'Maul and Cultist of the Absolute", &[0x2015]),
            ("Jaheira, Friend of the Forest and Cultist of the Absolute", &[0x2016]),
            ("Livaan, Cultist of Tiamat and Shameless Charlatan", &[0x2017]),
            ("The Fourteenth Doctor and Jamie McCrimmon", &[0x2018]),
            ("Ishai, Ojutai Dragonspeaker and Keleth, Sunmane Familiar", &[0x2019]),
            ("Kydele, Chosen of Kruphix and Tana, the Bloodsower", &[0x201A]),
            ("Rebbec, Architect of Ascension and Reyhan, Last of the Abzan", &[0x201B]),
            ("Alharu, Solemn Ritualist and Nadier, Agent of the Duskenel", &[0x201C]),
            ("Ganax, Astral Hunter and Passionate Archaeologist", &[0x201D]),
            ("Zellix, Sanity Flayer and Noble Heritage", &[0x201E]),
            ("The Eleventh Doctor and Jamie McCrimmon", &[0x201F]),
            ("The First Doctor and Nardole, Resourceful Cyborg", &[0x2020]),
            ("The Ninth Doctor and Vislor Turlough", &[0x7EFE42]),
            ("The Seventh Doctor and K-9, Mark I", &[0x2022]),
            ("The Third Doctor and K-9, Mark I", &[0x2023]),
            ("The Thirteenth Doctor and Peri Brown", &[0x2024]),
            ("Akiri, Line-Slinger and Ludevic, Necro-Alchemist", &[0x2025]),
            ("Esior, Wardwing Familiar and Kraum, Ludevic's Opus", &[0x2026]),
            ("Ghost of Ramirez DePietro and Reyhan, Last of the Abzan", &[0x2027]),
            ("Ishai, Ojutai Dragonspeaker and Keskit, the Flesh Sculptor", &[0x2028]),
            ("Brinelin, the Moon Kraken and Malcolm, Keen-Eyed Navigator", &[0x2029]),
            ("Falthis, Shadowcat Familiar and Ghost of Ramirez DePietro", &[0x202A]),
            ("Keskit, the Flesh Sculptor and Rebbec, Architect of Ascension", &[0x202B]),
            ("Keskit, the Flesh Sculptor and Sengir, the Dark Baron", &[0x202C]),
            ("Rograkh, Son of Rohgahh and Sengir, the Dark Baron", &[0x202D]),
            ("Lae'zel, Vlaakith's Champion and Popular Entertainer", &[0x202E]),
            ("Livaan, Cultist of Tiamat and Agent of the Shadow Thieves", &[0x202F]),
            ("The Fourth Doctor and Tegan Jovanka", &[0x2030]),
            ("Armix, Filigree Thrasher and Ludevic, Necro-Alchemist", &[0x2031]),
            ("Eligeth, Crossroads Augur and Ishai, Ojutai Dragonspeaker", &[0x2032]),
            ("Esior, Wardwing Familiar and Ludevic, Necro-Alchemist", &[0x2033]),
            ("Ishai, Ojutai Dragonspeaker and Silas Renn, Seeker Adept", &[0x2034]),
            ("Livio, Oathsworn Sentinel and Tana, the Bloodsower", &[0x2035]),
            ("Numa, Joraga Chieftain and Tymna the Weaver", &[0x2036]),
            ("Rebbec, Architect of Ascension and Vial Smasher the Fierce", &[0x2037]),
            ("Sengir, the Dark Baron and Vial Smasher the Fierce", &[0x2038]),
            ("Tormod, the Desecrator and Tymna the Weaver", &[0x2039]),
            ("Akroma, Vision of Ixidor and Alharu, Solemn Ritualist", &[0x203A]),
            ("Alharu, Solemn Ritualist and Tevesh Szat, Doom of Fools", &[0x203B]),
            ("Ardenn, Intrepid Archaeologist and Radiant, Serra Archangel", &[0x203C]),
            ("Gilanra, Caller of Wirewood and Toggo, Goblin Weaponsmith", &[0x203D]),
            ("Halana, Kessig Ranger and Tevesh Szat, Doom of Fools", &[0x203E]),
            ("Jeska, Thrice Reborn and Tormod, the Desecrator", &[0x203F]),
            ("Kamahl, Heart of Krosa and Numa, Joraga Chieftain", &[0x2040]),
            ("Burakos, Party Leader and Popular Entertainer", &[0x2041]),
            ("Volo, Itinerant Scholar and Dragon Cultist", &[0x2042]),
            ("The Eleventh Doctor and Graham O'Brien", &[0x2043]),
            ("The Third Doctor and Susan Foreman", &[0x2044]),
            ("Akiri, Line-Slinger and Akroma, Vision of Ixidor", &[0x2045]),
            ("Halana, Kessig Ranger and Ikra Shidiqi, the Usurper", &[0x2046]),
            ("Halana, Kessig Ranger and Reyhan, Last of the Abzan", &[0x2047]),
            ("Ikra Shidiqi, the Usurper and Rebbec, Architect of Ascension", &[0x2048]),
            ("Ikra Shidiqi, the Usurper and Tormod, the Desecrator", &[0x2049]),
            ("Kamahl, Heart of Krosa and Silas Renn, Seeker Adept", &[0x204A]),
            ("Livio, Oathsworn Sentinel and Reyhan, Last of the Abzan", &[0x204B]),
            ("Livio, Oathsworn Sentinel and Sidar Kondo of Jamuraa", &[0x204C]),
            ("Ludevic, Necro-Alchemist and Prava of the Steel Legion", &[0x204D]),
            ("Ludevic, Necro-Alchemist and Tana, the Bloodsower", &[0x204E]),
            ("Malcolm, Keen-Eyed Navigator and Reyhan, Last of the Abzan", &[0x204F]),
            ("Numa, Joraga Chieftain and Reyhan, Last of the Abzan", &[0x2050]),
            ("Tana, the Bloodsower and Toggo, Goblin Weaponsmith", &[0x2051]),
            ("Alena, Kessig Trapper and Tormod, the Desecrator", &[0x2052]),
            ("Ardenn, Intrepid Archaeologist and Sengir, the Dark Baron", &[0x2053]),
            ("Armix, Filigree Thrasher and Kediss, Emberclaw Familiar", &[0x2054]),
            ("Eligeth, Crossroads Augur and Sakashima of a Thousand Faces", &[0x2055]),
            ("Keskit, the Flesh Sculptor and Krark, the Thumbless", &[0x2056]),
            ("Krark, the Thumbless and Prava of the Steel Legion", &[0x2057]),
            ("Alora, Merry Thief and Criminal Past", &[0x2058]),
            ("Amber Gristle O'Maul and Tavern Brawler", &[0x2059]),
            ("Ellyn Harbreeze, Busybody and Folk Hero", &[0x205A]),
            ("Ellyn Harbreeze, Busybody and Popular Entertainer", &[0x205B]),
            ("Erinis, Gloom Stalker and Tavern Brawler", &[0x205C]),
            ("Halsin, Emerald Archdruid and Street Urchin", &[0x205D]),
            ("The Eleventh Doctor and Donna Noble", &[0x205E]),
            ("Armix, Filigree Thrasher and Kydele, Chosen of Kruphix", &[0x205F]),
            ("Breeches, Brazen Plunderer and Tymna the Weaver", &[0x2060]),
            ("Ich-Tekik, Salvage Splicer and Ludevic, Necro-Alchemist", &[0x2061]),
            ("Ikra Shidiqi, the Usurper and Silas Renn, Seeker Adept", &[0x2062]),
            ("Ludevic, Necro-Alchemist and Sakashima of a Thousand Faces", &[0x2063]),
            ("Ardenn, Intrepid Archaeologist and Livio, Oathsworn Sentinel", &[0x2064]),
            ("Armix, Filigree Thrasher and Esior, Wardwing Familiar", &[0x2065]),
            ("Livio, Oathsworn Sentinel and Prava of the Steel Legion", &[0x2066]),
            ("Tevesh Szat, Doom of Fools and Toggo, Goblin Weaponsmith", &[0x2067]),
            ("Amber Gristle O'Maul and Folk Hero", &[0x2068]),
            ("Ellyn Harbreeze, Busybody and Clan Crafter", &[0x2069]),
            ("Ganax, Astral Hunter and Street Urchin", &[0x206A]),
            ("Viconia, Drow Apostate and Feywild Visitor", &[0x206B]),
            ("The Eleventh Doctor and Susan Foreman", &[0x206C]),
            ("The Fourth Doctor and Jamie McCrimmon", &[0x206D]),
            ("The Tenth Doctor and Jo Grant", &[0x206E]),
            ("The Third Doctor and Ryan Sinclair", &[0x206F]),
            ("Akiri, Line-Slinger and Vial Smasher the Fierce", &[0x2070]),
            ("Armix, Filigree Thrasher and Bruse Tarl, Boorish Herder", &[0x2071]),
            ("Falthis, Shadowcat Familiar and Thrasios, Triton Hero", &[0x2072]),
            ("Reyhan, Last of the Abzan and Tormod, the Desecrator", &[0x2073]),
            ("Eligeth, Crossroads Augur and Livio, Oathsworn Sentinel", &[0x2074]),
            ("Esior, Wardwing Familiar and Halana, Kessig Ranger", &[0x2075]),
            ("Ghost of Ramirez DePietro and Tevesh Szat, Doom of Fools", &[0x2076]),
            ("Kamahl, Heart of Krosa and Nadier, Agent of the Duskenel", &[0x2077]),
            ("Burakos, Party Leader and Candlekeep Sage", &[0x2078]),
            ("Erinis, Gloom Stalker and Inspiring Leader", &[0x2079]),
            ("Gut, True Soul Zealot and Criminal Past", &[0x207A]),
            ("Livaan, Cultist of Tiamat and Guild Artisan", &[0x207B]),
            ("Lulu, Loyal Hollyphant and Criminal Past", &[0x207C]),
            ("Shadowheart, Dark Justiciar and Veteran Soldier", &[0x207D]),
            ("Volo, Itinerant Scholar and Inspiring Leader", &[0x207E]),
            ("Wyll, Blade of Frontiers and Dragon Cultist", &[0x207F]),
            ("Wyll, Blade of Frontiers and Passionate Archaeologist", &[0x2080]),
            ("The Fourth Doctor and Romana II", &[0x2081]),
            ("The Fugitive Doctor and K-9, Mark I", &[0x2082]),
            ("The Thirteenth Doctor and Bill Potts", &[0x2083]),
            ("Halana, Kessig Ranger and Ishai, Ojutai Dragonspeaker", &[0x2084]),
            ("Slurrk, All-Ingesting and Tana, the Bloodsower", &[0x2085]),
            ("Ardenn, Intrepid Archaeologist and Ghost of Ramirez DePietro", &[0x2086]),
            ("Kediss, Emberclaw Familiar and Kodama of the East Tree", &[0x2087]),
            ("Prava of the Steel Legion and Rograkh, Son of Rohgahh", &[0x2088]),
            ("Prava of the Steel Legion and Sengir, the Dark Baron", &[0x2089]),
            ("Gale, Waterdeep Prodigy and Cultist of the Absolute", &[0x208A]),
            ("Ganax, Astral Hunter and Popular Entertainer", &[0x208B]),
            ("Lae'zel, Vlaakith's Champion and Cultist of the Absolute", &[0x208C]),
            ("Volo, Itinerant Scholar and Hardy Outlander", &[0x208D]),
            ("Volo, Itinerant Scholar and Tavern Brawler", &[0x208E]),
            ("Zellix, Sanity Flayer and Popular Entertainer", &[0x208F]),
            ("The Fourteenth Doctor and Graham O'Brien", &[0x2090]),
            ("The Fugitive Doctor and Tegan Jovanka", &[0x2091]),
            ("The Twelfth Doctor and Nardole, Resourceful Cyborg", &[0x2092]),
            ("Alharu, Solemn Ritualist and Ravos, Soultender", &[0x2093]),
            ("Dargo, the Shipwrecker and Tana, the Bloodsower", &[0x2094]),
            ("Kodama of the East Tree and Sidar Kondo of Jamuraa", &[0x2095]),
            ("Anara, Wolvid Familiar and Toggo, Goblin Weaponsmith", &[0x2096]),
            ("Armix, Filigree Thrasher and Gilanra, Caller of Wirewood", &[0x2097]),
            ("Armix, Filigree Thrasher and Nadier, Agent of the Duskenel", &[0x2098]),
            ("Brinelin, the Moon Kraken and Krark, the Thumbless", &[0x2099]),
            ("Esior, Wardwing Familiar and Prava of the Steel Legion", &[0x209A]),
            ("Esior, Wardwing Familiar and Toggo, Goblin Weaponsmith", &[0x209B]),
            ("Prava of the Steel Legion and Slurrk, All-Ingesting", &[0x209C]),
            ("Abdel Adrian, Gorion's Ward and Passionate Archaeologist", &[0x209D]),
            ("Amber Gristle O'Maul and Master Chef", &[0x209E]),
            ("Burakos, Party Leader and Veteran Soldier", &[0x209F]),
            ("Jaheira, Friend of the Forest and Popular Entertainer", &[0x20A0]),
            ("Safana, Calimport Cutthroat and Popular Entertainer", &[0x20A1]),
            ("The Fifteenth Doctor and Dan Lewis", &[0x20A2]),
            ("The Fifth Doctor and Ryan Sinclair", &[0x20A3]),
            ("The Fourteenth Doctor and Romana II", &[0x20A4]),
            ("The Fourteenth Doctor and Ryan Sinclair", &[0x20A5]),
            ("The Ninth Doctor and Leela, Sevateem Warrior", &[0x20A6]),
            ("The Seventh Doctor and Donna Noble", &[0x20A7]),
            ("The Thirteenth Doctor and Susan Foreman", &[0x20A8]),
            ("Akiri, Line-Slinger and Eligeth, Crossroads Augur", &[0x20A9]),
            ("Akiri, Line-Slinger and Halana, Kessig Ranger", &[0x20AA]),
            ("Alharu, Solemn Ritualist and Silas Renn, Seeker Adept", &[0x20AB]),
            ("Alharu, Solemn Ritualist and Thrasios, Triton Hero", &[0x20AC]),
            ("Breeches, Brazen Plunderer and Ikra Shidiqi, the Usurper", &[0x20AD]),
            ("Ich-Tekik, Salvage Splicer and Kraum, Ludevic's Opus", &[0x20AE]),
            ("Ludevic, Necro-Alchemist and Malcolm, Keen-Eyed Navigator", &[0x20AF]),
            ("Alharu, Solemn Ritualist and Sengir, the Dark Baron", &[0x20B0]),
            ("Alharu, Solemn Ritualist and Tormod, the Desecrator", &[0x20B1]),
            ("Brinelin, the Moon Kraken and Halana, Kessig Ranger", &[0x20B2]),
            ("Dargo, the Shipwrecker and Esior, Wardwing Familiar", &[0x20B3]),
            ("Falthis, Shadowcat Familiar and Kamahl, Heart of Krosa", &[0x20B4]),
            ("Francisco, Fowl Marauder and Krark, the Thumbless", &[0x20B5]),
            ("Ghost of Ramirez DePietro and Jeska, Thrice Reborn", &[0x20B6]),
            ("Kodama of the East Tree and Nadier, Agent of the Duskenel", &[0x20B7]),
            ("Krark, the Thumbless and Sengir, the Dark Baron", &[0x20B8]),
            ("Ellyn Harbreeze, Busybody and Dragon Cultist", &[0x20B9]),
            ("Erinis, Gloom Stalker and Popular Entertainer", &[0x20BA]),
            ("Lulu, Loyal Hollyphant and Popular Entertainer", &[0x20BB]),
            ("Safana, Calimport Cutthroat and Feywild Visitor", &[0x20BC]),
            ("Volo, Itinerant Scholar and Clan Crafter", &[0x20BD]),
            ("The Fourteenth Doctor and Nyssa of Traken", &[0x20BE]),
            ("Alena, Kessig Trapper and Silas Renn, Seeker Adept", &[0x20BF]),
            ("Brinelin, the Moon Kraken and Bruse Tarl, Boorish Herder", &[0x20C0]),
            ("Bruse Tarl, Boorish Herder and Keskit, the Flesh Sculptor", &[0x20C1]),
            ("Alharu, Solemn Ritualist and Keskit, the Flesh Sculptor", &[0x20C2]),
            ("Ardenn, Intrepid Archaeologist and Krark, the Thumbless", &[0x20C3]),
            ("Ardenn, Intrepid Archaeologist and Prava of the Steel Legion", &[0x20C4]),
            ("Brinelin, the Moon Kraken and Tevesh Szat, Doom of Fools", &[0x20C5]),
            ("Eligeth, Crossroads Augur and Rograkh, Son of Rohgahh", &[0x20C6]),
            ("Esior, Wardwing Familiar and Kamahl, Heart of Krosa", &[0x20C7]),
            ("Ghost of Ramirez DePietro and Sakashima of a Thousand Faces", &[0x20C8]),
            ("Kamahl, Heart of Krosa and Livio, Oathsworn Sentinel", &[0x20C9]),
            ("Livio, Oathsworn Sentinel and Tevesh Szat, Doom of Fools", &[0x20CA]),
            ("Miara, Thorn of the Glade and Sakashima of a Thousand Faces", &[0x20CB]),
            ("Amber Gristle O'Maul and Agent of the Iron Throne", &[0x20CC]),
            ("Durnan of the Yawning Portal and Dragon Cultist", &[0x20CD]),
            ("Erinis, Gloom Stalker and Feywild Visitor", &[0x20CE]),
            ("Livaan, Cultist of Tiamat and Clan Crafter", &[0x20CF]),
            ("Livaan, Cultist of Tiamat and Inspiring Leader", &[0x20D0]),
            ("Sivriss, Nightmare Speaker and Acolyte of Bahamut", &[0x20D1]),
            ("Sivriss, Nightmare Speaker and Cultist of the Absolute", &[0x20D2]),
            ("The Fifteenth Doctor and Ace, Fearless Rebel", &[0x20D3]),
            ("The Fourth Doctor and Ace, Fearless Rebel", &[0x20D4]),
            ("The Fourth Doctor and Ryan Sinclair", &[0x20D5]),
            ("The Second Doctor and Romana II", &[0x20D6]),
            ("The Sixth Doctor and K-9, Mark I", &[0x20D7]),
            ("The Thirteenth Doctor and Dan Lewis", &[0x20D8]),
            ("Akiri, Line-Slinger and Dargo, the Shipwrecker", &[0x20D9]),
            ("Bruse Tarl, Boorish Herder and Nadier, Agent of the Duskenel", &[0x20DA]),
            ("Esior, Wardwing Familiar and Silas Renn, Seeker Adept", &[0x20DB]),
            ("Malcolm, Keen-Eyed Navigator and Silas Renn, Seeker Adept", &[0x20DC]),
            ("Prava of the Steel Legion and Silas Renn, Seeker Adept", &[0x20DD]),
            ("Slurrk, All-Ingesting and Tymna the Weaver", &[0x20DE]),
            ("Alena, Kessig Trapper and Malcolm, Keen-Eyed Navigator", &[0x20DF]),
            ("Dargo, the Shipwrecker and Halana, Kessig Ranger", &[0x20E0]),
            ("Dargo, the Shipwrecker and Krark, the Thumbless", &[0x20E1]),
            ("Ich-Tekik, Salvage Splicer and Nadier, Agent of the Duskenel", &[0x20E2]),
            ("Keskit, the Flesh Sculptor and Prava of the Steel Legion", &[0x20E3]),
            ("Abdel Adrian, Gorion's Ward and Cloakwood Hermit", &[0x20E4]),
            ("Amber Gristle O'Maul and Dragon Cultist", &[0x20E5]),
            ("Amber Gristle O'Maul and Noble Heritage", &[0x20E6]),
            ("Durnan of the Yawning Portal and Candlekeep Sage", &[0x20E7]),
            ("Gut, True Soul Zealot and Far Traveler", &[0x20E8]),
            ("Livaan, Cultist of Tiamat and Street Urchin", &[0x20E9]),
            ("The Fifth Doctor and Tegan Jovanka", &[0x20EA]),
            ("The First Doctor and Leela, Sevateem Warrior", &[0x20EB]),
            ("The Thirteenth Doctor and Adric, Mathematical Genius", &[0x20EC]),
            ("The Thirteenth Doctor and Romana II", &[0x20ED]),
            ("Brinelin, the Moon Kraken and Kraum, Ludevic's Opus", &[0x20EE]),
            ("Prava of the Steel Legion and Tymna the Weaver", &[0x20EF]),
            ("Radiant, Serra Archangel and Vial Smasher the Fierce", &[0x20F0]),
            ("Alena, Kessig Trapper and Toggo, Goblin Weaponsmith", &[0x20F1]),
            ("Alharu, Solemn Ritualist and Livio, Oathsworn Sentinel", &[0x20F2]),
            ("Ardenn, Intrepid Archaeologist and Keskit, the Flesh Sculptor", &[0x20F3]),
            ("Livio, Oathsworn Sentinel and Toggo, Goblin Weaponsmith", &[0x20F4]),
            ("Prava of the Steel Legion and Rebbec, Architect of Ascension", &[0x20F5]),
            ("Rebbec, Architect of Ascension and Toggo, Goblin Weaponsmith", &[0x20F6]),
            ("Amber Gristle O'Maul and Hardy Outlander", &[0x20F7]),
            ("Halsin, Emerald Archdruid and Popular Entertainer", &[0x20F8]),
            ("Lae'zel, Vlaakith's Champion and Folk Hero", &[0x20F9]),
            ("Lae'zel, Vlaakith's Champion and Hardy Outlander", &[0x20FA]),
            ("Shadowheart, Dark Justiciar and Flaming Fist", &[0x20FB]),
            ("Zellix, Sanity Flayer and Sword Coast Sailor", &[0x20FC]),
            ("The Fifteenth Doctor and Nyssa of Traken", &[0x20FD]),
            ("The Fifth Doctor and Dan Lewis", &[0x20FE]),
            ("The Seventh Doctor and Ryan Sinclair", &[0x20FF]),
            ("The Tenth Doctor and Leela, Sevateem Warrior", &[0x2100]),
            ("The Tenth Doctor and Peri Brown", &[0x2101]),
            ("Halana, Kessig Ranger and Thrasios, Triton Hero", &[0x2102]),
            ("Kamahl, Heart of Krosa and Kydele, Chosen of Kruphix", &[0x2103]),
            ("Kydele, Chosen of Kruphix and Malcolm, Keen-Eyed Navigator", &[0x2104]),
            ("Radiant, Serra Archangel and Ravos, Soultender", &[0x2105]),
            ("Akroma, Vision of Ixidor and Rebbec, Architect of Ascension", &[0x2106]),
            ("Dargo, the Shipwrecker and Miara, Thorn of the Glade", &[0x2107]),
            ("Dargo, the Shipwrecker and Rebbec, Architect of Ascension", &[0x2108]),
            ("Eligeth, Crossroads Augur and Kamahl, Heart of Krosa", &[0x2109]),
            ("Gilanra, Caller of Wirewood and Livio, Oathsworn Sentinel", &[0x210A]),
            ("Krark, the Thumbless and Livio, Oathsworn Sentinel", &[0x210B]),
            ("Alora, Merry Thief and Agent of the Iron Throne", &[0x210C]),
            ("Gut, True Soul Zealot and Acolyte of Bahamut", &[0x210D]),
            ("Zellix, Sanity Flayer and Clan Crafter", &[0x210E]),
            ("The Eighth Doctor and Donna Noble", &[0x210F]),
            ("The Eleventh Doctor and Yasmin Khan", &[0x2110]),
            ("The Fifth Doctor and Ace, Fearless Rebel", &[0x2111]),
            ("The Second Doctor and Nardole, Resourceful Cyborg", &[0x2112]),
            ("The Second Doctor and Nyssa of Traken", &[0x2113]),
            ("The Seventh Doctor and Leela, Sevateem Warrior", &[0x2114]),
            ("The Sixth Doctor and Ace, Fearless Rebel", &[0x2115]),
            ("The Sixth Doctor and Nardole, Resourceful Cyborg", &[0x2116]),
            ("Breeches, Brazen Plunderer and Ravos, Soultender", &[0x2117]),
            ("Ishai, Ojutai Dragonspeaker and Rebbec, Architect of Ascension", &[0x2118]),
            ("Keleth, Sunmane Familiar and Ludevic, Necro-Alchemist", &[0x2119]),
            ("Kraum, Ludevic's Opus and Nadier, Agent of the Duskenel", &[0x211A]),
            ("Nadier, Agent of the Duskenel and Tymna the Weaver", &[0x211B]),
            ("Radiant, Serra Archangel and Tana, the Bloodsower", &[0x211C]),
            ("Radiant, Serra Archangel and Thrasios, Triton Hero", &[0x211D]),
            ("Alena, Kessig Trapper and Nadier, Agent of the Duskenel", &[0x211E]),
            ("Alena, Kessig Trapper and Tevesh Szat, Doom of Fools", &[0x211F]),
            ("Alharu, Solemn Ritualist and Rograkh, Son of Rohgahh", &[0x2120]),
            ("Eligeth, Crossroads Augur and Jeska, Thrice Reborn", &[0x2121]),
            ("Francisco, Fowl Marauder and Halana, Kessig Ranger", &[0x2122]),
            ("Jeska, Thrice Reborn and Numa, Joraga Chieftain", &[0x2123]),
            ("Kamahl, Heart of Krosa and Keskit, the Flesh Sculptor", &[0x2124]),
            ("Kediss, Emberclaw Familiar and Numa, Joraga Chieftain", &[0x2125]),
            ("Keleth, Sunmane Familiar and Nadier, Agent of the Duskenel", &[0x2126]),
            ("Keleth, Sunmane Familiar and Tevesh Szat, Doom of Fools", &[0x2127]),
            ("Abdel Adrian, Gorion's Ward and Agent of the Shadow Thieves", &[0x2128]),
            ("Burakos, Party Leader and Cloakwood Hermit", &[0x2129]),
            ("Durnan of the Yawning Portal and Clan Crafter", &[0x212A]),
            ("Ellyn Harbreeze, Busybody and Noble Heritage", &[0x212B]),
            ("Ganax, Astral Hunter and Agent of the Shadow Thieves", &[0x212C]),
            ("Volo, Itinerant Scholar and Sword Coast Sailor", &[0x212D]),
            ("The Eighth Doctor and Leela, Sevateem Warrior", &[0x212E]),
            ("The Fifteenth Doctor and Adric, Mathematical Genius", &[0x212F]),
            ("The Fourteenth Doctor and Tegan Jovanka", &[0x2130]),
            ("The Fourth Doctor and Donna Noble", &[0x2131]),
            ("The Third Doctor and Adric, Mathematical Genius", &[0x2132]),
            ("The Third Doctor and Yasmin Khan", &[0x2133]),
            ("Akiri, Line-Slinger and Krark, the Thumbless", &[0x2134]),
            ("Anara, Wolvid Familiar and Kydele, Chosen of Kruphix", &[0x2135]),
            ("Anara, Wolvid Familiar and Reyhan, Last of the Abzan", &[0x2136]),
            ("Bruse Tarl, Boorish Herder and Numa, Joraga Chieftain", &[0x2137]),
            ("Bruse Tarl, Boorish Herder and Toggo, Goblin Weaponsmith", &[0x2138]),
            ("Falthis, Shadowcat Familiar and Silas Renn, Seeker Adept", &[0x2139]),
            ("Halana, Kessig Ranger and Ludevic, Necro-Alchemist", &[0x213A]),
            ("Akroma, Vision of Ixidor and Armix, Filigree Thrasher", &[0x213B]),
            ("Akroma, Vision of Ixidor and Eligeth, Crossroads Augur", &[0x213C]),
            ("Armix, Filigree Thrasher and Brinelin, the Moon Kraken", &[0x213D]),
            ("Dargo, the Shipwrecker and Prava of the Steel Legion", &[0x213E]),
            ("Ghost of Ramirez DePietro and Rograkh, Son of Rohgahh", &[0x213F]),
            ("Gilanra, Caller of Wirewood and Keskit, the Flesh Sculptor", &[0x2140]),
            ("Jeska, Thrice Reborn and Keleth, Sunmane Familiar", &[0x2141]),
            ("Kediss, Emberclaw Familiar and Rebbec, Architect of Ascension", &[0x2142]),
            ("Livio, Oathsworn Sentinel and Rograkh, Son of Rohgahh", &[0x2143]),
            ("Malcolm, Keen-Eyed Navigator and Rebbec, Architect of Ascension", &[0x2144]),
            ("Rebbec, Architect of Ascension and Tevesh Szat, Doom of Fools", &[0x2145]),
            ("Ellyn Harbreeze, Busybody and Raised by Giants", &[0x2146]),
            ("Erinis, Gloom Stalker and Dragon Cultist", &[0x2147]),
            ("The Eighth Doctor and Graham O'Brien", &[0x2148]),
            ("The Eleventh Doctor and Sarah Jane Smith", &[0x2149]),
            ("The Fifteenth Doctor and Nardole, Resourceful Cyborg", &[0x214A]),
            ("The Fugitive Doctor and Dan Lewis", &[0x214B]),
            ("The Third Doctor and Nyssa of Traken", &[0x214C]),
            ("Ikra Shidiqi, the Usurper and Miara, Thorn of the Glade", &[0x214D]),
            ("Kraum, Ludevic's Opus and Toggo, Goblin Weaponsmith", &[0x214E]),
            ("Rebbec, Architect of Ascension and Tymna the Weaver", &[0x214F]),
            ("Ardenn, Intrepid Archaeologist and Ich-Tekik, Salvage Splicer", &[0x2150]),
            ("Eligeth, Crossroads Augur and Tormod, the Desecrator", &[0x2151]),
            ("Ghost of Ramirez DePietro and Ich-Tekik, Salvage Splicer", &[0x2152]),
            ("Halana, Kessig Ranger and Keskit, the Flesh Sculptor", &[0x2153]),
            ("Halana, Kessig Ranger and Rebbec, Architect of Ascension", &[0x2154]),
            ("Jeska, Thrice Reborn and Keskit, the Flesh Sculptor", &[0x2155]),
            ("Rebbec, Architect of Ascension and Slurrk, All-Ingesting", &[0x2156]),
            ("Abdel Adrian, Gorion's Ward and Hardy Outlander", &[0x2157]),
            ("Burakos, Party Leader and Hardy Outlander", &[0x2158]),
            ("Durnan of the Yawning Portal and Agent of the Iron Throne", &[0x2159]),
            ("Ganax, Astral Hunter and Sword Coast Sailor", &[0x215A]),
            ("Halsin, Emerald Archdruid and Cultist of the Absolute", &[0x215B]),
            ("Sivriss, Nightmare Speaker and Passionate Archaeologist", &[0x215C]),
            ("Sivriss, Nightmare Speaker and Sword Coast Sailor", &[0x215D]),
            ("The Seventh Doctor and Adric, Mathematical Genius", &[0x215E]),
            ("The Tenth Doctor and Ace, Fearless Rebel", &[0x215F]),
            ("Akiri, Line-Slinger and Alharu, Solemn Ritualist", &[0x2160]),
            ("Akiri, Line-Slinger and Ghost of Ramirez DePietro", &[0x2161]),
            ("Armix, Filigree Thrasher and Vial Smasher the Fierce", &[0x2162]),
            ("Breeches, Brazen Plunderer and Reyhan, Last of the Abzan", &[0x2163]),
            ("Bruse Tarl, Boorish Herder and Miara, Thorn of the Glade", &[0x2164]),
            ("Gilanra, Caller of Wirewood and Tana, the Bloodsower", &[0x2165]),
            ("Kraum, Ludevic's Opus and Radiant, Serra Archangel", &[0x2166]),
            ("Kraum, Ludevic's Opus and Siani, Eye of the Storm", &[0x2167]),
            ("Akroma, Vision of Ixidor and Toggo, Goblin Weaponsmith", &[0x2168]),
            ("Akroma, Vision of Ixidor and Tormod, the Desecrator", &[0x2169]),
            ("Alena, Kessig Trapper and Siani, Eye of the Storm", &[0x216A]),
            ("Alharu, Solemn Ritualist and Francisco, Fowl Marauder", &[0x216B]),
            ("Armix, Filigree Thrasher and Kodama of the East Tree", &[0x216C]),
            ("Francisco, Fowl Marauder and Gilanra, Caller of Wirewood", &[0x216D]),
            ("Gilanra, Caller of Wirewood and Rebbec, Architect of Ascension", &[0x216E]),
            ("Jeska, Thrice Reborn and Nadier, Agent of the Duskenel", &[0x216F]),
            ("Kediss, Emberclaw Familiar and Prava of the Steel Legion", &[0x2170]),
            ("Keskit, the Flesh Sculptor and Livio, Oathsworn Sentinel", &[0x2171]),
            ("Slurrk, All-Ingesting and Toggo, Goblin Weaponsmith", &[0x2172]),
            ("Rasaad yn Bashir and Passionate Archaeologist", &[0x2173]),
            ("Skanos Dragonheart and Street Urchin", &[0x2174]),
            ("Viconia, Drow Apostate and Raised by Giants", &[0x2175]),
            ("Volo, Itinerant Scholar and Flaming Fist", &[0x2176]),
            ("The Eighth Doctor and K-9, Mark I", &[0x2177]),
            ("The Eleventh Doctor and Ace, Fearless Rebel", &[0x2178]),
            ("The Fourteenth Doctor and Leela, Sevateem Warrior", &[0x2179]),
            ("The Fourth Doctor and Leela, Sevateem Warrior", &[0x217A]),
            ("The Ninth Doctor and Jamie McCrimmon", &[0x217B]),
            ("The Second Doctor and Martha Jones", &[0x217C]),
            ("The Third Doctor and Peri Brown", &[0x217D]),
            ("The Third Doctor and Rose Noble", &[0x217E]),
            ("The War Doctor and Leela, Sevateem Warrior", &[0x217F]),
            ("Anara, Wolvid Familiar and Thrasios, Triton Hero", &[0x2180]),
            ("Breeches, Brazen Plunderer and Ishai, Ojutai Dragonspeaker", &[0x2181]),
            ("Dargo, the Shipwrecker and Kraum, Ludevic's Opus", &[0x2182]),
            ("Ich-Tekik, Salvage Splicer and Thrasios, Triton Hero", &[0x2183]),
            ("Ikra Shidiqi, the Usurper and Numa, Joraga Chieftain", &[0x2184]),
            ("Keskit, the Flesh Sculptor and Tymna the Weaver", &[0x2185]),
            ("Nadier, Agent of the Duskenel and Silas Renn, Seeker Adept", &[0x2186]),
            ("Radiant, Serra Archangel and Reyhan, Last of the Abzan", &[0x2187]),
            ("Reyhan, Last of the Abzan and Siani, Eye of the Storm", &[0x2188]),
            ("Alena, Kessig Trapper and Miara, Thorn of the Glade", &[0x2189]),
            ("Alharu, Solemn Ritualist and Dargo, the Shipwrecker", &[0x218A]),
            ("Breeches, Brazen Plunderer and Kamahl, Heart of Krosa", &[0x218B]),
            ("Dargo, the Shipwrecker and Kamahl, Heart of Krosa", &[0x218C]),
            ("Eligeth, Crossroads Augur and Glacian, Powerstone Engineer", &[0x218D]),
            ("Falthis, Shadowcat Familiar and Keskit, the Flesh Sculptor", &[0x218E]),
            ("Krark, the Thumbless and Siani, Eye of the Storm", &[0x218F]),
            ("Numa, Joraga Chieftain and Tevesh Szat, Doom of Fools", &[0x2190]),
            ("Radiant, Serra Archangel and Tevesh Szat, Doom of Fools", &[0x2191]),
            ("Durnan of the Yawning Portal and Criminal Past", &[0x2192]),
            ("Lulu, Loyal Hollyphant and Acolyte of Bahamut", &[0x2193]),
            ("Vhal, Candlekeep Researcher and Flaming Fist", &[0x2194]),
            ("Volo, Itinerant Scholar and Veteran Soldier", &[0x2195]),
            ("The First Doctor and Peri Brown", &[0x2196]),
            ("The Fugitive Doctor and Barbara Wright", &[0x2197]),
            ("The Ninth Doctor and Nardole, Resourceful Cyborg", &[0x2198]),
            ("The Second Doctor and Ace, Fearless Rebel", &[0x2199]),
            ("The Second Doctor and Peri Brown", &[0x219A]),
            ("The Second Doctor and Rose Noble", &[0x219B]),
            ("The Second Doctor and Tegan Jovanka", &[0x219C]),
            ("The Seventh Doctor and Rose Tyler", &[0x219D]),
            ("Francisco, Fowl Marauder and Ravos, Soultender", &[0x219E]),
            ("Kraum, Ludevic's Opus and Numa, Joraga Chieftain", &[0x219F]),
            ("Francisco, Fowl Marauder and Prava of the Steel Legion", &[0x21A0]),
            ("Francisco, Fowl Marauder and Radiant, Serra Archangel", &[0x21A1]),
            ("Halana, Kessig Ranger and Malcolm, Keen-Eyed Navigator", &[0x21A2]),
            ("Nadier, Agent of the Duskenel and Siani, Eye of the Storm", &[0x21A3]),
            ("Siani, Eye of the Storm and Slurrk, All-Ingesting", &[0x21A4]),
            ("Livaan, Cultist of Tiamat and Cloakwood Hermit", &[0x21A5]),
            ("Sivriss, Nightmare Speaker and Hardy Outlander", &[0x21A6]),
            ("Skanos Dragonheart and Clan Crafter", &[0x21A7]),
            ("Viconia, Drow Apostate and Hardy Outlander", &[0x21A8]),
            ("The Eighth Doctor and Bill Potts", &[0x21A9]),
            ("The Fifteenth Doctor and Leela, Sevateem Warrior", &[0x21AA]),
            ("The Second Doctor and Rose Tyler", &[0x21AB]),
            ("The Seventh Doctor and Jo Grant", &[0x21AC]),
            ("The Tenth Doctor and Barbara Wright", &[0x21AD]),
            ("The Tenth Doctor and Rose Noble", &[0x21AE]),
            ("The Third Doctor and Barbara Wright", &[0x21AF]),
            ("Akiri, Line-Slinger and Numa, Joraga Chieftain", &[0x21B0]),
            ("Brinelin, the Moon Kraken and Ludevic, Necro-Alchemist", &[0x21B1]),
            ("Ich-Tekik, Salvage Splicer and Tana, the Bloodsower", &[0x21B2]),
            ("Numa, Joraga Chieftain and Sidar Kondo of Jamuraa", &[0x21B3]),
            ("Siani, Eye of the Storm and Silas Renn, Seeker Adept", &[0x21B4]),
            ("Breeches, Brazen Plunderer and Eligeth, Crossroads Augur", &[0x21B5]),
            ("Breeches, Brazen Plunderer and Siani, Eye of the Storm", &[0x21B6]),
            ("Eligeth, Crossroads Augur and Ghost of Ramirez DePietro", &[0x21B7]),
            ("Miara, Thorn of the Glade and Prava of the Steel Legion", &[0x21B8]),
            ("Numa, Joraga Chieftain and Radiant, Serra Archangel", &[0x21B9]),
            ("Durnan of the Yawning Portal and Cloakwood Hermit", &[0x21BA]),
            ("Sivriss, Nightmare Speaker and Agent of the Shadow Thieves", &[0x21BB]),
            ("Akiri, Line-Slinger and Livio, Oathsworn Sentinel", &[0x21BC]),
            ("Akiri, Line-Slinger and Kamahl, Heart of Krosa", &[0x21BD]),
            ("Akroma, Vision of Ixidor and Thrasios, Triton Hero", &[0x21BE]),
            ("Dargo, the Shipwrecker and Tymna the Weaver", &[0x21BF]),
            ("Eligeth, Crossroads Augur and Slurrk, All-Ingesting", &[0x21C0]),
            ("Esior, Wardwing Familiar and Vial Smasher the Fierce", &[0x21C1]),
            ("Ganax, Astral Hunter and Veteran Soldier", &[0x21C2]),
            ("Ghost of Ramirez DePietro and Slurrk, All-Ingesting", &[0x21C3]),
            ("Gilanra, Caller of Wirewood and Ravos, Soultender", &[0x21C4]),
            ("Glacian, Powerstone Engineer and Tymna the Weaver", &[0x21C5]),
            ("Ikra Shidiqi, the Usurper and Kraum, Ludevic's Opus", &[0x21C6]),
            ("Ishai, Ojutai Dragonspeaker and Rograkh, Son of Rohgahh", &[0x21C7]),
            ("Jaheira, Friend of the Forest and Tavern Brawler", &[0x21C8]),
            ("Jeska, Thrice Reborn and Reyhan, Last of the Abzan", &[0x21C9]),
            ("Keskit, the Flesh Sculptor and Ludevic, Necro-Alchemist", &[0x21CA]),
            ("Kodama of the East Tree and Radiant, Serra Archangel", &[0x21CB]),
            ("Kodama of the East Tree and Ravos, Soultender", &[0x21CC]),
            ("Kydele, Chosen of Kruphix and Slurrk, All-Ingesting", &[0x21CD]),
            ("Rograkh, Son of Rohgahh and Silas Renn, Seeker Adept", &[0x21CE]),
            ("The Second Doctor and Ryan Sinclair", &[0x21CF]),
            ("The Second Doctor and Yasmin Khan", &[0x21D0]),
            ("The War Doctor and Ace, Fearless Rebel", &[0x21D1]),
            ("Wilson, Refined Grizzly and Guild Artisan", &[0x21D2]),
            ("Zellix, Sanity Flayer and Raised by Giants", &[0x21D3]),
            ("Isu the Abominable", &[0x21D4]),
            ("Scarlet Witch, Wanda Maximoff", &[0x21D5]),
            ("Stegron the Dinosaur Man", &[0x21D6]),
            ("Nael, Avizoa Aeronaut", &[0x21D7]),
            ("Verazol, the Split Current", &[0x21D8]),
            ("Chandra, Fire of Kaladesh", &[0x21D9]),
            ("Brigid, Hero of Kinsbaile", &[0x21DA]),
            ("Mavren Fein, Dusk Apostle", &[0x21DB]),
            ("Johan", &[0x21DC]),
            ("Liu Bei, Lord of Shu", &[0x21DD]),
            ("Living Lightning, Charged Up", &[0x21DE]),
            ("Major Teroh", &[0x21DF]),
            ("Irini Sengir", &[0x21E0]),
            ("Stockman, Mad Fly-entist", &[0x21E1]),
            ("Molly Hayes, Runaway", &[0x21E2]),
            ("Spider-Man, Hometown Hero", &[0x21E3]),
            ("Jean-Luc Picard, Luminary", &[0x21E4]),
            ("Worf, Defiant Commander", &[0x21E5]),
            ("The Borg Queen", &[0x21E6]),
            ("Captain Michael Burnham", &[0x21E7]),
            ("Cmdr. Troi, Outgoing Empath", &[0x21E8]),
            ("Constable Odo", &[0x21E9]),
            ("Data, Exploring Humanity", &[0x21EA]),
            ("Dathon, His Heart Open", &[0x21EB]),
            ("Deanna Troi, Psychic Counsel", &[0x21EC]),
            ("Dr. McCoy, Surly Surgeon", &[0x21ED]),
            ("D'Vana Tendi, Optimistic Ensign", &[0x21EE]),
            ("Grand Nagus Zek", &[0x21EF]),
            ("Guinan, Ancient Advisor", &[0x21F0]),
            ("Hemmer, Fixing What Is Broken", &[0x21F1]),
            ("Korok, Liberated Rage", &[0x21F2]),
            ("Locutus, the One Who Speaks", &[0x21F3]),
            ("Mr. Spock, Science Officer", &[0x21F4]),
            ("Nyota Uhura, Communications", &[0x21F5]),
            ("One, Borg Evolved", &[0x21F6]),
            ("Queen's Diamond", &[0x21F7]),
            ("Reg Barclay, Fidgety Fantasist", &[0x21F8]),
            ("Rom and Leeta, Unlikely Pair", &[0x21F9]),
            ("Spot, Felis catus", &[0x21FA]),
            ("Starship Enterprise", &[0x21FB]),
            ("The Doctor, EMH", &[0x21FC]),
            ("U.S.S. Discovery, at Black Alert", &[0x21FD]),
            ("U.S.S. Reliant, From Hell's Heart", &[0x21FE]),
            ("Vic Fontaine, One Night Only", &[0x21FF]),
            ("Worf, Chief Tactical Officer", &[0x2200]),
            ("Commander William Riker", &[0x2201]),
            ("Dal R'El, Augment Orphan", &[0x2202]),
            ("Data, New Life", &[0x2203]),
            ("Dr. Joseph M'Benga", &[0x2204]),
            ("Ensign Harry Kim, Operations", &[0x2205]),
            ("Ezri Dax, Newly Joined", &[0x2206]),
            ("Gray and Adira, Forever Joined", &[0x2207]),
            ("Jadzia Dax, Living Legacy", &[0x2208]),
            ("Jake Sisko, War Correspondent", &[0x2209]),
            ("Khan, Vengeful Heart", &[0x220A]),
            ("Lt. Cmdr. Geordi La Forge", &[0x220B]),
            ("Sarek, Federation Ambassador", &[0x220C]),
            ("Seven of Nine, Tertiary Adjunct", &[0x220D]),
            ("Seven of Nine, Unassimilated", &[0x220E]),
            ("Spock, Logical Choice", &[0x220F]),
            ("U.S.S. Prometheus, Prototype", &[0x2210]),
            ("Quark, Humble Proprietor", &[0x2211]),
            ("Worf, Intelligence Contractor", &[0x2212]),
            ("Locutus of Borg", &[0x2213]),
            ("Hugh, First of Many", &[0x2214]),
            ("Gwyndala, the Progeny", &[0x2215]),
            ("Ensign Pavel Chekov", &[0x2216]),
            ("Jurati, Cordial Queen", &[0x2217]),
            ("Pavel Chekov, First Posting", &[0x2218]),
            ("U.S.S. Enterprise-A, Free Spirit", &[0x2219]),
            ("U.S.S. Enterprise-C, Time-Tossed", &[0x221A]),
            ("La Forge, Thoughtful as Ever", &[0x221B]),
            ("Scotty, Chief Engineer", &[0x221C]),
            ("Worf, Still Not Merry", &[0x221D]),
            ("Lieutenant Hikaru Sulu", &[0x221E]),
            ("Q, Stacking the Deck", &[0x221F]),
            ("Jean-Luc, Mon Capitaine", &[0x2220]),
            ("Vash, Freelance Archaeologist", &[0x2221]),
            ("Uhura, Xenolinguist", &[0x2222]),
            ("Sylvia Tilly, Joy of Discovery", &[0x2223]),
            ("B'Elanna Torres, Scrapper", &[0x2224]),
            ("Sam Kirk, Xenoanthropologist", &[0x2225]),
            ("Fleet Captain Christopher Pike", &[0x2226]),
            ("Lt. Arex, Ever-Adapting", &[0x2227]),
            ("Wesley Crusher, Starfleet Cadet", &[0x2228]),
            ("Q, Your Illustrious Host", &[0x2229]),
            ("Will Riker, First in the Field", &[0x222A]),
            ("Dr. Leonard \"Bones\" McCoy", &[0x222B]),
            ("Voq, Torchbearer", &[0x222C]),
            ("Janice Rand, Essential Aide", &[0x222D]),
            ("Lieutenant Nyota Uhura", &[0x222E]),
            ("Rok-Tahk, Budding Scientist", &[0x222F]),
            ("Georgiou, Terran Emperor", &[0x2230]),
            ("Daniels, Temporal Agent", &[0x2231]),
            ("Tasha Yar, Out of Time", &[0x2232]),
            ("Neelix, Moral Support", &[0x2233]),
            ("Nog, Ambitious Cadet", &[0x2234]),
            ("Ro Laren, Double Agent", &[0x2235]),
            ("Kes, Evolving Telepath", &[0x2236]),
            ("Spock, Voice of Reason", &[0x2237]),
            ("Amanda Grayson, Logic's Link", &[0x2238]),
            ("Valko Indorian", &[0x2239]),
            ("Tolabow, Loch Rascal", &[0x223A]),
            ("Jabs, Mistress of Mockery", &[0x223B]),
            ("Grandmother Goby", &[0x223C]),
            ("Grizzlegom, Hurloon Hero", &[0x223D]),
            ("Massimo, the Magician", &[0x223E]),
            ("Halana, Kessig Ranger and Tymna the Weaver", &[0x223F]),
            ("Bruse Tarl, Boorish Herder and Reyhan, Last of the Abzan", &[0x2240]),
            ("The War Doctor and Susan Foreman", &[0x2241]),
            ("Bruse Tarl, Boorish Herder and Kamahl, Heart of Krosa", &[0x2242]),
            ("The First Doctor and Susan Foreman", &[0x2243]),
            ("Reyhan, Last of the Abzan and Sakashima of a Thousand Faces", &[0x2244]),
            ("Kraum, Ludevic's Opus and Reyhan, Last of the Abzan", &[0x2245]),
            ("Ravos, Soultender and Sakashima of a Thousand Faces", &[0x2246]),
            ("Kodama of the East Tree and Livio, Oathsworn Sentinel", &[0x2247]),
            ("Kodama of the East Tree and Tevesh Szat, Doom of Fools", &[0x2248]),
            ("Reyhan, Last of the Abzan and Tymna the Weaver", &[0x2249]),
            ("Kodama of the East Tree and Silas Renn, Seeker Adept", &[0x224A]),
            ("The Fourteenth Doctor and Vislor Turlough", &[0x224B]),
            ("The Sixth Doctor and Susan Foreman", &[0x224C]),
            ("Erinis, Gloom Stalker and Guild Artisan", &[0x224D]),
            ("Armix, Filigree Thrasher and Rebbec, Architect of Ascension", &[0x224E]),
            ("Miara, Thorn of the Glade and Thrasios, Triton Hero", &[0x224F]),
            ("Dargo, the Shipwrecker and Toggo, Goblin Weaponsmith", &[0x2250]),
            ("Prava of the Steel Legion and Tevesh Szat, Doom of Fools", &[0x2251]),
            ("Tana, the Bloodsower and Tormod, the Desecrator", &[0x2252]),
            ("Nadier, Agent of the Duskenel and Thrasios, Triton Hero", &[0x2253]),
            ("Kediss, Emberclaw Familiar and Tevesh Szat, Doom of Fools", &[0x2254]),
            ("Wyll, Blade of Frontiers and Flaming Fist", &[0x2255]),
            ("Francisco, Fowl Marauder and Tana, the Bloodsower", &[0x2256]),
            ("Akroma, Vision of Ixidor and Kydele, Chosen of Kruphix", &[0x2257]),
            ("Gilanra, Caller of Wirewood and Ishai, Ojutai Dragonspeaker", &[0x2258]),
            ("The Thirteenth Doctor and Nardole, Resourceful Cyborg", &[0x2259]),
            ("Gilanra, Caller of Wirewood and Krark, the Thumbless", &[0x225A]),
            ("Gale, Waterdeep Prodigy and Cloakwood Hermit", &[0x225B]),
            ("The Eighth Doctor and Dan Lewis", &[0x225C]),
            ("The Fourth Doctor and Yasmin Khan", &[0x225D]),
            ("Jeska, Thrice Reborn and Sengir, the Dark Baron", &[0x225E]),
            ("Kydele, Chosen of Kruphix and Nadier, Agent of the Duskenel", &[0x225F]),
            ("Alora, Merry Thief and Haunted One", &[0x2260]),
            ("Akiri, Line-Slinger and Tana, the Bloodsower", &[0x2261]),
            ("Ardenn, Intrepid Archaeologist and Dargo, the Shipwrecker", &[0x2262]),
            ("Armix, Filigree Thrasher and Tormod, the Desecrator", &[0x2263]),
            ("Volo, Itinerant Scholar and Criminal Past", &[0x2264]),
            ("Anara, Wolvid Familiar and Krark, the Thumbless", &[0x2265]),
            ("The Eighth Doctor and Sarah Jane Smith", &[0x2266]),
            ("Armix, Filigree Thrasher and Ravos, Soultender", &[0x2267]),
            ("Anara, Wolvid Familiar and Miara, Thorn of the Glade", &[0x2268]),
            ("The Fifth Doctor and Bill Potts", &[0x2269]),
            ("The Eighth Doctor and Tegan Jovanka", &[0x226A]),
            ("The Seventh Doctor and Nardole, Resourceful Cyborg", &[0x226B]),
            ("The Eleventh Doctor and Clara Oswald", &[0x226C]),
            ("Faceless One and Scion of Halaster", &[0x226D]),
            ("Faceless One and Flaming Fist", &[0x226E]),
            ("Sengir, the Dark Baron and The Prismatic Piper", &[0x226F]),
            ("Faceless One and Acolyte of Bahamut", &[0x2270]),
            ("Sidar Kondo of Jamuraa and The Prismatic Piper", &[0x2271]),
            ("Lae'zel, Vlaakith's Champion and Faceless One", &[0x2272]),
            ("Faceless One and Passionate Archaeologist", &[0x2273]),
            ("Safana, Calimport Cutthroat and Faceless One", &[0x2274]),
            ("Sahir, Visitor in Darkness", &[0x2275]),
            ("Ambassador K'Ehleyr", &[0x2276]),
            ("Armus, Skin of Evil", &[0x2277]),
            ("Grilka, Widowed Warrior", &[0x2278]),
            ("Lieutenant Commander Data", &[0x2279]),
            ("Kang, Suspicious Captain", &[0x227A]),
            ("Erica Ortegas, Plucky Pilot", &[0x227B]),
            ("M'Ress, Crew Coordinator", &[0x227C]),
            ("Worf, Son of Mogh", &[0x227D]),
            ("Brad Boimler, Eager Ensign", &[0x227E]),
            ("Itazura, Lingering Wick", &[0x227F]),
            ("Miss Highwater", &[0x2280]),
            ("Tuvok, Chief Tactical Officer", &[0x2281]),
            ("Salinae, the Ocean Mother", &[0x2282]),
            ("The Sixth Doctor and Nyssa of Traken", &[0x2283]),
            ("The War Doctor and Dan Lewis", &[0x2284]),
            ("Jaheira, Friend of the Forest and Noble Heritage", &[0x2285]),
            ("Sengir, the Dark Baron and Tymna the Weaver", &[0x2286]),
            ("Sash and Waistcoat, Unmen", &[0x2287]),
            ("Glava, Five-Advents Mage", &[0x2288]),
            ("Matoc, Lavamancer", &[0x2289]),
            ("The Madcap Jester", &[0x228A]),
            ("Chira, All In", &[0x228B]),
            ("Gale, Waterdeep Prodigy and Feywild Visitor", &[0x228C]),
            ("Alora, Merry Thief and Flaming Fist", &[0x228D]),
            ("Yume, Chronicler of Valor", &[0x228E]),
            ("Benjamin Sisko, Besieged", &[0x228F]),
            ("Grakk the Pacifist", &[0x2290]),
            ("Shuttlecraft Galileo", &[0x2291]),
            ("Captain Pike, Fullness of Time", &[0x2292]),
            ("Kor, Cause of Vengeance", &[0x2293]),
            ("Gul Dukat, Colonial Prefect", &[0x2294]),
            ("Zero, Incorporeal Sensate", &[0x2295]),
            ("The Traveler", &[0x2296]),
            ("The Caretaker", &[0x2297]),
            ("Jett Reno, Problem Solver", &[0x2298]),
            ("Data, Professor of Humanities", &[0x2299]),
            ("Scotty, Miracle Worker", &[0x229A]),
            ("Chief Montgomery Scott", &[0x229B]),
            ("Beverly Crusher, Ship's Doctor", &[0x229C]),
            ("Sulu, Space Swashbuckler", &[0x229D]),
            ("Subcommander T'Pol", &[0x229E]),
            ("Chancellor Gorkon", &[0x229F]),
            ("Saavik, Stoic Student", &[0x22A0]),
            ("Ixidor, Reality Sculptor", &[0x22A1]),
            ("Võx, Child of the Collective", &[0x22A2]),
            ("Geordi La Forge, Innovator", &[0x22A3]),
            ("Radha, Coalition Warlord", &[0x22A4]),
            ("Martok, Hero of the Empire", &[0x22A5]),
            ("Dr. Pulaski, Cynical Clinician", &[0x22A6]),
            ("Sela, Tal Shiar Paradox", &[0x22A7]),
            ("Rutherford, Upgraded Ensign", &[0x22A8]),
            ("Worf, Honor-Bound Warrior", &[0x22A9]),
            ("Chekov and McCoy", &[0x22AA]),
            ("Zefram Cochrane, Warp Pioneer", &[0x22AB]),
            ("H.M.S. Bounty, Unlikely Timeship", &[0x22AC]),
            ("Cleveland Booker, Empath", &[0x22AD]),
            ("Sulu, Heroic Helmsman", &[0x22AE]),
            ("Commander Spock", &[0x22AF]),
            ("Seven of Nine", &[0x22B0]),
            ("Will Riker, Assuming Command", &[0x22B1]),
            ("Commander Raffi Musiker", &[0x22B2]),
            ("Culber and Stamets, Star-Crossed", &[0x22B3]),
            ("U.S.S. Defiant, Tough Little Ship", &[0x22B4]),
            ("U.S.S. Cerritos, Following Up", &[0x22B5]),
            ("Captain Jean-Luc Picard", &[0x22B6]),
            ("Captain Janeway, Endgame", &[0x22B7]),
            ("Captain Kirk, Boldly Going", &[0x22B8]),
            ("Miles O'Brien, Transporter Ops", &[0x22B9]),
            ("Enterprise NX-01", &[0x22BA]),
            ("U.S.S. Excelsior, Cutting Edge", &[0x22BB]),
            ("U.S.S. Defiant, Mirror Migrant", &[0x22BC]),
            ("Elim Garak, Simple Tailor", &[0x22BD]),
            ("Una Chin-Riley, Number One", &[0x22BE]),
            ("Hologram Janeway", &[0x22BF]),
            ("Kirk, Man of Action", &[0x22C0]),
            ("Lore, Positronic Provocateur", &[0x22C1]),
            ("Gabriel Lorca, Mirror Menace", &[0x22C2]),
            ("Borg Queen, Perfection Manifest", &[0x22C3]),
            ("Curzon Dax, Bound by Blood", &[0x22C4]),
            ("Gowron, Eager for Battle", &[0x22C5]),
            ("Kruge, Genesis Seeker", &[0x22C6]),
            ("McCoy, Not a Bricklayer", &[0x22C7]),
            ("Phlox, Unorthodox Doctor", &[0x22C8]),
            ("Saru, Unthreatened", &[0x22C9]),
            ("Captain Benjamin Sisko", &[0x22CA]),
            ("The Duras Sisters", &[0x22CB]),
            ("L'Rell, Fierce Visionary", &[0x22CC]),
            ("Khan, Despot by Design", &[0x22CD]),
            ("Kirk, Commanding Officer", &[0x22CE]),
            ("The Fugitive Doctor and Adric, Mathematical Genius", &[0x22CF]),
            ("Armix, Filigree Thrasher and Falthis, Shadowcat Familiar", &[0x22D0]),
            ("Bruse Tarl, Boorish Herder and Sakashima of a Thousand Faces", &[0x22D1]),
            ("Brinelin, the Moon Kraken and Esior, Wardwing Familiar", &[0x22D2]),
            ("The Fifth Doctor and Ian Chesterton", &[0x22D3]),
            ("Kai Winn, Faithless Leader", &[0x22D4]),
            ("Whtz, the Bibliophile", &[0x22D5]),
            ("Faceless One and Raised by Giants", &[0x22D6]),
            ("Silas Renn, Seeker Adept and The Prismatic Piper", &[0x22D7]),
            ("Faceless One and Folk Hero", &[0x22D8]),
            ("Esior, Wardwing Familiar and The Prismatic Piper", &[0x22D9]),
            ("Alora, Merry Thief and Faceless One", &[0x22DA]),
            ("The Eighth Doctor and Yasmin Khan", &[0x22DB]),
            ("The Sixth Doctor and Rose Tyler", &[0x22DC]),
            ("The First Doctor and Rose Noble", &[0x22DD]),
            ("Livaan, Cultist of Tiamat and Faceless One", &[0x22DE]),
            ("Paul Atreides, Ducal Heir", &[0x22DF]),
            ("Reverend Mother Jessica", &[0x22E0]),
            ("Mohiam, Imperial Truthsayer", &[0x22E1]),
            ("Princess Irulan Corrino", &[0x22E2]),
            ("Padishah Emperor Shaddam IV", &[0x22E3]),
            ("Chani, Blade of Sietch Tabr", &[0x22E4]),
            ("Baron Vladimir Harkonnen", &[0x22E5]),
            ("Muad'Dib, Prophet Foretold", &[0x22E6]),
        ];
        // One work item per (seat, seed), pulled by a worker per core (this
        // test is the suite's long pole); every game is seeded, so order
        // changes nothing. `RUST_MIN_STACK` (`.cargo/config.toml`) sizes the
        // workers' stacks. `CRAB_SEAT_SHARD=i/n` runs every n-th job from the
        // i-th (0-based), so the list can be checked in pieces; `CRAB_SEAT=<name
        // prefix>[|<prefix>…]` runs those seats, and `CRAB_SEAT_LOG=1` times each game
        // (Loot seed 0xad8, once over an hour in debug, was Augur of Autumn's
        // coven re-walked per static read: 26 s -> 5.6 s on `overflow`).
        let shard = std::env::var("CRAB_SEAT_SHARD").ok().and_then(|v| {
            let (i, n) = v.split_once('/')?;
            Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?.max(1)))
        });
        let only = std::env::var("CRAB_SEAT").ok();
        let sample = sample && shard.is_none() && only.is_none();
        let total: usize = seats.iter().map(|(_, seeds)| seeds.len()).sum();
        let jobs: Vec<(&str, u64)> = seats
            .iter()
            .flat_map(|(name, seeds)| seeds.iter().map(move |&seed| (*name, seed)))
            .enumerate()
            .filter(|(k, _)| !sample || k % 16 == 0 || k + 48 >= total)
            .filter(|(k, _)| shard.is_none_or(|(i, n)| k % n == i))
            .filter(|(_, (name, _))| only.as_deref().is_none_or(|p| p.split('|').any(|q| name.starts_with(q))))
            .map(|(_, j)| j)
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(jobs.len());
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    while let Some(&(name, seed)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let precon = *field.iter().find(|d| d.name.starts_with(name)).expect("the precon seat");
                        assert!(precon.card_count() == 100 || precon.no_max_deck_size() && precon.card_count() > 100);
                        let decks = vec![precon, field[0], field[1], field[2]];
                        let t = build_pod_template(&decks);
                        assert_eq!(t.players[0].library.len(), precon.card_count() - precon.commanders.len());
                        let pilots = vec![Pilot::default(); 4];
                        let log = std::env::var_os("CRAB_SEAT_LOG").is_some();
                        if log {
                            eprintln!("seat {name} seed {seed:#x}: start");
                        }
                        let started = std::time::Instant::now();
                        let o = play_one_pod_game(&t, &pilots, 50_000, seed);
                        if log {
                            eprintln!("seat {name} seed {seed:#x}: {:.0}s, turn {}, {} actions", started.elapsed().as_secs_f64(), o.turns, o.actions);
                        }
                        assert!(
                            o.winner.is_some(),
                            "{name} seed {seed} left the pod undecided ({:?}, turn {}, {} actions)",
                            o.stop,
                            o.turns,
                            o.actions
                        );
                        assert!(o.turns > 0);
                    }
                });
            }
        });
    }

    /// CR 702.121 (Melee) — the multiplayer-native seat: its commander grants
    /// melee to the board, the 99 carries the mechanics that only mean
    /// something past two seats, and a four-seat game with it finishes.
    #[test]
    fn cr_702_121_the_multiplayer_native_seat_plays_a_pod_game() {
        let field = target_decks();
        let mp = *field.iter().find(|d| d.name.starts_with("Adriana")).expect("the RW seat");
        assert_eq!(mp.card_count(), 100);
        let def = mp.commanders[0]();
        // Melee is modelled as its attack trigger rather than as
        // `Keyword::Melee` here, because the printed second line grants it.
        assert!(
            format!("{:?}", def.triggered_abilities).contains("OpponentsYouAttackedThisCombat"),
            "Adriana has melee herself",
        );
        assert_eq!(
            def.static_abilities.len(), 1,
            "and grants it to the other creatures, which is what makes the 99 wide",
        );

        // The mechanics the other nine lists never played. Each is a distinct
        // multiplayer rule, so a miss here means the seat stopped testing it.
        let texts: Vec<String> =
            mp.main.iter().map(|f| format!("{:?}", f())).collect();
        for (mechanic, needle) in [
            ("the monarch", "Monarch"),
            ("goad", "Goad"),
            ("melee", "Melee"),
            ("voting", "WillOfTheCouncil"),
            ("tempting offer", "TemptingOffer"),
            ("join forces", "JoinForces"),
            ("myriad", "Myriad"),
        ] {
            assert!(
                texts.iter().any(|t| t.contains(needle)),
                "the 99 stopped carrying {mechanic}",
            );
        }

        let decks = vec![mp, field[0], field[1], field[2]];
        let t = build_pod_template(&decks);
        assert_eq!(t.players[0].library.len(), 99);
        let pilots = vec![Pilot::default(); 4];
        for seed in [0xADD1A_u64, 77, 9001] {
            let o = play_one_pod_game(&t, &pilots, 50_000, seed);
            assert!(o.winner.is_some(), "seed {seed} left the pod undecided");
            assert!(o.turns > 0);
        }
    }

    /// CR 733.2a — an optional loop stops where its player chooses: past the
    /// per-turn cap the same activation of the same permanent is a pass.
    #[test]
    fn cr_733_2a_a_seat_stops_repeating_one_activation_past_the_cap() {
        let act = |card, ability_index| crate::game::GameAction::ActivateAbility {
            card_id: crate::card::CardId(card),
            ability_index,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        let mut guard = RepeatGuard::default();
        for _ in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit(7, 1, &act(408, 0)));
        }
        assert!(!guard.admit(7, 1, &act(408, 0)), "the 65th in one turn is a pass");
        assert!(guard.admit(7, 1, &act(408, 1)), "another ability");
        assert!(guard.admit(7, 2, &act(408, 0)), "another seat");
        assert!(guard.admit(7, 1, &crate::game::GameAction::PassPriority));
        assert!(guard.admit(8, 1, &act(408, 0)), "a new turn resets it");
    }

    /// CR 733.2a — an Equip (its own action, not `ActivateAbility`) counts
    /// too: a free equip moved back and forth is the same loop (Puresteel
    /// Paladin and Assimilation Aegis, sweep 306001, 401 equips in a turn).
    #[test]
    fn cr_733_2a_a_seat_stops_re_equipping_past_the_cap() {
        let equip = |to| crate::game::GameAction::Equip {
            equipment: crate::card::CardId(303),
            target: crate::card::CardId(to),
        };
        let mut guard = RepeatGuard::default();
        for i in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit(38, 3, &equip(343 + (i % 2) * 57)));
        }
        assert!(!guard.admit(38, 3, &equip(343)), "the 65th equip of one Equipment is a pass");
    }

    /// CR 702.49 / 733.2a — a seat's ninjutsus share one per-turn count: two
    /// Ninjas returning each other is one loop (Moon-Circuit Hacker and
    /// Mistblade Shinobi under Academy Manufactor, 7 seats 32274 game 174).
    #[test]
    fn cr_733_2a_a_seat_stops_ninjutsu_swaps_past_the_cap() {
        let swap = |i: u32| crate::game::GameAction::Ninjutsu {
            ninja: crate::card::CardId(339 + i % 2),
            returning: crate::card::CardId(340 - i % 2),
        };
        let mut guard = RepeatGuard::default();
        for i in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit(32, 3, &swap(i)));
        }
        assert!(!guard.admit(32, 3, &swap(0)), "the 65th ninjutsu is a pass");
        assert!(guard.admit(32, 4, &swap(0)), "another seat");
        assert!(guard.admit(33, 3, &swap(0)), "a new turn resets it");
    }

    /// CR 734.1 — a cast its own answer made illegal is rewound; casting the
    /// same card again past the per-turn cap is a pass (Launch the Fleet, 643
    /// rewound casts in one turn under `--a uniform`).
    #[test]
    fn cr_734_1_a_seat_stops_recasting_one_card_past_the_cap() {
        let cast = |card| crate::game::GameAction::CastSpell {
            card_id: crate::card::CardId(card),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        let mut guard = RepeatGuard::default();
        for _ in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit(3, 0, &cast(6)));
        }
        assert!(!guard.admit(3, 0, &cast(6)), "the 65th cast in one turn is a pass");
        assert!(guard.admit(3, 0, &cast(7)), "another card");
        assert!(guard.admit(4, 0, &cast(6)), "a new turn resets it");
    }

    /// CR 733.2a — an optional loop spread over many copies of one card is
    /// still one loop: the 65th cast of a name in a turn is a pass, whichever
    /// copy it is (Shadowborn Apostle under Edgewalker and Athreos, God of
    /// Passage, seed 17100148).
    #[test]
    fn cr_733_2a_a_seat_stops_recasting_one_name_past_the_cap() {
        let cast = |card| crate::game::GameAction::CastSpell {
            card_id: crate::card::CardId(card),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        let mut guard = RepeatGuard::default();
        for i in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit_named(3, 0, &cast(100 + i % 16), Some("Shadowborn Apostle")));
        }
        assert!(!guard.admit_named(3, 0, &cast(200), Some("Shadowborn Apostle")), "a fresh copy, same loop");
        assert!(guard.admit_named(3, 0, &cast(201), Some("Grizzly Bears")), "another name");
        assert!(guard.admit_named(3, 1, &cast(202), Some("Shadowborn Apostle")), "another seat");
    }

    /// CR 733.2a — equips spread over many token copies of one Equipment are
    /// one optional loop: the 65th equip of a name in a turn is a pass (351
    /// Improvised Arsenal copies, 821 equips, 31967 8 seats game 325).
    #[test]
    fn cr_733_2a_a_seat_stops_equipping_one_name_past_the_cap() {
        let equip = |e| crate::game::GameAction::Equip { equipment: crate::card::CardId(e), target: crate::card::CardId(1) };
        let mut guard = RepeatGuard::default();
        for i in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit_named(3, 0, &equip(100 + i), Some("Improvised Arsenal")));
        }
        assert!(!guard.admit_named(3, 0, &equip(500), Some("Improvised Arsenal")), "a fresh copy, same loop");
        assert!(guard.admit_named(3, 0, &equip(501), Some("Bonesplitter")), "another name");
    }

    /// CR 704.5j — a recast of a legend its seat already controls is capped
    /// at two a turn (8-seat seed 931516: Scrap Trawler, The Eternity Elevator
    /// and Liberator recast each legend 64 times a turn for hours). Bug fix.
    #[test]
    fn duplicate_legend_casts_are_capped_per_turn() {
        let mut guard = RepeatGuard::default();
        assert!(guard.admit_duplicate_legend(5, 1, "The Eternity Elevator"));
        assert!(guard.admit_duplicate_legend(5, 1, "The Eternity Elevator"));
        assert!(!guard.admit_duplicate_legend(5, 1, "The Eternity Elevator"), "third copy this turn");
        assert!(guard.admit_duplicate_legend(5, 1, "Memnarch, the Warden"), "another name");
        assert!(guard.admit_duplicate_legend(5, 2, "The Eternity Elevator"), "another seat");
        assert!(guard.admit_duplicate_legend(6, 1, "The Eternity Elevator"), "a new turn resets it");
    }

    /// CR 733.1b / 733.2a — an optional copy-and-blink loop (Preston, the
    /// Vanisher + Wispweaver Angel's token copies: 17,000 blinks in one end
    /// step, seed 29552 game 105) stops after the cap per source name. Bug fix.
    #[test]
    fn cr_733_2a_a_seat_stops_accepting_one_names_optional_target_past_the_cap() {
        let mut guard = RepeatGuard::default();
        for _ in 0..POD_SAME_ACTIVATION_PER_TURN {
            assert!(guard.admit_optional_pick(33, 1, "Wispweaver Angel"));
        }
        assert!(!guard.admit_optional_pick(33, 1, "Wispweaver Angel"), "the 65th pick declines");
        assert!(guard.admit_optional_pick(33, 1, "Glimmerpoint Stag"), "another name");
        assert!(guard.admit_optional_pick(33, 2, "Wispweaver Angel"), "another seat");
        assert!(guard.admit_optional_pick(34, 1, "Wispweaver Angel"), "a new turn resets it");
    }

    /// CR 733.2a — a non-empty answer to a min-0 card pick is an optional
    /// pick too, declined by the empty answer: two Kodamas of the East Tree
    /// (one a Sakashima copy) and Cloudstone Curio hand lands back and forth
    /// without end — each Kodama's intervening "if" skips only its own puts.
    /// A forced pick (min > 0) and an empty answer are not counted.
    #[test]
    fn cr_733_2a_a_non_empty_optional_card_pick_is_an_optional_pick() {
        use crate::decision::{Decision, DecisionAnswer as A, PickValue};
        use crate::game::GameAction;
        let mut g = GameState::new((0..2).map(|i| Player::new(i, format!("S{i}"))).collect());
        let kodama = g.add_card_to_battlefield(0, crate::catalog::kodama_of_the_east_tree());
        let pick = |min| {
            Box::new(crate::game::types::PendingDecision {
                decision: Decision::ChooseCards {
                    source: kodama,
                    prompt: String::new(),
                    candidates: vec![(crate::card::CardId(9_999), String::new())],
                    min,
                    max: 1,
                    eligible: None,
                    value: PickValue::Gain,
                },
                resume: crate::game::types::ResumeContext::Mulligan { player: 0, mulligans_taken: 0, next_player: None },
            })
        };
        let put = GameAction::SubmitDecision(A::Cards(vec![crate::card::CardId(9_999)]));
        g.pending_decision = Some(pick(0));
        assert_eq!(accepted_optional_pick(&g, &put), Some(("Kodama of the East Tree", A::Cards(vec![]))));
        assert_eq!(accepted_optional_pick(&g, &GameAction::SubmitDecision(A::Cards(vec![]))), None);
        g.pending_decision = Some(pick(1));
        assert_eq!(accepted_optional_pick(&g, &put), None, "a forced pick is not optional");
    }

    /// CR 603.6a / 400.7 / 614.13 — an "up to one target" blink of a nontoken
    /// Exalted Sunborn feeds Preston, the Vanisher, whose trigger Elesh Norn
    /// doubles: each copy is a doubler for the next, 62 -> 1,025 permanents
    /// (The Mind Stone, 7 seats 32325 game 187). Four doublings price 32
    /// copies linearly, a runaway compounded. The pick is gated (and so
    /// declined); a token's blink is free (it doesn't come back).
    #[test]
    fn cr_603_6a_a_blink_pick_that_feeds_an_entering_copier_under_doublers_is_gated() {
        use crate::decision::{Decision, DecisionAnswer as A};
        use crate::game::{GameAction, Target};
        let mut g = crate::game::multi_player_game(4);
        let ascension = g.add_card_to_battlefield(0, crate::catalog::airbender_ascension());
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        g.add_card_to_battlefield(0, crate::catalog::elesh_norn_mother_of_machines());
        let mut token = sunborn;
        for _ in 0..3 {
            token = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
            g.battlefield_find_mut(token).unwrap().is_token = true;
        }
        g.pending_decision = Some(Box::new(crate::game::types::PendingDecision {
            decision: Decision::ChooseTarget {
                source: ascension,
                legal: vec![Target::Permanent(sunborn), Target::Permanent(token)],
                source_name: String::new(),
                description: String::new(),
                optional: true,
                extra_cast_slot: false,
            },
            resume: crate::game::types::ResumeContext::Mulligan { player: 0, mulligans_taken: 0, next_player: None },
        }));
        let pick = |t| GameAction::SubmitDecision(A::Target(Target::Permanent(t)));
        assert!(token_blowup(&g, 0, &pick(sunborn)), "16 Illusion doublers, then 2^20");
        assert!(!token_blowup(&g, 0, &pick(token)));
        // The resolving blink (exile, then a `Move` back) prices the same.
        let body = &g.find_card_anywhere(ascension).unwrap().definition.triggered_abilities[2].effect;
        let mut ctx = crate::game::effects::EffectContext::for_trigger(ascension, 0, None, 0);
        ctx.targets = vec![Target::Permanent(sunborn)];
        assert!(g.effect_token_estimate(body, &ctx) > crate::recommend::BOARD_GATE as i64);
    }

    /// The pod loop is reproducible: same seed, same outcome. Cross-process
    /// determinism is what the seeded smoke test rests on.
    #[test]
    fn a_seeded_pod_game_replays_identically() {
        let decks = rofellos_pod(3);
        let t = build_pod_template(&decks);
        let pilots = vec![Pilot::default(); 3];
        let a = play_one_pod_game(&t, &pilots, 3_000, 0xC0FFEE);
        let b = play_one_pod_game(&t, &pilots, 3_000, 0xC0FFEE);
        assert_eq!((a.winner, a.actions, a.turns), (b.winner, b.actions, b.turns));
    }

    /// A state read back from its JSON plays on exactly as the live one: a
    /// remote bot, a debug export and a record checkpoint all resume from it.
    /// A strict probe panics on the first differing result (`reload.rs`).
    #[test]
    fn a_reloaded_state_plays_the_next_action_identically() {
        let t = build_pod_template(&pod_field(3));
        // ~1 s a probe in a debug build: a sample, `reload_sweep.sh` is the sweep.
        reload::set_strict(Some(100));
        let o = play_pod_game(&t, &vec![Pilot::default(); 3], 150, 21, None, None);
        assert!(o.actions > 300, "a few probes ran: {} actions", o.actions);
        reload::set_strict(None);
    }

    /// CR 104.3a / 800.4a — a player may concede at any time, so the leave
    /// path runs mid-combat, mid-payment and under a pending ask, not only
    /// from a state-based check. Four seats, a concession roughly every 200
    /// actions: every game ends, nothing panics, and a seat that left owes
    /// nothing (the loop's own debug assertion).
    #[test]
    fn cr_800_4a_pods_survive_concessions_at_arbitrary_points() {
        let field = pod_field(4);
        let t = build_pod_template(&field);
        let pilots = vec![Pilot::default(); 4];
        for seed in [11u64, 12, 13, 14] {
            let o = play_pod_game(&t, &pilots, 20_000, seed, None, Some(50));
            assert!(matches!(o.stop, StopReason::GameOver), "seed {seed}: {:?}", o.stop);
        }
    }

    /// The pod's half of the two-player `thread_determinism` gate: a run split
    /// three ways must merge to what one chunk produced. It holds because the
    /// per-game seed is `seed_base + i * <golden>`, not per-worker; this fails
    /// the moment a scheduler reaches for a per-worker stream.
    #[test]
    fn cr_903_a_pod_run_is_independent_of_how_it_is_chunked() {
        // Three seats, six games: the split is under test, not the sample.
        let field = pod_field(3);
        let whole = run_pod_games(&field, 0, 6, 43, 20_000, Pilot::default());
        let mut split = PodTally { wins: vec![0; 3], ..Default::default() };
        for first in [0u32, 2, 4] {
            split.merge(&run_pod_games(&field, first, 2, 43, 20_000, Pilot::default()));
        }
        assert_eq!(whole.games, split.games);
        assert_eq!(whole.wins, split.wins, "the same seats win the same games");
        assert_eq!(whole.total_turns, split.total_turns);
        assert_eq!(whole.total_actions, split.total_actions);
        assert_eq!(whole.undecided(), split.undecided());
        // And the run is decided end to end, the smoke test's own claim.
        assert_eq!(whole.undecided(), 0, "six three-seat pods, all decided");
    }

    /// The pod A/B's null: with the same pilot everywhere, the `n` games of
    /// a deal group are one game played `n` times, so the "hero" wins it
    /// exactly once when it decides — a share of `1 / n` with no spread. Any
    /// seat- or deal-dependence leaking into the hero's count breaks that.
    #[test]
    fn a_mirror_pod_ab_gives_the_hero_one_seat_in_n_exactly() {
        let field = pod_field(3);
        let pilot = Pilot::Scored(crate::server::bot::EvalWeights::baseline());
        let t = run_pod_hero_games(&field, 0, 6, 7, 3_000, pilot, pilot);
        assert_eq!(t.tally.games, 6);
        assert_eq!(t.groups.len(), 2);
        for (g, (w, n)) in &t.groups {
            assert_eq!(*n, 3, "group {g}");
            assert_eq!(*w, 1, "group {g}: one game, won once from whichever seat won it");
        }
        let (share, se) = t.share();
        assert!((share - 1.0 / 3.0).abs() < 1e-9 && se < 1e-9, "{share} ± {se}");
        // Split across workers, the same answer.
        let mut split = run_pod_hero_games(&field, 0, 4, 7, 3_000, pilot, pilot);
        split.merge(&run_pod_hero_games(&field, 4, 2, 7, 3_000, pilot, pilot));
        assert_eq!((split.hero_wins, split.groups), (t.hero_wins, t.groups));
    }

    /// CR 104.4b — an optional loop is not a draw: near the turn watch's
    /// draw, the Nexus of Fate seat's extra-turn cast is refused.
    #[test]
    fn cr_104_4b_a_nexus_loop_is_broken_before_the_turn_watch_draw() {
        let mut g = crate::game::multi_player_game(3);
        let nexus = g.add_card_to_hand(0, crate::catalog::nexus_of_fate());
        let act = crate::game::GameAction::CastSpell {
            card_id: nexus,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!extends_optional_loop(&g, &act), "a fresh watch");
        g.no_progress_watch = (1, GameState::NO_PROGRESS_DRAW_REPEATS - 2, 0);
        assert!(extends_optional_loop(&g, &act), "two samples from the draw");
    }

    /// CR 305.2 / 603.2 — an activation that puts lands onto the battlefield
    /// prices their landfall: Nissa, Who Shakes the World's -8 under 299 Scute
    /// Swarms stacked 4,042 triggers (4 seats 32101 game 85). Her +1 puts no
    /// land, and the -8 over a bare board mints nothing.
    #[test]
    fn cr_305_2_an_activation_that_puts_lands_prices_their_landfall() {
        let mut g = crate::game::multi_player_game(4);
        let nissa = g.add_card_to_battlefield(0, crate::catalog::nissa_who_shakes_the_world());
        if let Some(c) = g.battlefield_find_mut(nissa) {
            c.add_counters(crate::card::CounterType::Loyalty, 8);
        }
        for _ in 0..6 {
            g.add_card_to_battlefield(0, crate::catalog::forest());
            g.add_card_to_library(0, crate::catalog::forest());
        }
        let act = |ability_index| crate::game::GameAction::ActivateLoyaltyAbility {
            card_id: nissa,
            ability_index,
            target: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &act(1)), "no landfall mints");
        for _ in 0..299 {
            g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
        }
        assert!(token_blowup(&g, 0, &act(1)), "ten Forests under 299 Swarms");
        assert!(!token_blowup(&g, 0, &act(0)), "the +1 puts no land");
    }

    /// A sacrifice that mints nothing is never held, even on a board already
    /// past the gate (the bare sum refused every fetchland crack there).
    #[test]
    fn a_mintless_sacrifice_cost_passes_a_full_board() {
        let mut g = crate::game::multi_player_game(4);
        for _ in 0..crate::recommend::BOARD_GATE {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        let wilds = g.add_card_to_battlefield(0, crate::catalog::evolving_wilds());
        let act = crate::game::GameAction::ActivateAbility {
            card_id: wilds,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(!token_blowup(&g, 0, &act));
    }

    /// CR 614.13 — Orvar's "copy one of those" reads the cast's targets too:
    /// Quasiduplicate on Mondrak beside two Mondraks and three Orvars made 11
    /// Mondraks, 735 Knights (4 seats 32241 game 2607). One Orvar beside one
    /// Mondrak is two copies; three Orvars beside two compound past the ceiling.
    #[test]
    fn a_spell_at_a_doubler_under_cast_target_copiers_is_priced() {
        let mut g = crate::game::multi_player_game(4);
        let mondrak = g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        g.add_card_to_battlefield(0, crate::catalog::orvar_the_all_form());
        let quasi = g.add_card_to_hand(0, crate::catalog::quasiduplicate());
        let act = crate::game::GameAction::CastSpell {
            card_id: quasi,
            target: Some(crate::game::Target::Permanent(mondrak)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &act), "1 + 2 doublings");
        g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        g.add_card_to_battlefield(0, crate::catalog::orvar_the_all_form());
        g.add_card_to_battlefield(0, crate::catalog::orvar_the_all_form());
        assert!(token_blowup(&g, 0, &act));
    }

    /// CR 601.2 / 614.13 — a free-cast pick off a reveal is priced as the
    /// cast: Cosmic Cube cast Koma, Cosmos Serpent beside 19 Adrix and Nev
    /// copies, 2^19 Coils at the next upkeep (6 seats 32271 game 1870). The
    /// pick declines under ten doublers and is taken under one.
    #[test]
    fn a_free_cast_pick_of_an_upkeep_minter_under_doublers_is_priced() {
        use crate::decision::{Decision, DecisionAnswer as A, PickValue};
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let cube = g.add_card_to_battlefield(0, crate::catalog::cosmic_cube());
        let koma = g.add_card_to_library(0, crate::catalog::koma_cosmos_serpent());
        g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        let pick = |prompt: &str| {
            Box::new(crate::game::types::PendingDecision {
                decision: Decision::ChooseCards {
                    source: cube,
                    prompt: prompt.into(),
                    candidates: vec![(koma, String::new())],
                    min: 0,
                    max: 1,
                    eligible: None,
                    value: PickValue::Gain,
                },
                resume: crate::game::types::ResumeContext::Mulligan { player: 0, mulligans_taken: 0, next_player: None },
            })
        };
        let take = crate::game::GameAction::SubmitDecision(A::Cards(vec![koma]));
        g.pending_decision = Some(pick("Cast a revealed spell without paying its mana cost?"));
        assert!(!token_blowup(&g, 0, &take), "one doubler: two Coils an upkeep");
        for _ in 0..9 {
            let id = g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
            g.battlefield_find_mut(id).unwrap().is_token = true;
        }
        assert!(token_blowup(&g, 0, &take));
        assert_eq!(accepted_optional_pick(&g, &take).map(|p| p.1), Some(A::Cards(vec![])), "declined, not passed");
        g.pending_decision = Some(pick("Put a card into your hand?"));
        assert!(!token_blowup(&g, 0, &take), "not a cast");
    }

    /// CR 601.2b / 614.13 — a cast with a cost rider (convoke, kicker) is
    /// priced like the plain cast: a convoked Saga and doubler over 270 Foods
    /// were never priced (3 seats 32273 game 1452, board cap).
    #[test]
    fn a_convoked_or_kicked_cast_is_priced_like_a_plain_cast() {
        use crate::game::GameAction as A;
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let koma = g.add_card_to_hand(0, crate::catalog::koma_cosmos_serpent());
        g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        let casts = [
            A::CastSpell { card_id: koma, target: None, additional_targets: vec![], mode: None, x_value: None },
            A::CastSpellConvoke {
                card_id: koma,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
                convoke_creatures: vec![],
            },
            A::CastSpellKicked { card_id: koma, target: None, additional_targets: vec![], mode: None, x_value: None },
        ];
        assert!(casts.iter().all(|a| !token_blowup(&g, 0, a)), "one doubler");
        for _ in 0..9 {
            let id = g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
            g.battlefield_find_mut(id).unwrap().is_token = true;
        }
        assert!(casts.iter().all(|a| token_blowup(&g, 0, a)));
    }

    /// CR 714.2 / 714.3b — a Saga's chapters are priced at its cast: Of Herbs
    /// and Stewed Rabbit's III makes a Halfling per Food (3 seats 32273 game
    /// 1452: 270 Foods under three doublers). Ten Foods are a small board.
    #[test]
    fn a_saga_s_chapter_mint_is_priced_at_its_cast() {
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        let saga = g.add_card_to_hand(0, crate::catalog::of_herbs_and_stewed_rabbit());
        let cast = crate::game::GameAction::CastSpell {
            card_id: saga,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        for _ in 0..10 {
            g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
        }
        assert!(!token_blowup(&g, 0, &cast), "40 Halflings fit");
        for _ in 0..240 {
            g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
        }
        assert!(token_blowup(&g, 0, &cast));
    }

    /// CR 707.10f — a Saga's cast copies each run the chapters: City of Death
    /// under 40 The Sixth Doctor tokens and two Adrix and Nev is 41 Sagas of
    /// 24 tokens each (6 seats 32330 game 2435: 64 Doctors). One Doctor is two.
    #[test]
    fn a_saga_s_cast_copies_each_mint_its_chapters() {
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        }
        g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
        let city = g.add_card_to_hand(0, crate::catalog::city_of_death());
        let cast = crate::game::GameAction::CastSpell {
            card_id: city,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &cast), "two Sagas fit");
        for _ in 0..39 {
            let id = g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
            g.battlefield_find_mut(id).unwrap().is_token = true;
        }
        assert!(token_blowup(&g, 0, &cast));
    }

    /// CR 701.36 / 614.13 — a copy of Ojer Taq beside two Nesting Dovehawks
    /// leaves only Ojer Taq tokens for the combat populates: each copies a
    /// tripler (4 seats 32330 game 1897: 965 Ojer Taqs). A Spirit token gives
    /// the populates a harmless pick.
    #[test]
    fn a_doubler_copy_beside_a_recurring_populate_is_a_runaway() {
        let mut g = crate::game::multi_player_game(4);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let taq = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::nesting_dovehawk());
        }
        let quasi = g.add_card_to_hand(0, crate::catalog::quasiduplicate());
        let cast = crate::game::GameAction::CastSpell {
            card_id: quasi,
            target: Some(crate::game::Target::Permanent(taq)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &cast), "the populates can take only an Ojer Taq");
        g.add_token_to_battlefield(0, &crabomination_base::tokens::spirit_token());
        assert!(!token_blowup(&g, 0, &cast), "the populates take the Spirit");
    }

    /// CR 707.10f — a permanent spell's cast-trigger copies enter as tokens:
    /// Thought Vessel under The Sixth Doctor and 286 Twinning Staffs is 287
    /// permanents (5 seats 32316 game 649). With one Staff it is three.
    #[test]
    fn a_permanent_spell_s_cast_copies_count_as_entering_tokens() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
        g.add_card_to_battlefield(0, crate::catalog::twinning_staff());
        let vessel = g.add_card_to_hand(0, crate::catalog::thought_vessel());
        let cast = crate::game::GameAction::CastSpell {
            card_id: vessel,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &cast), "three Vessels fit");
        for _ in 0..crate::recommend::BOARD_GATE {
            let id = g.add_card_to_battlefield(0, crate::catalog::twinning_staff());
            g.battlefield_find_mut(id).unwrap().is_token = true;
        }
        assert!(token_blowup(&g, 0, &cast));
    }

    /// CR 614.13 / 714.3b — Three Blind Mice enters on two lore counters under
    /// Doubling Season, so II fires beside I; with only Doubling Season tokens
    /// to copy, each copy is a doubler for the next (3 seats 32316 game 1343:
    /// 16, then the board cap). A Food token is a harmless target instead.
    #[test]
    fn a_saga_copying_only_doubler_tokens_is_priced_as_compounding() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        for _ in 0..2 {
            let id = g.add_card_to_battlefield(0, crate::catalog::doubling_season());
            g.battlefield_find_mut(id).unwrap().is_token = true;
        }
        let mice = g.add_card_to_hand(0, crate::catalog::three_blind_mice());
        let cast = crate::game::GameAction::CastSpell {
            card_id: mice,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &cast), "II can take only a Doubling Season token");
        g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
        assert!(!token_blowup(&g, 0, &cast), "II can take the Food");
    }

    /// CR 714.2 / 614.13 — City of Death's copy chapters fire on later turns,
    /// and a Treasure is spent by then: cast beside an Adrix and Nev token
    /// (The Sixth Doctor's copy), IV could copy only Adrix tokens (6 seats
    /// 32325 game 870). A lasting token (a Spirit) shields it.
    #[test]
    fn a_saga_whose_only_later_shield_is_a_treasure_compounds() {
        let mut g = crate::game::multi_player_game(6);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        let copy = g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        g.battlefield_find_mut(copy).unwrap().is_token = true;
        g.add_token_to_battlefield(0, &crabomination_base::tokens::treasure_token());
        let city = g.add_card_to_hand(0, crate::catalog::city_of_death());
        let cast = crate::game::GameAction::CastSpell {
            card_id: city,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &cast), "the Treasure is gone by II");
        g.add_token_to_battlefield(0, &crabomination_base::tokens::spirit_token());
        assert!(!token_blowup(&g, 0, &cast), "II..VI can take the Spirit");
    }

    /// CR 614.13 — an Aura that copies its host each upkeep cast on a token
    /// doubler is Helm of the Host's spiral (Followed Footsteps beside Mondrak,
    /// Glory Dominus, 4 seats 32241 game 2607). On a Bear it is free.
    #[test]
    fn an_aura_that_copies_its_host_is_held_off_a_doubler() {
        let mut g = crate::game::multi_player_game(4);
        let mondrak = g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let steps = g.add_card_to_hand(0, crate::catalog::followed_footsteps());
        let act = |t: crate::card::CardId| crate::game::GameAction::CastSpell {
            card_id: steps,
            target: Some(crate::game::Target::Permanent(t)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &act(bear)));
        assert!(token_blowup(&g, 0, &act(mondrak)));
    }

    /// CR 707.2 / 603.2d — a blinked doubler re-enters uncast, and each
    /// Preston, the Vanisher fire copies it under the doublings the earlier
    /// fires made: Semester's End on Exalted Sunborn under Preston + Delney
    /// made 11 Sunborns, then 901 Overseers (6 seats 32101 game 815). Preston
    /// alone makes 3; a blink of a non-doubler is free.
    #[test]
    fn cr_707_2_a_blinked_doubler_under_an_entering_copier_is_priced() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let end = g.add_card_to_hand(0, crate::catalog::semesters_end());
        let act = |t: crate::card::CardId| crate::game::GameAction::CastSpell {
            card_id: end,
            target: Some(crate::game::Target::Permanent(bear)),
            additional_targets: vec![crate::game::Target::Permanent(t)],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &act(sunborn)), "one Preston fire: three Sunborns");
        g.add_card_to_battlefield(0, crate::catalog::delney_streetwise_lookout());
        assert!(token_blowup(&g, 0, &act(sunborn)), "two fires: eleven Sunborns");
        assert!(!token_blowup(&g, 0, &act(bear)), "a blinked Bear copies no doubler");
    }

    /// CR 707.2 / 603.7 — an opponent's flicker returns a doubler to its
    /// owner, under the owner's entering copiers: The Eternal Wanderer's +1 on
    /// an Exalted Sunborn beside Preston + Delney is the owner's runaway too
    /// (4 seats 32355 game 1363: 987 Sunborns at the return).
    #[test]
    fn cr_707_2_an_opponent_s_flicker_of_a_doubler_is_priced_for_its_owner() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(1, crate::catalog::preston_the_vanisher());
        g.add_card_to_battlefield(1, crate::catalog::delney_streetwise_lookout());
        let sunborn = g.add_card_to_battlefield(1, crate::catalog::exalted_sunborn());
        let bear = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        let wanderer = g.add_card_to_battlefield(0, crate::catalog::the_eternal_wanderer());
        let act = |t: crate::card::CardId| crate::game::GameAction::ActivateLoyaltyAbility {
            card_id: wanderer,
            ability_index: 0,
            target: Some(crate::game::Target::Permanent(t)),
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &act(sunborn)));
        assert!(!token_blowup(&g, 0, &act(bear)));
    }

    /// CR 614.13 / 702.172 — a "choose two" cast is priced on its chosen
    /// modes: Kozilek's Command's Spawn mode at X = 1,121 under Parallel Lives
    /// carried a 3-seat board to 1,020 (32080 game 1392); its scry mode at the
    /// same X mints nothing.
    #[test]
    fn cr_614_13_a_spree_cast_is_priced_on_its_chosen_modes() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        let cmd = g.add_card_to_hand(0, crate::catalog::kozileks_command());
        let act = |modes: Vec<u8>| crate::game::GameAction::CastSpellSpree {
            card_id: cmd,
            spree_modes: modes,
            target: Some(crate::game::Target::Player(0)),
            additional_targets: vec![crate::game::Target::Player(0)],
            x_value: Some(1121),
        };
        assert!(token_blowup(&g, 0, &act(vec![0, 1])), "1,121 Spawns, doubled");
        assert!(!token_blowup(&g, 0, &act(vec![1, 3])), "scry and graveyard exile mint nothing");
    }

    /// CR 614.13 — Romana II copying a token Mondrak, Glory Dominus under
    /// nine Mondraks is a 512-token batch of doublers: the pod plays a pass.
    /// One Mondrak copies freely (seed 990872, game 5 ran to 901 Mondraks).
    #[test]
    fn cr_614_13_a_doubler_copy_past_the_ceiling_is_passed() {
        let mut g = crate::game::multi_player_game(4);
        let romana = g.add_card_to_battlefield(0, crate::catalog::romana_ii());
        g.clear_sickness(romana);
        let first = g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let act = crate::game::GameAction::ActivateAbility {
            card_id: romana,
            ability_index: 0,
            target: Some(crate::game::Target::Permanent(first)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(!token_blowup(&g, 0, &act), "one doubler: two copies");
        for _ in 0..8 {
            g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        }
        assert!(token_blowup(&g, 0, &act), "nine doublers: 512 more");
    }

    /// CR 707.2 — a token copy carries the copied permanent's upkeep mint:
    /// Romana II copying a Koma under six Mondraks is 64 Komas, 4,096 Coils
    /// at the next upkeep (FUZZ=100 32022 7 seats game 818). Under one
    /// Mondrak it is two Komas and four Coils.
    #[test]
    fn cr_707_2_a_token_copy_prices_the_copied_upkeep_mint() {
        let mut g = crate::game::multi_player_game(4);
        let romana = g.add_card_to_battlefield(0, crate::catalog::romana_ii());
        g.clear_sickness(romana);
        let koma = g.add_card_to_battlefield(0, crate::catalog::koma_cosmos_serpent());
        g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let act = crate::game::GameAction::ActivateAbility {
            card_id: romana,
            ability_index: 0,
            target: Some(crate::game::Target::Permanent(koma)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(!token_blowup(&g, 0, &act), "one Mondrak: two Komas");
        for _ in 0..5 {
            g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        }
        assert!(token_blowup(&g, 0, &act), "six Mondraks: 64 Komas, 4,096 Coils");
    }

    /// CR 701.36 / 614.13 — a cast prices the seat's "whenever you cast"
    /// populate, and a populate whose every creature token is a runaway copies
    /// one anyway: Parallel Lives cast under Song of the Worldsoul with only
    /// Ojer Taq tokens out ran a 6-seat pod to 990 Ojers (`--a dflt` 32062
    /// game 581). With a Bear token to copy instead, the cast is fine.
    #[test]
    fn cr_701_36_a_cast_prices_a_forced_runaway_populate() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::song_of_the_worldsoul());
        for _ in 0..2 {
            let o = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
            g.battlefield_find_mut(o).unwrap().is_token = true;
        }
        let pl = g.add_card_to_hand(0, crate::catalog::parallel_lives());
        let act = crate::game::GameAction::CastSpell { card_id: pl, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(token_blowup(&g, 0, &act), "only Ojer Taq tokens: the populate is forced");
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().is_token = true;
        assert!(!token_blowup(&g, 0, &act), "a Bear token to copy: nine Bears");
    }

    /// CR 614.13 / 616.1 — a tripler counts too, and a spell is gated like an
    /// activation: Quantum Misalignment copying Ojer Taq under Anointed
    /// Procession is six more triplers (seed 2811128 board-capped at 1,458
    /// Lorans two turns later); with no doubler beside it, the copy is three.
    #[test]
    fn cr_614_13_a_tripler_copy_spell_past_the_ceiling_is_passed() {
        let mut g = crate::game::multi_player_game(4);
        let ojer = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        let qm = g.add_card_to_hand(0, crate::catalog::quantum_misalignment());
        let act = crate::game::GameAction::CastSpell {
            card_id: qm,
            target: Some(crate::game::Target::Permanent(ojer)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &act), "one tripler: 2 + 3 x 2 = 8 doublings");
        g.add_card_to_battlefield(0, crate::catalog::anointed_procession());
        assert!(token_blowup(&g, 0, &act), "tripler + doubler: 3 + 6 x 2 = 15 doublings");
    }

    /// CR 702.144a / 614.13 — a demonstrated copy resolves first, so the spell
    /// copies again under the doublers that copy made: Replication Technique on
    /// a lone Mondrak goes 1 → 3 → 11 doublings (8 seats, seed 30030 game 819
    /// reached eleven Mondraks). A Bear under the same Mondrak is two Bears.
    #[test]
    fn cr_702_144a_a_demonstrated_doubler_copy_counts_its_second_copy() {
        let mut g = crate::game::multi_player_game(4);
        let mondrak = g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let rt = g.add_card_to_hand(0, crate::catalog::replication_technique());
        let act = |target| crate::game::GameAction::CastSpell {
            card_id: rt,
            target: Some(crate::game::Target::Permanent(target)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &act(bear)), "Bears are no doublers");
        assert!(token_blowup(&g, 0, &act(mondrak)), "1 + 2 doublings, then 8 more Mondraks");
        let rally = g.add_card_to_hand(0, crate::catalog::rally_the_galadhrim());
        g.add_card_to_battlefield(0, crate::catalog::grizzly_bears()); // two creatures to tap
        let conspired = crate::game::GameAction::CastSpell {
            card_id: rally,
            target: Some(crate::game::Target::Permanent(mondrak)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &conspired), "CR 702.78a — a conspired copy compounds the same way");
    }

    /// A loyalty ability is gated like an activation: Elspeth, Storm Slayer's
    /// +1 Soldier under eight Mondraks (her own replacement makes nine) is 512
    /// tokens, past the board gate on a board of 400 (seed 31157 / 2 / 444).
    #[test]
    fn a_loyalty_token_maker_past_the_board_gate_is_passed() {
        let mut g = crate::game::multi_player_game(2);
        let elspeth = g.add_card_to_battlefield(0, crate::catalog::elspeth_storm_slayer());
        let plus = crate::game::GameAction::ActivateLoyaltyAbility {
            card_id: elspeth,
            ability_index: 0,
            target: None,
            x_value: None,
        };
        for _ in 0..8 {
            g.add_card_to_battlefield(0, crate::catalog::mondrak_glory_dominus());
        }
        assert!(!token_blowup(&g, 0, &plus), "512 Soldiers on a small board");
        for _ in 0..400 {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(token_blowup(&g, 0, &plus), "412 + 512 is past the gate");
    }

    /// A cast's X and a permanent spell's own ETB mint reach the board gate:
    /// Farmer Cotton was priced at 0 tokens (its spell effect mints nothing, and
    /// X read as 0). Bug fix.
    #[test]
    fn a_permanent_spells_etb_mint_for_x_counts_toward_the_board_gate() {
        let mut g = crate::game::multi_player_game(2);
        let farmer = g.add_card_to_hand(0, crate::catalog::farmer_cotton());
        let cast = |x| crate::game::GameAction::CastSpell {
            card_id: farmer,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: Some(x),
        };
        for _ in 0..880 {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(!token_blowup(&g, 0, &cast(1)), "880 + 2 is under the gate");
        assert!(token_blowup(&g, 0, &cast(10)), "880 + 20 is past it");
    }

    /// A commander whose upkeep trigger mints is priced at its cast: Koma,
    /// Cosmos Serpent from the command zone under eleven token doublers made
    /// 2,048 Coils at the next upkeep, a board cap (31962 7 seats game 1486).
    /// Bug fix.
    #[test]
    fn a_commanders_upkeep_mint_counts_toward_the_board_gate() {
        let mut g = crate::game::multi_player_game(3);
        let koma = g.seat_commanders(0, vec![crate::catalog::koma_cosmos_serpent()])[0];
        let cast = crate::game::GameAction::CastFromCommandZone {
            card_id: koma,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: false,
            pitch_card: None,
        };
        for _ in 0..3 {
            g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        }
        assert!(!token_blowup(&g, 0, &cast), "eight Coils");
        for _ in 0..8 {
            g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        }
        assert!(token_blowup(&g, 0, &cast), "2,048 Coils");
    }

    /// CR 614.13 — a graveyard cast is gated like a hand cast: Quasiduplicate's
    /// jump-start on Bard, King of Dale with three Bards out is 3 + 8 = 11
    /// doublings (979 Sidar Kondos, `--a dflt` 31982 5 seats game 78); with
    /// one Bard out it is 1 + 2. Bug fix: the gate matched only hand and
    /// command-zone casts.
    #[test]
    fn cr_614_13_a_graveyard_copy_cast_at_a_runaway_doubler_is_passed() {
        let mut g = crate::game::multi_player_game(4);
        let bard = g.add_card_to_battlefield(0, crate::catalog::bard_king_of_dale());
        let quasi = g.add_card_to_graveyard(0, crate::catalog::quasiduplicate());
        let jump = crate::game::GameAction::CastFlashback {
            card_id: quasi,
            target: Some(crate::game::Target::Permanent(bard)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &jump), "one Bard: two copies");
        for _ in 0..2 {
            g.add_card_to_battlefield(0, crate::catalog::bard_king_of_dale());
        }
        assert!(token_blowup(&g, 0, &jump), "three Bards: eight more");
    }

    /// CR 614.13 — a self-sacrifice cost's "whenever you sacrifice" mints are
    /// priced: under Ragost every artifact is a Food, so cracking a Clue fed
    /// Nuka-Cola and Experimental Confectioner through Academy Manufactor,
    /// Anointed Procession and Peregrin Took (8 seats 31999 game 759, 1,000
    /// permanents). A small board still cracks it.
    #[test]
    fn cr_614_13_a_sacrifice_cost_s_mints_are_priced() {
        let mut g = crate::game::multi_player_game(4);
        for def in [
            crate::catalog::ragost_deft_gastronaut(),
            crate::catalog::nuka_cola_vending_machine(),
            crate::catalog::experimental_confectioner(),
            crate::catalog::academy_manufactor(),
            crate::catalog::anointed_procession(),
            crate::catalog::peregrin_took(),
        ] {
            g.add_card_to_battlefield(0, def);
        }
        let clue = g.add_token_to_battlefield(0, &crabomination_base::tokens::clue_token());
        let crack = crate::game::GameAction::ActivateAbility {
            card_id: clue,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(!token_blowup(&g, 0, &crack), "a small board cracks it");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 4 {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(token_blowup(&g, 0, &crack), "a crack mints past the gate");
    }

    /// CR 614.13 — a "sacrifice a Food" cost (Bosco) prices the Food's
    /// Nuka-Cola mints the same way (5 seats 32040 game 586: 996 permanents
    /// under Academy Manufactor, Doubling Season and Peregrin Took).
    #[test]
    fn cr_614_13_a_sacrifice_other_cost_s_mints_are_priced() {
        let mut g = crate::game::multi_player_game(4);
        for def in [
            crate::catalog::nuka_cola_vending_machine(),
            crate::catalog::academy_manufactor(),
            crate::catalog::doubling_season(),
            crate::catalog::peregrin_took(),
        ] {
            g.add_card_to_battlefield(0, def);
        }
        let bosco = g.add_card_to_battlefield(0, crate::catalog::bosco_just_a_bear());
        g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
        let grow = crate::game::GameAction::ActivateAbility {
            card_id: bosco,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(!token_blowup(&g, 0, &grow), "a small board grows Bosco");
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 4 {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(token_blowup(&g, 0, &grow), "a Food sacrifice mints past the gate");
    }

    /// CR 603.2d / 614.13 — a permanent spell's ETB mint is priced once per
    /// fire: Hare Apparent under Panharmonicon + Delney mints three batches a
    /// cast, and the one-fire price let 816 Rabbits pass (8 seats 32070 game 617).
    #[test]
    fn cr_603_2d_an_etb_mint_is_priced_per_doubled_fire() {
        let mut g = crate::game::multi_player_game(4);
        for _ in 0..10 {
            g.add_card_to_battlefield(0, crate::catalog::hare_apparent());
        }
        let hare = g.add_card_to_hand(0, crate::catalog::hare_apparent());
        let cast = crate::game::GameAction::CastSpell {
            card_id: hare,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 15 {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(!token_blowup(&g, 0, &cast), "ten Rabbits fit");
        g.add_card_to_battlefield(0, crate::catalog::panharmonicon());
        assert!(token_blowup(&g, 0, &cast), "Panharmonicon: twenty Rabbits");
        let mut g2 = g.clone();
        g2.add_card_to_battlefield(2, crate::catalog::elesh_norn_mother_of_machines());
        assert!(!token_blowup(&g2, 0, &cast), "an opponent's Elesh Norn: no Rabbits");
        assert_eq!(g.entering_etb_fires(0, g.players[0].hand.iter().find(|c| c.id == hare).unwrap()), 2);
        g.add_card_to_battlefield(0, crate::catalog::delney_streetwise_lookout());
        assert_eq!(g.entering_etb_fires(0, g.players[0].hand.iter().find(|c| c.id == hare).unwrap()), 3);
        // The free-cast gates' estimate (Thrumming Stone's ripple) prices it too.
        assert_eq!(g.spell_token_estimate(hare, 0), 30);
    }

    /// CR 405.5 / 603.2d — stacked permanent spells resolve top first, so each
    /// Hare Apparent counts the Hares above it: Thrumming Stone's ripple of ~25
    /// Hares was priced against the board alone (3 seats 32161 game 1550, 949 Rabbits).
    #[test]
    fn cr_405_5_stacked_hares_count_the_hares_resolving_first() {
        let mut g = crate::game::multi_player_game(3);
        let spell = |g: &mut crate::game::GameState, caster: usize| crate::game::StackItem::Spell {
            card: Box::new(crate::card::CardInstance::new(g.next_id(), crate::catalog::hare_apparent(), caster)),
            caster,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: 0,
            converged_value: 0,
            mana_spent: 0,
            uncounterable: false,
        };
        for _ in 0..5 {
            let s = spell(&mut g, 0);
            g.stack.push(s);
        }
        // An opponent's Hare on top counts for neither seat's other Hares.
        let s = spell(&mut g, 1);
        g.stack.push(s);
        assert_eq!(g.pending_stack_tokens(), 1 + 2 + 3 + 4);
        g.add_card_to_battlefield(0, crate::catalog::hare_apparent());
        assert_eq!(g.pending_stack_tokens(), 5 + 1 + 2 + 3 + 4);
    }

    /// CR 603.2 / 614.13 — a creature card returned to the battlefield is
    /// priced under its controller's entering-copy triggers: Emeria's upkeep
    /// return of Priest of Ancient Lore under Preston, the Vanisher and eleven
    /// Exalted Sunborns minted 977 (6 seats 32155 game 2521).
    #[test]
    fn cr_614_13_a_returned_creature_is_priced_under_entering_copiers() {
        use crate::effect::{Effect, PlayerRef, ZoneDest};
        let mut g = crate::game::multi_player_game(3);
        let priest = g.add_card_to_graveyard(0, crate::catalog::priest_of_ancient_lore());
        let body = Effect::Move {
            what: crate::effect::shortcut::target_filtered(crate::card::SelectionRequirement::Creature),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        };
        let ctx = crate::game::effects::EffectContext::for_spell(0, Some(crate::game::types::Target::Permanent(priest)), 0, 0);
        assert_eq!(g.effect_token_estimate(&body, &ctx), 0, "no copier: no tokens");
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        assert_eq!(g.effect_token_estimate(&body, &ctx), 1, "Preston copies it");
        for _ in 0..3 {
            g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        }
        assert_eq!(g.effect_token_estimate(&body, &ctx), 8, "three Sunborns double it thrice");
    }

    /// CR 603.3b — a counter-doubling attack trigger may resolve before a
    /// power-counted attack mint: Jacked Rabbit under Byrke, Long Ear of the
    /// Law and Doubling Season made 980 Rabbits in one swing (6 seats 32191
    /// game 2728).
    #[test]
    fn cr_603_3b_an_attack_mint_reads_the_counters_doubled_first() {
        let mut g = crate::game::multi_player_game(3);
        let rabbit = g.add_card_to_battlefield(0, crate::catalog::jacked_rabbit());
        g.battlefield_find_mut(rabbit).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 4);
        g.add_card_to_battlefield(0, crate::catalog::doubling_season());
        assert_eq!(g.attack_token_estimate(rabbit).0, 10, "power 5, doubled");
        g.add_card_to_battlefield(0, crate::catalog::byrke_long_ear_of_the_law());
        assert_eq!(g.attack_token_estimate(rabbit).0, 26, "4 + 8 counters: power 13, doubled");
        // Sovereign Okinec Ahau's attack adds the power over base again (8
        // seats 32301 game 2504: 890 Rabbits in one swing).
        g.add_card_to_battlefield(0, crate::catalog::sovereign_okinec_ahau());
        assert_eq!(g.attack_token_estimate(rabbit).0, 74, "4 + 8 + 24 counters: power 37, doubled");
    }

    /// CR 603.7 / 707.2 — Preston, the Vanisher cast while a flickered Exalted
    /// Sunborn waits for its end-step return copies the doubler as it comes
    /// back: 11 Sunborns, then 846 Skyclave Apparitions (8 seats 32301 game 2626).
    #[test]
    fn cr_707_2_an_entering_copier_waits_out_a_flickered_doubler() {
        use crate::game::effects::EffectContext;
        let mut g = crate::game::multi_player_game(3);
        let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        let preston = g.add_card_to_hand(0, crate::catalog::preston_the_vanisher());
        let cast = crate::game::GameAction::CastSpell {
            card_id: preston,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &cast), "the Sunborn is out: nothing comes back");
        let flicker = crate::effect::Effect::ExileReturnToOwnerNextEndStep {
            what: crate::effect::Selector::ExactObjects(vec![sunborn]),
            tapped: false,
        };
        g.resolve_effect(&flicker, &EffectContext::for_ability(sunborn, 0, None)).expect("flicker");
        assert!(g.exile.iter().any(|c| c.id == sunborn), "fixture: exiled until the end step");
        assert!(token_blowup(&g, 0, &cast), "Preston would copy the returning Sunborn");
    }

    /// CR 603.2 — Nesting Dovehawk's beginning-of-combat populate under eight
    /// Exalted Sunborns makes 256 tokens a turn: the cast is held (8 seats
    /// 32304 game 63, nine Sunborns, 512 a turn into the board cap).
    #[test]
    fn cr_603_2_a_per_turn_step_mint_past_a_quarter_gate_is_held() {
        let mut g = crate::game::multi_player_game(4);
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().is_token = true;
        g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        let dovehawk = g.add_card_to_hand(0, crate::catalog::nesting_dovehawk());
        let cast = crate::game::GameAction::CastSpell {
            card_id: dovehawk,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!token_blowup(&g, 0, &cast), "one Sunborn: two tokens a turn");
        for _ in 0..7 {
            g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        }
        assert!(token_blowup(&g, 0, &cast), "eight Sunborns: 256 tokens a turn");
    }

    /// CR 603.2 — a self-mill ETB fires "whenever you mill creature cards"
    /// mints, its own included: Sidisi, Brood Tyrant cast under ten Parallel
    /// Lives minted 942 Zombies (8 seats 32113 game 1217).
    #[test]
    fn cr_603_2_a_self_mill_etb_is_priced_with_its_mill_mints() {
        let mut g = crate::game::multi_player_game(4);
        let sidisi = g.add_card_to_hand(0, crate::catalog::sidisi_brood_tyrant());
        assert_eq!(g.spell_token_estimate(sidisi, 0), 1, "its own Zombie for the mill");
        for _ in 0..10 {
            g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        }
        let cast = crate::game::GameAction::CastSpell {
            card_id: sidisi,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &cast), "ten Parallel Lives: 1,024 Zombies");
    }

    /// CR 614.13 — "for each token you control, create a copy of it" lands
    /// its copies together, so the copied doublers' doublings sum: Second
    /// Harvest took a seat to ten Parallel Lives (8 seats 32113 game 1217).
    #[test]
    fn cr_614_13_a_mass_token_copy_sums_the_doublers_it_copies() {
        let mut g = crate::game::multi_player_game(4);
        for _ in 0..2 {
            let pl = g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
            g.battlefield_find_mut(pl).unwrap().is_token = true;
        }
        let harvest = g.add_card_to_hand(0, crate::catalog::second_harvest());
        let cast = crate::game::GameAction::CastSpell {
            card_id: harvest,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        // Two doublings, four copies of each Parallel Lives: six after one
        // alone, ten after both.
        assert!(token_blowup(&g, 0, &cast), "two Parallel Lives tokens copied together");
    }

    /// CR 707.10f — a multiplier's cast copies resolve as tokens an end-step
    /// copier copies again: The Sixth Doctor + Twinning Staff copied Adrix and
    /// Nev twice, and Octomancer took a token Adrix, 3 -> 11 doublings
    /// (`--a dflt` 5 seats 32134 game 187).
    #[test]
    fn cr_707_10f_a_doublers_cast_copies_under_an_end_step_copier_are_a_runaway() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
        let adrix = g.add_card_to_hand(0, crate::catalog::adrix_and_nev_twincasters());
        let cast = crate::game::GameAction::CastSpell {
            card_id: adrix,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        let card = |g: &GameState| g.players[0].hand.iter().find(|c| c.id == adrix).unwrap().clone();
        assert_eq!(g.cast_copy_estimate(0, &card(&g)), 1);
        g.add_card_to_battlefield(0, crate::catalog::twinning_staff());
        assert_eq!(g.cast_copy_estimate(0, &card(&g)), 2, "Twinning Staff: one more");
        assert!(!token_blowup(&g, 0, &cast), "three Adrixes fit");
        g.add_card_to_battlefield(0, crate::catalog::octomancer());
        assert!(token_blowup(&g, 0, &cast), "Octomancer copies a token Adrix: 3 + 8");
    }

    /// CR 714.2 / 707.10f — City of Death's copy chapters still to come take
    /// the token Adrix and Nev The Sixth Doctor's copy makes, one doubling
    /// pass each: 80 -> 1,025 (8 seats 32254 game 522). A spent Saga is fine.
    #[test]
    fn cr_714_2_a_doublers_cast_copy_under_a_token_copying_saga_is_a_runaway() {
        let blowup_at = |lore: u32| {
            let mut g = crate::game::multi_player_game(4);
            g.add_card_to_battlefield(0, crate::catalog::the_sixth_doctor());
            let city = g.add_card_to_battlefield(0, crate::catalog::city_of_death());
            g.battlefield_find_mut(city).unwrap().add_counters(crate::card::CounterType::Lore, lore);
            let adrix = g.add_card_to_hand(0, crate::catalog::adrix_and_nev_twincasters());
            let cast = crate::game::GameAction::CastSpell { card_id: adrix, target: None, additional_targets: vec![], mode: None, x_value: None };
            token_blowup(&g, 0, &cast)
        };
        assert!(blowup_at(3), "IV, V and VI copy a token Adrix");
        assert!(!blowup_at(6), "no chapter left");
    }

    /// CR 707.10 — a cast is priced with the copies its cast triggers make:
    /// Thousand-Year Storm's copies of Rise from the Tides were priced at none,
    /// to 981 Zombies (7 seats 32064 game 1977).
    #[test]
    fn cr_707_10_a_cast_is_priced_with_its_storm_copies() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::thousand_year_storm());
        for _ in 0..10 {
            g.add_card_to_graveyard(0, crate::catalog::lightning_bolt());
        }
        let rise = g.add_card_to_hand(0, crate::catalog::rise_from_the_tides());
        g.players[0].instants_or_sorceries_cast_this_turn = 4;
        let card = g.players[0].hand.iter().find(|c| c.id == rise).unwrap();
        assert_eq!(g.cast_copy_estimate(0, card), 4, "four before it: four copies");
        assert_eq!(g.spell_token_estimate(rise, 0), 50);
        let cast = crate::game::GameAction::CastSpell {
            card_id: rise,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        while g.battlefield.len() < crate::recommend::BOARD_GATE - 30 {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(token_blowup(&g, 0, &cast), "fifty Zombies past the gate");
        let bear = crate::card::CardInstance::new(crate::card::CardId(99_999), crate::catalog::grizzly_bears(), 0);
        assert_eq!(g.cast_copy_estimate(0, &bear), 0, "a creature spell isn't copied");
    }

    /// CR 707.10 — a cast is priced with the "when you next cast an instant
    /// or sorcery spell this turn, copy it" watchers waiting for it: copied
    /// Galvanic Iterations left 24 copies of Rise from the Tides waiting, to 911
    /// Zombies (7 seats 32175 game 18). A creature spell wakes none of them.
    #[test]
    fn cr_707_10_a_cast_is_priced_with_its_pending_next_spell_copies() {
        use crate::game::types::{DelayedKind, DelayedTrigger};
        let mut g = crate::game::multi_player_game(4);
        let rise = g.add_card_to_hand(0, crate::catalog::rise_from_the_tides());
        for _ in 0..3 {
            g.delayed_triggers.push(DelayedTrigger {
                controller: 0,
                source: crate::card::CardId(77_777),
                kind: DelayedKind::YourNextInstantSorceryCastThisTurn,
                effect: crate::effect::Effect::CopySpellMayChooseTargets {
                    what: crate::effect::Selector::TriggerSource,
                    count: crate::effect::Value::Const(1),
                },
                target: None,
                bound_token: None,
                bound_subject: None,
                fires_once: true,
                expires_after_turn: None,
            });
        }
        let card = g.players[0].hand.iter().find(|c| c.id == rise).unwrap();
        assert_eq!(g.cast_copy_estimate(0, card), 3);
        assert_eq!(g.cast_copy_estimate(1, card), 0, "another seat's watchers");
        let bear = crate::card::CardInstance::new(crate::card::CardId(99_999), crate::catalog::grizzly_bears(), 0);
        assert_eq!(g.cast_copy_estimate(0, &bear), 0, "a creature spell wakes none");
    }

    /// Bug fix (6 seats 32074 game 1686): "each player keeps one, sacrifices
    /// the rest" keeps the death minter whose death would carry the board past
    /// the gate — The Eternal Wanderer's -4 kept a Greatwurm and let a Goldvein
    /// Hydra with 246 counters die under Doubling Season: 986 Treasures.
    #[test]
    fn a_board_bound_death_mint_is_the_kept_permanent() {
        let mut g = crate::game::multi_player_game(4);
        let hydra = g.add_card_to_battlefield(1, crate::catalog::goldvein_hydra());
        let bear = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.battlefield.find_by_id_mut(hydra).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 10);
        assert_eq!(g.sacrifice_token_estimate(1, hydra), 10);
        assert_eq!(g.board_bound_keep(1, &[hydra, bear]), None, "ten Treasures fit");
        g.battlefield.find_by_id_mut(hydra).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 990);
        assert_eq!(g.board_bound_keep(1, &[hydra, bear]), Some(hydra));
    }

    /// CR 616.1 / 614.13 — the sacrifice estimate is what one Nuka-Cola
    /// trigger mints: Peregrin Took's extra Food is made one of each by
    /// Academy Manufactor and doubled like the Treasure (12, priced as 8 — a
    /// Campsite Cuisine run of 60 Foods took 5 seats 32040 game 586 to 996).
    #[test]
    fn cr_616_1_the_sacrifice_estimate_is_what_nuka_cola_mints() {
        let mut g = crate::game::multi_player_game(4);
        let mut nuka = None;
        for def in [
            crate::catalog::nuka_cola_vending_machine(),
            crate::catalog::academy_manufactor(),
            crate::catalog::doubling_season(),
            crate::catalog::peregrin_took(),
        ] {
            let id = g.add_card_to_battlefield(0, def);
            nuka.get_or_insert(id);
        }
        let food = g.add_token_to_battlefield(0, &crabomination_base::tokens::food_token());
        let estimate = g.sacrifice_token_estimate(0, food);
        let trigger = crate::catalog::nuka_cola_vending_machine()
            .triggered_abilities
            .into_iter()
            .find(|t| t.event.kind == crate::card::EventKind::PermanentSacrificed)
            .expect("Nuka-Cola's sacrifice trigger");
        let before = g.battlefield.len() as i64;
        let ctx = crate::game::effects::EffectContext::for_trigger(nuka.unwrap(), 0, None, 0);
        g.resolve_effect(&trigger.effect, &ctx).expect("resolves");
        assert_eq!(estimate, g.battlefield.len() as i64 - before);
    }

    /// CR 614.13 — under Vesuvan Duplimancy any spell aimed at a doubler past
    /// the ceiling is a copy of it, so it is passed; aimed at a Bear it isn't.
    #[test]
    fn cr_614_13_duplimancy_spell_at_a_runaway_doubler_is_passed() {
        let mut g = crate::game::multi_player_game(4);
        g.add_card_to_battlefield(0, crate::catalog::vesuvan_duplimancy());
        let ojer = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        g.add_card_to_battlefield(0, crate::catalog::parallel_lives());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let growth = g.add_card_to_hand(0, crate::catalog::giant_growth());
        let act = |target| crate::game::GameAction::CastSpell {
            card_id: growth,
            target: Some(crate::game::Target::Permanent(target)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(token_blowup(&g, 0, &act(ojer)), "2 + 2 doublings, then 4 copies x 2");
        assert!(!token_blowup(&g, 0, &act(bear)));
    }

    /// CR 605.1a — past the gate, an activation whose mana may come from
    /// sacrificed Foods under Nuka-Cola Vending Machine is passed (Quina's
    /// pump netted ~13 permanents an activation, 7 seats 32211 game 1324);
    /// below the gate it's taken.
    #[test]
    fn cr_605_1a_a_paid_activation_past_the_gate_under_a_sacrifice_mint_is_passed() {
        let mut g = crate::game::multi_player_game(4);
        let quina = g.add_card_to_battlefield(0, crate::catalog::quina_qu_gourmet());
        g.add_card_to_battlefield(0, crate::catalog::nuka_cola_vending_machine());
        let act = crate::game::GameAction::ActivateAbility {
            card_id: quina,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        assert!(!token_blowup(&g, 0, &act));
        while g.battlefield.len() < crate::recommend::BOARD_GATE {
            g.add_card_to_battlefield(1, crate::catalog::forest());
        }
        assert!(token_blowup(&g, 0, &act));
    }

    /// CR 614.13 — equipping Helm of the Host to a token multiplier is passed
    /// (its copy trigger is mandatory each combat); to a plain creature it isn't.
    #[test]
    fn cr_614_13_a_recurring_copier_is_not_equipped_to_a_multiplier() {
        let mut g = crate::game::multi_player_game(4);
        let helm = g.add_card_to_battlefield(0, crate::catalog::helm_of_the_host());
        let ojer = g.add_card_to_battlefield(0, crate::catalog::ojer_taq_deepest_foundation());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let equip = |target| crate::game::GameAction::Equip { equipment: helm, target };
        assert!(token_blowup(&g, 0, &equip(ojer)), "a tripler under Helm triples every combat");
        assert!(!token_blowup(&g, 0, &equip(bear)), "a Bear copy is one token");
    }

    /// The Commander guardrail the two-player golden traces are, at pod scale:
    /// a committed (winner, turns, actions) per fixed seed, so a change that
    /// moves pod play shows up as a diff. The values came from another
    /// process, so this is a cross-process determinism check too. A triple,
    /// not a per-action trace: it moves on exactly the changes a trace would.
    ///
    /// When a change legitimately moves one, re-bless it in the same commit,
    /// say why (bisected) in the message, and replace the `Latest:` line.
    #[test]
    fn cr_903_seeded_pod_outcomes_match_the_committed_table() {
        // (seed, winner, turns, actions)
        // Re-bless history: `git log -L` on `GOLDEN`. ⚠ Three games is a
        // re-bless gate, not a measurement — size a move with a
        // `bot_ladder --commander` aggregate.
        // Latest: 2026-12-28 — all three: what a pod bot weighs that it never did (cards it
        // may play from exile, plot, bites, whom an Aura is for, instants in combat, X
        // targets; two-hundred-sixtieth, not bisected between them).
        const GOLDEN: [(u64, Option<usize>, u32, usize); 3] = [
            (0xC0FFEE, Some(1), 73, 3918),
            (43, Some(0), 47, 2785),
            (4242, Some(0), 74, 3685),
        ];
        let decks = rofellos_pod(4);
        let t = build_pod_template(&decks);
        let pilots = vec![Pilot::default(); 4];
        let got: Vec<(u64, Option<usize>, u32, usize)> = GOLDEN
            .iter()
            .map(|&(seed, ..)| {
                let o = play_one_pod_game(&t, &pilots, 50_000, seed);
                (seed, o.winner, o.turns, o.actions)
            })
            .collect();
        assert_eq!(got.as_slice(), GOLDEN.as_slice(), "pod outcomes moved");
    }

    /// A four-seat pod plays to a finish without panicking — the whole point
    /// of the module.
    #[test]
    fn a_four_seat_pod_finishes() {
        let t = run_pod(&rofellos_pod(4), 2, 7, 20_000, Pilot::default());
        assert_eq!(t.games, 2);
        assert!(t.total_turns > 0);
    }

    /// CR 733.4 / 104.4b — a mandatory loop that makes progress (each life
    /// gain triggers another) repeats no board, so the exact loop watch can't
    /// call it. It once ran to the pass-streak cap (an action cap after
    /// `PASS_STREAK_CAP` passes rather than the 200-passes-per-play backstop,
    /// 1.6 M actions in an 8-seat pod); since the fifty-first, life gained past
    /// `RUNAWAY_LIFE` is loop growth, so it ends as a draw well inside that cap.
    #[test]
    fn a_progressing_mandatory_loop_stops_at_the_pass_streak_cap() {
        use crate::card::{CardDefinition, CardType, EventKind, EventScope, EventSpec, TriggeredAbility};
        use crate::effect::{Effect, Selector, Value};
        let mut t = build_pod_template(&rofellos_pod(4));
        let gain = || Effect::GainLife { who: Selector::You, amount: Value::ONE };
        t.add_card_to_battlefield(0, CardDefinition {
            name: "Endless Font",
            card_types: vec![CardType::Enchantment],
            triggered_abilities: vec![
                TriggeredAbility {
                    event: EventSpec::new(EventKind::StepBegins(crate::game::TurnStep::Upkeep), EventScope::YourControl),
                    effect: gain(),
                },
                TriggeredAbility { event: EventSpec::new(EventKind::LifeGained, EventScope::YourControl), effect: gain() },
            ],
            ..Default::default()
        });
        let o = play_pod_game(&t, &vec![Pilot::default(); 4], 4_000, 11, None, None);
        assert_eq!((o.stop, o.winner), (StopReason::GameOver, None), "a mandatory loop is a draw");
        assert!(o.turns <= 2, "the loop starts at the first upkeep, turn {}", o.turns);
        assert!(o.actions < PASS_STREAK_CAP + 5_000, "{} actions", o.actions);
    }
}
