//! Shorthand for Arena's digital-only verbs (`alchemy_*`): seek, conjure,
//! spellbooks, "perpetually", and "the starting player".

use super::cmdr_kit::{act, arc, card, filtered, n, not, on, on_self, seq, stat, subject, when};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, EnchantmentSubtype, EventKind, EventScope, Keyword, LandType, MayPlayDuration,
    SelectionRequirement as R, Subtypes, Supertype, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one};
use crate::effect::{
    Conjure, Conjured, DelayedTriggerKind, Effect, KeywordAct, LibraryPosition, Perpetual, PlayerRef, Predicate, Selector, StaticEffect, TriggerZone,
    Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost};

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

pub(super) fn legend(d: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..d }
}

/// "Specialize [mana]" into `faces`, white through green: an ability a color,
/// each discarding a card of that color or a land of its basic type.
pub(super) fn specialize(mana: ManaCost, faces: [&str; 5]) -> Vec<ActivatedAbility> {
    let colors = [
        (Color::White, LandType::Plains),
        (Color::Blue, LandType::Island),
        (Color::Black, LandType::Swamp),
        (Color::Red, LandType::Mountain),
        (Color::Green, LandType::Forest),
    ];
    colors
        .into_iter()
        .zip(faces)
        .map(|((color, land), face)| ActivatedAbility {
            sorcery_speed: true,
            discard_cost: Some((R::HasColor(color).or(R::HasLandType(land)), 1)),
            ..act(mana.clone(), Effect::Specialize { into: face.into(), quiet: false })
        })
        .collect()
}

/// A legend's face that only specializing reaches.
pub(super) fn face(d: CardDefinition) -> CardDefinition {
    CardDefinition { specialized: true, ..legend(d) }
}

/// "When this creature specializes, …"
pub(super) fn on_specialize(effect: Effect) -> TriggeredAbility {
    on_self(EventKind::Performed(KeywordAct::Specialized), effect)
}

pub(super) fn boon(trigger: TriggeredAbility) -> Effect {
    boons(1, trigger)
}

/// "You get a [uses]-time boon with '[trigger]'."
pub(super) fn boons(uses: u32, trigger: TriggeredAbility) -> Effect {
    Effect::GetBoon { uses, trigger: Box::new(trigger) }
}

pub(super) fn prismatic(what: Selector) -> Effect {
    perpetual_keywords(what, vec![Keyword::Prismatic])
}

/// "Conjure a duplicate of [what] into your hand. It perpetually gains prismatic."
pub(super) fn prismatic_duplicate(what: Selector) -> Effect {
    seq(vec![duplicate(what, to_your_hand()), prismatic(Selector::LastMoved)])
}

/// "[Do]. If you do, [then]", of a move that may find nothing.
pub(super) fn if_moved(r#do: Effect, then: Effect) -> Effect {
    seq(vec![Effect::ClearLastMoved, r#do, when(Predicate::SelectorExists(Selector::LastMoved), then)])
}

/// The cards in exile put there with the source.
pub(super) fn exiled_with_this(filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::EachPlayer, zone: Zone::Exile, filter: filter.and(R::ExiledWithSource) }
}

/// "This ability triggers only once each turn."
pub(super) fn once_each_turn(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.once_per_turn = true;
    t
}

pub(super) fn once_per_batch(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.once_per_batch = true;
    t
}

pub(super) fn enters_yours(filter: R, effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::EntersBattlefield, EventScope::YourControl, effect), subject(filter))
}

pub(super) fn begin_combat(effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl, effect)
}

pub(super) fn draft(names: &[&str], to: ZoneDest) -> Effect {
    conjures(Conjured::Draft(book(names)), n(1), to)
}

pub(super) fn draft_to_hand(names: &[&str]) -> Effect {
    draft(names, to_your_hand())
}

/// "Until end of turn, you may [cast / play] that card", at its cost.
pub(super) fn playable(duration: MayPlayDuration, free: bool) -> Effect {
    Effect::GrantMayPlay {
        what: Selector::LastMoved,
        duration,
        to_owner: false,
        exile_after: false,
        pay_own_cost: !free,
        any_color: false,
    }
}

/// "that creature enters with an additional +1/+1 counter[, and these] on it", of the spell just cast.
pub(super) fn enters_with(keywords: &[Keyword]) -> Effect {
    let what = || Selector::TriggerSource;
    let plus = Effect::SpellEntersWithCounters { what: what(), kind: CounterType::PlusOnePlusOne, amount: n(1) };
    let keyworded = keywords
        .iter()
        .map(|k| Effect::SpellEntersWithKeywordCounter { what: what(), keyword: k.clone() });
    seq(std::iter::once(plus).chain(keyworded).collect())
}

pub(super) fn intensify(what: Selector, by: Value) -> Effect {
    perpetually(what, Perpetual { intensify: Some(by), ..Default::default() })
}

/// "perpetually gains 'When you cast this spell, …'"
pub(super) fn when_cast(what: Selector, effect: Effect) -> Effect {
    perpetual_trigger(what, crate::effect::shortcut::on_cast(effect))
}

/// "Conjure a duplicate of a random [filter] card from an opponent's library into your hand. It perpetually gains
/// prismatic."
pub(super) fn from_an_opponents_library(filter: R) -> Effect {
    let library = Selector::CardsInZone { who: PlayerRef::ChosenPlayerOfSource, zone: Zone::Library, filter };
    Effect::ChooseOpponentThen { then: Box::new(prismatic_duplicate(random_of(library))) }
}

/// `t`, functioning only while the card is in exile.
pub(super) fn while_exiled(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.zone = TriggerZone::WhileExiled;
    t
}

/// `t`, and "This ability also triggers if this card is in exile."
pub(super) fn in_exile_too(t: TriggeredAbility) -> Vec<TriggeredAbility> {
    vec![t.clone(), while_exiled(t)]
}

pub(super) fn cheaper_on_the_draw() -> crate::card::StaticAbility {
    stat(
        "If you weren't the starting player, this spell costs {1} less to cast.",
        StaticEffect::SelfCostReducedIfPredicate { amount: 1, condition: on_the_draw() },
    )
}
