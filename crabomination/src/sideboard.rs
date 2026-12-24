//! What a bot trades between two games of a match: cards of its deck that do
//! little against what it has seen of the other one, for cards of its
//! sideboard that do more.
//!
//! What counts is how much of the other deck a card takes care of: an answer to
//! artifacts is a wasted card against a deck without any, and the best one
//! against a deck full of them. A card that isn't an answer is as good against
//! any deck, and part of what its own sets out to do: the more copies of it the
//! deck has, the more so. Between cards that do as much, [`duel_score`] decides,
//! a model of bot games; on its own it would trade away the one card that a
//! deck is built around, which it doesn't know about.

use std::sync::Arc;

use crate::card::{CardDefinition, CardId, CardInstance, SelectionRequirement as R};
use crate::color_identity::color_identity;
use crate::cube::card_arc;
use crate::deck_odds::duel_score;
use crate::effect::{Effect, Selector, StaticEffect};
use crate::fxhash::{HashMap, HashSet};
use crate::game::GameState;
use crate::series::{Cards, Deck};

/// Cards of the other deck it takes to know what to do about it.
const ENOUGH_SEEN: usize = 4;
/// The most cards to trade: more would make another deck of it.
const MOST_TRADES: usize = 8;
/// What a card that isn't an answer is worth, in the share of the other deck
/// that an answer as good takes care of; and what it is worth more in its own
/// deck for each copy.
const USUAL: f32 = 0.35;
const OF_THE_PLAN: f32 = 0.08;
/// What a trade has to be good for, and what the model has to say in it.
const WORTH_A_TRADE: f32 = 0.12;
const SAY: f32 = 0.06;

/// The cards of `seat`'s deck that everyone has seen by now: those in the open,
/// wherever they are.
pub fn shown_by(state: &GameState, seat: usize) -> Cards {
    let piles = state.players.iter().flat_map(|p| p.graveyard.iter().chain(&p.command));
    let exile = state.exile.iter().filter(|c| !c.face_down);
    let cards = state.battlefield.iter().filter(|c| !c.face_down).chain(piles).chain(exile);
    cards.filter(|c| c.owner == seat && !c.is_token).map(|c| printed(&c.definition)).collect()
}

/// The card as it is in the deck, whatever it is a copy of or turned into.
fn printed(def: &Arc<CardDefinition>) -> Arc<CardDefinition> {
    crate::card_registry::factory_by_name(def.name).map_or_else(|| Arc::clone(def), card_arc)
}

/// `deck`, traded for the next game against a deck of which `seen` was.
pub fn trade(deck: &Deck, seen: &[Arc<CardDefinition>]) -> Deck {
    let mut deck = deck.clone();
    let game = GameState::new(vec![crate::player::Player::new(0, "You"), crate::player::Player::new(1, "They")]);
    let theirs: Vec<Theirs> = seen.iter().map(Theirs::new).collect();
    if theirs.iter().filter(|t| !t.land).count() < ENOUGH_SEEN {
        return deck;
    }
    // Nothing its lands don't cast.
    let colors = deck.main.iter().filter(|c| !c.is_land()).fold(crate::mana::ColorSet::empty(), |all, c| {
        all.union(color_identity(c))
    });
    let castable = |c: &CardDefinition| color_identity(c).is_subset_of(colors);
    let copies: HashMap<&'static str, f32> = deck.main.iter().fold(HashMap::default(), |mut all, c| {
        *all.entry(c.name).or_default() += 1.0;
        all
    });
    let worth = |c: &CardDefinition| share(&game, c, &theirs).unwrap_or(USUAL);
    let worth_here = |c: &CardDefinition| {
        let plan = || USUAL + OF_THE_PLAN * copies.get(c.name).unwrap_or(&0.0);
        share(&game, c, &theirs).unwrap_or_else(plan)
    };
    for _ in 0..MOST_TRADES {
        let score = |main: &Cards| duel_score(main.iter().map(|c| &**c));
        let now = score(&deck.main);
        let into = one_of_each(&deck.side, |c| castable(c).then(|| worth(c)));
        let out = one_of_each(&deck.main, |c| (!makes_mana(c)).then(|| worth_here(c)));
        let mut best: Option<(f32, usize, usize)> = None;
        for &(side, gain) in &into {
            for &(main, loss) in &out {
                if gain - loss + SAY <= best.map_or(WORTH_A_TRADE, |(most, ..)| most) {
                    continue;
                }
                let mut traded = deck.main.clone();
                traded[main] = Arc::clone(&deck.side[side]);
                let gain = gain - loss + (score(&traded) - now).clamp(-SAY, SAY);
                if gain > best.map_or(WORTH_A_TRADE, |(most, ..)| most) {
                    best = Some((gain, main, side));
                }
            }
        }
        let Some((_, main, side)) = best else { break };
        std::mem::swap(&mut deck.main[main], &mut deck.side[side]);
    }
    deck
}

/// Where the first copy of each card is that isn't a land and that `worth` has
/// a number for, with the number.
fn one_of_each(cards: &Cards, worth: impl Fn(&CardDefinition) -> Option<f32>) -> Vec<(usize, f32)> {
    let mut seen = HashSet::default();
    let new = |(_, c): &(usize, &Arc<CardDefinition>)| !c.is_land() && seen.insert(c.name);
    cards.iter().enumerate().filter(new).filter_map(|(i, c)| Some((i, worth(c)?))).collect()
}

/// Whether a deck runs on `card`: it leaves its Moxen in.
pub(crate) fn makes_mana(card: &CardDefinition) -> bool {
    let adds = |effect: &Effect| effect.any_nested(&|e| matches!(e, Effect::AddMana { .. }));
    adds(&card.effect) || card.activated_abilities.iter().any(|a| adds(&a.effect))
}

/// A card of the other deck.
struct Theirs {
    card: CardInstance,
    land: bool,
    /// Whether it does something with cards in a graveyard.
    digs: bool,
}

impl Theirs {
    fn new(def: &Arc<CardDefinition>) -> Self {
        let text = format!("{def:?}");
        let digs = GRAVEYARD_WORDS.iter().any(|w| text.contains(w)) && !locks_graveyards(&text);
        Self { card: CardInstance::new(CardId(u32::MAX), Arc::clone(def), 1), land: def.is_land(), digs }
    }
}

/// What the rules of a card say that has a use for cards in graveyards. The
/// text is the definition's own, as `server::card_tokens` reads it.
const GRAVEYARD_WORDS: [&str; 9] =
    ["zone: Graveyard", "from_graveyard: true", "Flashback", "Escape", "Delve", "Unearth", "Dredge", "Reanimate", "Embalm"];

/// Whether a card takes graveyards away, or what is bound for them.
fn locks_graveyards(text: &str) -> bool {
    const WORDS: [&str; 7] = [
        "ExileAllGraveyards",
        "ExileCardsBoundForGraveyard",
        "ExilePlayerGraveyard",
        "ExileUpToNFromGraveyards",
        "ExileSameNameAsTarget",
        "GraveyardLibraryLockdown",
        "ShuffleGraveyardIntoLibrary",
    ];
    WORDS.iter().any(|w| text.contains(w)) || text.contains("CardsInZone") && text.contains("to: Exile")
}

/// How much of `theirs` the card is an answer to, from 0 to 1. `None` for a
/// card that isn't one: it is as good against any deck.
fn share(game: &GameState, card: &CardDefinition, theirs: &[Theirs]) -> Option<f32> {
    let spells = theirs.iter().filter(|t| !t.land).count().max(1) as f32;
    let aims = aims(card);
    let hit = |t: &&Theirs| aims.iter().any(|aim| meets(game, aim, &t.card));
    let hits = theirs.iter().filter(hit).count();
    // A few of them carry the whole plan of a deck that has a use for its
    // graveyard.
    let graves = locks_graveyards(&format!("{card:?}")).then(|| theirs.iter().filter(|t| t.digs).count() * 2);
    let found = match (aims.is_empty(), graves) {
        (true, None) => return None,
        (_, graves) => hits.max(graves.unwrap_or(0)),
    };
    let share = (found as f32 / spells).min(1.0);
    // It is a body as well, whatever it finds.
    Some(if card.is_creature() { share.max(USUAL * 0.7) } else { share })
}

/// What `card` can take care of, in each of its ways to. Nothing if it does as
/// well aimed at a player: that is good against any deck.
fn aims(card: &CardDefinition) -> Vec<R> {
    let mut found = Vec::new();
    let mut to_the_face = false;
    let halves = card.split.iter().map(|s| &s.right.effect).chain(card.back_face.iter().map(|b| &b.effect));
    let abilities = card.triggered_abilities.iter().map(|t| &t.effect).chain(card.activated_abilities.iter().map(|a| &a.effect));
    for effect in std::iter::once(&card.effect).chain(halves).chain(abilities) {
        collect(effect, &mut found, &mut to_the_face);
    }
    for sa in &card.static_abilities {
        match &sa.effect {
            StaticEffect::PreventUntap { applies_to: Selector::EachPermanent(what) } => found.push(what.clone()),
            StaticEffect::ArtifactActivatedAbilitiesLocked => found.push(R::Artifact),
            _ => {}
        }
    }
    if to_the_face { Vec::new() } else { found }
}

/// The requirements of what `effect` takes out, and whether it can be aimed at
/// a player instead.
fn collect(effect: &Effect, found: &mut Vec<R>, any: &mut bool) {
    let takes_out = match effect {
        Effect::DealDamage { .. }
        | Effect::Destroy { .. }
        | Effect::DestroyNoRegen { .. }
        | Effect::Exile { .. }
        | Effect::ExileUntilSourceLeaves { .. }
        | Effect::Fight { .. }
        | Effect::CounterSpell { .. }
        | Effect::CounterUnlessPaid { .. }
        | Effect::CounterUnless { .. }
        | Effect::CounterSpellToZone { .. } => true,
        Effect::PumpPT { .. } => !effect.prefers_friendly_target(),
        _ => false,
    };
    if takes_out && let Some(what) = effect.primary_target_filter() {
        if mentions_player(what) { *any = true } else { found.push(what.clone()) }
    }
    effect.for_each_inner(&mut |inner| collect(inner, found, any));
}

/// Whether "any target" is meant, or a player as good as a creature.
fn mentions_player(what: &R) -> bool {
    match what {
        R::And(a, b) | R::Or(a, b) => mentions_player(a) || mentions_player(b),
        R::Player | R::Any => true,
        _ => false,
    }
}

/// Whether `card`, a card in the other deck, is `what` once it is played: as
/// far as the card itself can tell.
fn meets(game: &GameState, what: &R, card: &CardInstance) -> bool {
    match what {
        R::And(a, b) => meets(game, a, card) && meets(game, b, card),
        R::Or(a, b) => meets(game, a, card) || meets(game, b, card),
        R::Not(what) => !meets(game, what, card),
        R::ControlledByYou | R::OwnedByYou => false,
        R::IsSpellOnStack | R::ControlledByOpponent => true,
        R::Permanent => !card.definition.is_instant() && !card.definition.is_sorcery(),
        what => game.evaluate_requirement_on_card(what, card, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::CardPool;
    use crate::stock_decks;

    fn stock(pool: CardPool, name: &str) -> Deck {
        let deck = stock_decks::named(pool, name).unwrap();
        Deck::new(&deck.main, &deck.side)
    }

    /// The cards that came in and those that went out, each with how many.
    fn traded(pool: CardPool, name: &str, seen: &[Arc<CardDefinition>]) -> (String, String) {
        let deck = stock(pool, name);
        let now = trade(&deck, seen);
        assert!(deck.same_cards(&now) && deck.main.len() == now.main.len());
        let more = |a: &Cards, b: &Cards| {
            let count = |cards: &Cards, name| cards.iter().filter(|c| c.name == name).count();
            let mut names: Vec<_> = a.iter().map(|c| c.name).collect();
            names.sort_unstable();
            names.dedup();
            let more = names.into_iter().map(|n| (n, count(a, n).saturating_sub(count(b, n))));
            more.filter(|(_, n)| *n > 0).map(|(name, n)| format!("{n} {name}")).collect::<Vec<_>>().join(", ")
        };
        (more(&now.main, &deck.main), more(&deck.main, &now.main))
    }

    /// Pauper Burn wants its Pyroblasts for Faeries and not for Elves, and never
    /// at the price of what makes it Burn.
    #[test]
    fn answers_come_in_for_what_they_answer() {
        let seen = |name| stock(CardPool::Pauper, name).main;
        let (against_faeries, _) = traded(CardPool::Pauper, "Burn", &seen("Blue Faeries"));
        assert!(against_faeries.contains("Pyroblast"), "{against_faeries}");
        let (against_elves, went) = traded(CardPool::Pauper, "Burn", &seen("Elves"));
        assert!(!against_elves.contains("Pyroblast"), "{against_elves}");
        assert!(!went.contains("Lightning Bolt"), "{went}");
    }

    /// Nothing is traded on a hunch: not before it has seen some of the deck.
    #[test]
    fn a_bot_that_has_seen_little_keeps_its_deck() {
        let seen = stock(CardPool::Pauper, "Blue Faeries").main;
        let few: Vec<_> = seen.iter().filter(|c| !c.is_land()).take(ENOUGH_SEEN - 1).cloned().collect();
        assert_eq!(traded(CardPool::Pauper, "Burn", &few), Default::default());
        let lands: Vec<_> = seen.iter().filter(|c| c.is_land()).cloned().collect();
        assert_eq!(traded(CardPool::Pauper, "Burn", &lands), Default::default());
    }

    /// The cards a deck has four of because it is about them stay in it.
    #[test]
    fn a_deck_keeps_what_it_is_about() {
        for (pool, name, heart) in [
            (CardPool::Modern, "Goryo's Vengeance", "Goryo's Vengeance"),
            (CardPool::Modern, "Merfolk", "Aether Vial"),
            (CardPool::Legacy, "Death and Taxes", "Aether Vial"),
        ] {
            for other in stock_decks::of_pool(pool).into_iter().filter(|d| d.name != name) {
                let (_, went) = traded(pool, name, &stock(pool, other.name).main);
                assert!(!went.contains(heart), "{name} against {}: {went}", other.name);
            }
        }
    }

    /// `cargo test -p crabomination --lib sideboard -- --ignored --nocapture`:
    /// what every stock deck does about the others of its pool, for a look.
    #[test]
    #[ignore = "prints"]
    fn show_trades() {
        for a in stock_decks::STOCK_DECKS.iter() {
            for b in stock_decks::of_pool(a.pool).into_iter().filter(|b| b.name != a.name) {
                let (came, went) = traded(a.pool, a.name, &stock(b.pool, b.name).main);
                println!("{} | {} vs {}: +[{came}] -[{went}]", a.pool.label(), a.name, b.name);
            }
        }
    }
}
