//! Card-building shorthand the `cmdr_dec23_*` files share: frames, the verbs
//! a rules line is made of, and the trigger and static shapes around them.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType,
    PlaneswalkerSubtype, SelectionRequirement as R, StaticAbility, Subtypes, TokenDefinition,
    TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    cast_in_steps, etb, intervening_if, recheck_filter, target_filtered,
};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, LibraryPosition, ManaPayload, PlayerRef, Predicate,
    Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost};
use crate::sets::search_library_and_or_graveyard;

// ── Frames ──────────────────────────────────────────────────────────────────

pub fn creature(
    name: &'static str,
    mana: ManaCost,
    types: Vec<CreatureType>,
    power: i32,
    toughness: i32,
) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        power,
        toughness,
        ..Default::default()
    }
}

pub fn card(
    name: &'static str,
    mana: ManaCost,
    kind: CardType,
    effect: Effect,
) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![kind],
        effect,
        ..Default::default()
    }
}

pub fn aura(
    name: &'static str,
    mana: ManaCost,
    enchant: R,
    bonus: EquipBonus,
) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        equipped_bonus: Some(bonus),
        ..card(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(enchant),
            },
        )
    }
}

pub fn equipment(name: &'static str, mana: ManaCost, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        equipped_bonus: Some(bonus),
        ..card(name, mana, CardType::Artifact, Effect::Noop)
    }
}

pub fn token(
    name: &str,
    power: i32,
    toughness: i32,
    colors: Vec<Color>,
    types: Vec<CreatureType>,
) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power,
        toughness,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Ice Age's depletion duals: `{T}: Add {A} or {B}`, then a turn off.
pub fn depletion_land(name: &'static str, a: Color, c: Color) -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoesntUntapWhileCounter(CounterType::Depletion)],
        triggered_abilities: vec![upkeep(shed(Selector::This, CounterType::Depletion, 1))],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            seq(vec![
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColors(vec![a, c], Value::ONE),
                },
                put(Selector::This, CounterType::Depletion, 1),
            ]),
        )],
        ..card(name, ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

// ── Selectors and filters ───────────────────────────────────────────────────

pub fn tgt(filter: R) -> Selector {
    target_filtered(filter)
}

pub fn each(filter: R) -> Selector {
    Selector::EachPermanent(filter)
}

pub fn yours(filter: R) -> R {
    filter.and(R::ControlledByYou)
}

pub fn theirs(filter: R) -> R {
    filter.and(R::ControlledByOpponent)
}

pub fn color(c: Color) -> R {
    R::HasColor(c)
}

pub fn kind(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

pub fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

pub fn player(who: PlayerRef) -> Selector {
    Selector::Player(who)
}

pub fn arc<T>(t: T) -> Arc<T> {
    Arc::new(t)
}

pub fn n(k: i32) -> Value {
    Value::Const(k)
}

pub fn how_many(filter: R) -> Value {
    Value::CountOf(arc(each(filter)))
}

// ── Verbs ───────────────────────────────────────────────────────────────────

pub fn seq(steps: Vec<Effect>) -> Effect {
    Effect::Seq(steps)
}

pub fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

pub fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo {
        description: description.into(),
        body: Box::new(body),
    }
}

pub fn may_pay(description: &str, mana_cost: ManaCost, body: Effect) -> Effect {
    Effect::MayPay {
        description: description.into(),
        mana_cost,
        body: Box::new(body),
        else_: None,
    }
}

pub fn pump_by(what: Selector, power: Value, toughness: Value) -> Effect {
    Effect::PumpPT {
        what,
        power,
        toughness,
        duration: Duration::EndOfTurn,
    }
}

pub fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    pump_by(what, n(power), n(toughness))
}

pub fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword {
        what,
        keyword,
        duration: Duration::EndOfTurn,
    }
}

pub fn dmg(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

pub fn gain(amount: i32) -> Effect {
    gain_by(n(amount))
}

pub fn gain_by(amount: Value) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount,
    }
}

pub fn lose(who: Selector, amount: i32) -> Effect {
    Effect::LoseLife {
        who,
        amount: n(amount),
    }
}

pub fn discards(who: Selector, count: i32, random: bool) -> Effect {
    Effect::Discard {
        who,
        amount: n(count),
        random,
    }
}

pub fn put(what: Selector, kind: CounterType, amount: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind,
        amount: n(amount),
    }
}

pub fn grow(what: Selector, amount: i32) -> Effect {
    put(what, CounterType::PlusOnePlusOne, amount)
}

pub fn shed(what: Selector, kind: CounterType, amount: i32) -> Effect {
    Effect::RemoveCounter {
        what,
        kind,
        amount: n(amount),
    }
}

pub fn destroy(what: Selector) -> Effect {
    Effect::Destroy { what }
}

pub fn untap(what: Selector) -> Effect {
    Effect::Untap { what, up_to: None }
}

pub fn to_hand(what: Selector) -> Effect {
    Effect::Move {
        to: ZoneDest::Hand(PlayerRef::OwnerOf(arc(what.clone()))),
        what,
    }
}

pub fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: arc(definition),
    }
}

pub fn up_to(max: u8, filter: R, each: Effect) -> Effect {
    targets(0, max, filter, each)
}

pub fn targets(min: u8, max: u8, filter: R, each: Effect) -> Effect {
    Effect::ApplyToTargets {
        max_targets: max,
        min_targets: min,
        filter,
        effect: Box::new(each),
    }
}

/// "Change the text of target [`filter`] by replacing all instances of one color word with another or one basic land type
/// with another": which kind of word is chosen as it resolves.
pub fn reword(filter: R, duration: Duration) -> Effect {
    let what = || Selector::Target(0);
    targets(
        1,
        1,
        filter,
        crate::effect::shortcut::your_choice_of([
            ("A color word", Effect::ReplaceColorWord { what: what(), duration }),
            ("A basic land type", Effect::ReplaceBasicLandType { what: what(), duration }),
        ]),
    )
}

pub fn shield(target: Selector, amount: i32) -> Effect {
    Effect::PreventNextDamage {
        target,
        amount: n(amount),
    }
}

pub fn target_player(filter: R, then: Effect) -> Effect {
    Effect::TargetPlayerThen {
        filter,
        then: Box::new(then),
    }
}

/// "At the beginning of the next turn's upkeep, …"
pub fn next_upkeep(body: Effect) -> Effect {
    Effect::AtNextTurnsUpkeep {
        body: Box::new(body),
    }
}

/// "At end of combat, if this creature attacked or blocked this combat, …".
pub fn fought_this_combat(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(TurnStep::EndCombat), EventScope::AnyPlayer)
            .with_filter(Predicate::SourceFoughtThisCombat),
        effect,
    }
}

pub fn end_of_combat(body: Effect) -> Effect {
    Effect::AtEndOfCombat {
        body: Box::new(body),
    }
}

pub fn mana_of(colors: Vec<Color>) -> Effect {
    Effect::AddMana {
        who: PlayerRef::You,
        pool: ManaPayload::Colors(colors),
    }
}

pub fn on_top(what: Selector) -> Effect {
    Effect::Move {
        to: ZoneDest::Library {
            who: PlayerRef::OwnerOf(arc(what.clone())),
            pos: LibraryPosition::Top,
        },
        what,
    }
}

/// "A card named …"
pub fn named(name: &str) -> R {
    R::HasName(name.into())
}

// ── Triggers ────────────────────────────────────────────────────────────────

pub fn on(kind: EventKind, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(kind, scope),
        effect,
    }
}

pub fn on_self(kind: EventKind, effect: Effect) -> TriggeredAbility {
    on(kind, EventScope::SelfSource, effect)
}

pub fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

pub fn subject(filter: R) -> Predicate {
    Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter,
    }
}

pub fn upkeep(effect: Effect) -> TriggeredAbility {
    on(
        EventKind::StepBegins(TurnStep::Upkeep),
        EventScope::YourControl,
        effect,
    )
}

pub fn end_step(effect: Effect) -> TriggeredAbility {
    on(
        EventKind::StepBegins(TurnStep::End),
        EventScope::YourControl,
        effect,
    )
}

/// "At end of combat, …" on every player's turn.
pub fn combat_ends(effect: Effect) -> TriggeredAbility {
    on(
        EventKind::StepBegins(TurnStep::EndCombat),
        EventScope::AnyPlayer,
        effect,
    )
}

pub fn you_cast(spell: R, effect: Effect) -> TriggeredAbility {
    filtered(
        on(EventKind::SpellCast, EventScope::YourControl, effect),
        Predicate::CastSpellMatches(spell),
    )
}

pub fn cycled(effect: Effect) -> TriggeredAbility {
    on_self(EventKind::CardCycled, effect)
}

pub fn turned_up(effect: Effect) -> TriggeredAbility {
    on_self(EventKind::TurnedFaceUp, effect)
}

/// "When this enters, if [cond], …" — checked again as it resolves (CR 603.4).
pub fn etb_if(cond: Predicate, effect: Effect) -> TriggeredAbility {
    intervening_if(etb(when(cond, effect)))
}

/// "When this enters, sacrifice it unless you [cost]."
pub fn etb_toll(cost: WardCost) -> TriggeredAbility {
    etb(Effect::SacrificeSourceUnlessCost { cost })
}

/// "At the beginning of your upkeep, sacrifice this unless you pay [mana]."
pub fn upkeep_toll(cost: ManaCost) -> TriggeredAbility {
    upkeep(Effect::SacrificeSourceUnlessPay { cost })
}

/// "At the beginning of the upkeep of enchanted permanent's controller, …"
pub fn host_upkeep(effect: Effect) -> TriggeredAbility {
    filtered(
        on(
            EventKind::StepBegins(TurnStep::Upkeep),
            EventScope::AnyPlayer,
            effect,
        ),
        Predicate::IsTurnOf(PlayerRef::ControllerOf(arc(enchanted()))),
    )
}

/// The Mimic cycle: a spell of both colors sets its base stats and lends it an edge.
pub fn mimic(
    a: Color,
    c: Color,
    power: i32,
    toughness: i32,
    edge: Effect,
) -> TriggeredAbility {
    you_cast(
        color(a).and(color(c)),
        seq(vec![
            Effect::SetBasePT {
                what: Selector::This,
                power: n(power),
                toughness: n(toughness),
                duration: Duration::EndOfTurn,
            },
            edge,
        ]),
    )
}

// ── Activated abilities ─────────────────────────────────────────────────────

pub fn act(mana_cost: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost,
        effect,
        ..Default::default()
    }
}

pub fn tap_act(mana_cost: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        ..act(mana_cost, effect)
    }
}

pub fn untap_act(mana_cost: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        untap_self_cost: true,
        ..act(mana_cost, effect)
    }
}

pub fn sac_act(mana_cost: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        sac_cost: true,
        ..act(mana_cost, effect)
    }
}

pub fn only_if(condition: Predicate, ability: ActivatedAbility) -> ActivatedAbility {
    ActivatedAbility {
        condition: Some(condition),
        ..ability
    }
}

// ── Conditions ──────────────────────────────────────────────────────────────

pub fn control(filter: R) -> Predicate {
    Predicate::SelectorExists(each(yours(filter)))
}

pub fn control_n(filter: R, count: i32) -> Predicate {
    Predicate::SelectorCountAtLeast {
        sel: each(yours(filter)),
        n: n(count),
    }
}

pub fn your_turn() -> Predicate {
    Predicate::IsTurnOf(PlayerRef::You)
}

pub fn not(p: Predicate) -> Predicate {
    Predicate::Not(Box::new(p))
}

/// "Activate only during combat."
pub fn during_combat() -> Predicate {
    cast_in_steps(&[
        TurnStep::BeginCombat,
        TurnStep::DeclareAttackers,
        TurnStep::DeclareBlockers,
        TurnStep::FirstStrikeDamage,
        TurnStep::CombatDamage,
        TurnStep::EndCombat,
    ])
}

/// "Activate only during your turn, before attackers are declared."
pub fn your_turn_before_attackers() -> Predicate {
    Predicate::All(vec![
        your_turn(),
        cast_in_steps(&[
            TurnStep::Untap,
            TurnStep::Upkeep,
            TurnStep::Draw,
            TurnStep::PreCombatMain,
            TurnStep::BeginCombat,
        ]),
    ])
}

/// "… only during the declare attackers step and only if you've been attacked this step."
pub fn when_attacked() -> Predicate {
    Predicate::All(vec![
        Predicate::CurrentStepIs(TurnStep::DeclareAttackers),
        Predicate::SelectorExists(each(R::IsAttackingYou)),
    ])
}

/// "… as long as you control a [subtype] planeswalker."
pub fn has_walker(t: PlaneswalkerSubtype) -> Predicate {
    control(R::HasPlaneswalkerType(t))
}

// ── Statics ─────────────────────────────────────────────────────────────────

pub fn stat(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility {
        description,
        effect,
    }
}

pub fn self_if(
    condition: Predicate,
    power: i32,
    toughness: i32,
    keywords: Vec<Keyword>,
) -> StaticEffect {
    StaticEffect::PumpSelfIf {
        condition,
        power,
        toughness,
        keywords,
    }
}

/// "This creature can't attack unless defending player controls an [land]."
pub fn homebound(land: LandType) -> Keyword {
    Keyword::CantAttackUnlessDefenderControlsLandType(land)
}

// ── One text, several cards ─────────────────────────────────────────────────

/// "Target spell or permanent becomes [color]."
pub fn lace(c: Color) -> Effect {
    Effect::BecomeColor {
        what: tgt(R::Permanent.or(R::IsSpellOnStack)),
        colors: vec![c],
        duration: Duration::Permanent,
        additive: false,
    }
}

/// "Target Forest, green enchantment, or green planeswalker."
pub fn green_or_forest() -> Selector {
    tgt(R::HasLandType(LandType::Forest)
        .or(color(Color::Green).and(R::Enchantment.or(R::Planeswalker))))
}

/// "Target [color] creature that's attacking or blocking."
pub fn fighting(c: Color) -> Selector {
    tgt(R::Creature
        .and(color(c))
        .and(R::IsAttacking.or(R::IsBlocking)))
}

/// "Return it … at the beginning of the next end step and you skip your next draw step."
pub fn phoenix_return() -> Effect {
    seq(vec![
        Effect::DelayUntil {
            kind: DelayedTriggerKind::NextEndStep,
            body: Box::new(Effect::ReturnSelf),
        },
        Effect::SkipPlayerDrawStep {
            player: PlayerRef::You,
        },
    ])
}

/// "This gains shroud until end of turn and doesn't untap during your next untap step. Tap it."
pub fn go_deep() -> Effect {
    seq(vec![
        grant_eot(Selector::This, Keyword::Shroud),
        Effect::SkipNextUntap {
            what: Selector::This,
        },
        Effect::Tap {
            what: Selector::This,
        },
    ])
}

/// "Target creature gets +N/+N. When it leaves the battlefield this turn, sacrifice this creature."
pub fn guard(amount: i32) -> Effect {
    seq(vec![
        pump(tgt(R::Creature), amount, amount),
        Effect::WhenTargetLeavesBattlefieldThisTurn {
            what: Selector::Target(0),
            body: Box::new(Effect::SacrificeSource),
        },
    ])
}

/// "You've cast another [color] spell this turn": the source's own cast doesn't count.
pub fn cast_another(c: Color) -> Predicate {
    let own = Value::IfPred {
        pred: Box::new(Predicate::SourceWasCast),
        then: arc(n(1)),
        else_: arc(n(0)),
    };
    Predicate::ValueAtLeast(
        Value::Diff(
            arc(Value::SpellsOfColorCastThisTurn(PlayerRef::You, c)),
            arc(own),
        ),
        n(1),
    )
}

/// "[mana]: Transform this creature. Activate only as a sorcery."
pub fn transforms(mana_cost: ManaCost) -> ActivatedAbility {
    ActivatedAbility {
        sorcery_speed: true,
        ..act(
            mana_cost,
            Effect::Transform {
                what: Selector::This,
            },
        )
    }
}

/// The Hedge-Mage cycle: "When this enters, if you control two or more [land]s, you may …"
pub fn hedge(land: LandType, description: &str, effect: Effect) -> TriggeredAbility {
    recheck_filter(filtered(
        etb(may(description, effect)),
        control_n(R::HasLandType(land), 2),
    ))
}

/// The Trials of Amonkhet: "When a Cartouche you control enters, return this to its owner's hand."
pub fn cartouche_return() -> TriggeredAbility {
    filtered(
        on(
            EventKind::EntersBattlefield,
            EventScope::YourControl,
            to_hand(Selector::This),
        ),
        subject(R::HasEnchantmentSubtype(EnchantmentSubtype::Cartouche)),
    )
}

/// "You may search your library and/or graveyard for a card named …"
pub fn may_find(name: &'static str) -> Effect {
    may(
        &format!("Search for {name}?"),
        search_library_and_or_graveyard(named(name)),
    )
}

/// "You control a Desert or there is a Desert card in your graveyard."
pub fn desert_near() -> Predicate {
    let desert = || R::HasLandType(LandType::Desert);
    Predicate::Any(vec![control(desert()), buried(desert(), 1)])
}

/// At least `count` cards of `filter` in your graveyard.
pub fn buried(filter: R, count: i32) -> Predicate {
    Predicate::ValueAtLeast(
        Value::CardsInGraveyardMatching {
            who: PlayerRef::You,
            filter,
        },
        n(count),
    )
}

pub fn counters_on(what: Selector, kind: CounterType) -> Value {
    Value::CountersOn {
        what: arc(what),
        kind,
    }
}

/// "… has base power and toughness P/T until end of turn."
pub fn base_pt(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::SetBasePT {
        what,
        power: n(power),
        toughness: n(toughness),
        duration: Duration::EndOfTurn,
    }
}

/// "This becomes a [type] … until end of turn" in place of its creature types.
pub fn turns_into(what: Selector, types: Vec<CreatureType>) -> Effect {
    Effect::BecomeCreatureType {
        what,
        creature_types: types,
        duration: Duration::EndOfTurn,
    }
}
