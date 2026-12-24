//! Shorthand for Arena's digital-only verbs (`alchemy_*`): seek, conjure,
//! spellbooks, "perpetually", and "the starting player".

use super::cmdr_kit::{arc, card, n, not, on_self};
use crate::card::{
    CardDefinition, CardType, EnchantmentSubtype, EventKind, SelectionRequirement as R, Subtypes, TriggeredAbility,
    Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one};
use crate::effect::{
    Conjure, Conjured, DelayedTriggerKind, Effect, LibraryPosition, Perpetual, PlayerRef, Predicate, Selector, Value,
    ZoneDest,
};
use crate::mana::ManaCost;

pub(super) fn to_your_hand() -> ZoneDest {
    ZoneDest::Hand(PlayerRef::You)
}

pub(super) fn onto_battlefield(tapped: bool) -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::You, tapped }
}

pub(super) fn into_library(pos: LibraryPosition) -> ZoneDest {
    ZoneDest::Library { who: PlayerRef::You, pos }
}

/// "Seek [count] [filter] cards", put into `to`.
pub(super) fn seek_to(filter: R, count: Value, to: ZoneDest) -> Effect {
    Effect::Seek { who: PlayerRef::You, filter, count, to }
}

/// "Seek a [filter] card."
pub(super) fn seek(filter: R) -> Effect {
    seek_n(filter, 1)
}

pub(super) fn seek_n(filter: R, count: i32) -> Effect {
    seek_to(filter, n(count), to_your_hand())
}

/// "Seek a [filter] card with mana value equal to `mv`."
pub(super) fn seek_mv(filter: R, mv: Value) -> Effect {
    Effect::WithX { x: mv, body: Box::new(seek(filter.and(R::ManaValueExactlyXFromCost))) }
}

/// "Seek a [filter] card with mana value `mv` or less."
pub(super) fn seek_up_to_mv(filter: R, mv: Value) -> Effect {
    Effect::WithX { x: mv, body: Box::new(seek(filter.and(R::ManaValueAtMostXFromCost))) }
}

/// "Seek a card with the highest mana value among cards in your library with mana value `cap` or less."
pub(super) fn seek_dearest(cap: Value) -> Effect {
    let highest = Value::HighestManaValueAmong(arc(in_library(R::ManaValueAtMostXFromCost)));
    Effect::WithX { x: cap, body: Box::new(seek_mv(R::Any, highest)) }
}

pub(super) fn conjures(what: Conjured, count: Value, to: ZoneDest) -> Effect {
    Effect::Conjure(Box::new(Conjure { who: PlayerRef::You, what, count, to }))
}

/// "Conjure a card named `name`" to `to`.
pub(super) fn conjure(name: &str, to: ZoneDest) -> Effect {
    conjure_n(name, 1, to)
}

pub(super) fn conjure_n(name: &str, count: i32, to: ZoneDest) -> Effect {
    conjures(Conjured::Named(vec![name.into()]), n(count), to)
}

/// "Conjure a duplicate of [what]" to `to`.
pub(super) fn duplicate(what: Selector, to: ZoneDest) -> Effect {
    conjures(Conjured::DuplicateOf(what), n(1), to)
}

pub(super) fn book(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

pub(super) fn perpetually(what: Selector, change: Perpetual) -> Effect {
    Effect::Perpetually { what, change: Box::new(change) }
}

/// "perpetually gets +p/+t".
pub(super) fn perpetual_pump(what: Selector, p: i32, t: i32) -> Effect {
    perpetual_pump_by(what, n(p), n(t))
}

pub(super) fn perpetual_pump_by(what: Selector, p: Value, t: Value) -> Effect {
    perpetually(what, Perpetual { pump: Some((p, t)), ..Default::default() })
}

pub(super) fn perpetual_keywords(what: Selector, keywords: Vec<crate::card::Keyword>) -> Effect {
    perpetually(what, Perpetual { keywords, ..Default::default() })
}

/// "perpetually gains 'This spell costs {less} less to cast.'"
pub(super) fn perpetual_discount(what: Selector, less: i32) -> Effect {
    perpetually(what, Perpetual { cost_less: Some(n(less)), ..Default::default() })
}

pub(super) fn perpetual_trigger(what: Selector, t: TriggeredAbility) -> Effect {
    perpetually(what, Perpetual { triggered: vec![t], ..Default::default() })
}

/// The [filter] cards in your hand.
pub(super) fn in_hand(filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Hand, filter }
}

pub(super) fn in_library(filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Library, filter }
}

pub(super) fn in_graveyard(filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter }
}

/// "the topmost [filter] card in your library".
pub(super) fn topmost(filter: R) -> Selector {
    Selector::Take { inner: arc(in_library(filter)), count: arc(n(1)) }
}

/// "a random one of [what]".
pub(super) fn random_of(what: Selector) -> Selector {
    Selector::RandomOf(arc(what))
}

/// "Choose a [filter] card in your hand. [then]", over `chosen_one()`.
pub(super) fn choose_in_hand(filter: R, then: impl FnOnce(Selector) -> Effect) -> Effect {
    choose_one_then(in_hand(filter), PlayerRef::You, then(chosen_one()))
}

pub(super) fn started() -> Predicate {
    Predicate::WasStartingPlayer { who: PlayerRef::You }
}

/// "if you weren't the starting player".
pub(super) fn on_the_draw() -> Predicate {
    not(started())
}

/// "Discard those cards at the beginning of [kind]": what this resolution moved.
pub(super) fn discard_later(kind: DelayedTriggerKind) -> Effect {
    Effect::DiscardTheseLater { what: Selector::LastMoved, kind, exile: false }
}

pub(super) fn draw_n(count: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: n(count) }
}

pub(super) fn on_combat_damage(effect: Effect) -> TriggeredAbility {
    on_self(EventKind::DealsCombatDamageToPlayer, effect)
}

pub(super) fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

pub(super) fn saga(name: &'static str, mana: ManaCost, chapters: Vec<(u32, Effect)>) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: chapters,
        ..card(name, mana, CardType::Enchantment, Effect::Noop)
    }
}
