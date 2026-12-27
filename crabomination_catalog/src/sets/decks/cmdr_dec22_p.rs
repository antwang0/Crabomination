//! EDHREC-ranked Commander cards no list had yet (ranks 21,000-24,450).
//! Tests in `tests/recent_b/cmdr_dec22_p.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, ConditionalEquipBonus, CounterType, CreatureType,
    DynamicPt, EnchantmentSubtype, EquipBonus, EquipScale, EventKind, EventScope, EventSpec, Keyword, LandType,
    LevelBand, MayPlayDuration, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes,
    Supertype, TokenDefinition, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{
    backup, blocked_by_each, blocks, control_enchanted, declare_target_opponent, emerge, encore, enlist, etb, on_attack, on_cast, on_dies, on_target_opponent,
    raid_value, revolt_value, target_any, target_filtered, token_copy_of, werewolf_day_transform,
    werewolf_night_transform,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, ManaSymbol, b, cost, g, generic, hybrid, phyrexian, r, u, w, x};

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![kind],
        effect,
        ..Default::default()
    }
}

fn permanent(name: &'static str, mana: ManaCost, kind: CardType) -> CardDefinition {
    card(name, mana, kind, Effect::Noop)
}

fn token(name: &str, p: i32, t: i32, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: Arc::new(definition),
    }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword {
        what,
        keyword,
        duration: Duration::EndOfTurn,
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: mana,
        effect,
        ..Default::default()
    }
}

fn up_to(max: u8, filter: R, effect: Effect) -> Effect {
    Effect::ApplyToTargets {
        max_targets: max,
        min_targets: 0,
        filter,
        effect: Box::new(effect),
    }
}

fn to_hand(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
    }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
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

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn target_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))
}

fn equipment(name: &'static str, mana: ManaCost, equip: ManaCost, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(equip)],
        equipped_bonus: Some(bonus),
        ..permanent(name, mana, CardType::Artifact)
    }
}

fn hits_player(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
        effect,
    }
}

fn creature_of(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn level_up(mana: ManaCost) -> ActivatedAbility {
    ActivatedAbility {
        sorcery_speed: true,
        ..act(
            mana,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Level,
                amount: Value::ONE,
            },
        )
    }
}

fn opposing(f: R) -> Selector {
    target_filtered(f.and(R::ControlledByOpponent))
}

fn enters_with(counter: CounterType, n: Value) -> Option<(CounterType, Value)> {
    Some((counter, n))
}

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn permanents(f: R) -> Selector {
    target_filtered(R::Permanent.and(f))
}

fn kicked(then: Effect, otherwise: Effect) -> Effect {
    Effect::If { cond: Predicate::SpellWasKicked, then: Box::new(then), else_: Box::new(otherwise) }
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

fn may_pay(description: &str, mana_cost: ManaCost, body: Effect) -> Effect {
    Effect::MayPay { description: description.into(), mana_cost, body: Box::new(body), else_: None }
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn cast_trigger(filter: R, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::CastSpellMatches(filter)),
        effect,
    }
}

fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

fn creature_or_walker() -> R {
    R::Creature.or(R::Planeswalker)
}

/// The Obscura-style "{2}, Exile this card from your hand: Target land gains
/// "{T}: Add one of three" until this card is cast from exile" cycle.
fn land_lender(colors: [Color; 3]) -> ActivatedAbility {
    ActivatedAbility {
        from_hand: true,
        exile_self_cost: true,
        ..act(
            cost(&[generic(2)]),
            Effect::Seq(vec![
                Effect::GainActivatedAbility {
                    what: target_filtered(R::Land),
                    ability: Box::new(ActivatedAbility {
                        tap_cost: true,
                        effect: Effect::AddMana {
                            who: PlayerRef::You,
                            pool: ManaPayload::OfColors(colors.to_vec(), Value::ONE),
                        },
                        ..Default::default()
                    }),
                    duration: Duration::UntilSourceCast,
                },
                Effect::GrantMayPlay {
                    what: Selector::This,
                    duration: MayPlayDuration::WhileExiled,
                    to_owner: true,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ]),
        )
    }
}

/// Glamorous Outlaw — {3}{U}{B}{R} 4/5. ETB: 2 damage to each opponent, scry 2. Lends a land {U}, {B} or {R}.
pub fn glamorous_outlaw() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            deal(opponents(), Value::Const(2)),
            Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) },
        ]))],
        activated_abilities: vec![land_lender([Color::Blue, Color::Black, Color::Red])],
        ..creature("Glamorous Outlaw", cost(&[generic(3), u(), b(), r()]), vec![CreatureType::Vampire, CreatureType::Rogue], 4, 5)
    }
}

/// Shattered Seraph — {4}{W}{U}{B} 4/4 flier. ETB: gain 3. Lends a land {W}, {U} or {B}.
pub fn shattered_seraph() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(gain(3))],
        activated_abilities: vec![land_lender([Color::White, Color::Blue, Color::Black])],
        ..creature("Shattered Seraph", cost(&[generic(4), w(), u(), b()]), vec![CreatureType::Angel, CreatureType::Rogue], 4, 4)
    }
}

/// Rakish Revelers — {2}{R}{G}{W} 5/3. ETB: a 1/1 Citizen. Lends a land {R}, {G} or {W}.
pub fn rakish_revelers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::ONE,
            token("Citizen", 1, 1, vec![Color::Green, Color::White], vec![CreatureType::Citizen]),
        ))],
        activated_abilities: vec![land_lender([Color::Red, Color::Green, Color::White])],
        ..creature(
            "Rakish Revelers",
            cost(&[generic(2), r(), g(), w()]),
            vec![CreatureType::Elf, CreatureType::Druid, CreatureType::Rogue],
            5,
            3,
        )
    }
}

/// Masked Bandits — {3}{B}{R}{G} 5/5 vigilance, menace. Lends a land {B}, {R} or {G}.
pub fn masked_bandits() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::Menace],
        activated_abilities: vec![land_lender([Color::Black, Color::Red, Color::Green])],
        ..creature("Masked Bandits", cost(&[generic(3), b(), r(), g()]), vec![CreatureType::Raccoon, CreatureType::Rogue], 5, 5)
    }
}

/// Spara's Adjudicators — {2}{G}{W}{U} 4/4. ETB: an opponent's creature can't attack or block until your next turn.
pub fn sparas_adjudicators() -> CardDefinition {
    let hold = |what, keyword| Effect::GrantKeyword { what, keyword, duration: Duration::UntilNextTurn };
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            hold(opposing(R::Creature), Keyword::CantAttack),
            hold(Selector::Target(0), Keyword::CantBlock),
        ]))],
        activated_abilities: vec![land_lender([Color::Green, Color::White, Color::Blue])],
        ..creature("Spara's Adjudicators", cost(&[generic(2), g(), w(), u()]), vec![CreatureType::Cat, CreatureType::Citizen], 4, 4)
    }
}

/// Stitcher's Graft — {1} Equipment: +3/+3; an attacker misses its next untap; sacrificed when it comes off. Equip {2}.
pub fn stitchers_graft() -> CardDefinition {
    equipment(
        "Stitcher's Graft",
        cost(&[generic(1)]),
        cost(&[generic(2)]),
        EquipBonus {
            power: 3,
            toughness: 3,
            sacrifice_host_when_unattached: true,
            triggers_on_equipment: true,
            triggered_abilities: vec![on_attack(Effect::SkipNextUntap { what: enchanted() })],
            ..Default::default()
        },
    )
}

/// Heavy Arbalest — {3} Equipment: the bearer stays tapped and has "{T}: 2 damage to any target". Equip {4}.
pub fn heavy_arbalest() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Equipped creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntapGlobal { applies_to: enchanted(), condition: None },
        ),
        ..equipment(
            "Heavy Arbalest",
            cost(&[generic(3)]),
            cost(&[generic(4)]),
            EquipBonus {
                activated_abilities: vec![ActivatedAbility {
                    tap_cost: true,
                    ..act(ManaCost::default(), deal(target_any(), Value::Const(2)))
                }],
                ..Default::default()
            },
        )
    }
}

/// Gate Smasher — {3} Equipment for toughness 4 or greater: +3/+0, trample. Equip {3}.
pub fn gate_smasher() -> CardDefinition {
    CardDefinition {
        attach_only_filter: Some(R::Creature.and(R::ToughnessAtLeast(4))),
        ..equipment(
            "Gate Smasher",
            cost(&[generic(3)]),
            cost(&[generic(3)]),
            EquipBonus { power: 3, keywords: vec![Keyword::Trample], ..Default::default() },
        )
    }
}

/// Inventor's Goggles — {1} Equipment: +1/+2; may jump to an arriving Artificer. Equip {2}.
pub fn inventors_goggles() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl),
                effect: may(
                    "Attach Inventor's Goggles to it?",
                    Effect::Attach { what: Selector::This, to: Selector::TriggerSource },
                ),
            },
            Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::Creature.and(creature_of(CreatureType::Artificer)),
            },
        )],
        ..equipment(
            "Inventor's Goggles",
            cost(&[generic(1)]),
            cost(&[generic(2)]),
            EquipBonus { power: 1, toughness: 2, ..Default::default() },
        )
    }
}

fn wedding_gear(name: &'static str, mana: ManaCost, partner: &'static str, keyword: Keyword) -> CardDefinition {
    equipment(
        name,
        mana,
        cost(&[generic(2)]),
        EquipBonus {
            power: 2,
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                toughness: 2,
                keywords: vec![keyword],
                condition: Some(Predicate::SelectorExists(each(
                    R::HasName(partner.into())
                        .and(R::HasArtifactSubtype(ArtifactSubtype::Equipment))
                        .and(R::AttachedToCreatureYouControl),
                ))),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// Bride's Gown — {1}{W} Equipment: +2/+0, and +0/+2 with first strike beside a worn Groom's Finery. Equip {2}.
pub fn brides_gown() -> CardDefinition {
    wedding_gear(
        "Bride's Gown",
        cost(&[generic(1), w()]),
        "Groom's Finery",
        Keyword::FirstStrike,
    )
}

/// Groom's Finery — {1}{B} Equipment: +2/+0, and +0/+2 with deathtouch beside a worn Bride's Gown. Equip {2}.
pub fn grooms_finery() -> CardDefinition {
    wedding_gear(
        "Groom's Finery",
        cost(&[generic(1), b()]),
        "Bride's Gown",
        Keyword::Deathtouch,
    )
}

/// Rosethorn Halberd — {G} Equipment. ETB: attach to a non-Human creature you control. +2/+1. Equip {5}.
pub fn rosethorn_halberd() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Attach {
            what: Selector::This,
            to: target_filtered(yours(R::Creature.and(creature_of(CreatureType::Human).negate()))),
        })],
        ..equipment(
            "Rosethorn Halberd",
            cost(&[g()]),
            cost(&[generic(5)]),
            EquipBonus { power: 2, toughness: 1, ..Default::default() },
        )
    }
}

/// Relentless Rohirrim — {3}{R} 4/3. ETB: the Ring tempts you.
pub fn relentless_rohirrim() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::RingTempts { who: PlayerRef::You })],
        ..creature("Relentless Rohirrim", cost(&[generic(3), r()]), vec![CreatureType::Human, CreatureType::Knight], 4, 3)
    }
}

/// Putrid Pals — {2}{B/G}{B/G} 3/3 deathtouch; two +1/+1 counters if a permanent left under your control this turn.
pub fn putrid_pals() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, revolt_value(2)),
        ..creature(
            "Putrid Pals",
            cost(&[generic(2), hybrid(Color::Black, Color::Green), hybrid(Color::Black, Color::Green)]),
            vec![CreatureType::Human, CreatureType::Ooze, CreatureType::Mutant],
            3,
            3,
        )
    }
}

fn kicker_grower(name: &'static str, mana: ManaCost, kicker: ManaCost, n: i32, t: CreatureType, pt: (i32, i32)) -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(kicker)],
        enters_with_counters: crate::sets::kicked_counters(n),
        ..creature(name, mana, vec![t], pt.0, pt.1)
    }
}

/// Baloth Gorger — {2}{G}{G} 4/4, kicker {4}: three +1/+1 counters.
pub fn baloth_gorger() -> CardDefinition {
    kicker_grower("Baloth Gorger", cost(&[generic(2), g(), g()]), cost(&[generic(4)]), 3, CreatureType::Beast, (4, 4))
}

/// Pouncing Wurm — {3}{G} 3/3, kicker {2}{G}: three +1/+1 counters and haste.
pub fn pouncing_wurm() -> CardDefinition {
    CardDefinition {
        // "with haste": it enters with the keyword, for good.
        as_enters_effect: Some(when(
            Predicate::SpellWasKicked,
            Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Haste, duration: Duration::Permanent },
        )),
        ..kicker_grower("Pouncing Wurm", cost(&[generic(3), g()]), cost(&[generic(2), g()]), 3, CreatureType::Wurm, (3, 3))
    }
}

/// Kavu Primarch — {3}{G} 3/3 convoke, kicker {4}: four +1/+1 counters.
pub fn kavu_primarch() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(4)])), Keyword::Convoke],
        ..kicker_grower("Kavu Primarch", cost(&[generic(3), g()]), cost(&[generic(4)]), 4, CreatureType::Kavu, (3, 3))
    }
}

/// Shivan Fire — {R} instant, kicker {4}. 2 damage to target creature, 4 if kicked.
pub fn shivan_fire() -> CardDefinition {
    let hit = |n| deal(target_filtered(R::Creature), Value::Const(n));
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(4)]))],
        ..card("Shivan Fire", cost(&[r()]), CardType::Instant, kicked(hit(4), hit(2)))
    }
}

/// Hurloon Battle Hymn — {2}{R} instant, kicker {W}. 4 damage to target creature or planeswalker; kicked, gain 4.
pub fn hurloon_battle_hymn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[w()]))],
        ..card(
            "Hurloon Battle Hymn",
            cost(&[generic(2), r()]),
            CardType::Instant,
            Effect::Seq(vec![
                deal(target_filtered(creature_or_walker()), Value::Const(4)),
                when(Predicate::SpellWasKicked, gain(4)),
            ]),
        )
    }
}

/// Fires of Victory — {1}{R} instant, kicker {2}{U}. Kicked, draw; then damage equal to your hand size.
pub fn fires_of_victory() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), u()]))],
        ..card(
            "Fires of Victory",
            cost(&[generic(1), r()]),
            CardType::Instant,
            Effect::Seq(vec![
                when(Predicate::SpellWasKicked, draw(1)),
                deal(target_filtered(creature_or_walker()), Value::HandSizeOf(PlayerRef::You)),
            ]),
        )
    }
}

fn opponents_discard() -> Effect {
    Effect::Discard { who: opponents(), amount: Value::ONE, random: false }
}

/// Phyrexian Espionage — {2}{U} sorcery, kicker {1}{B}. Draw two; kicked, each opponent discards.
pub fn phyrexian_espionage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), b()]))],
        ..card(
            "Phyrexian Espionage",
            cost(&[generic(2), u()]),
            CardType::Sorcery,
            Effect::Seq(vec![draw(2), when(Predicate::SpellWasKicked, opponents_discard())]),
        )
    }
}

/// Vivid Revival — {4}{G} sorcery. Up to three multicolored cards from your graveyard to hand; exile this.
pub fn vivid_revival() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..card(
            "Vivid Revival",
            cost(&[generic(4), g()]),
            CardType::Sorcery,
            up_to(3, R::Multicolored.from_your_graveyard(), to_hand(Selector::Target(0))),
        )
    }
}

/// Decommission — {2}{W} instant. Destroy target artifact or enchantment. Revolt — gain 3.
pub fn decommission() -> CardDefinition {
    card(
        "Decommission",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy { what: target_filtered(R::Artifact.or(R::Enchantment)) },
            when(Predicate::RevoltActive { who: PlayerRef::You }, gain(3)),
        ]),
    )
}

/// Turn to Slag — {3}{R}{R} sorcery. 5 damage to target creature; destroy all Equipment attached to it.
pub fn turn_to_slag() -> CardDefinition {
    card(
        "Turn to Slag",
        cost(&[generic(3), r(), r()]),
        CardType::Sorcery,
        // Read the gear before the damage: state-based actions wait for the end (CR 608.2), so the order is unobservable.
        Effect::Seq(vec![
            Effect::Destroy {
                what: Selector::MatchingAmong {
                    inner: Arc::new(Selector::AttachedToMe(Arc::new(target_filtered(R::Creature)))),
                    filter: R::HasArtifactSubtype(ArtifactSubtype::Equipment),
                },
            },
            deal(Selector::Target(0), Value::Const(5)),
        ]),
    )
}

/// Death Frenzy — {3}{B}{G} sorcery. All creatures get -2/-2; gain 1 whenever a creature dies this turn.
pub fn death_frenzy() -> CardDefinition {
    card(
        "Death Frenzy",
        cost(&[generic(3), b(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            pump(each(R::Creature), -2, -2),
            Effect::WheneverCreatureDiesThisTurn { filter: R::Creature, body: Box::new(gain(1)) },
        ]),
    )
}

/// Festering March — {3}{B}{B} sorcery. Opponents' creatures get -1/-1; it exiles itself with three time counters.
pub fn festering_march() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Suspend(3, cost(&[generic(2), b()]))],
        exile_on_resolve_time_counters: 3,
        ..card(
            "Festering March",
            cost(&[generic(3), b(), b()]),
            CardType::Sorcery,
            pump(each(R::Creature.and(R::ControlledByOpponent)), -1, -1),
        )
    }
}

/// Sonic Assault — {1}{U}{R} instant, jump-start. Tap target creature; 2 damage to its controller.
pub fn sonic_assault() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::JumpStart],
        ..card(
            "Sonic Assault",
            cost(&[generic(1), u(), r()]),
            CardType::Instant,
            Effect::Seq(vec![
                Effect::Tap { what: target_filtered(R::Creature) },
                deal(Selector::Player(target_controller()), Value::Const(2)),
            ]),
        )
    }
}

/// Geistblast — {2}{R} instant. 2 damage to any target. {2}{U}, exile it from your graveyard: copy your instant or sorcery.
pub fn geistblast() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            ..act(
                cost(&[generic(2), u()]),
                Effect::CopySpellMayChooseTargets {
                    what: target_filtered(R::IsSpellOnStack.and(instant_or_sorcery()).and(R::ControlledByYou)),
                    count: Value::ONE,
                },
            )
        }],
        ..card("Geistblast", cost(&[generic(2), r()]), CardType::Instant, deal(target_any(), Value::Const(2)))
    }
}

/// Thought Distortion — {4}{B}{B} sorcery, uncounterable. Target opponent's noncreature, nonland cards leave hand and graveyard.
pub fn thought_distortion() -> CardDefinition {
    let theirs = |zone| Effect::Exile {
        what: Selector::CardsInZone { who: PlayerRef::Target(0), zone, filter: R::Noncreature.and(R::Nonland) },
    };
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        ..card(
            "Thought Distortion",
            cost(&[generic(4), b(), b()]),
            CardType::Sorcery,
            on_target_opponent(Effect::Seq(vec![
                Effect::RevealHand { who: PlayerRef::Target(0) },
                theirs(Zone::Hand),
                theirs(Zone::Graveyard),
            ])),
        )
    }
}

/// Nimble Larcenist — {W}{U}{B} 2/1 flier. ETB: exile an artifact, instant or sorcery from target opponent's hand.
pub fn nimble_larcenist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(on_target_opponent(Effect::ExileChosenFromHand {
            from: Selector::Player(PlayerRef::Target(0)),
            count: Value::ONE,
            filter: R::Artifact.or(instant_or_sorcery()),
            link_to_source: false,
            face_down: false,
        }))],
        ..creature("Nimble Larcenist", cost(&[w(), u(), b()]), vec![CreatureType::Bird, CreatureType::Rogue], 2, 1)
    }
}

/// Chandra's Defeat — {R} instant. 5 damage to a red creature or planeswalker; if it was a Chandra, you may loot.
pub fn chandras_defeat() -> CardDefinition {
    card(
        "Chandra's Defeat",
        cost(&[r()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_filtered(creature_or_walker().and(R::HasColor(Color::Red))), Value::Const(5)),
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::HasPlaneswalkerType(PlaneswalkerSubtype::Chandra),
                },
                Effect::MayDiscard {
                    description: "Discard a card to draw a card?".into(),
                    count: Value::ONE,
                    then: Box::new(draw(1)),
                    else_: None,
                },
            ),
        ]),
    )
}

/// Jace's Defeat — {1}{U} instant. Counter target blue spell; scry 2 if it was a Jace.
pub fn jaces_defeat() -> CardDefinition {
    let counter = || Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack.and(R::HasColor(Color::Blue))) };
    card(
        "Jace's Defeat",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::HasPlaneswalkerType(PlaneswalkerSubtype::Jace),
            },
            then: Box::new(Effect::Seq(vec![counter(), Effect::Scry { who: PlayerRef::You, amount: Value::Const(2) }])),
            else_: Box::new(counter()),
        },
    )
}

/// Firecannon Blast — {1}{R}{R} sorcery. 3 damage to target creature; Raid — 6 instead.
pub fn firecannon_blast() -> CardDefinition {
    card(
        "Firecannon Blast",
        cost(&[generic(1), r(), r()]),
        CardType::Sorcery,
        deal(target_filtered(R::Creature), Value::Sum(vec![Value::Const(3), raid_value(3)])),
    )
}

/// Shadows' Verdict — {3}{B}{B} sorcery. Exile every creature and planeswalker of mana value 3 or less, graveyards included.
pub fn shadows_verdict() -> CardDefinition {
    let small = || creature_or_walker().and(R::ManaValueAtMost(3));
    card(
        "Shadows' Verdict",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::Exile {
            what: Selector::Both(
                Arc::new(each(small())),
                Arc::new(Selector::CardsInZone { who: PlayerRef::EachPlayer, zone: Zone::Graveyard, filter: small() }),
            ),
        },
    )
}

/// Exploding Borders — {2}{R}{G} sorcery. Fetch a basic tapped; Domain — X damage to target player or planeswalker.
pub fn exploding_borders() -> CardDefinition {
    card(
        "Exploding Borders",
        cost(&[generic(2), r(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Search {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
            },
            deal(target_filtered(R::Player.or(R::Planeswalker)), Value::DomainCount(PlayerRef::You)),
        ]),
    )
}

/// Monomania — {3}{B}{B} sorcery. Target player keeps one card and discards the rest.
pub fn monomania() -> CardDefinition {
    card(
        "Monomania",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::Discard {
                who: Selector::Player(PlayerRef::Target(0)),
                amount: Value::NonNeg(Arc::new(Value::Diff(
                    Arc::new(Value::HandSizeOf(PlayerRef::Target(0))),
                    Arc::new(Value::ONE),
                ))),
                random: false,
            }),
        },
    )
}

/// Spin into Myth — {4}{U} instant. Target creature goes on top of its owner's library, then fateseal 2.
pub fn spin_into_myth() -> CardDefinition {
    card(
        "Spin into Myth",
        cost(&[generic(4), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Move {
                what: target_filtered(R::Creature),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Top },
            },
            Effect::Fateseal { who: PlayerRef::HostileOpponent, amount: Value::Const(2) },
        ]),
    )
}

/// Gang Up — {X}{B} instant, assist. Destroy target creature with power X or less.
pub fn gang_up() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist],
        ..card(
            "Gang Up",
            cost(&[x(), b()]),
            CardType::Instant,
            Effect::Destroy { what: target_filtered(R::Creature.and(R::PowerAtMostXFromCost)) },
        )
    }
}

fn spent(color: Color) -> Predicate {
    Predicate::ManaSpentOfColorAtLeast { color, at_least: 1 }
}

/// Dawnglow Infusion — {X}{G/W} sorcery. Gain X if {G} was spent, and X if {W} was.
pub fn dawnglow_infusion() -> CardDefinition {
    card(
        "Dawnglow Infusion",
        cost(&[x(), hybrid(Color::Green, Color::White)]),
        CardType::Sorcery,
        // X + X with both spent, as one event (ruling 2008-08-01).
        Effect::GainLife {
            who: Selector::You,
            amount: Value::Sum(
                [Color::Green, Color::White]
                    .map(|c| Value::IfPred {
                        pred: Box::new(spent(c)),
                        then: Arc::new(Value::XFromCost),
                        else_: Arc::new(Value::ZERO),
                    })
                    .to_vec(),
            ),
        },
    )
}

/// Moonhold — {2}{R/W} instant. Target player plays no lands this turn ({R}) and casts no creature spells ({W}).
pub fn moonhold() -> CardDefinition {
    card(
        "Moonhold",
        cost(&[generic(2), hybrid(Color::Red, Color::White)]),
        CardType::Instant,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::Seq(vec![
                when(spent(Color::Red), Effect::PlayerCantPlayLandsThisTurn { player: PlayerRef::Target(0) }),
                when(
                    spent(Color::White),
                    Effect::PlayerCantCastMatchingThisTurn { who: PlayerRef::Target(0), filter: R::Creature },
                ),
            ])),
        },
    )
}

/// Sudden Insight — {4}{U}{U} instant. Draw per distinct mana value among nonland cards in your graveyard.
pub fn sudden_insight() -> CardDefinition {
    card(
        "Sudden Insight",
        cost(&[generic(4), u(), u()]),
        CardType::Instant,
        Effect::Draw {
            who: Selector::You,
            amount: Value::DistinctManaValuesInGraveyardMatching { who: PlayerRef::You, filter: R::Nonland },
        },
    )
}

/// Huddle Up — {2}{U} sorcery, assist. Two target players each draw a card.
pub fn huddle_up() -> CardDefinition {
    let one = |slot, filter| Effect::Draw { who: Selector::TargetFiltered { slot, filter }, amount: Value::ONE };
    CardDefinition {
        keywords: vec![Keyword::Assist],
        ..card(
            "Huddle Up",
            cost(&[generic(2), u()]),
            CardType::Sorcery,
            Effect::Seq(vec![one(0, R::Player), one(1, R::Player.and(R::OtherThanTargetSlot(0)))]),
        )
    }
}

/// Seismic Shift — {3}{R} sorcery. Destroy target land; up to two target creatures can't block this turn.
pub fn seismic_shift() -> CardDefinition {
    let hold = |slot, other: Option<u8>| Effect::GrantKeyword {
        what: Selector::TargetFiltered {
            slot,
            filter: match other {
                Some(o) => R::Creature.and(R::OtherThanTargetSlot(o)),
                None => R::Creature,
            },
        },
        keyword: Keyword::CantBlock,
        duration: Duration::EndOfTurn,
    };
    card(
        "Seismic Shift",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::OptionalTargets {
            min: 1,
            body: Box::new(Effect::Seq(vec![
                Effect::Destroy { what: target_filtered(R::Land) },
                hold(1, None),
                hold(2, Some(1)),
            ])),
        },
    )
}

/// Sphinx's Decree — {1}{W} sorcery. Each opponent casts no instants or sorceries during their next turn.
pub fn sphinxs_decree() -> CardDefinition {
    card(
        "Sphinx's Decree",
        cost(&[generic(1), w()]),
        CardType::Sorcery,
        Effect::PlayerCantCastMatchingDuringTheirNextTurn { who: PlayerRef::EachOpponent, filter: instant_or_sorcery() },
    )
}

/// The Fall of Kroog — {4}{R}{R} sorcery. An opponent loses a target land, takes 3, and their creatures take 1 each.
pub fn the_fall_of_kroog() -> CardDefinition {
    card(
        "The Fall of Kroog",
        cost(&[generic(4), r(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            declare_target_opponent(),
            Effect::Destroy {
                what: Selector::TargetFiltered { slot: 1, filter: R::Land.and(R::SameControllerAsTargetSlot(0)) },
            },
            deal(Selector::Player(PlayerRef::Target(0)), Value::Const(3)),
            Effect::DealDamage {
                to: Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature },
                amount: Value::ONE,
            },
        ]),
    )
}

/// Majestic Metamorphosis — {2}{U} instant. Target artifact or creature becomes a 4/4 flying Angel artifact creature; draw.
pub fn majestic_metamorphosis() -> CardDefinition {
    card(
        "Majestic Metamorphosis",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::BecomeCreature {
                what: permanents(R::Artifact.or(R::Creature)),
                power: Value::Const(4),
                toughness: Value::Const(4),
                creature_types: vec![CreatureType::Angel],
                keywords: vec![Keyword::Flying],
                duration: Duration::EndOfTurn,
            },
            Effect::AddCardTypeIndefinitely { what: Selector::Target(0), card_type: CardType::Artifact, until_eot: true },
            draw(1),
        ]),
    )
}

/// Doomfall — {2}{B} sorcery. Target opponent exiles a creature, or you exile a nonland card from their hand.
pub fn doomfall() -> CardDefinition {
    card(
        "Doomfall",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            Effect::TargetPlayerThen {
                filter: R::OpponentPlayer,
                then: Box::new(Effect::PlayerExilesPermanents {
                    who: PlayerRef::Target(0),
                    count: Value::ONE,
                    filter: R::Creature,
                }),
            },
            on_target_opponent(Effect::ExileChosenFromHand {
                from: Selector::Player(PlayerRef::Target(0)),
                count: Value::ONE,
                filter: R::Nonland,
                link_to_source: false,
                face_down: false,
            }),
        ]),
    )
}

/// Split the Party — {3}{U}{U} sorcery. Return half of target player's creatures, rounded up, to hand.
pub fn split_the_party() -> CardDefinition {
    let theirs = || Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature };
    card(
        "Split the Party",
        cost(&[generic(3), u(), u()]),
        CardType::Sorcery,
        Effect::TargetPlayerThen {
            filter: R::Player,
            then: Box::new(Effect::MoveChosen {
                from: theirs(),
                filter: None,
                count: Value::HalvedRoundUp(Arc::new(Value::count(theirs()))),
                up_to: false,
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            }),
        },
    )
}

/// Gift of the Gargantuan — {2}{G} sorcery. Of your top four, a creature card and/or a land card to hand.
pub fn gift_of_the_gargantuan() -> CardDefinition {
    card(
        "Gift of the Gargantuan",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(4),
            pick_filter: Some(R::Creature.or(R::Land)),
            take: Some(Value::Const(2)),
            one_each: vec![R::Creature, R::Land],
            optional: true,
            ..Default::default()
        })),
    )
}
fn end_step_if(cond: Predicate, effect: Effect) -> TriggeredAbility {
    filtered(step(TurnStep::End, EventScope::YourControl, effect), cond)
}

fn opponents_turn_cast(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::Not(Box::new(Predicate::IsTurnOf(PlayerRef::You)))),
        effect,
    }
}

fn powerstone() -> Effect {
    mint(Value::ONE, TokenDefinition { tapped: true, ..crabomination_base::tokens::powerstone_token() })
}

/// Thorntooth Witch — {5}{B} 3/4. Casting a Treefolk: you may give target creature +3/-3.
pub fn thorntooth_witch() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![cast_trigger(
            creature_of(CreatureType::Treefolk),
            up_to(1, R::Creature, pump(Selector::Target(0), 3, -3)),
        )],
        ..creature("Thorntooth Witch", cost(&[generic(5), b()]), vec![CreatureType::Treefolk, CreatureType::Shaman], 3, 4)
    }
}

/// Dreamspoiler Witches — {3}{B} 2/2 flier. Casting on an opponent's turn: you may give target creature -1/-1.
pub fn dreamspoiler_witches() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![opponents_turn_cast(up_to(1, R::Creature, pump(Selector::Target(0), -1, -1)))],
        ..creature("Dreamspoiler Witches", cost(&[generic(3), b()]), vec![CreatureType::Faerie, CreatureType::Wizard], 2, 2)
    }
}

/// Vent Sentinel — {3}{R} 2/4 defender. {1}{R}, {T}: damage to target player or planeswalker per defender you control.
pub fn vent_sentinel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(1), r()]),
                deal(
                    target_filtered(R::Player.or(R::Planeswalker)),
                    Value::count(each(yours(R::Creature.and(R::HasKeyword(Keyword::Defender))))),
                ),
            )
        }],
        ..creature("Vent Sentinel", cost(&[generic(3), r()]), vec![CreatureType::Elemental], 2, 4)
    }
}

fn put_into_graveyard(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::PermanentDied, EventScope::SelfSource), effect }
}

/// Implement of Malice — {2} artifact. {B}, sacrifice, sorcery speed: target player discards. Dies: draw.
pub fn implement_of_malice() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[b()]),
                Effect::Discard { who: target_filtered(R::Player), amount: Value::ONE, random: false },
            )
        }],
        triggered_abilities: vec![put_into_graveyard(draw(1))],
        ..permanent("Implement of Malice", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Retributive Wand — {3} artifact. {3}, {T}: 1 damage to any target. Dies: 5 damage to any target.
pub fn retributive_wand() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(cost(&[generic(3)]), deal(target_any(), Value::ONE))
        }],
        triggered_abilities: vec![put_into_graveyard(deal(target_any(), Value::Const(5)))],
        ..permanent("Retributive Wand", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Domestication — {2}{U}{U} Aura. You control enchanted creature; sacrificed at your end step if its power is 4 or greater.
pub fn domestication() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![control_enchanted()],
        triggered_abilities: vec![end_step_if(
            Predicate::EntityMatches { what: enchanted(), filter: R::PowerAtLeast(4) },
            Effect::SacrificeSource,
        )],
        ..aura("Domestication", cost(&[generic(2), u(), u()]), R::Creature, EquipBonus::default())
    }
}

/// Jaded Sell-Sword — {3}{R} 4/3. ETB, if Treasure mana was spent: first strike and haste.
pub fn jaded_sell_sword() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            etb(Effect::Seq(vec![
                grant_eot(Selector::This, Keyword::FirstStrike),
                grant_eot(Selector::This, Keyword::Haste),
            ])),
            Predicate::ValueAtLeast(Value::TreasureManaSpentToCastSource, Value::ONE),
        )],
        ..creature("Jaded Sell-Sword", cost(&[generic(3), r()]), vec![CreatureType::Dragon, CreatureType::Warrior], 4, 3)
    }
}

/// Thunder Totem — {3} artifact. {T}: {W}. {1}{W}{W}: a 2/2 white Spirit with flying and first strike this turn.
pub fn thunder_totem() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            crate::sets::tap_add(Color::White),
            act(
                cost(&[generic(1), w(), w()]),
                Effect::Seq(vec![
                    Effect::BecomeCreature {
                        what: Selector::This,
                        power: Value::Const(2),
                        toughness: Value::Const(2),
                        creature_types: vec![CreatureType::Spirit],
                        keywords: vec![Keyword::Flying, Keyword::FirstStrike],
                        duration: Duration::EndOfTurn,
                    },
                    Effect::BecomeColor {
                        what: Selector::This,
                        colors: vec![Color::White],
                        duration: Duration::EndOfTurn,
                        additive: false,
                    },
                ]),
            ),
        ],
        ..permanent("Thunder Totem", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Defiler of Souls — {3}{B}{B}{R} 5/5 flier. Each player's upkeep: they sacrifice a monocolored creature.
pub fn defiler_of_souls() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::AnyPlayer,
            Effect::Sacrifice {
                who: Selector::Player(PlayerRef::ActivePlayer),
                count: Value::ONE,
                filter: R::Creature.and(R::Monocolored),
            },
        )],
        ..creature("Defiler of Souls", cost(&[generic(3), b(), b(), r()]), vec![CreatureType::Demon], 5, 5)
    }
}

fn may_tutor(filter: R) -> Effect {
    may(
        "Search your library?",
        Effect::Search { who: PlayerRef::You, filter, to: ZoneDest::Hand(PlayerRef::You) },
    )
}

/// Self-Assembler — {5} 4/4 artifact creature. ETB: you may tutor an Assembly-Worker creature card.
pub fn self_assembler() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![etb(may_tutor(R::Creature.and(creature_of(CreatureType::AssemblyWorker))))],
        ..creature("Self-Assembler", cost(&[generic(5)]), vec![CreatureType::AssemblyWorker], 4, 4)
    }
}

/// Alpine Houndmaster — {R}{W} 2/2. ETB: tutor an Alpine Watchdog and/or an Igneous Cur. Attacks: +1/+0 per other attacker.
pub fn alpine_houndmaster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(may(
                "Search for an Alpine Watchdog and/or an Igneous Cur?",
                Effect::SearchUpToN {
                    who: PlayerRef::You,
                    filter: R::HasName("Alpine Watchdog".into())
                        .or(R::HasName("Igneous Cur".into()))
                        .and(R::NameDiffersFromLastMoved),
                    to: ZoneDest::Hand(PlayerRef::You),
                    count: Value::Const(2),
                },
            )),
            on_attack(Effect::PumpPT {
                what: Selector::This,
                power: Value::count(each(R::Creature.and(R::IsAttacking).and(R::OtherThanSource))),
                toughness: Value::ZERO,
                duration: Duration::EndOfTurn,
            }),
        ],
        ..creature("Alpine Houndmaster", cost(&[r(), w()]), vec![CreatureType::Human, CreatureType::Warrior], 2, 2)
    }
}

/// Sabertooth Mauler — {3}{G} 3/3. Your end step, if a creature died this turn: +1/+1 counter and untap.
pub fn sabertooth_mauler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![end_step_if(
            Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
            Effect::Seq(vec![counters(Selector::This, 1), Effect::Untap { what: Selector::This, up_to: None }]),
        )],
        ..creature("Sabertooth Mauler", cost(&[generic(3), g()]), vec![CreatureType::Cat], 3, 3)
    }
}

/// Ichor Shade — {2}{B} 2/3. Your end step, if an artifact or creature died this turn: +1/+1 counter.
pub fn ichor_shade() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![end_step_if(
            Predicate::Any(vec![
                Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
                Predicate::ValueAtLeast(Value::ArtifactsToGraveyardFromBattlefieldThisTurn, Value::ONE),
            ]),
            counters(Selector::This, 1),
        )],
        ..creature("Ichor Shade", cost(&[generic(2), b()]), vec![CreatureType::Phyrexian, CreatureType::Shade], 2, 3)
    }
}

/// Arbalest Engineers — {1}{R}{G} 2/2. ETB: ping, or a counter with trample and haste, or a tapped Powerstone.
pub fn arbalest_engineers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            deal(target_any(), Value::ONE),
            Effect::Seq(vec![
                counters(target_filtered(R::Creature), 1),
                grant_eot(Selector::Target(0), Keyword::Trample),
                grant_eot(Selector::Target(0), Keyword::Haste),
            ]),
            powerstone(),
        ]))],
        ..creature("Arbalest Engineers", cost(&[generic(1), r(), g()]), vec![CreatureType::Human, CreatureType::Artificer], 2, 2)
    }
}

/// Horned Stoneseeker — {1}{R} 2/2 menace. ETB: a tapped Powerstone. Leaves: sacrifice a Powerstone.
pub fn horned_stoneseeker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![
            etb(powerstone()),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::ONE,
                    filter: R::HasArtifactSubtype(ArtifactSubtype::Powerstone),
                },
            },
        ],
        ..creature("Horned Stoneseeker", cost(&[generic(1), r()]), vec![CreatureType::Lizard], 2, 2)
    }
}

/// Eyes of the Wisent — {1}{G} Kindred Elemental. An opponent's blue spell on your turn: you may make a 4/4 Elemental.
pub fn eyes_of_the_wisent() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Enchantment],
        subtypes: Subtypes { creature_types: vec![CreatureType::Elemental], ..Default::default() },
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::OpponentControl).with_filter(Predicate::All(vec![
                Predicate::CastSpellMatches(R::HasColor(Color::Blue)),
                Predicate::IsTurnOf(PlayerRef::You),
            ])),
            effect: may(
                "Create a 4/4 Elemental?",
                mint(Value::ONE, token("Elemental", 4, 4, vec![Color::Green], vec![CreatureType::Elemental])),
            ),
        }],
        ..permanent("Eyes of the Wisent", cost(&[generic(1), g()]), CardType::Enchantment)
    }
}

/// Balduvian Berserker — {2}{R} 1/3 enlist. Dies: damage equal to its power to any target.
pub fn balduvian_berserker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            enlist(),
            on_dies(deal(target_any(), Value::PowerOf(Arc::new(Selector::This)))),
        ],
        ..creature("Balduvian Berserker", cost(&[generic(2), r()]), vec![CreatureType::Kor, CreatureType::Berserker], 1, 3)
    }
}

/// Hexbane Tortoise — {2}{G} 3/2 ward {2}, enlist.
pub fn hexbane_tortoise() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))],
        triggered_abilities: vec![enlist()],
        ..creature("Hexbane Tortoise", cost(&[generic(2), g()]), vec![CreatureType::Turtle], 3, 2)
    }
}

/// Fin-Clade Fugitives — {5}{G} 7/4, unblockable by power 2 or less. Encore {4}{G}.
pub fn fin_clade_fugitives() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeBlockedByPowerAtMost(2)],
        activated_abilities: vec![encore(cost(&[generic(4), g()]))],
        ..creature(
            "Fin-Clade Fugitives",
            cost(&[generic(5), g()]),
            vec![CreatureType::Elf, CreatureType::Salamander, CreatureType::Rogue],
            7,
            4,
        )
    }
}

/// Utopia Vow — {1}{G} Aura. Enchanted creature can't attack or block and has "{T}: Add one mana of any color."
pub fn utopia_vow() -> CardDefinition {
    aura(
        "Utopia Vow",
        cost(&[generic(1), g()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock],
            activated_abilities: vec![crate::sets::tap_add_any_color()],
            ..Default::default()
        },
    )
}

/// Compulsory Rest — {1}{W} Aura. Enchanted creature can't attack or block and has "{2}, Sacrifice this creature: gain 2".
pub fn compulsory_rest() -> CardDefinition {
    aura(
        "Compulsory Rest",
        cost(&[generic(1), w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock],
            activated_abilities: vec![ActivatedAbility { sac_cost: true, ..act(cost(&[generic(2)]), gain(2)) }],
            ..Default::default()
        },
    )
}

/// Caught in the Brights — {2}{W} Aura. Enchanted creature can't attack or block; exiled when your Vehicle attacks.
pub fn caught_in_the_brights() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::YourControl),
                effect: Effect::Exile { what: enchanted() },
            },
            Predicate::EntityMatches {
                what: Selector::TriggerSource,
                filter: R::HasArtifactSubtype(ArtifactSubtype::Vehicle),
            },
        )],
        ..aura(
            "Caught in the Brights",
            cost(&[generic(2), w()]),
            R::Creature,
            EquipBonus { keywords: vec![Keyword::CantAttack, Keyword::CantBlock], ..Default::default() },
        )
    }
}

fn freezing_aura(name: &'static str, mana: ManaCost, enchant: R) -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Enchanted permanent doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntapGlobal { applies_to: enchanted(), condition: None },
        ),
        ..aura(name, mana, enchant, EquipBonus::default())
    }
}

/// Ice Over — {1}{U} Aura on an artifact or creature: it doesn't untap.
pub fn ice_over() -> CardDefinition {
    freezing_aura("Ice Over", cost(&[generic(1), u()]), R::Artifact.or(R::Creature))
}

/// Bind the Monster — {U} Aura. ETB: tap the creature, which deals its power to you. It doesn't untap.
pub fn bind_the_monster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::Tap { what: enchanted() },
            Effect::DealDamageFrom {
                source: enchanted(),
                to: Selector::You,
                amount: Value::PowerOf(Arc::new(enchanted())),
            },
        ]))],
        ..freezing_aura("Bind the Monster", cost(&[u()]), R::Creature)
    }
}

/// Quiet Disrepair — {1}{G} Aura on an artifact or enchantment. Your upkeep: destroy it, or gain 2.
pub fn quiet_disrepair() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::ChooseMode(vec![Effect::Destroy { what: enchanted() }, gain(2)]),
        )],
        ..aura("Quiet Disrepair", cost(&[generic(1), g()]), R::Artifact.or(R::Enchantment), EquipBonus::default())
    }
}

/// Mishra's Domination — {1}{R} Aura. +2/+2 while you control the creature; otherwise it can't block.
pub fn mishras_domination() -> CardDefinition {
    aura(
        "Mishra's Domination",
        cost(&[generic(1), r()]),
        R::Creature,
        EquipBonus {
            conditional: vec![
                ConditionalEquipBonus {
                    host_filter: R::ControlledByYou,
                    power: 2,
                    toughness: 2,
                    ..Default::default()
                },
                ConditionalEquipBonus {
                    host_filter: R::ControlledByYou.negate(),
                    keywords: vec![Keyword::CantBlock],
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    )
}

/// Blessing — {W}{W} Aura. {W}: enchanted creature gets +1/+1 this turn.
pub fn blessing() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[w()]), pump(enchanted(), 1, 1))],
        ..aura("Blessing", cost(&[w(), w()]), R::Creature, EquipBonus::default())
    }
}

/// Blue Ward — {W} Aura. Protection from blue, which doesn't remove this Aura.
pub fn blue_ward() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Enchanted creature has protection from blue. This effect doesn't remove this Aura.",
            StaticEffect::GrantKeyword { applies_to: enchanted(), keyword: Keyword::Protection(Color::Blue) },
        ),
        ..aura(
            "Blue Ward",
            cost(&[w()]),
            R::Creature,
            EquipBonus { protection_keeps_self: true, ..Default::default() },
        )
    }
}

fn graveyard_shrinker(name: &'static str, mana: ManaCost, mill: Effect, scale: EquipScale) -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mill)],
        ..aura(name, mana, R::Creature, EquipBonus { scale: Some(scale), ..Default::default() })
    }
}

/// Fear of Death — {1}{U} Aura. ETB: mill two. -X/-0, X the cards in your graveyard.
pub fn fear_of_death() -> CardDefinition {
    graveyard_shrinker(
        "Fear of Death",
        cost(&[generic(1), u()]),
        Effect::Mill { who: Selector::You, amount: Value::Const(2) },
        EquipScale { per_power: -1, count_graveyard: Some(R::Any), ..Default::default() },
    )
}

/// Worldsoul Colossus — {X}{G}{W} 0/0 convoke with X +1/+1 counters.
pub fn worldsoul_colossus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, Value::XFromCost),
        ..creature("Worldsoul Colossus", cost(&[x(), g(), w()]), vec![CreatureType::Elemental], 0, 0)
    }
}

/// Alloy Animist — {G} 1/1. {2}{G}: target noncreature artifact you control becomes a 4/4 artifact creature this turn.
pub fn alloy_animist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(2), g()]),
            Effect::BecomeCreature {
                what: target_filtered(yours(R::Artifact.and(R::Noncreature))),
                power: Value::Const(4),
                toughness: Value::Const(4),
                creature_types: vec![],
                keywords: vec![],
                duration: Duration::EndOfTurn,
            },
        )],
        ..creature("Alloy Animist", cost(&[g()]), vec![CreatureType::Human, CreatureType::Druid], 1, 1)
    }
}

/// Ethersworn Shieldmage — {1}{W}{U} 2/2 flash. ETB: prevent all damage to artifact creatures this turn.
pub fn ethersworn_shieldmage() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flash],
        // A rule for the turn: later arrivals too (ruling).
        triggered_abilities: vec![etb(Effect::GrantKeywordToMatchingThisTurn {
            filter: R::Artifact.and(R::Creature),
            keyword: Keyword::PreventDamageFromMatching(std::sync::Arc::new(R::Any)),
        })],
        ..creature(
            "Ethersworn Shieldmage",
            cost(&[generic(1), w(), u()]),
            vec![CreatureType::Vedalken, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// The First Eruption — {2}{R} Saga. I: 1 damage to each nonflier. II: {R}{R}. III: sacrifice a Mountain for 3 to each creature.
pub fn the_first_eruption() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: vec![
            (1, deal(each(R::Creature.and(R::HasKeyword(Keyword::Flying).negate())), Value::ONE)),
            (2, Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Red, Color::Red]) }),
            (
                3,
                when(
                    Predicate::SelectorExists(each(yours(R::Land.and(R::HasLandType(LandType::Mountain))))),
                    Effect::Seq(vec![
                        Effect::Sacrifice {
                            who: Selector::You,
                            count: Value::ONE,
                            filter: R::Land.and(R::HasLandType(LandType::Mountain)),
                        },
                        deal(each(R::Creature), Value::Const(3)),
                    ]),
                ),
            ),
        ],
        ..permanent("The First Eruption", cost(&[generic(2), r()]), CardType::Enchantment)
    }
}

/// Hanweir Watchkeep // Bane of Hanweir — {2}{R} 1/5 defender Werewolf; the 5/5 night side attacks each combat.
pub fn hanweir_watchkeep() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::MustAttack],
            triggered_abilities: vec![werewolf_night_transform()],
            ..back("Bane of Hanweir", vec![Color::Red], vec![CreatureType::Werewolf], 5, 5)
        })),
        ..creature(
            "Hanweir Watchkeep",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Warrior, CreatureType::Werewolf],
            1,
            5,
        )
    }
}

/// Tarkir Duneshaper // Burnished Dunestomper — {W} 1/2. {4}{G/P}, sorcery speed: transform into a 4/3 trampler.
pub fn tarkir_duneshaper() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(cost(&[generic(4), phyrexian(Color::Green)]), Effect::Transform { what: Selector::This })
        }],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Trample],
            ..back(
                "Burnished Dunestomper",
                vec![Color::Green, Color::White],
                vec![CreatureType::Phyrexian, CreatureType::Dog, CreatureType::Warrior],
                4,
                3,
            )
        })),
        ..creature("Tarkir Duneshaper", cost(&[w()]), vec![CreatureType::Dog, CreatureType::Warrior], 1, 2)
    }
}

/// Heir of Falkenrath // Heir to the Night — {1}{B} 2/1. Discard a card, once each turn: transform into a 3/2 flier.
pub fn heir_of_falkenrath() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            once_per_turn: true,
            ..act(ManaCost::default(), Effect::Transform { what: Selector::This })
        }],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Flying],
            ..back("Heir to the Night", vec![Color::Black], vec![CreatureType::Vampire, CreatureType::Berserker], 3, 2)
        })),
        ..creature("Heir of Falkenrath", cost(&[generic(1), b()]), vec![CreatureType::Vampire], 2, 1)
    }
}

/// Chosen of Markov // Markov's Servant — {2}{B} 2/2. {T}, tap an untapped Vampire you control: transform into a 4/4.
pub fn chosen_of_markov() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            tap_other_filter: Some(creature_of(CreatureType::Vampire)),
            ..act(ManaCost::default(), Effect::Transform { what: Selector::This })
        }],
        back_face: Some(Box::new(back("Markov's Servant", vec![Color::Black], vec![CreatureType::Vampire], 4, 4))),
        ..creature("Chosen of Markov", cost(&[generic(2), b()]), vec![CreatureType::Human], 2, 2)
    }
}

/// Guild Thief — {1}{U} 1/1. Combat damage to a player: +1/+1 counter. {3}{U}: unblockable this turn.
pub fn guild_thief() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![hits_player(counters(Selector::This, 1))],
        activated_abilities: vec![act(cost(&[generic(3), u()]), grant_eot(Selector::This, Keyword::Unblockable))],
        ..creature("Guild Thief", cost(&[generic(1), u()]), vec![CreatureType::Orc, CreatureType::Rogue], 1, 1)
    }
}

/// Clockwork Servant — {3} 2/3 artifact creature. Adamant ETB, any one color: draw.
pub fn clockwork_servant() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![filtered(etb(draw(1)), Predicate::SourceCastWithOneColorSpent { at_least: 3 })],
        ..creature("Clockwork Servant", cost(&[generic(3)]), vec![CreatureType::Gnome], 2, 3)
    }
}

/// Tempered Veteran — {1}{W} 1/2. {W}, {T}: a counter on a creature that has one. {4}{W}{W}, {T}: a counter on any.
pub fn tempered_veteran() -> CardDefinition {
    let grow = |mana, filter| ActivatedAbility { tap_cost: true, ..act(mana, counters(target_filtered(filter), 1)) };
    CardDefinition {
        activated_abilities: vec![
            grow(cost(&[w()]), R::Creature.and(R::WithCounter(CounterType::PlusOnePlusOne))),
            grow(cost(&[generic(4), w(), w()]), R::Creature),
        ],
        ..creature("Tempered Veteran", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Knight], 1, 2)
    }
}

/// Nightshade Schemers — {4}{B} 3/2 flier. Kinship — each opponent loses 2.
pub fn nightshade_schemers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![crate::effect::shortcut::kinship(Effect::LoseLife {
            who: opponents(),
            amount: Value::Const(2),
        })],
        ..creature("Nightshade Schemers", cost(&[generic(4), b()]), vec![CreatureType::Faerie, CreatureType::Wizard], 3, 2)
    }
}

/// Darkblade Agent — {1}{U}{B} 2/3. While you've surveilled this turn: deathtouch and a combat-damage draw.
pub fn darkblade_agent() -> CardDefinition {
    let surveilled = || Predicate::SurveiledThisTurn { who: PlayerRef::You };
    CardDefinition {
        static_abilities: ab(
            "As long as you've surveilled this turn, this creature has deathtouch.",
            StaticEffect::PumpSelfIf {
                condition: surveilled(),
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::Deathtouch],
            },
        ),
        triggered_abilities: vec![filtered(hits_player(draw(1)), surveilled())],
        ..creature("Darkblade Agent", cost(&[generic(1), u(), b()]), vec![CreatureType::Human, CreatureType::Assassin], 2, 3)
    }
}

/// Halimar Wavewatch — {1}{U} 0/3, level up {2}. 1-4: 0/6. 5+: 6/6 islandwalk.
pub fn halimar_wavewatch() -> CardDefinition {
    CardDefinition {
        level_bands: vec![
            LevelBand { min: 1, max: Some(4), power: 0, toughness: 6, keywords: vec![] },
            LevelBand {
                min: 5,
                max: None,
                power: 6,
                toughness: 6,
                keywords: vec![Keyword::Landwalk(LandType::Island)],
            },
        ],
        activated_abilities: vec![level_up(cost(&[generic(2)]))],
        ..creature("Halimar Wavewatch", cost(&[generic(1), u()]), vec![CreatureType::Merfolk, CreatureType::Soldier], 0, 3)
    }
}

/// Ire Shaman — {1}{R} 2/1 menace, megamorph {R}. Turned face up: exile your top card; you may play it this turn.
pub fn ire_shaman() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Megamorph(cost(&[r()]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::TurnedFaceUp, EventScope::SelfSource),
            effect: Effect::ExileTopAndGrantMayPlay {
                who: PlayerRef::You,
                count: Value::ONE,
                duration: MayPlayDuration::EndOfThisTurn,
                pay_any_color: false,
                max_mana_value: None,
                pay_own_cost: true,
                uncast_penalty: None,
            },
        }],
        ..creature("Ire Shaman", cost(&[generic(1), r()]), vec![CreatureType::Orc, CreatureType::Shaman], 2, 1)
    }
}

/// Inspiring Bard — {3}{G} 3/3. ETB: target creature gets +2/+2, or gain 3.
pub fn inspiring_bard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![pump(target_filtered(R::Creature), 2, 2), gain(3)]))],
        ..creature("Inspiring Bard", cost(&[generic(3), g()]), vec![CreatureType::Elf, CreatureType::Bard], 3, 3)
    }
}

/// Redcap Heelslasher — {3}{R} 2/3 first strike, backup 1.
pub fn redcap_heelslasher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![backup(1, vec![Keyword::FirstStrike])],
        ..creature("Redcap Heelslasher", cost(&[generic(3), r()]), vec![CreatureType::Goblin, CreatureType::Rogue], 2, 3)
    }
}

/// Scourge Wolf — {R}{R} 2/2 first strike. Delirium — double strike.
pub fn scourge_wolf() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        static_abilities: ab(
            "Delirium — This creature has double strike as long as there are four or more card types among cards in your graveyard.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::DeliriumActive { who: PlayerRef::You },
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::DoubleStrike],
            },
        ),
        ..creature("Scourge Wolf", cost(&[r(), r()]), vec![CreatureType::Wolf, CreatureType::Horror], 2, 2)
    }
}

/// Trigon of Infestation — {4} artifact with three charge counters; {G}{G} adds one, {2} spends one on an infect Insect.
pub fn trigon_of_infestation() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::Charge, Value::Const(3)),
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[g(), g()]),
                    Effect::AddCounter { what: Selector::This, kind: CounterType::Charge, amount: Value::ONE },
                )
            },
            ActivatedAbility {
                tap_cost: true,
                remove_counter_cost: Some((CounterType::Charge, 1)),
                ..act(
                    cost(&[generic(2)]),
                    mint(
                        Value::ONE,
                        TokenDefinition {
                            keywords: vec![Keyword::Infect],
                            ..token("Phyrexian Insect", 1, 1, vec![Color::Green], vec![CreatureType::Phyrexian, CreatureType::Insect])
                        },
                    ),
                )
            },
        ],
        ..permanent("Trigon of Infestation", cost(&[generic(4)]), CardType::Artifact)
    }
}

/// Exuberant Firestoker — {2}{R} 1/1. {T}: {C}. Your end step with a power 5+ creature: you may deal 2 to a player or walker.
pub fn exuberant_firestoker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![end_step_if(
            Predicate::SelectorExists(each(yours(R::Creature.and(R::PowerAtLeast(5))))),
            up_to(1, R::Player.or(R::Planeswalker), deal(Selector::Target(0), Value::Const(2))),
        )],
        activated_abilities: vec![crate::sets::tap_add_colorless()],
        ..creature(
            "Exuberant Firestoker",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Druid, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Rage Nimbus — {2}{R} 5/3 defender, flying. {1}{R}: target creature attacks this turn if able.
pub fn rage_nimbus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying],
        activated_abilities: vec![act(
            cost(&[generic(1), r()]),
            grant_eot(target_filtered(R::Creature), Keyword::MustAttack),
        )],
        ..creature("Rage Nimbus", cost(&[generic(2), r()]), vec![CreatureType::Elemental], 5, 3)
    }
}

/// Mysterious Pathlighter — {2}{W} 2/2 flier. Your creatures with an Adventure enter with an additional +1/+1 counter.
pub fn mysterious_pathlighter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: ab(
            "Each creature you control that has an Adventure enters with an additional +1/+1 counter on it.",
            StaticEffect::MatchingEntersWithExtraCounters {
                filter: R::Creature.and(R::HasAdventure),
                kind: CounterType::PlusOnePlusOne,
                amount: 1,
            },
        ),
        ..creature("Mysterious Pathlighter", cost(&[generic(2), w()]), vec![CreatureType::Faerie], 2, 2)
    }
}

/// Heir of the Ancient Fang — {2}{G} 2/3; enters with a +1/+1 counter if you control a modified creature.
pub fn heir_of_the_ancient_fang() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(
            CounterType::PlusOnePlusOne,
            Value::OneIf(Box::new(Predicate::SelectorExists(each(yours(R::Creature.and(R::IsModified)))))),
        ),
        ..creature("Heir of the Ancient Fang", cost(&[generic(2), g()]), vec![CreatureType::Snake, CreatureType::Samurai], 2, 3)
    }
}

/// Deity of Scars — {B/G}×5 7/7 trample with two -1/-1 counters. {B/G}, remove one: regenerate.
pub fn deity_of_scars() -> CardDefinition {
    let bg = || hybrid(Color::Black, Color::Green);
    CardDefinition {
        keywords: vec![Keyword::Trample],
        enters_with_counters: enters_with(CounterType::MinusOneMinusOne, Value::Const(2)),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::MinusOneMinusOne, 1)),
            ..act(cost(&[bg()]), Effect::Regenerate { what: Selector::This })
        }],
        ..creature(
            "Deity of Scars",
            cost(&[bg(), bg(), bg(), bg(), bg()]),
            vec![CreatureType::Spirit, CreatureType::Avatar],
            7,
            7,
        )
    }
}

/// Phantom Wurm — {4}{G}{G} 2/0 with four +1/+1 counters; damage to it is prevented for a counter.
pub fn phantom_wurm() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, Value::Const(4)),
        static_abilities: ab(
            "Damage to this is prevented; remove a +1/+1 counter instead.",
            StaticEffect::PreventDamageByRemovingCounters {
                kind: CounterType::PlusOnePlusOne,
                single: true,
                even_without: true,
                deal_removed: false,
                or_sacrifice: false,
            },
        ),
        ..creature("Phantom Wurm", cost(&[generic(4), g(), g()]), vec![CreatureType::Wurm, CreatureType::Spirit], 2, 0)
    }
}

/// Apothecary Initiate — {W} 1/1. Whenever a player casts a white spell, you may pay {1} to gain 1.
pub fn apothecary_initiate() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer)
                .with_filter(Predicate::CastSpellMatches(R::HasColor(Color::White))),
            effect: may_pay("Pay {1} to gain 1 life?", cost(&[generic(1)]), gain(1)),
        }],
        ..creature("Apothecary Initiate", cost(&[w()]), vec![CreatureType::Kithkin, CreatureType::Cleric], 1, 1)
    }
}

/// Firefist Adept — {4}{R} 3/3. ETB: damage to an opponent's creature equal to your Wizards.
pub fn firefist_adept() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            opposing(R::Creature),
            Value::count(each(yours(creature_of(CreatureType::Wizard)))),
        ))],
        ..creature("Firefist Adept", cost(&[generic(4), r()]), vec![CreatureType::Human, CreatureType::Wizard], 3, 3)
    }
}

fn grows_if(description: &'static str, condition: Predicate, power: i32, toughness: i32) -> StaticAbility {
    static_ab(description, StaticEffect::PumpSelfIf { condition, power, toughness, keywords: vec![] })
}

/// Shinechaser — {1}{W}{U} 1/1 flying, vigilance; +1/+1 with an artifact, +1/+1 with an enchantment.
pub fn shinechaser() -> CardDefinition {
    let have = |f| Predicate::SelectorExists(each(yours(f)));
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        static_abilities: vec![
            grows_if("+1/+1 as long as you control an artifact.", have(R::Artifact), 1, 1),
            grows_if("+1/+1 as long as you control an enchantment.", have(R::Enchantment), 1, 1),
        ],
        ..creature("Shinechaser", cost(&[generic(1), w(), u()]), vec![CreatureType::Faerie], 1, 1)
    }
}

/// Novice Knight — {W} 2/3 defender; attacks anyway while enchanted or equipped.
pub fn novice_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: ab(
            "As long as this creature is enchanted or equipped, it can attack as though it didn't have defender.",
            StaticEffect::CanAttackIgnoringDefenderWhile {
                condition: Predicate::EntityMatches { what: Selector::This, filter: R::IsEnchanted.or(R::IsEquipped) },
            },
        ),
        ..creature("Novice Knight", cost(&[w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 3)
    }
}

/// Tenured Oilcaster — {3}{B} 2/4 menace; +3/+0 against an eight-card graveyard. Attacks or blocks: each player mills one.
pub fn tenured_oilcaster() -> CardDefinition {
    let mill = || Effect::Mill { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE };
    CardDefinition {
        keywords: vec![Keyword::Menace],
        static_abilities: vec![grows_if(
            "+3/+0 as long as an opponent has eight or more cards in their graveyard.",
            Predicate::ValueAtLeast(Value::GreatestGraveyardSizeAmong(PlayerRef::EachOpponent), Value::Const(8)),
            3,
            0,
        )],
        triggered_abilities: vec![on_attack(mill()), blocks(mill())],
        ..creature("Tenured Oilcaster", cost(&[generic(3), b()]), vec![CreatureType::Phyrexian, CreatureType::Wizard], 2, 4)
    }
}

/// Drift of the Dead — {3}{B} */* defender, sized by the snow lands you control.
pub fn drift_of_the_dead() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        dynamic_pt: Some(DynamicPt::PermanentsControlledMatching {
            base_p: 0,
            base_t: 0,
            filter: Arc::new(R::Land.and(R::IsSnow)),
        }),
        ..creature("Drift of the Dead", cost(&[generic(3), b()]), vec![CreatureType::Wall], 0, 0)
    }
}

/// Shadow Stinger — {2}{B} 1/4. Tap another untapped Rogue: deathtouch. Combat damage to a player mills three.
pub fn shadow_stinger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(creature_of(CreatureType::Rogue)),
            ..act(ManaCost::default(), grant_eot(Selector::This, Keyword::Deathtouch))
        }],
        triggered_abilities: vec![hits_player(Effect::Mill {
            who: Selector::Player(PlayerRef::Triggerer),
            amount: Value::Const(3),
        })],
        ..creature("Shadow Stinger", cost(&[generic(2), b()]), vec![CreatureType::Vampire, CreatureType::Rogue], 1, 4)
    }
}

/// Brass Gnat — {1} 1/1 flying artifact creature that doesn't untap; {1} on your upkeep untaps it.
pub fn brass_gnat() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        static_abilities: ab(
            "This creature doesn't untap during your untap step.",
            StaticEffect::PreventUntap { applies_to: Selector::This },
        ),
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            may_pay(
                "Untap Brass Gnat?",
                cost(&[generic(1)]),
                Effect::Untap { what: Selector::This, up_to: None },
            ),
        )],
        ..creature("Brass Gnat", cost(&[generic(1)]), vec![CreatureType::Insect], 1, 1)
    }
}

/// Kithkeeper — {6}{W} 3/3. Vivid ETB: a 1/1 Kithkin per color among your permanents. Tap three creatures: +3/+0, flying.
pub fn kithkeeper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::DistinctColorsAmong(Arc::new(each(yours(R::Permanent)))),
            token("Kithkin", 1, 1, vec![Color::Green, Color::White], vec![CreatureType::Kithkin]),
        ))],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((R::Creature, 3)),
            ..act(
                ManaCost::default(),
                Effect::Seq(vec![pump(Selector::This, 3, 0), grant_eot(Selector::This, Keyword::Flying)]),
            )
        }],
        ..creature("Kithkeeper", cost(&[generic(6), w()]), vec![CreatureType::Elemental], 3, 3)
    }
}

fn cheat_in(filter: R, haste: bool) -> Effect {
    Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter,
        count: Value::ONE,
        tapped: false,
        haste,
        sacrifice_eot: true,
        return_eot: false,
        then: None,
    }
}

/// Planebound Accomplice — {2}{R} 1/3. {R}: put a planeswalker from hand onto the battlefield until the next end step.
pub fn planebound_accomplice() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[r()]), cheat_in(R::Planeswalker, false))],
        ..creature("Planebound Accomplice", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Wizard], 1, 3)
    }
}

/// Arms Race — {3}{R} enchantment. {3}{R}: put an artifact from hand onto the battlefield with haste until the next end step.
pub fn arms_race() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(3), r()]), cheat_in(R::Artifact, true))],
        ..permanent("Arms Race", cost(&[generic(3), r()]), CardType::Enchantment)
    }
}

/// Illusory Angel — {2}{U} 4/4 flier, castable only after another spell this turn.
pub fn illusory_angel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        cast_condition: Some(Predicate::ValueAtLeast(Value::SpellsCastThisTurn(PlayerRef::You), Value::ONE)),
        ..creature("Illusory Angel", cost(&[generic(2), u()]), vec![CreatureType::Angel, CreatureType::Illusion], 4, 4)
    }
}

/// Personal Sanctuary — {2}{W} enchantment. During your turn, prevent all damage that would be dealt to you.
pub fn personal_sanctuary() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "During your turn, prevent all damage that would be dealt to you.",
            StaticEffect::WhileYourTurn { inner: Box::new(StaticEffect::PreventAllDamageToController) },
        ),
        ..permanent("Personal Sanctuary", cost(&[generic(2), w()]), CardType::Enchantment)
    }
}

/// Skullslither Worm — {3}{B} 3/3. ETB: each opponent discards; two +1/+1 counters for each who can't.
pub fn skullslither_worm() -> CardDefinition {
    CardDefinition {
        // Counted before the discards: an opponent who can't is one with no card in hand then.
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::Times(Arc::new(Value::OpponentsWithHandSizeAtMost(0)), Arc::new(Value::Const(2))),
            },
            opponents_discard(),
        ]))],
        ..creature("Skullslither Worm", cost(&[generic(3), b()]), vec![CreatureType::Worm], 3, 3)
    }
}

/// Vedalken Heretic — {G}{U} 1/1. Damage to an opponent: you may draw.
pub fn vedalken_heretic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealsDamageToPlayer, EventScope::SelfSource),
                effect: may("Draw a card?", draw(1)),
            },
            Predicate::PlayerIsOpponent { who: PlayerRef::TriggerEventPlayer },
        )],
        ..creature("Vedalken Heretic", cost(&[g(), u()]), vec![CreatureType::Vedalken, CreatureType::Rogue], 1, 1)
    }
}

/// Phyrexian Snowcrusher — {6} 6/5 snow artifact creature that attacks each combat. {1}{S}: +1/+0.
pub fn phyrexian_snowcrusher() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::MustAttack],
        activated_abilities: vec![act(cost(&[generic(1), ManaSymbol::Snow]), pump(Selector::This, 1, 0))],
        ..creature(
            "Phyrexian Snowcrusher",
            cost(&[generic(6)]),
            vec![CreatureType::Phyrexian, CreatureType::Juggernaut],
            6,
            5,
        )
    }
}

/// Conductor of Cacophony — {3}{B} 2/1 with two +1/+1 counters. {B}, remove one: 1 damage to each other creature and each player.
pub fn conductor_of_cacophony() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, Value::Const(2)),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
            ..act(
                cost(&[b()]),
                Effect::Seq(vec![
                    deal(each(R::Creature.and(R::OtherThanSource)), Value::ONE),
                    deal(Selector::Player(PlayerRef::EachPlayer), Value::ONE),
                ]),
            )
        }],
        ..creature("Conductor of Cacophony", cost(&[generic(3), b()]), vec![CreatureType::Demon], 2, 1)
    }
}

/// Rimescale Dragon — {5}{R}{R} 5/5 snow flier. {2}{S}: tap target creature and put an ice counter on it; iced creatures don't untap.
pub fn rimescale_dragon() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        keywords: vec![Keyword::Flying],
        static_abilities: ab(
            "Creatures with ice counters on them don't untap during their controllers' untap steps.",
            StaticEffect::PreventUntapGlobal {
                applies_to: each(R::Creature.and(R::WithCounter(CounterType::Ice))),
                condition: None,
            },
        ),
        activated_abilities: vec![act(
            cost(&[generic(2), ManaSymbol::Snow]),
            Effect::Seq(vec![
                Effect::Tap { what: target_filtered(R::Creature) },
                Effect::AddCounter { what: Selector::Target(0), kind: CounterType::Ice, amount: Value::ONE },
            ]),
        )],
        ..creature("Rimescale Dragon", cost(&[generic(5), r(), r()]), vec![CreatureType::Dragon], 5, 5)
    }
}

/// Cloven Casting — {5}{U}{R} enchantment. Casting a multicolored instant or sorcery: {1} to copy it.
pub fn cloven_casting() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![cast_trigger(
            instant_or_sorcery().and(R::Multicolored),
            may_pay(
                "Pay {1} to copy that spell?",
                cost(&[generic(1)]),
                Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: Value::ONE },
            ),
        )],
        ..permanent("Cloven Casting", cost(&[generic(5), u(), r()]), CardType::Enchantment)
    }
}

/// Sorcerer's Broom — {2} 2/1 artifact creature. Sacrificing another permanent: {3} for a token copy of this.
pub fn sorcerers_broom() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentSacrificed, EventScope::YourControl),
                effect: may_pay(
                    "Pay {3} to copy Sorcerer's Broom?",
                    cost(&[generic(3)]),
                    token_copy_of(PlayerRef::You, Value::ONE, Selector::This),
                ),
            },
            Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::OtherThanSource },
        )],
        ..creature("Sorcerer's Broom", cost(&[generic(2)]), vec![CreatureType::Spirit], 2, 1)
    }
}

/// Encumbered Reejerey — {1}{W} 5/4 with three -1/-1 counters; becoming tapped with one removes it.
pub fn encumbered_reejerey() -> CardDefinition {
    CardDefinition {
        enters_with_counters: enters_with(CounterType::MinusOneMinusOne, Value::Const(3)),
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::Tapped, EventScope::SelfSource),
                effect: Effect::RemoveCounter {
                    what: Selector::This,
                    kind: CounterType::MinusOneMinusOne,
                    amount: Value::ONE,
                },
            },
            Predicate::EntityMatches {
                what: Selector::This,
                filter: R::WithCounter(CounterType::MinusOneMinusOne),
            },
        )],
        ..creature("Encumbered Reejerey", cost(&[generic(1), w()]), vec![CreatureType::Merfolk, CreatureType::Soldier], 5, 4)
    }
}

/// Manor Gargoyle — {5} 4/4 defender, indestructible while it has defender. {1}: loses defender, gains flying this turn.
pub fn manor_gargoyle() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        static_abilities: ab(
            "This creature has indestructible as long as it has defender.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::HasKeyword(Keyword::Defender),
                },
                power: 0,
                toughness: 0,
                keywords: vec![Keyword::Indestructible],
            },
        ),
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            Effect::Seq(vec![
                Effect::LoseKeyword {
                    what: Selector::This,
                    keyword: Keyword::Defender,
                    duration: Duration::EndOfTurn,
                },
                grant_eot(Selector::This, Keyword::Flying),
            ]),
        )],
        ..creature("Manor Gargoyle", cost(&[generic(5)]), vec![CreatureType::Gargoyle], 4, 4)
    }
}

/// Deflection — {3}{U} instant. Change the target of target spell with a single target.
pub fn deflection() -> CardDefinition {
    card(
        "Deflection",
        cost(&[generic(3), u()]),
        CardType::Instant,
        Effect::ChangeSpellTarget { what: target_filtered(R::IsSpellOnStack.and(R::SpellWithSingleTarget)) },
    )
}

/// Gloom Sower — {5}{B}{B} 8/6. Each creature that blocks it: its controller loses 2 and you gain 2.
pub fn gloom_sower() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![blocked_by_each(
            R::Any,
            Effect::Seq(vec![
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::TriggerSource))),
                    amount: Value::Const(2),
                },
                gain(2),
            ]),
        )],
        ..creature("Gloom Sower", cost(&[generic(5), b(), b()]), vec![CreatureType::Horror], 8, 6)
    }
}

/// Lashweed Lurker — {8} 5/4 emerge {5}{G}{U}. When cast: you may put target nonland permanent on its owner's library.
pub fn lashweed_lurker() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(emerge(cost(&[generic(5), g(), u()]))),
        triggered_abilities: vec![on_cast(up_to(
            1,
            R::Permanent.and(R::Nonland),
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Top },
            },
        ))],
        ..creature("Lashweed Lurker", cost(&[generic(8)]), vec![CreatureType::Eldrazi, CreatureType::Horror], 5, 4)
    }
}
