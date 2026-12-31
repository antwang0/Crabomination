//! Shorthand for the playtest and un-set cards (`playtest_*`): cards of no
//! tournament format whose text the ordinary rules carry.

use super::cmdr_kit::{card, n, named, player};
use crate::card::{ActivatedAbility, CardDefinition, CardType, SelectionRequirement as R, TokenDefinition};
use crate::effect::{Effect, ManaPayload, PlayerRef, Predicate, Selector, Value, VoteOption, ZoneDest};
use crate::mana::{Color, ManaCost};

/// "a [name] token", of a printed card a token can carry whole.
pub fn token_of(d: CardDefinition) -> TokenDefinition {
    let mut colors: Vec<Color> = Color::ALL.into_iter().filter(|&c| d.cost.colors().contains(&c)).collect();
    colors.extend(d.color_indicator.iter().copied());
    TokenDefinition {
        name: d.name.into(),
        power: d.power,
        toughness: d.toughness,
        keywords: d.keywords,
        card_types: d.card_types,
        colors,
        supertypes: d.supertypes,
        subtypes: d.subtypes,
        activated_abilities: d.activated_abilities,
        triggered_abilities: d.triggered_abilities,
        static_abilities: d.static_abilities,
        equipped_bonus: d.equipped_bonus,
        cost: d.cost,
        ..Default::default()
    }
}

pub fn draw(count: i32) -> Effect {
    draw_by(n(count))
}

pub fn draw_by(amount: Value) -> Effect {
    Effect::Draw { who: Selector::You, amount }
}

pub fn add(pool: ManaPayload) -> Effect {
    Effect::AddMana { who: PlayerRef::You, pool }
}

pub fn opponents() -> Selector {
    player(PlayerRef::EachOpponent)
}

pub fn onto_yours(tapped: bool) -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::You, tapped }
}

/// "Search your library for a [filter] card", put into `to`.
pub fn tutor(filter: R, to: ZoneDest) -> Effect {
    Effect::Search { who: PlayerRef::You, filter, to }
}

pub fn tutor_to_hand(filter: R) -> Effect {
    tutor(filter, ZoneDest::Hand(PlayerRef::You))
}

/// "Choose one", on the resolving ability, of labelled options.
pub fn choose_among(options: Vec<(&str, Effect)>) -> Effect {
    Effect::PlayerChoosesOne {
        who: PlayerRef::You,
        options: options.into_iter().map(|(label, e)| VoteOption::new(label, e)).collect(),
    }
}

/// "An opponent" of your choice, `PlayerRef::ChosenPlayerOfSource` inside `then`.
pub fn an_opponent(then: Effect) -> Effect {
    Effect::ChooseOpponentLedBy { lead: PlayerRef::HostileOpponent, then: Box::new(then) }
}

/// "[mana], {T}, Sacrifice this [artifact]: You gain 3 life.", and `more`.
pub fn eat(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, sac_cost: true, mana_cost: mana, effect, ..Default::default() }
}

/// A permanent that is a `kind` too.
pub fn also(kind: CardType, mut d: CardDefinition) -> CardDefinition {
    d.card_types.insert(0, kind);
    d
}

pub fn both(a: Predicate, b: Predicate) -> Predicate {
    Predicate::All(vec![a, b])
}

/// A sorcery or instant of one effect.
pub fn sorcery(name: &'static str, mana: ManaCost, effect: Effect) -> CardDefinition {
    card(name, mana, CardType::Sorcery, effect)
}

pub fn instant(name: &'static str, mana: ManaCost, effect: Effect) -> CardDefinition {
    card(name, mana, CardType::Instant, effect)
}

/// "Choose one at random" of printed cards, as a filter.
pub fn one_of(names: &[&str]) -> R {
    names.iter().map(|k| named(k)).reduce(R::or).unwrap_or(R::Any)
}

/// "Assemble N Contraptions" (`game/contraptions.rs`).
pub fn assemble(count: i32) -> Effect {
    assemble_by(n(count))
}

pub fn assemble_by(amount: Value) -> Effect {
    Effect::AssembleContraptions { amount, settled: false }
}
