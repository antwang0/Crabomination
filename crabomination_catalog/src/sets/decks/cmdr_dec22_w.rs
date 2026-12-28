//! EDHREC-ranked Commander cards no list had yet (ranks 25,980-26,660).
//! Tests in `tests/recent_b/cmdr_dec22_w.rs`.

use std::sync::Arc;

use crate::card::{ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, ConditionalEquipBonus, CounterType, CreatureType, CumulativeUpkeepCost, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility, Zone};
use crate::effect::shortcut::{target_filtered, target_any, evoke, etb, intervening_if, on_attack, revolt_etb, on_dies, werewolf_day_transform, werewolf_night_transform, afflict, choose_one_then, chosen_one};
use crate::effect::{Duration, Effect, LibraryPosition, LookPick, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, ManaSymbol, b, cost, g, generic, hybrid, r, u, w};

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

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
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

fn kicked(then: Effect, otherwise: Effect) -> Effect {
    Effect::If { cond: Predicate::SpellWasKicked, then: Box::new(then), else_: Box::new(otherwise) }
}

fn may_pay(description: &str, mana_cost: ManaCost, body: Effect) -> Effect {
    Effect::MayPay { description: description.into(), mana_cost, body: Box::new(body), else_: None }
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
    }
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

fn permanents(f: R) -> Selector {
    target_filtered(R::Permanent.and(f))
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

fn cast_trigger(filter: R, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::CastSpellMatches(filter)),
        effect,
    }
}

fn creature_or_walker() -> R {
    R::Creature.or(R::Planeswalker)
}

fn end_step_if(cond: Predicate, effect: Effect) -> TriggeredAbility {
    filtered(step(TurnStep::End, EventScope::YourControl, effect), cond)
}

fn grows_if(description: &'static str, condition: Predicate, power: i32, toughness: i32) -> StaticAbility {
    static_ab(description, StaticEffect::PumpSelfIf { condition, power, toughness, keywords: vec![] })
}

fn host_tapped(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::Tapped, EventScope::EnchantedBySource), effect }
}

fn host_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(enchanted()))
}

fn tap(effect: Effect) -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, effect, ..Default::default() }
}

fn delirium() -> Predicate {
    Predicate::DeliriumActive { who: PlayerRef::You }
}

fn controls(f: R) -> Predicate {
    Predicate::SelectorExists(each(yours(f)))
}

fn colored_talisman(name: &'static str, color: Color) -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::AnyPlayer)
                .with_filter(Predicate::CastSpellMatches(R::HasColor(color))),
            effect: may_pay(
                "Pay {3} to untap a permanent?",
                cost(&[generic(3)]),
                Effect::Untap { what: target_filtered(R::Permanent), up_to: None },
            ),
        }],
        ..permanent(name, cost(&[generic(2)]), CardType::Artifact)
    }
}

fn flies(what: Selector) -> Effect {
    grant_eot(what, Keyword::Flying)
}

fn next_upkeep_cantrip() -> Effect {
    Effect::AtNextTurnsUpkeep { body: Box::new(draw(1)) }
}

fn modes(modes: Vec<Effect>) -> Effect {
    Effect::ChooseMode(modes)
}

/// Rimehorn Aurochs — {4}{G} 3/3 trample. Attacks: +1/+0 per other attacking Aurochs. {2}{S}: a creature blocks another this turn if able.
pub fn rimehorn_aurochs() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(Effect::PumpPT {
            what: Selector::This,
            power: Value::count(each(
                creature_of(CreatureType::Aurochs).and(R::IsAttacking).and(R::OtherThanSource),
            )),
            toughness: Value::ZERO,
            duration: Duration::EndOfTurn,
        })],
        activated_abilities: vec![act(
            cost(&[generic(2), ManaSymbol::Snow]),
            Effect::MustBlockTarget {
                blocker: Selector::TargetFiltered { slot: 0, filter: R::Creature },
                attacker: Selector::TargetFiltered { slot: 1, filter: R::Creature },
            },
        )],
        ..creature("Rimehorn Aurochs", cost(&[generic(4), g()]), vec![CreatureType::Aurochs], 3, 3)
    }
}

/// Traitor's Clutch — {4}{B} instant, flashback {1}{B}. A creature gets +1/+0, turns black and gains shadow.
pub fn traitors_clutch() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(1), b()]))],
        ..card(
            "Traitor's Clutch",
            cost(&[generic(4), b()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), 1, 0),
                Effect::BecomeColor {
                    what: Selector::Target(0),
                    colors: vec![Color::Black],
                    duration: Duration::EndOfTurn,
                    additive: false,
                },
                grant_eot(Selector::Target(0), Keyword::Shadow),
            ]),
        )
    }
}

/// Vampire Charmseeker — {6}{U}{B} 3/4 assist flier. ETB: an instant, sorcery or creature card from a graveyard to its owner's hand.
pub fn vampire_charmseeker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist, Keyword::Flying],
        triggered_abilities: vec![etb(to_hand(target_filtered(
            instant_or_sorcery().or(R::Creature).from_any_graveyard(),
        )))],
        ..creature(
            "Vampire Charmseeker",
            cost(&[generic(6), u(), b()]),
            vec![CreatureType::Vampire, CreatureType::Wizard],
            3,
            4,
        )
    }
}

/// Village Ironsmith // Ironfang — {1}{R} 1/1 first strike, the old Werewolf clock to a 3/1.
pub fn village_ironsmith() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![werewolf_day_transform()],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::FirstStrike],
            triggered_abilities: vec![werewolf_night_transform()],
            ..back("Ironfang", vec![Color::Red], vec![CreatureType::Werewolf], 3, 1)
        })),
        ..creature("Village Ironsmith", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Werewolf], 1, 1)
    }
}

/// Walking Wall — {4} 0/6 defender. {3}, once a turn: +3/-1 and it can attack.
pub fn walking_wall() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(
                cost(&[generic(3)]),
                Effect::Seq(vec![
                    pump(Selector::This, 3, -1),
                    Effect::AttackDespiteDefenderThisTurn { what: Selector::This },
                ]),
            )
        }],
        ..creature("Walking Wall", cost(&[generic(4)]), vec![CreatureType::Wall], 0, 6)
    }
}

/// Drifter il-Dal — {U} 2/1 shadow. Your upkeep: {U} or sacrifice it.
pub fn drifter_il_dal() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Shadow],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::SacrificeSourceUnlessPay { cost: cost(&[u()]) },
        )],
        ..creature("Drifter il-Dal", cost(&[u()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 1)
    }
}

/// Gaea's Courser — {4}{G} 4/5. Attacks with three creature cards in your graveyard: draw.
pub fn gaeas_courser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(intervening_if(filtered(
            on_attack(draw(1)),
            Predicate::ValueAtLeast(
                Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Creature },
                Value::Const(3),
            ),
        )))],
        ..creature("Gaea's Courser", cost(&[generic(4), g()]), vec![CreatureType::Centaur, CreatureType::Soldier], 4, 5)
    }
}

/// Chilling Grasp — {2}{U} instant, madness {3}{U}. Tap up to two creatures; they skip their next untap.
pub fn chilling_grasp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Madness(cost(&[generic(3), u()]))],
        ..card(
            "Chilling Grasp",
            cost(&[generic(2), u()]),
            CardType::Instant,
            up_to(
                2,
                R::Creature,
                Effect::Seq(vec![
                    Effect::Tap { what: Selector::Target(0) },
                    Effect::SkipNextUntap { what: Selector::Target(0) },
                ]),
            ),
        )
    }
}

/// Choking Miasma — {1}{B}{B} sorcery, kicker {G}. Kicked: a +1/+1 counter on your creature. All creatures get -2/-2.
pub fn choking_miasma() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[g()]))],
        ..card(
            "Choking Miasma",
            cost(&[generic(1), b(), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                when(
                    Predicate::SpellWasKicked,
                    choose_one_then(each(yours(R::Creature)), PlayerRef::You, counters(chosen_one(), 1)),
                ),
                pump(each(R::Creature), -2, -2),
            ]),
        )
    }
}

/// Demonic Appetite — {B} Aura for your creature: +3/+3. Your upkeep: sacrifice a creature.
pub fn demonic_appetite() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature },
        )],
        ..aura(
            "Demonic Appetite",
            cost(&[b()]),
            yours(R::Creature),
            EquipBonus { power: 3, toughness: 3, ..Default::default() },
        )
    }
}

/// Grixis Grimblade — {U/R}{B} 2/1; +1/+1 and deathtouch beside another multicolored permanent.
pub fn grixis_grimblade() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control another multicolored permanent, this creature gets +1/+1 and has deathtouch.",
            StaticEffect::PumpSelfIf {
                condition: controls(R::Multicolored.and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
                keywords: vec![Keyword::Deathtouch],
            },
        ),
        ..creature(
            "Grixis Grimblade",
            cost(&[hybrid(Color::Blue, Color::Red), b()]),
            vec![CreatureType::Zombie, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Hematite Talisman — {2} artifact. A red spell cast: pay {3} to untap target permanent.
pub fn hematite_talisman() -> CardDefinition {
    colored_talisman("Hematite Talisman", Color::Red)
}

/// Onyx Talisman — {2} artifact. A black spell cast: pay {3} to untap target permanent.
pub fn onyx_talisman() -> CardDefinition {
    colored_talisman("Onyx Talisman", Color::Black)
}

/// When We Were Young — {3}{W} instant. Up to two creatures get +2/+2, and lifelink if you control an artifact and an enchantment.
pub fn when_we_were_young() -> CardDefinition {
    card(
        "When We Were Young",
        cost(&[generic(3), w()]),
        CardType::Instant,
        up_to(
            2,
            R::Creature,
            Effect::Seq(vec![
                pump(Selector::Target(0), 2, 2),
                when(
                    Predicate::All(vec![controls(R::Artifact), controls(R::Enchantment)]),
                    grant_eot(Selector::Target(0), Keyword::Lifelink),
                ),
            ]),
        ),
    )
}

/// Veilborn Ghoul — {4}{B} 4/1 that can't block. A Swamp of yours entering may return it from your graveyard to hand.
pub fn veilborn_ghoul() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::FromYourGraveyard).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: yours(R::HasLandType(LandType::Swamp)),
                },
            ),
            effect: may("Return Veilborn Ghoul to your hand?", to_hand(Selector::This)),
        }],
        ..creature("Veilborn Ghoul", cost(&[generic(4), b()]), vec![CreatureType::Zombie], 4, 1)
    }
}

/// Whispers of Emrakul — {1}{B} sorcery. Target opponent discards a card at random, two under delirium.
pub fn whispers_of_emrakul() -> CardDefinition {
    card(
        "Whispers of Emrakul",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        Effect::Discard {
            who: target_filtered(R::OpponentPlayer),
            amount: Value::Sum(vec![Value::ONE, Value::OneIf(Box::new(delirium()))]),
            random: true,
        },
    )
}

/// Predatory Wurm — {3}{G} 4/4 vigilance, +2/+2 beside a Garruk.
pub fn predatory_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        static_abilities: vec![grows_if(
            "This creature gets +2/+2 as long as you control a Garruk planeswalker.",
            controls(R::HasPlaneswalkerType(PlaneswalkerSubtype::Garruk)),
            2,
            2,
        )],
        ..creature("Predatory Wurm", cost(&[generic(3), g()]), vec![CreatureType::Wurm], 4, 4)
    }
}

/// Fiery Intervention — {4}{R} sorcery. 5 damage to a creature, or destroy an artifact.
pub fn fiery_intervention() -> CardDefinition {
    card(
        "Fiery Intervention",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        modes(vec![
            deal(target_filtered(R::Creature), Value::Const(5)),
            Effect::Destroy { what: target_filtered(R::Artifact) },
        ]),
    )
}

/// Ready to Rumble — {4}{R} sorcery. 5 damage to a creature or planeswalker, or destroy an artifact.
pub fn ready_to_rumble() -> CardDefinition {
    card(
        "Ready to Rumble",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        modes(vec![
            deal(target_filtered(creature_or_walker()), Value::Const(5)),
            Effect::Destroy { what: target_filtered(R::Artifact) },
        ]),
    )
}

/// Twinblade Slasher — {G} 1/1 wither. {1}{G}, once a turn: +2/+2.
pub fn twinblade_slasher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        activated_abilities: vec![ActivatedAbility {
            once_per_turn: true,
            ..act(cost(&[generic(1), g()]), pump(Selector::This, 2, 2))
        }],
        ..creature("Twinblade Slasher", cost(&[g()]), vec![CreatureType::Elf, CreatureType::Warrior], 1, 1)
    }
}

/// Gravebind — {B} instant. A creature can't be regenerated this turn; draw at the next turn's upkeep.
pub fn gravebind() -> CardDefinition {
    card(
        "Gravebind",
        cost(&[b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CantBeRegeneratedThisTurn { what: target_filtered(R::Creature) },
            next_upkeep_cantrip(),
        ]),
    )
}

/// Flare — {2}{R} instant. 1 damage to any target; draw at the next turn's upkeep.
pub fn flare() -> CardDefinition {
    card(
        "Flare",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::Seq(vec![deal(target_any(), Value::ONE), next_upkeep_cantrip()]),
    )
}

/// Foxfire — {2}{G} instant. Untap an attacker and fog it both ways; draw at the next turn's upkeep.
pub fn foxfire() -> CardDefinition {
    card(
        "Foxfire",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Untap { what: target_filtered(R::Creature.and(R::IsAttacking)), up_to: None },
            Effect::PreventAllCombatDamageInvolving { target: Selector::Target(0), this_combat: false },
            next_upkeep_cantrip(),
        ]),
    )
}

/// Stromgald Crusader — {B}{B} 2/1 protection from white. {B}: flying. {B}{B}: +1/+0.
pub fn stromgald_crusader() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Protection(Color::White)],
        activated_abilities: vec![
            act(cost(&[b()]), flies(Selector::This)),
            act(cost(&[b(), b()]), pump(Selector::This, 1, 0)),
        ],
        ..creature("Stromgald Crusader", cost(&[b(), b()]), vec![CreatureType::Zombie, CreatureType::Knight], 2, 1)
    }
}

/// Ruination Rioter — {R}{G} 2/2. Dies: you may deal damage to any target equal to the lands in your graveyard.
pub fn ruination_rioter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(may(
            "Deal damage equal to the land cards in your graveyard?",
            deal(target_any(), Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Land }),
        ))],
        ..creature("Ruination Rioter", cost(&[r(), g()]), vec![CreatureType::Human, CreatureType::Berserker], 2, 2)
    }
}

/// Ruthless Disposal — {4}{B} sorcery, discarding a card and sacrificing a creature. Two creatures get -13/-13.
pub fn ruthless_disposal() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![
            AdditionalCastCost::Discard { count: 1, filter: None },
            AdditionalCastCost::SacrificePermanent { filter: R::Creature, count: 1 },
        ],
        ..card(
            "Ruthless Disposal",
            cost(&[generic(4), b()]),
            CardType::Sorcery,
            Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 2,
                filter: R::Creature,
                effect: Box::new(pump(Selector::Target(0), -13, -13)),
            },
        )
    }
}

/// One-Clown Band — {1}{R} 1/3 artifact creature. {2}{R}: a Robot gets +2/+0.
pub fn one_clown_band() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![act(
            cost(&[generic(2), r()]),
            pump(target_filtered(R::Permanent.and(creature_of(CreatureType::Robot))), 2, 0),
        )],
        ..creature(
            "One-Clown Band",
            cost(&[generic(1), r()]),
            vec![CreatureType::Clown, CreatureType::Robot, CreatureType::Bard],
            1,
            3,
        )
    }
}

/// Kindly Stranger // Demon-Possessed Witch — {2}{B} 2/3. Delirium, {2}{B}: becomes a 4/3 that may destroy a creature.
pub fn kindly_stranger() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            condition: Some(delirium()),
            ..act(cost(&[generic(2), b()]), Effect::Transform { what: Selector::This })
        }],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
                effect: may("Destroy that creature?", Effect::Destroy { what: target_filtered(R::Creature) }),
            }],
            ..back(
                "Demon-Possessed Witch",
                vec![Color::Black],
                vec![CreatureType::Human, CreatureType::Shaman],
                4,
                3,
            )
        })),
        ..creature("Kindly Stranger", cost(&[generic(2), b()]), vec![CreatureType::Human], 2, 3)
    }
}

/// Merciless Eternal — {2}{B} 2/2 afflict 2. {2}{B}, discard a card: +2/+2.
pub fn merciless_eternal() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![afflict(2)],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            ..act(cost(&[generic(2), b()]), pump(Selector::This, 2, 2))
        }],
        ..creature("Merciless Eternal", cost(&[generic(2), b()]), vec![CreatureType::Zombie, CreatureType::Cleric], 2, 2)
    }
}

/// Run Ashore — {4}{U}{U} instant. One or both: a nonland permanent to its owner's choice of library top or bottom; a nonland permanent to hand.
pub fn run_ashore() -> CardDefinition {
    card(
        "Run Ashore",
        cost(&[generic(4), u(), u()]),
        CardType::Instant,
        Effect::ChooseModesCast {
            modes: vec![
                Effect::Move {
                    what: permanents(R::Nonland),
                    to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::OwnerChoice },
                },
                to_hand(permanents(R::Nonland)),
            ],
            min: 1,
            max: 2,
            allow_repeats: false,
        },
    )
}

/// Mystic Meditation — {3}{U} sorcery. Draw three, then discard two cards or a creature card.
pub fn mystic_meditation() -> CardDefinition {
    card(
        "Mystic Meditation",
        cost(&[generic(3), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            draw(3),
            Effect::DiscardUnlessKind { who: PlayerRef::You, count: Value::Const(2), instead: R::Creature },
        ]),
    )
}

/// Jade Guardian — {3}{G} 2/2 hexproof. ETB: a +1/+1 counter on your Merfolk.
pub fn jade_guardian() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Hexproof],
        triggered_abilities: vec![etb(counters(permanents(yours(creature_of(CreatureType::Merfolk))), 1))],
        ..creature("Jade Guardian", cost(&[generic(3), g()]), vec![CreatureType::Merfolk, CreatureType::Shaman], 2, 2)
    }
}

/// Seafloor Stalker — {2}{U} 2/3. {4}{U}, {1} less per party member: +1/+0 and unblockable.
pub fn seafloor_stalker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            cost_reduction_value: Some(Value::PartyCount),
            ..act(
                cost(&[generic(4), u()]),
                Effect::Seq(vec![pump(Selector::This, 1, 0), grant_eot(Selector::This, Keyword::Unblockable)]),
            )
        }],
        ..creature("Seafloor Stalker", cost(&[generic(2), u()]), vec![CreatureType::Merfolk, CreatureType::Rogue], 2, 3)
    }
}

/// Short Circuit — {1}{U} flash Aura for an artifact or creature: a creature gets -3/-0 and loses flying.
pub fn short_circuit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Short Circuit",
            cost(&[generic(1), u()]),
            R::Artifact.or(R::Creature),
            EquipBonus { power: -3, remove_keywords: vec![Keyword::Flying], ..Default::default() },
        )
    }
}

/// Dawnfluke — {3}{W} 0/3 flash, evoke {W}. ETB: prevent the next 3 damage to any target.
pub fn dawnfluke() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        alternative_cost: Some(evoke(cost(&[w()]))),
        triggered_abilities: vec![etb(Effect::PreventNextDamage { target: target_any(), amount: Value::Const(3) })],
        ..creature("Dawnfluke", cost(&[generic(3), w()]), vec![CreatureType::Elemental], 0, 3)
    }
}

/// Glarewielder — {4}{R} 3/1 haste, evoke {1}{R}. ETB: up to two creatures can't block.
pub fn glarewielder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        alternative_cost: Some(evoke(cost(&[generic(1), r()]))),
        triggered_abilities: vec![etb(up_to(2, R::Creature, grant_eot(Selector::Target(0), Keyword::CantBlock)))],
        ..creature("Glarewielder", cost(&[generic(4), r()]), vec![CreatureType::Elemental, CreatureType::Shaman], 3, 1)
    }
}

/// Spore Burst — {3}{G} sorcery. Domain — a 1/1 Saproling per basic land type.
pub fn spore_burst() -> CardDefinition {
    card(
        "Spore Burst",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        mint(
            Value::DomainCount(PlayerRef::You),
            token("Saproling", 1, 1, vec![Color::Green], vec![CreatureType::Saproling]),
        ),
    )
}

/// Merrow Levitator — {3}{U} 2/3. {T}: a creature gains flying. Casting a blue spell may untap it.
pub fn merrow_levitator() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap(flies(target_filtered(R::Creature)))],
        triggered_abilities: vec![cast_trigger(
            R::HasColor(Color::Blue),
            may("Untap Merrow Levitator?", Effect::Untap { what: Selector::This, up_to: None }),
        )],
        ..creature("Merrow Levitator", cost(&[generic(3), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 2, 3)
    }
}

/// Grizzled Angler // Grisly Anglerfish — {2}{U} 2/3. {T}: mill two, flipping beside a colorless creature card into a 4/5 with {6}: opponents' creatures must attack.
pub fn grizzled_angler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap(Effect::Seq(vec![
            Effect::Mill { who: Selector::You, amount: Value::Const(2) },
            when(
                Predicate::SelectorExists(Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: Zone::Graveyard,
                    filter: R::Creature.and(R::Colorless),
                }),
                Effect::Transform { what: Selector::This },
            ),
        ]))],
        back_face: Some(Box::new(CardDefinition {
            activated_abilities: vec![act(cost(&[generic(6)]), Effect::AttackIfAbleThisTurn { who: opponents() })],
            ..back("Grisly Anglerfish", vec![], vec![CreatureType::Eldrazi, CreatureType::Fish], 4, 5)
        })),
        ..creature("Grizzled Angler", cost(&[generic(2), u()]), vec![CreatureType::Human], 2, 3)
    }
}

/// Crimson Muckwader — {1}{R} 2/1, +1/+1 beside a Swamp. {2}{B}: regenerate.
pub fn crimson_muckwader() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![grows_if(
            "This creature gets +1/+1 as long as you control a Swamp.",
            controls(R::HasLandType(LandType::Swamp)),
            1,
            1,
        )],
        activated_abilities: vec![act(cost(&[generic(2), b()]), Effect::Regenerate { what: Selector::This })],
        ..creature("Crimson Muckwader", cost(&[generic(1), r()]), vec![CreatureType::Lizard], 2, 1)
    }
}

/// Fire Urchin — {1}{R} 1/3 trample. Casting an instant or sorcery: +1/+0.
pub fn fire_urchin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![cast_trigger(instant_or_sorcery(), pump(Selector::This, 1, 0))],
        ..creature("Fire Urchin", cost(&[generic(1), r()]), vec![CreatureType::Elemental], 1, 3)
    }
}

/// Salivating Gremlins — {2}{R} 2/3. Your artifact entering: +2/+0 and trample.
pub fn salivating_gremlins() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl),
                effect: Effect::Seq(vec![pump(Selector::This, 2, 0), grant_eot(Selector::This, Keyword::Trample)]),
            },
            Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Artifact },
        )],
        ..creature("Salivating Gremlins", cost(&[generic(2), r()]), vec![CreatureType::Gremlin], 2, 3)
    }
}

/// Dauntless Cathar — {2}{W} 3/2. {1}{W}, exile it from your graveyard, as a sorcery: a flying 1/1 Spirit.
pub fn dauntless_cathar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[generic(1), w()]),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        keywords: vec![Keyword::Flying],
                        ..token("Spirit", 1, 1, vec![Color::White], vec![CreatureType::Spirit])
                    },
                ),
            )
        }],
        ..creature("Dauntless Cathar", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Soldier], 3, 2)
    }
}

/// Thelonite Druid — {2}{G} 1/1. {1}{G}, {T}, sacrifice a creature: your Forests are also 2/3 creatures this turn.
pub fn thelonite_druid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            ..act(
                cost(&[generic(1), g()]),
                Effect::BecomeCreature {
                    what: each(yours(R::HasLandType(LandType::Forest))),
                    power: Value::Const(2),
                    toughness: Value::Const(3),
                    creature_types: vec![],
                    keywords: vec![],
                    duration: Duration::EndOfTurn,
                },
            )
        }],
        ..creature(
            "Thelonite Druid",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Cleric, CreatureType::Druid],
            1,
            1,
        )
    }
}

/// Final Strike — {2}{B}{B} sorcery, sacrificing a creature. Its power in damage to an opponent or planeswalker.
pub fn final_strike() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::SacrificePermanent { filter: R::Creature, count: 1 }],
        ..card(
            "Final Strike",
            cost(&[generic(2), b(), b()]),
            CardType::Sorcery,
            deal(target_filtered(R::OpponentPlayer.or(R::Planeswalker)), Value::SacrificedPower),
        )
    }
}

/// Avalanche Tusker — {2}{G}{U}{R} 6/4. Attacks: a creature the defending player controls blocks it if able.
pub fn avalanche_tusker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::MustBlockTarget {
            blocker: target_filtered(R::Creature.and(R::ControlledByDefendingPlayer)),
            attacker: Selector::This,
        })],
        ..creature(
            "Avalanche Tusker",
            cost(&[generic(2), g(), u(), r()]),
            vec![CreatureType::Elephant, CreatureType::Warrior],
            6,
            4,
        )
    }
}

/// Marrow Chomper — {3}{B}{G} 3/3 devour 2. ETB: 2 life per creature devoured.
pub fn marrow_chomper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Devour(2)],
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Times(Arc::new(Value::DevouredMatching(R::Any)), Arc::new(Value::Const(2))),
        })],
        ..creature("Marrow Chomper", cost(&[generic(3), b(), g()]), vec![CreatureType::Zombie, CreatureType::Lizard], 3, 3)
    }
}

/// Zenith Seeker — {3}{U} 2/2 flier. Cycling or discarding a card: a creature gains flying.
pub fn zenith_seeker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        // A cycled card is discarded (CR 702.29a), so the discard covers both halves.
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CardDiscarded, EventScope::YourControl),
            effect: flies(target_filtered(R::Creature)),
        }],
        ..creature("Zenith Seeker", cost(&[generic(3), u()]), vec![CreatureType::Bird, CreatureType::Wizard], 2, 2)
    }
}

/// Cleaving Skyrider — {2}{W} 2/2 flash flier, kicker {2}{R}. Kicked: damage to any target equal to the attacking creatures.
pub fn cleaving_skyrider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Kicker(cost(&[generic(2), r()])), Keyword::Flying],
        triggered_abilities: vec![intervening_if(filtered(
            etb(deal(target_any(), Value::count(each(R::Creature.and(R::IsAttacking))))),
            Predicate::SpellWasKicked,
        ))],
        ..creature("Cleaving Skyrider", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Warrior], 2, 2)
    }
}

/// Sparkhunter Masticore — {3} 3/4 protection from planeswalkers, discarding a card. {1}: 1 damage to a planeswalker. {3}: indestructible.
pub fn sparkhunter_masticore() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        additional_cast_cost: vec![AdditionalCastCost::Discard { count: 1, filter: None }],
        keywords: vec![Keyword::ProtectionFromCardType(CardType::Planeswalker)],
        activated_abilities: vec![
            act(cost(&[generic(1)]), deal(target_filtered(R::Planeswalker), Value::ONE)),
            act(cost(&[generic(3)]), grant_eot(Selector::This, Keyword::Indestructible)),
        ],
        ..creature("Sparkhunter Masticore", cost(&[generic(3)]), vec![CreatureType::Masticore], 3, 4)
    }
}

/// Curse of Marit Lage — {3}{R}{R} enchantment. ETB: tap all Islands; Islands don't untap.
pub fn curse_of_marit_lage() -> CardDefinition {
    let islands = || each(R::HasLandType(LandType::Island));
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Tap { what: islands() })],
        static_abilities: ab(
            "Islands don't untap during their controllers' untap steps.",
            StaticEffect::PreventUntapGlobal { applies_to: islands(), condition: None },
        ),
        ..permanent("Curse of Marit Lage", cost(&[generic(3), r(), r()]), CardType::Enchantment)
    }
}

/// Erdwal Ripper — {1}{R}{R} 2/1 haste. Combat damage to a player: a +1/+1 counter.
pub fn erdwal_ripper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![hits_player(counters(Selector::This, 1))],
        ..creature("Erdwal Ripper", cost(&[generic(1), r(), r()]), vec![CreatureType::Vampire], 2, 1)
    }
}

/// Tapestry of the Ages — {4} artifact. {2}, {T}, after a noncreature spell this turn: draw.
pub fn tapestry_of_the_ages() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            condition: Some(Predicate::NoncreatureSpellsCastThisTurnAtLeast {
                who: PlayerRef::You,
                at_least: Value::ONE,
            }),
            mana_cost: cost(&[generic(2)]),
            ..tap(draw(1))
        }],
        ..permanent("Tapestry of the Ages", cost(&[generic(4)]), CardType::Artifact)
    }
}

/// Archdemon of Unx — {5}{B}{B} 6/6 flying, trample. Your upkeep: sacrifice a non-Zombie creature, then make a 2/2 Zombie.
pub fn archdemon_of_unx() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::Seq(vec![
                Effect::Sacrifice {
                    who: Selector::You,
                    count: Value::ONE,
                    filter: R::Creature.and(creature_of(CreatureType::Zombie).negate()),
                },
                mint(Value::ONE, token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])),
            ]),
        )],
        ..creature("Archdemon of Unx", cost(&[generic(5), b(), b()]), vec![CreatureType::Demon], 6, 6)
    }
}

/// Firemaw Kavu — {5}{R} 4/2, echo {5}{R}. ETB: 2 damage to a creature. Leaves: 4 damage to a creature.
pub fn firemaw_kavu() -> CardDefinition {
    let scorch = |n| deal(target_filtered(R::Creature), Value::Const(n));
    CardDefinition {
        keywords: vec![Keyword::Echo(cost(&[generic(5), r()]))],
        triggered_abilities: vec![
            etb(scorch(2)),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: scorch(4),
            },
        ],
        ..creature("Firemaw Kavu", cost(&[generic(5), r()]), vec![CreatureType::Kavu], 4, 2)
    }
}

/// Dauntless Unity — {1}{W} instant, kicker {1}{W}. Your creatures get +1/+1, or +2/+1 kicked.
pub fn dauntless_unity() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), w()]))],
        ..card(
            "Dauntless Unity",
            cost(&[generic(1), w()]),
            CardType::Instant,
            kicked(pump(each(yours(R::Creature)), 2, 1), pump(each(yours(R::Creature)), 1, 1)),
        )
    }
}

/// Corrupted Roots — {B} Aura for a Forest or Plains. The land tapping costs its controller 2 life.
pub fn corrupted_roots() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_tapped(Effect::LoseLife {
            who: Selector::Player(host_controller()),
            amount: Value::Const(2),
        })],
        ..aura(
            "Corrupted Roots",
            cost(&[b()]),
            R::HasLandType(LandType::Forest).or(R::HasLandType(LandType::Plains)),
            EquipBonus::default(),
        )
    }
}

/// Swift Kick — {3}{R} instant. Your creature gets +1/+0 and fights one you don't control.
pub fn swift_kick() -> CardDefinition {
    card(
        "Swift Kick",
        cost(&[generic(3), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(yours(R::Creature)), 1, 0),
            Effect::Fight {
                attacker: Selector::Target(0),
                defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
            },
        ]),
    )
}

/// Karfell Kennel-Master — {4}{B} 4/4. ETB: up to two creatures get +1/+0 and indestructible.
pub fn karfell_kennel_master() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            2,
            R::Creature,
            Effect::Seq(vec![
                pump(Selector::Target(0), 1, 0),
                grant_eot(Selector::Target(0), Keyword::Indestructible),
            ]),
        ))],
        ..creature("Karfell Kennel-Master", cost(&[generic(4), b()]), vec![CreatureType::Zombie, CreatureType::Berserker], 4, 4)
    }
}

/// Wasp of the Bitter End — {1}{B} 2/1 flier. Casting a Bolas planeswalker: you may sacrifice it to destroy a creature.
pub fn wasp_of_the_bitter_end() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![cast_trigger(
            R::HasPlaneswalkerType(PlaneswalkerSubtype::Bolas),
            Effect::MaySacrificeSource {
                description: "Sacrifice Wasp of the Bitter End to destroy that creature?".into(),
                then: Box::new(Effect::Destroy { what: target_filtered(R::Creature) }),
                else_: None,
            },
        )],
        ..creature("Wasp of the Bitter End", cost(&[generic(1), b()]), vec![CreatureType::Insect, CreatureType::Horror], 2, 1)
    }
}

/// Furnace Gremlin — {1}{R} 1/2. {1}{R}: +1/+0. Dies: incubate its power.
pub fn furnace_gremlin() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(1), r()]), pump(Selector::This, 1, 0))],
        triggered_abilities: vec![on_dies(Effect::Incubate {
            who: PlayerRef::You,
            amount: Value::PowerOf(Arc::new(Selector::This)),
        })],
        ..creature("Furnace Gremlin", cost(&[generic(1), r()]), vec![CreatureType::Phyrexian, CreatureType::Gremlin], 1, 2)
    }
}

/// Somberwald Spider — {4}{G} 2/4 reach. Morbid — enters with two +1/+1 counters.
pub fn somberwald_spider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        enters_with_counters: enters_with(
            CounterType::PlusOnePlusOne,
            crate::sets::kicked_value(
                Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::ONE },
                2,
            ),
        ),
        ..creature("Somberwald Spider", cost(&[generic(4), g()]), vec![CreatureType::Spider], 2, 4)
    }
}

/// Ragged Recluse // Odious Witch — {1}{B} 2/1. Your end step after a discard flips it to a 3/3 whose attacks drain the defender 1.
pub fn ragged_recluse() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(end_step_if(
            Predicate::DiscardedThisTurn { who: PlayerRef::You },
            Effect::Transform { what: Selector::This },
        ))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![on_attack(Effect::Seq(vec![
                Effect::LoseLife { who: Selector::Player(PlayerRef::DefendingPlayer), amount: Value::ONE },
                gain(1),
            ]))],
            ..back("Odious Witch", vec![Color::Black], vec![CreatureType::Human, CreatureType::Warlock], 3, 3)
        })),
        ..creature("Ragged Recluse", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Peasant], 2, 1)
    }
}

/// Desperate Sentry — {2}{W} 1/2, +3/+0 under delirium. Dies: a 3/2 Eldrazi Horror.
pub fn desperate_sentry() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![grows_if(
            "Delirium — This creature gets +3/+0 as long as there are four or more card types among cards in your graveyard.",
            delirium(),
            3,
            0,
        )],
        triggered_abilities: vec![on_dies(mint(
            Value::ONE,
            token("Eldrazi Horror", 3, 2, vec![], vec![CreatureType::Eldrazi, CreatureType::Horror]),
        ))],
        ..creature("Desperate Sentry", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Soldier], 1, 2)
    }
}

/// Green Scarab — {W} Aura. Green creatures can't block it; +2/+2 while an opponent controls a green permanent.
pub fn green_scarab() -> CardDefinition {
    aura(
        "Green Scarab",
        cost(&[w()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::CantBeBlockedBy(Arc::new(R::HasColor(Color::Green)))],
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                power: 2,
                toughness: 2,
                condition: Some(Predicate::SelectorExists(each(
                    R::Permanent.and(R::HasColor(Color::Green)).and(R::ControlledByOpponent),
                ))),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// Festive Funeral — {4}{B} instant. A creature gets -X/-X, X the cards in your graveyard.
pub fn festive_funeral() -> CardDefinition {
    let less = || Value::Negate(Arc::new(Value::GraveyardSizeOf(PlayerRef::You)));
    card(
        "Festive Funeral",
        cost(&[generic(4), b()]),
        CardType::Instant,
        Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: less(),
            toughness: less(),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Fervent Paincaster — {2}{R} 3/1. {T}: 1 damage to a player or planeswalker. {T}, exert: 1 damage to a creature.
pub fn fervent_paincaster() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap(deal(target_filtered(R::Player.or(R::Planeswalker)), Value::ONE)),
            ActivatedAbility { exert_cost: true, ..tap(deal(target_filtered(R::Creature), Value::ONE)) },
        ],
        ..creature("Fervent Paincaster", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Wizard], 3, 1)
    }
}

/// Illusionary Wall — {4}{U} 7/4 defender, flying, first strike, cumulative upkeep {U}.
pub fn illusionary_wall() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Defender,
            Keyword::Flying,
            Keyword::FirstStrike,
            Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[u()]))),
        ],
        ..creature("Illusionary Wall", cost(&[generic(4), u()]), vec![CreatureType::Illusion, CreatureType::Wall], 7, 4)
    }
}

/// Nath's Elite — {4}{G} 4/2 that everything able must block. ETB: clash; a win is a +1/+1 counter.
pub fn naths_elite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AllMustBlock],
        triggered_abilities: vec![etb(Effect::ClashWithOpponent {
            on_win: Box::new(counters(Selector::This, 1)),
            on_lose: None,
            with: None,
        })],
        ..creature("Nath's Elite", cost(&[generic(4), g()]), vec![CreatureType::Elf, CreatureType::Warrior], 4, 2)
    }
}

/// Lust for War — {2}{R} Aura. The creature attacks each combat, and tapping deals its controller 3.
pub fn lust_for_war() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_tapped(deal(Selector::Player(host_controller()), Value::Const(3)))],
        ..aura(
            "Lust for War",
            cost(&[generic(2), r()]),
            R::Creature,
            EquipBonus { keywords: vec![Keyword::MustAttack], ..Default::default() },
        )
    }
}

/// Sparkspitter — {2}{R} 1/3. {R}, {T}, discard a card: a 3/1 trample, haste Spark Elemental that dies at the end step.
pub fn sparkspitter() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            mana_cost: cost(&[r()]),
            ..tap(mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Trample, Keyword::Haste],
                    triggered_abilities: vec![step(TurnStep::End, EventScope::AnyPlayer, Effect::SacrificeSource)],
                    ..token("Spark Elemental", 3, 1, vec![Color::Red], vec![CreatureType::Elemental])
                },
            ))
        }],
        ..creature("Sparkspitter", cost(&[generic(2), r()]), vec![CreatureType::Elemental, CreatureType::Spellshaper], 1, 3)
    }
}

/// Nivix Barrier — {3}{U} 0/4 flash defender. ETB: an attacker gets -4/-0.
pub fn nivix_barrier() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Defender],
        triggered_abilities: vec![etb(pump(target_filtered(R::Creature.and(R::IsAttacking)), -4, 0))],
        ..creature("Nivix Barrier", cost(&[generic(3), u()]), vec![CreatureType::Illusion, CreatureType::Wall], 0, 4)
    }
}

/// Jetmir's Fixer — {R}{G} 2/2. {R}{G}: +1/+1, or a +1/+1 counter if Treasure mana paid.
pub fn jetmirs_fixer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[r(), g()]),
            Effect::If {
                cond: Predicate::ValueAtLeast(Value::TreasureManaSpentToActivate, Value::ONE),
                then: Box::new(counters(Selector::This, 1)),
                else_: Box::new(pump(Selector::This, 1, 1)),
            },
        )],
        ..creature("Jetmir's Fixer", cost(&[r(), g()]), vec![CreatureType::Cat, CreatureType::Warrior], 2, 2)
    }
}

/// Ghitu Amplifier — {1}{R} 1/2, kicker {2}{U}. Kicked: bounce an opponent's creature. Casting an instant or sorcery: +2/+0.
pub fn ghitu_amplifier() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), u()]))],
        triggered_abilities: vec![
            intervening_if(filtered(etb(to_hand(opposing(R::Creature))), Predicate::SpellWasKicked)),
            cast_trigger(instant_or_sorcery(), pump(Selector::This, 2, 0)),
        ],
        ..creature("Ghitu Amplifier", cost(&[generic(1), r()]), vec![CreatureType::Human, CreatureType::Wizard], 1, 2)
    }
}

/// Obelisk of Alara — {6} artifact. One tap ability a color: 5 life, loot, -2/-2, 3 damage to a player or planeswalker, +4/+4.
pub fn obelisk_of_alara() -> CardDefinition {
    let pays = |pip, effect| ActivatedAbility { mana_cost: cost(&[generic(1), pip]), ..tap(effect) };
    let discard = Effect::Discard { who: Selector::You, amount: Value::ONE, random: false };
    CardDefinition {
        activated_abilities: vec![
            pays(w(), gain(5)),
            pays(u(), Effect::Seq(vec![draw(1), discard])),
            pays(b(), pump(target_filtered(R::Creature), -2, -2)),
            pays(r(), deal(target_filtered(R::Player.or(R::Planeswalker)), Value::Const(3))),
            pays(g(), pump(target_filtered(R::Creature), 4, 4)),
        ],
        ..permanent("Obelisk of Alara", cost(&[generic(6)]), CardType::Artifact)
    }
}

/// Courageous Outrider — {3}{W} 3/4. ETB: a Human card from your top four.
pub fn courageous_outrider() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(4),
            pick_filter: Some(creature_of(CreatureType::Human)),
            optional: true,
            ..Default::default()
        })))],
        ..creature("Courageous Outrider", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Scout], 3, 4)
    }
}

/// Zodiac Dragon — {7}{R}{R} 8/8. Dies: you may return it to your hand.
pub fn zodiac_dragon() -> CardDefinition {
    CardDefinition {
        // "Into your graveyard": a stolen one goes to its owner's.
        triggered_abilities: vec![{
            let mut dies = on_dies(may("Return Zodiac Dragon to your hand?", to_hand(Selector::This)));
            dies.event = dies.event.with_filter(Predicate::EntityMatches { what: Selector::This, filter: R::OwnedByYou });
            dies
        }],
        ..creature("Zodiac Dragon", cost(&[generic(7), r(), r()]), vec![CreatureType::Dragon], 8, 8)
    }
}

/// Mardu Outrider — {1}{B}{B} 5/5, discarding a card.
pub fn mardu_outrider() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::Discard { count: 1, filter: None }],
        ..creature("Mardu Outrider", cost(&[generic(1), b(), b()]), vec![CreatureType::Orc, CreatureType::Warrior], 5, 5)
    }
}

/// Sea Legs — {U} flash Aura: +0/+2 on a Pirate, -2/-0 on anything else.
pub fn sea_legs() -> CardDefinition {
    let pirate = || creature_of(CreatureType::Pirate);
    let when_host = |host_filter, power, toughness| ConditionalEquipBonus {
        host_filter,
        power,
        toughness,
        ..Default::default()
    };
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Sea Legs",
            cost(&[u()]),
            R::Creature,
            EquipBonus {
                conditional: vec![when_host(pirate(), 0, 2), when_host(pirate().negate(), -2, 0)],
                ..Default::default()
            },
        )
    }
}

/// Pious Interdiction — {3}{W} Aura. ETB: gain 2. The creature can't attack or block.
pub fn pious_interdiction() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(gain(2))],
        ..aura(
            "Pious Interdiction",
            cost(&[generic(3), w()]),
            R::Creature,
            EquipBonus { keywords: vec![Keyword::CantAttack, Keyword::CantBlock], ..Default::default() },
        )
    }
}

/// Corpse Traders — {3}{B} 3/3. {2}{B}, sacrifice a creature, as a sorcery: take a card from target opponent's hand.
pub fn corpse_traders() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            ..act(
                cost(&[generic(2), b()]),
                Effect::DiscardChosen {
                    from: target_filtered(R::OpponentPlayer),
                    count: Value::ONE,
                    filter: R::Any,
                },
            )
        }],
        ..creature("Corpse Traders", cost(&[generic(3), b()]), vec![CreatureType::Human, CreatureType::Rogue], 3, 3)
    }
}

/// Brine Shaman — {1}{B} 1/1. {T}, sacrifice a creature: +2/+2. {1}{U}{U}, sacrifice a creature: counter a creature spell.
pub fn brine_shaman() -> CardDefinition {
    let eats = |ability| ActivatedAbility {
        sac_other_filter: Some((R::Creature, 1)),
        sac_other_may_be_source: true,
        ..ability
    };
    CardDefinition {
        activated_abilities: vec![
            eats(tap(pump(target_filtered(R::Creature), 2, 2))),
            eats(act(
                cost(&[generic(1), u(), u()]),
                Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack.and(R::Creature)) },
            )),
        ],
        ..creature(
            "Brine Shaman",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Cleric, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Ceremonial Groundbreaker — {1}{G}{W} Equipment: +2/+1, trample. Equip Citizen {1}, equip {3}.
pub fn ceremonial_groundbreaker() -> CardDefinition {
    CardDefinition {
        equip_filtered_cost: Some((creature_of(CreatureType::Citizen), cost(&[generic(1)]))),
        ..equipment(
            "Ceremonial Groundbreaker",
            cost(&[generic(1), g(), w()]),
            cost(&[generic(3)]),
            EquipBonus { power: 2, toughness: 1, keywords: vec![Keyword::Trample], ..Default::default() },
        )
    }
}

/// Countless Gears Renegade — {1}{W} 2/2. Revolt — ETB: a 1/1 Servo.
pub fn countless_gears_renegade() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![intervening_if(revolt_etb(mint(
            Value::ONE,
            TokenDefinition {
                card_types: vec![CardType::Artifact, CardType::Creature],
                ..token("Servo", 1, 1, vec![], vec![CreatureType::Servo])
            },
        )))],
        ..creature("Countless Gears Renegade", cost(&[generic(1), w()]), vec![CreatureType::Dwarf, CreatureType::Artificer], 2, 2)
    }
}

/// Consign to Dream — {2}{U} instant. A permanent to its owner's hand, or the top of their library if it's red or green.
pub fn consign_to_dream() -> CardDefinition {
    card(
        "Consign to Dream",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::If {
            cond: Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::HasColor(Color::Red).or(R::HasColor(Color::Green)),
            },
            then: Box::new(Effect::Move {
                what: target_filtered(R::Permanent),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Top },
            }),
            else_: Box::new(to_hand(target_filtered(R::Permanent))),
        },
    )
}

/// Strength of Solidarity — {G} sorcery. A +1/+1 counter on your creature per party member.
pub fn strength_of_solidarity() -> CardDefinition {
    card(
        "Strength of Solidarity",
        cost(&[g()]),
        CardType::Sorcery,
        Effect::AddCounter {
            what: target_filtered(yours(R::Creature)),
            kind: CounterType::PlusOnePlusOne,
            amount: Value::PartyCount,
        },
    )
}

/// Cliffrunner Behemoth — {3}{G} 5/3; haste beside a red permanent, lifelink beside a white one.
pub fn cliffrunner_behemoth() -> CardDefinition {
    let has = |description, keyword, color| {
        static_ab(
            description,
            StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition: controls(R::Permanent.and(R::HasColor(color))) },
        )
    };
    CardDefinition {
        static_abilities: vec![
            has("This creature has haste as long as you control a red permanent.", Keyword::Haste, Color::Red),
            has("This creature has lifelink as long as you control a white permanent.", Keyword::Lifelink, Color::White),
        ],
        ..creature("Cliffrunner Behemoth", cost(&[generic(3), g()]), vec![CreatureType::Rhino, CreatureType::Beast], 5, 3)
    }
}

/// Jhessian Balmgiver — {1}{W}{U} 1/1. {T}: prevent the next 1 damage to any target, or make a creature unblockable.
pub fn jhessian_balmgiver() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap(Effect::PreventNextDamage { target: target_any(), amount: Value::ONE }),
            tap(grant_eot(target_filtered(R::Creature), Keyword::Unblockable)),
        ],
        ..creature("Jhessian Balmgiver", cost(&[generic(1), w(), u()]), vec![CreatureType::Human, CreatureType::Cleric], 1, 1)
    }
}

/// Kheru Dreadmaw — {4}{B} 4/4 defender. {1}{G}, sacrifice another creature: gain its toughness.
pub fn kheru_dreadmaw() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            ..act(
                cost(&[generic(1), g()]),
                Effect::GainLife { who: Selector::You, amount: Value::SacrificedToughness },
            )
        }],
        ..creature("Kheru Dreadmaw", cost(&[generic(4), b()]), vec![CreatureType::Zombie, CreatureType::Crocodile], 4, 4)
    }
}

/// Umezawa's Charm — {1}{B} instant. +2/+2, or -1/-1, or gain 2 life.
pub fn umezawas_charm() -> CardDefinition {
    card(
        "Umezawa's Charm",
        cost(&[generic(1), b()]),
        CardType::Instant,
        modes(vec![
            pump(target_filtered(R::Creature), 2, 2),
            pump(target_filtered(R::Creature), -1, -1),
            gain(2),
        ]),
    )
}

/// Strange Augmentation — {B} Aura: +1/+1, and another +2/+2 under delirium.
pub fn strange_augmentation() -> CardDefinition {
    aura(
        "Strange Augmentation",
        cost(&[b()]),
        R::Creature,
        EquipBonus {
            power: 1,
            toughness: 1,
            conditional: vec![ConditionalEquipBonus {
                host_filter: R::Any,
                power: 2,
                toughness: 2,
                condition: Some(delirium()),
                ..Default::default()
            }],
            ..Default::default()
        },
    )
}

/// Castaway's Despair — {3}{U} Aura. ETB: tap the creature. It doesn't untap.
pub fn castaways_despair() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Tap { what: enchanted() })],
        static_abilities: ab(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: enchanted() },
        ),
        ..aura("Castaway's Despair", cost(&[generic(3), u()]), R::Creature, EquipBonus::default())
    }
}

/// Gangrenous Zombies — {1}{B}{B} 2/2. {T}, sacrifice it: 1 damage to everything, 2 beside a snow Swamp.
pub fn gangrenous_zombies() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..tap(deal(
                Selector::Both(Arc::new(each(R::Creature)), Arc::new(Selector::Player(PlayerRef::EachPlayer))),
                Value::Sum(vec![
                    Value::ONE,
                    Value::OneIf(Box::new(controls(R::HasLandType(LandType::Swamp).and(R::IsSnow)))),
                ]),
            ))
        }],
        ..creature("Gangrenous Zombies", cost(&[generic(1), b(), b()]), vec![CreatureType::Zombie], 2, 2)
    }
}

/// Frightful Delusion — {2}{U} instant. Counter a spell unless its controller pays {1}; that player discards a card.
pub fn frightful_delusion() -> CardDefinition {
    card(
        "Frightful Delusion",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: cost(&[generic(1)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
            Effect::Discard { who: Selector::Player(target_controller()), amount: Value::ONE, random: false },
        ]),
    )
}
