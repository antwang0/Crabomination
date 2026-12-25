//! EDHREC-ranked Commander cards no list had yet (ranks 13,000-22,000), fourth
//! batch: small creatures, Auras, tricks and removal. Tests in
//! `tests/recent_b/cmdr_dec22.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, MayPlayDuration,
    SelectionRequirement as R, Selector, StaticAbility, Subtypes, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    bolster, connive, emerge, etb, evoke, evolve, exalted, investigate, on_attack, on_cast, on_dies, renown,
    target_any, target_filtered, unearth,
};
use crate::effect::{
    AttackingTokenCleanup, Duration, Effect, ManaPayload, PlayerRef, Predicate, StaticEffect, Value,
};
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};
use crate::sets::ascend;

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

fn sliver() -> R {
    R::HasCreatureType(CreatureType::Sliver)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn pump(what: Selector, power: Value, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power,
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

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn you_cast(filter: R) -> EventSpec {
    EventSpec::new(EventKind::SpellCast, EventScope::YourControl).with_filter(Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter,
    })
}

fn vehicle(name: &'static str, mana: ManaCost, keywords: Vec<Keyword>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords,
        ..creature(name, mana, vec![], p, t)
    }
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

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

/// "All/Your Slivers have '[ability]'".
fn sliver_ability(applies_to: Selector, description: &'static str, ability: ActivatedAbility) -> Vec<StaticAbility> {
    vec![static_ab(
        description,
        StaticEffect::GrantActivatedAbility {
            applies_to,
            condition: None,
            ability,
        },
    )]
}

/// Blinding Mage — {1}{W} 1/2. {W}, {T}: tap target creature.
pub fn blinding_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w()]),
            tap_cost: true,
            effect: Effect::Tap {
                what: target_filtered(R::Creature),
            },
            ..Default::default()
        }],
        ..creature(
            "Blinding Mage",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            2,
        )
    }
}

/// Living Wall — {4} 0/6. Defender. {1}: regenerate.
pub fn living_wall() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            effect: Effect::Regenerate { what: Selector::This },
            ..Default::default()
        }],
        ..creature("Living Wall", cost(&[generic(4)]), vec![CreatureType::Wall], 0, 6)
    }
}

/// Blood Burglar — {1}{B} 2/2. Lifelink during your turn.
pub fn blood_burglar() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "During your turn, this creature has lifelink.",
            StaticEffect::WhileCondition {
                condition: Predicate::IsTurnOf(PlayerRef::You),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Lifelink,
                }),
            },
        )],
        ..creature(
            "Blood Burglar",
            cost(&[generic(1), b()]),
            vec![CreatureType::Vampire, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Spiketail Drakeling — {1}{U}{U} 2/2. Flying. Sacrifice: counter target spell unless its
/// controller pays {2}.
pub fn spiketail_drakeling() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: cost(&[generic(2)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
            ..Default::default()
        }],
        ..creature(
            "Spiketail Drakeling",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Drake],
            2,
            2,
        )
    }
}

/// Shivan Branch-Burner — {5}{R}{R} 4/4. Convoke, flying, haste.
pub fn shivan_branch_burner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke, Keyword::Flying, Keyword::Haste],
        ..creature(
            "Shivan Branch-Burner",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Dragon],
            4,
            4,
        )
    }
}

/// Infectious Horror — {3}{B} 2/2. Attacks: each opponent loses 2 life.
pub fn infectious_horror() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::LoseLife {
            who: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::Const(2),
        })],
        ..creature(
            "Infectious Horror",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie, CreatureType::Horror],
            2,
            2,
        )
    }
}

/// Gavony Unhallowed — {3}{B} 2/4. Another creature you control dies: a +1/+1 counter.
pub fn gavony_unhallowed() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnotherOfYours),
            effect: counters(Selector::This, 1),
        }],
        ..creature(
            "Gavony Unhallowed",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            2,
            4,
        )
    }
}

/// Briarhorn — {3}{G} 3/3. Flash, evoke {1}{G}. ETB: target creature gets +3/+3.
pub fn briarhorn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        alternative_cost: Some(evoke(cost(&[generic(1), g()]))),
        triggered_abilities: vec![etb(pump(target_filtered(R::Creature), Value::Const(3), 3))],
        ..creature(
            "Briarhorn",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elemental],
            3,
            3,
        )
    }
}

/// Weirded Vampire — {3}{B} 3/3. Madness {2}{B}.
pub fn weirded_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Madness(cost(&[generic(2), b()]))],
        ..creature(
            "Weirded Vampire",
            cost(&[generic(3), b()]),
            vec![CreatureType::Vampire, CreatureType::Horror],
            3,
            3,
        )
    }
}

/// Jousting Dummy — {2} 2/1. {3}: +1/+0.
pub fn jousting_dummy() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            effect: pump(Selector::This, Value::ONE, 0),
            ..Default::default()
        }],
        ..creature(
            "Jousting Dummy",
            cost(&[generic(2)]),
            vec![CreatureType::Scarecrow, CreatureType::Knight],
            2,
            1,
        )
    }
}

/// Wishcoin Crab — {3}{U} 2/5.
pub fn wishcoin_crab() -> CardDefinition {
    creature(
        "Wishcoin Crab",
        cost(&[generic(3), u()]),
        vec![CreatureType::Crab],
        2,
        5,
    )
}

/// Dreadwurm — {4}{B} 5/4. Landfall — indestructible until end of turn.
pub fn dreadwurm() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::LandPlayed, EventScope::YourControl),
            effect: grant_eot(Selector::This, Keyword::Indestructible),
        }],
        ..creature(
            "Dreadwurm",
            cost(&[generic(4), b()]),
            vec![CreatureType::Wurm, CreatureType::Horror],
            5,
            4,
        )
    }
}

/// River Hoopoe — {G}{U} 1/3. Flying. {3}{G}{U}: gain 2 life and draw a card.
pub fn river_hoopoe() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), g(), u()]),
            effect: Effect::Seq(vec![
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(2),
                },
                draw(1),
            ]),
            ..Default::default()
        }],
        ..creature("River Hoopoe", cost(&[g(), u()]), vec![CreatureType::Bird], 1, 3)
    }
}

/// It of the Horrid Swarm — {8} 4/4. Emerge {6}{G}. Cast: two 1/1 green Insects.
pub fn it_of_the_horrid_swarm() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(emerge(cost(&[generic(6), g()]))),
        triggered_abilities: vec![on_cast(mint(
            Value::Const(2),
            token("Insect", 1, 1, vec![Color::Green], vec![CreatureType::Insect]),
        ))],
        ..creature(
            "It of the Horrid Swarm",
            cost(&[generic(8)]),
            vec![CreatureType::Eldrazi, CreatureType::Insect],
            4,
            4,
        )
    }
}

/// Abundant Maw — {8} 6/4. Emerge {6}{B}. Cast: target opponent loses 3 life and you gain 3.
pub fn abundant_maw() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(emerge(cost(&[generic(6), b()]))),
        triggered_abilities: vec![on_cast(Effect::Seq(vec![
            Effect::LoseLife {
                who: target_filtered(R::OpponentPlayer),
                amount: Value::Const(3),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
        ]))],
        ..creature(
            "Abundant Maw",
            cost(&[generic(8)]),
            vec![CreatureType::Eldrazi, CreatureType::Leech],
            6,
            4,
        )
    }
}

/// Blightsoil Druid — {1}{B} 1/2. {T}, pay 1 life: {G}.
pub fn blightsoil_druid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            life_cost: 1,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Green]),
            },
            ..Default::default()
        }],
        ..creature(
            "Blightsoil Druid",
            cost(&[generic(1), b()]),
            vec![CreatureType::Elf, CreatureType::Druid],
            1,
            2,
        )
    }
}

/// Dismissive Pyromancer — {1}{R} 2/2. {R}, {T}, discard a card: draw a card. {2}{R}, {T},
/// sacrifice: 4 damage to target creature.
pub fn dismissive_pyromancer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[r()]),
                tap_cost: true,
                discard_cost: Some((R::Any, 1)),
                effect: draw(1),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(2), r()]),
                tap_cost: true,
                sac_cost: true,
                effect: Effect::DealDamage {
                    to: target_filtered(R::Creature),
                    amount: Value::Const(4),
                },
                ..Default::default()
            },
        ],
        ..creature(
            "Dismissive Pyromancer",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Initiate's Companion — {1}{G} 3/1. Combat damage to a player: untap target creature or land.
pub fn initiates_companion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::Untap {
                what: target_filtered(R::Creature.or(R::Land)),
                up_to: None,
            },
        }],
        ..creature(
            "Initiate's Companion",
            cost(&[generic(1), g()]),
            vec![CreatureType::Cat],
            3,
            1,
        )
    }
}

/// Smelt-Ward Minotaur — {2}{R} 2/3. Casting an instant or sorcery: target creature an opponent
/// controls can't block this turn.
pub fn smelt_ward_minotaur() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))),
            effect: grant_eot(
                target_filtered(R::Creature.and(R::ControlledByOpponent)),
                Keyword::CantBlock,
            ),
        }],
        ..creature(
            "Smelt-Ward Minotaur",
            cost(&[generic(2), r()]),
            vec![CreatureType::Minotaur, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Goblin Battle Jester — {3}{R} 2/2. Casting a red spell: target creature can't block this turn.
pub fn goblin_battle_jester() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::HasColor(Color::Red)),
            effect: grant_eot(target_filtered(R::Creature), Keyword::CantBlock),
        }],
        ..creature(
            "Goblin Battle Jester",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin],
            2,
            2,
        )
    }
}

/// Surly Farrier — {1}{G} 2/2. {T}, as a sorcery: target creature you control gets +1/+1 and
/// vigilance.
pub fn surly_farrier() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sorcery_speed: true,
            effect: Effect::Seq(vec![
                pump(target_filtered(yours(R::Creature)), Value::ONE, 1),
                grant_eot(Selector::Target(0), Keyword::Vigilance),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Surly Farrier",
            cost(&[generic(1), g()]),
            vec![CreatureType::Kithkin, CreatureType::Citizen],
            2,
            2,
        )
    }
}

/// Deeproot Champion — {1}{G} 1/1. Casting a noncreature spell: a +1/+1 counter.
pub fn deeproot_champion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: counters(Selector::This, 1),
        }],
        ..creature(
            "Deeproot Champion",
            cost(&[generic(1), g()]),
            vec![CreatureType::Merfolk, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Gnawing Zombie — {1}{B} 1/3. {1}{B}, sacrifice a creature: target player loses 1 life and you
/// gain 1.
pub fn gnawing_zombie() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            effect: Effect::Seq(vec![
                Effect::LoseLife {
                    who: target_filtered(R::Player),
                    amount: Value::ONE,
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::ONE,
                },
            ]),
            ..Default::default()
        }],
        ..creature(
            "Gnawing Zombie",
            cost(&[generic(1), b()]),
            vec![CreatureType::Zombie],
            1,
            3,
        )
    }
}

/// Jungleborn Pioneer — {2}{G} 2/2. ETB: a 1/1 blue hexproof Merfolk.
pub fn jungleborn_pioneer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::ONE,
            TokenDefinition {
                keywords: vec![Keyword::Hexproof],
                ..token("Merfolk", 1, 1, vec![Color::Blue], vec![CreatureType::Merfolk])
            },
        ))],
        ..creature(
            "Jungleborn Pioneer",
            cost(&[generic(2), g()]),
            vec![CreatureType::Merfolk, CreatureType::Scout],
            2,
            2,
        )
    }
}

/// Offalsnout — {2}{B} 2/2. Flash, evoke {B}. Leaves: exile target card from a graveyard.
pub fn offalsnout() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        alternative_cost: Some(evoke(cost(&[b()]))),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: Effect::Exile {
                what: target_filtered(R::InGraveyard),
            },
        }],
        ..creature(
            "Offalsnout",
            cost(&[generic(2), b()]),
            vec![CreatureType::Elemental],
            2,
            2,
        )
    }
}

/// Moaning Wall — {2}{B} 0/5. Defender, cycling {2}.
pub fn moaning_wall() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Cycling(cost(&[generic(2)]))],
        ..creature(
            "Moaning Wall",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Wall],
            0,
            5,
        )
    }
}

/// Gluttonous Slug — {1}{B} 0/3. Menace, evolve.
pub fn gluttonous_slug() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![evolve()],
        ..creature(
            "Gluttonous Slug",
            cost(&[generic(1), b()]),
            vec![CreatureType::Slug, CreatureType::Horror],
            0,
            3,
        )
    }
}

/// Warclamp Mastiff — {W} 1/1. First strike.
pub fn warclamp_mastiff() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        ..creature("Warclamp Mastiff", cost(&[w()]), vec![CreatureType::Dog], 1, 1)
    }
}

/// Monastery Flock — {2}{U} 0/5. Defender, flying, morph {U}.
pub fn monastery_flock() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying, Keyword::Morph(cost(&[u()]))],
        ..creature(
            "Monastery Flock",
            cost(&[generic(2), u()]),
            vec![CreatureType::Bird],
            0,
            5,
        )
    }
}

/// Jhessian Infiltrator — {G}{U} 2/2. Can't be blocked.
pub fn jhessian_infiltrator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Unblockable],
        ..creature(
            "Jhessian Infiltrator",
            cost(&[g(), u()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Soulblade Djinn — {3}{U}{U} 4/3. Flying. Casting a noncreature spell: your creatures get +1/+1.
pub fn soulblade_djinn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: pump(each(yours(R::Creature)), Value::ONE, 1),
        }],
        ..creature(
            "Soulblade Djinn",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Djinn],
            4,
            3,
        )
    }
}

/// Sage of the Inward Eye — {2}{U}{R}{W} 3/4. Flying. Casting a noncreature spell: your creatures
/// gain lifelink.
pub fn sage_of_the_inward_eye() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: grant_eot(each(yours(R::Creature)), Keyword::Lifelink),
        }],
        ..creature(
            "Sage of the Inward Eye",
            cost(&[generic(2), u(), r(), w()]),
            vec![CreatureType::Djinn, CreatureType::Wizard],
            3,
            4,
        )
    }
}

/// Cliffhaven Sell-Sword — {1}{W} 3/1.
pub fn cliffhaven_sell_sword() -> CardDefinition {
    creature(
        "Cliffhaven Sell-Sword",
        cost(&[generic(1), w()]),
        vec![CreatureType::Kor, CreatureType::Warrior],
        3,
        1,
    )
}

/// Knight of New Benalia — {1}{W} 3/1.
pub fn knight_of_new_benalia() -> CardDefinition {
    creature(
        "Knight of New Benalia",
        cost(&[generic(1), w()]),
        vec![CreatureType::Human, CreatureType::Knight],
        3,
        1,
    )
}

/// Cowl Prowler — {4}{G}{G} 6/6.
pub fn cowl_prowler() -> CardDefinition {
    creature(
        "Cowl Prowler",
        cost(&[generic(4), g(), g()]),
        vec![CreatureType::Wurm],
        6,
        6,
    )
}

/// Alabaster Mage — {1}{W} 2/1. {1}{W}: target creature you control gains lifelink.
pub fn alabaster_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), w()]),
            effect: grant_eot(target_filtered(yours(R::Creature)), Keyword::Lifelink),
            ..Default::default()
        }],
        ..creature(
            "Alabaster Mage",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Falconer Adept — {3}{W} 2/3. Attacks: a tapped and attacking 1/1 flying Bird.
pub fn falconer_adept() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::CreateTokenAttacking {
            who: PlayerRef::You,
            count: Value::ONE,
            definition: Arc::new(TokenDefinition {
                keywords: vec![Keyword::Flying],
                ..token("Bird", 1, 1, vec![Color::White], vec![CreatureType::Bird])
            }),
            cleanup: AttackingTokenCleanup::default(),
            defender: Default::default(),
        })],
        ..creature(
            "Falconer Adept",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Subterranean Scout — {1}{R} 2/1. ETB: target creature with power 2 or less can't be blocked this
/// turn.
pub fn subterranean_scout() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(grant_eot(
            target_filtered(R::Creature.and(R::PowerAtMost(2))),
            Keyword::Unblockable,
        ))],
        ..creature(
            "Subterranean Scout",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Scout],
            2,
            1,
        )
    }
}

/// Weaselback Redcap — {R} 1/1. {1}{R}: +2/+0.
pub fn weaselback_redcap() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            effect: pump(Selector::This, Value::Const(2), 0),
            ..Default::default()
        }],
        ..creature(
            "Weaselback Redcap",
            cost(&[r()]),
            vec![CreatureType::Goblin, CreatureType::Knight],
            1,
            1,
        )
    }
}

/// Raffine's Informant — {1}{W} 2/1. ETB: connives.
pub fn raffines_informant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(connive(1))],
        ..creature(
            "Raffine's Informant",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Duskhunter Bat — {1}{B} 1/1. Bloodthirst 1, flying.
pub fn duskhunter_bat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Bloodthirst(1), Keyword::Flying],
        ..creature(
            "Duskhunter Bat",
            cost(&[generic(1), b()]),
            vec![CreatureType::Bat],
            1,
            1,
        )
    }
}

/// Blistergrub — {2}{B} 2/2. Swampwalk. Dies: each opponent loses 2 life.
pub fn blistergrub() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Swamp)],
        triggered_abilities: vec![on_dies(Effect::LoseLife {
            who: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::Const(2),
        })],
        ..creature(
            "Blistergrub",
            cost(&[generic(2), b()]),
            vec![CreatureType::Phyrexian, CreatureType::Horror],
            2,
            2,
        )
    }
}

/// Hellkite Punisher — {5}{R}{R} 6/6. Flying. {R}: +1/+0.
pub fn hellkite_punisher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            effect: pump(Selector::This, Value::ONE, 0),
            ..Default::default()
        }],
        ..creature(
            "Hellkite Punisher",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Dragon],
            6,
            6,
        )
    }
}

/// Ashnod's Harvester — {2} 3/1. Attacks: exile target card from a graveyard. Unearth {1}{B}.
pub fn ashnods_harvester() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![on_attack(Effect::Exile {
            what: target_filtered(R::InGraveyard),
        })],
        activated_abilities: vec![unearth(cost(&[generic(1), b()]))],
        ..creature(
            "Ashnod's Harvester",
            cost(&[generic(2)]),
            vec![CreatureType::Construct],
            3,
            1,
        )
    }
}

/// Scrapwork Rager — {4} 2/2. ETB: draw a card and lose 1 life. Unearth {3}{B}.
pub fn scrapwork_rager() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            draw(1),
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::ONE,
            },
        ]))],
        activated_abilities: vec![unearth(cost(&[generic(3), b()]))],
        ..creature(
            "Scrapwork Rager",
            cost(&[generic(4)]),
            vec![CreatureType::Phyrexian, CreatureType::Horror],
            2,
            2,
        )
    }
}

/// Elephant-Rat — {1}{B} 1/3. Menace.
pub fn elephant_rat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        ..creature(
            "Elephant-Rat",
            cost(&[generic(1), b()]),
            vec![CreatureType::Elephant, CreatureType::Rat],
            1,
            3,
        )
    }
}

/// Goblin Glory Chaser — {R} 1/1. Renown 1; menace while renowned.
pub fn goblin_glory_chaser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![renown(1)],
        static_abilities: vec![static_ab(
            "As long as this creature is renowned, it has menace.",
            StaticEffect::WhileCondition {
                condition: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::IsRenowned,
                },
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Menace,
                }),
            },
        )],
        ..creature(
            "Goblin Glory Chaser",
            cost(&[r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Imperial Aerosaur — {3}{W} 3/3. Flying. ETB: another target creature you control gets +1/+1 and
/// flying.
pub fn imperial_aerosaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            pump(
                target_filtered(yours(R::Creature.and(R::OtherThanSource))),
                Value::ONE,
                1,
            ),
            grant_eot(Selector::Target(0), Keyword::Flying),
        ]))],
        ..creature(
            "Imperial Aerosaur",
            cost(&[generic(3), w()]),
            vec![CreatureType::Dinosaur],
            3,
            3,
        )
    }
}

/// Ghitu Journeymage — {2}{R} 3/2. ETB: with another Wizard, 2 damage to each opponent.
pub fn ghitu_journeymage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource).with_filter(
                Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Wizard).and(R::OtherThanSource),
                ))),
            ),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(2),
            },
        })],
        ..creature(
            "Ghitu Journeymage",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            3,
            2,
        )
    }
}

/// Mistmeadow Council — {4}{G} 4/3. {1} less with a Kithkin. ETB: draw a card.
pub fn mistmeadow_council() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        static_abilities: vec![static_ab(
            "This spell costs {1} less to cast if you control a Kithkin.",
            StaticEffect::SelfCostReducedIfPredicate {
                condition: Predicate::SelectorExists(each(yours(R::HasCreatureType(CreatureType::Kithkin)))),
                amount: 1,
            },
        )],
        ..creature(
            "Mistmeadow Council",
            cost(&[generic(4), g()]),
            vec![CreatureType::Kithkin, CreatureType::Advisor],
            4,
            3,
        )
    }
}

/// Grotag Night-Runner — {2}{R} 2/3. Combat damage to a player: exile your top card; you may play
/// it this turn.
pub fn grotag_night_runner() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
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
        ..creature(
            "Grotag Night-Runner",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            3,
        )
    }
}

/// Swathcutter Giant — {4}{R}{W} 5/5. Vigilance. Attacks: 1 damage to each creature defending
/// player controls.
pub fn swathcutter_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![on_attack(Effect::DealDamage {
            to: each(R::Creature.and(R::ControlledByDefendingPlayer)),
            amount: Value::ONE,
        })],
        ..creature(
            "Swathcutter Giant",
            cost(&[generic(4), r(), w()]),
            vec![CreatureType::Giant, CreatureType::Soldier],
            5,
            5,
        )
    }
}

/// Zephyr Sprite — {U} 1/1. Flying.
pub fn zephyr_sprite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature("Zephyr Sprite", cost(&[u()]), vec![CreatureType::Faerie], 1, 1)
    }
}

/// Swift Warden — {1}{G}{G} 3/3. Flash. ETB: target Merfolk you control gains hexproof.
pub fn swift_warden() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(grant_eot(
            target_filtered(yours(R::HasCreatureType(CreatureType::Merfolk))),
            Keyword::Hexproof,
        ))],
        ..creature(
            "Swift Warden",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Timid Shieldbearer — {1}{W} 2/2. {4}{W}: your creatures get +1/+1.
pub fn timid_shieldbearer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4), w()]),
            effect: pump(each(yours(R::Creature)), Value::ONE, 1),
            ..Default::default()
        }],
        ..creature(
            "Timid Shieldbearer",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kithkin, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Thraxodemon — {1}{B} 2/2. {3}, {T}, sacrifice another creature or artifact: draw a card.
pub fn thraxodemon() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            tap_cost: true,
            sac_other_filter: Some((R::Creature.or(R::Artifact).and(R::OtherThanSource), 1)),
            effect: draw(1),
            ..Default::default()
        }],
        ..creature("Thraxodemon", cost(&[generic(1), b()]), vec![CreatureType::Demon], 2, 2)
    }
}

/// Skittering Heartstopper — {B} 1/2. {B}: deathtouch until end of turn.
pub fn skittering_heartstopper() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[b()]),
            effect: grant_eot(Selector::This, Keyword::Deathtouch),
            ..Default::default()
        }],
        ..creature(
            "Skittering Heartstopper",
            cost(&[b()]),
            vec![CreatureType::Insect],
            1,
            2,
        )
    }
}

/// Lone Missionary — {1}{W} 2/1. ETB: gain 4 life.
pub fn lone_missionary() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(4),
        })],
        ..creature(
            "Lone Missionary",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kor, CreatureType::Monk],
            2,
            1,
        )
    }
}

/// Arashin Cleric — {1}{W} 1/3. ETB: gain 3 life.
pub fn arashin_cleric() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Arashin Cleric",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            3,
        )
    }
}

/// Nocturnal Feeder — {2}{B} 2/1. Flying. Dies: each opponent loses 2 life and you gain 2.
pub fn nocturnal_feeder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(Effect::Seq(vec![
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(2),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]))],
        ..creature(
            "Nocturnal Feeder",
            cost(&[generic(2), b()]),
            vec![CreatureType::Vampire, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Loch Dragon — {U/R}{U/R}{U/R}{U/R} 3/2. Flying. Enters or attacks: you may discard a card to
/// draw one.
pub fn loch_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(Effect::MayDiscard {
                description: "Discard a card to draw a card?".into(),
                count: Value::ONE,
                then: Box::new(draw(1)),
                else_: None,
            }),
            on_attack(Effect::MayDiscard {
                description: "Discard a card to draw a card?".into(),
                count: Value::ONE,
                then: Box::new(draw(1)),
                else_: None,
            }),
        ],
        ..creature(
            "Loch Dragon",
            cost(&[
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
                hybrid(Color::Blue, Color::Red),
            ]),
            vec![CreatureType::Dragon],
            3,
            2,
        )
    }
}

/// Blighted Bat — {2}{B} 2/1. Flying. {1}: haste.
pub fn blighted_bat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            effect: grant_eot(Selector::This, Keyword::Haste),
            ..Default::default()
        }],
        ..creature(
            "Blighted Bat",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Bat],
            2,
            1,
        )
    }
}

/// Accursed Horde — {3}{B} 3/3. {1}{B}: target attacking Zombie gains indestructible.
pub fn accursed_horde() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            effect: grant_eot(
                target_filtered(R::HasCreatureType(CreatureType::Zombie).and(R::IsAttacking)),
                Keyword::Indestructible,
            ),
            ..Default::default()
        }],
        ..creature(
            "Accursed Horde",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            3,
            3,
        )
    }
}

/// Soldier of Fortune — {R} 1/1. {R}, {T}: target player shuffles their library.
pub fn soldier_of_fortune() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            tap_cost: true,
            effect: Effect::TargetPlayerThen {
                filter: R::Player,
                then: Box::new(Effect::ShuffleLibrary {
                    who: PlayerRef::Target(0),
                }),
            },
            ..Default::default()
        }],
        ..creature(
            "Soldier of Fortune",
            cost(&[r()]),
            vec![CreatureType::Human, CreatureType::Mercenary],
            1,
            1,
        )
    }
}

/// Dragon-Style Twins — {3}{R}{R} 3/3. Double strike, prowess.
pub fn dragon_style_twins() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike, Keyword::Prowess],
        ..creature(
            "Dragon-Style Twins",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Human, CreatureType::Monk],
            3,
            3,
        )
    }
}

/// Sighted-Caste Sorcerer — {1}{W} 1/1. Exalted. {U}: shroud.
pub fn sighted_caste_sorcerer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exalted()],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            effect: grant_eot(Selector::This, Keyword::Shroud),
            ..Default::default()
        }],
        ..creature(
            "Sighted-Caste Sorcerer",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Wizard, CreatureType::Sorcerer],
            1,
            1,
        )
    }
}

/// Avacynian Priest — {1}{W} 1/2. {1}, {T}: tap target non-Human creature.
pub fn avacynian_priest() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            effect: Effect::Tap {
                what: target_filtered(R::Creature.and(R::HasCreatureType(CreatureType::Human).negate())),
            },
            ..Default::default()
        }],
        ..creature(
            "Avacynian Priest",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            2,
        )
    }
}

/// Armored Skaab — {2}{U} 1/4. ETB: mill four cards.
pub fn armored_skaab() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Mill {
            who: Selector::You,
            amount: Value::Const(4),
        })],
        ..creature(
            "Armored Skaab",
            cost(&[generic(2), u()]),
            vec![CreatureType::Zombie, CreatureType::Warrior],
            1,
            4,
        )
    }
}

/// Anointed Chorister — {W} 1/1. Lifelink. {4}{W}: +3/+3.
pub fn anointed_chorister() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4), w()]),
            effect: pump(Selector::This, Value::Const(3), 3),
            ..Default::default()
        }],
        ..creature(
            "Anointed Chorister",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Snubhorn Sentry — {W} 0/3. Ascend; +3/+0 with the city's blessing.
pub fn snubhorn_sentry() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            ascend(),
            static_ab(
                "This creature gets +3/+0 as long as you have the city's blessing.",
                StaticEffect::WhileCondition {
                    condition: Predicate::HasCityBlessing { who: PlayerRef::You },
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: Selector::This,
                        power: 3,
                        toughness: 0,
                    }),
                },
            ),
        ],
        ..creature("Snubhorn Sentry", cost(&[w()]), vec![CreatureType::Dinosaur], 0, 3)
    }
}

/// Spitting Sliver — {4}{B} 3/3. All Sliver creatures have first strike.
pub fn spitting_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "All Sliver creatures have first strike.",
            StaticEffect::GrantKeyword {
                applies_to: each(sliver().and(R::Creature)),
                keyword: Keyword::FirstStrike,
            },
        )],
        ..creature(
            "Spitting Sliver",
            cost(&[generic(4), b()]),
            vec![CreatureType::Sliver],
            3,
            3,
        )
    }
}

/// Psionic Sliver — {4}{U} 2/2. All Sliver creatures have "{T}: This creature deals 2 damage to any
/// target and 3 damage to itself."
pub fn psionic_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: sliver_ability(
            each(sliver().and(R::Creature)),
            "All Sliver creatures have \"{T}: This creature deals 2 damage to any target and 3 damage to itself.\"",
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::DealDamage {
                        to: target_any(),
                        amount: Value::Const(2),
                    },
                    Effect::DealDamage {
                        to: Selector::This,
                        amount: Value::Const(3),
                    },
                ]),
                ..Default::default()
            },
        ),
        ..creature(
            "Psionic Sliver",
            cost(&[generic(4), u()]),
            vec![CreatureType::Sliver],
            2,
            2,
        )
    }
}

/// Barbed Battlegear — {3} artifact. Equipment, equip {2}: +4/-1.
pub fn barbed_battlegear() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            power: 4,
            toughness: -1,
            ..Default::default()
        }),
        ..permanent("Barbed Battlegear", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Vanquisher's Axe — {1} artifact. Equipment, equip {2}: +2/+0.
pub fn vanquishers_axe() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus {
            power: 2,
            ..Default::default()
        }),
        ..permanent("Vanquisher's Axe", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Dusk Legion Dreadnought — {5} 4/6 Vehicle, crew 2. Vigilance.
pub fn dusk_legion_dreadnought() -> CardDefinition {
    vehicle(
        "Dusk Legion Dreadnought",
        cost(&[generic(5)]),
        vec![Keyword::Vigilance, Keyword::Crew(2)],
        4,
        6,
    )
}

/// Funeral Longboat — {2} 3/3 Vehicle, crew 1. Vigilance.
pub fn funeral_longboat() -> CardDefinition {
    vehicle(
        "Funeral Longboat",
        cost(&[generic(2)]),
        vec![Keyword::Vigilance, Keyword::Crew(1)],
        3,
        3,
    )
}

/// Crook of Condemnation — {2} artifact. {1}, {T}: exile target card from a graveyard. {1}, exile
/// this: exile all graveyards.
pub fn crook_of_condemnation() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                tap_cost: true,
                effect: Effect::Exile {
                    what: target_filtered(R::InGraveyard),
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                exile_self_cost: true,
                effect: Effect::ExileAllGraveyards {
                    filter: None,
                    opponents_only: false,
                },
                ..Default::default()
            },
        ],
        ..permanent("Crook of Condemnation", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Implement of Examination — {3} artifact. {U}, sacrifice: draw a card. Put into a graveyard from
/// the battlefield: draw a card.
pub fn implement_of_examination() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentDied, EventScope::SelfSource),
            effect: draw(1),
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            sac_cost: true,
            effect: draw(1),
            ..Default::default()
        }],
        ..permanent("Implement of Examination", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Gift of Granite — {W} Aura. Flash. +0/+2.
pub fn gift_of_granite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Gift of Granite",
            cost(&[w()]),
            R::Creature,
            EquipBonus {
                toughness: 2,
                ..Default::default()
            },
        )
    }
}

/// Oakenform — {2}{G} Aura. +3/+3.
pub fn oakenform() -> CardDefinition {
    aura(
        "Oakenform",
        cost(&[generic(2), g()]),
        R::Creature,
        EquipBonus {
            power: 3,
            toughness: 3,
            ..Default::default()
        },
    )
}

/// Knight's Pledge — {1}{W} Aura. +2/+2.
pub fn knights_pledge() -> CardDefinition {
    aura(
        "Knight's Pledge",
        cost(&[generic(1), w()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 2,
            ..Default::default()
        },
    )
}

/// Gruesome Deformity — {B} Aura. Intimidate.
pub fn gruesome_deformity() -> CardDefinition {
    aura(
        "Gruesome Deformity",
        cost(&[b()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::Intimidate],
            ..Default::default()
        },
    )
}

/// Dark Favor — {1}{B} Aura. +3/+1. ETB: lose 1 life.
pub fn dark_favor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LoseLife {
            who: Selector::You,
            amount: Value::ONE,
        })],
        ..aura(
            "Dark Favor",
            cost(&[generic(1), b()]),
            R::Creature,
            EquipBonus {
                power: 3,
                toughness: 1,
                ..Default::default()
            },
        )
    }
}

/// Call to Serve — {1}{W} Aura. On a nonblack creature: +1/+2, flying, and an Angel as well.
pub fn call_to_serve() -> CardDefinition {
    aura(
        "Call to Serve",
        cost(&[generic(1), w()]),
        R::Creature.and(R::HasColor(Color::Black).negate()),
        EquipBonus {
            power: 1,
            toughness: 2,
            keywords: vec![Keyword::Flying],
            add_creature_types: vec![CreatureType::Angel],
            ..Default::default()
        },
    )
}

/// Oath of the Ancient Wood — {2}{G} enchantment. This or another enchantment of yours enters: you
/// may put a +1/+1 counter on target creature.
pub fn oath_of_the_ancient_wood() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Enchantment,
                },
            ),
            effect: Effect::MayDo {
                description: "Put a +1/+1 counter on target creature?".into(),
                body: Box::new(counters(target_filtered(R::Creature), 1)),
            },
        }],
        ..permanent(
            "Oath of the Ancient Wood",
            cost(&[generic(2), g()]),
            CardType::Enchantment,
        )
    }
}

/// Consume the Meek — {3}{B}{B} instant. Destroy each creature of mana value 3 or less, without
/// regeneration.
pub fn consume_the_meek() -> CardDefinition {
    card(
        "Consume the Meek",
        cost(&[generic(3), b(), b()]),
        CardType::Instant,
        Effect::DestroyNoRegen {
            what: each(R::Creature.and(R::ManaValueAtMost(3))),
        },
    )
}

/// Virulent Swipe — {B} instant. Rebound. Target creature gets +2/+0 and deathtouch.
pub fn virulent_swipe() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Rebound],
        ..card(
            "Virulent Swipe",
            cost(&[b()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), Value::Const(2), 0),
                grant_eot(Selector::Target(0), Keyword::Deathtouch),
            ]),
        )
    }
}

/// Crippling Chill — {2}{U} instant. Tap target creature; it skips its next untap. Draw a card.
pub fn crippling_chill() -> CardDefinition {
    card(
        "Crippling Chill",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Tap {
                what: target_filtered(R::Creature),
            },
            Effect::SkipNextUntap {
                what: Selector::Target(0),
            },
            draw(1),
        ]),
    )
}

/// Daring Escape — {R} instant. Target creature gets +1/+0 and first strike; scry 1.
pub fn daring_escape() -> CardDefinition {
    card(
        "Daring Escape",
        cost(&[r()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::ONE, 0),
            grant_eot(Selector::Target(0), Keyword::FirstStrike),
            Effect::Scry {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        ]),
    )
}

/// Incandescent Aria — {R}{G}{W} sorcery. 3 damage to each nontoken creature.
pub fn incandescent_aria() -> CardDefinition {
    card(
        "Incandescent Aria",
        cost(&[r(), g(), w()]),
        CardType::Sorcery,
        Effect::DealDamage {
            to: each(R::Creature.and(R::NotToken)),
            amount: Value::Const(3),
        },
    )
}

/// Sovereign's Bite — {1}{B} sorcery. Target player loses 3 life and you gain 3.
pub fn sovereigns_bite() -> CardDefinition {
    card(
        "Sovereign's Bite",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::LoseLife {
                who: target_filtered(R::Player),
                amount: Value::Const(3),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Thunderous Wrath — {4}{R}{R} instant. 5 damage to any target. Miracle {R}.
pub fn thunderous_wrath() -> CardDefinition {
    CardDefinition {
        miracle: Some(cost(&[r()])),
        ..card(
            "Thunderous Wrath",
            cost(&[generic(4), r(), r()]),
            CardType::Instant,
            Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(5),
            },
        )
    }
}

/// Take Vengeance — {1}{W} sorcery. Destroy target tapped creature.
pub fn take_vengeance() -> CardDefinition {
    card(
        "Take Vengeance",
        cost(&[generic(1), w()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Creature.and(R::Tapped)),
        },
    )
}

/// Hideous End — {1}{B}{B} instant. Destroy target nonblack creature; its controller loses 2 life.
pub fn hideous_end() -> CardDefinition {
    card(
        "Hideous End",
        cost(&[generic(1), b(), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(
                    R::Creature.and(R::HasColor(Color::Black).negate()),
                ),
            },
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Cleaver Riot — {4}{R} sorcery. Your creatures gain double strike.
pub fn cleaver_riot() -> CardDefinition {
    card(
        "Cleaver Riot",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        grant_eot(each(yours(R::Creature)), Keyword::DoubleStrike),
    )
}

/// Chill of Foreboding — {2}{U} sorcery. Each player mills five. Flashback {7}{U}.
pub fn chill_of_foreboding() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(7), u()]))],
        ..card(
            "Chill of Foreboding",
            cost(&[generic(2), u()]),
            CardType::Sorcery,
            Effect::Mill {
                who: Selector::Player(PlayerRef::EachPlayer),
                amount: Value::Const(5),
            },
        )
    }
}

/// Butcher's Glee — {2}{B} instant. Target creature gets +3/+0 and lifelink; regenerate it.
pub fn butchers_glee() -> CardDefinition {
    card(
        "Butcher's Glee",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(3), 0),
            grant_eot(Selector::Target(0), Keyword::Lifelink),
            Effect::Regenerate {
                what: Selector::Target(0),
            },
        ]),
    )
}

/// Necrobite — {2}{B} instant. Target creature gains deathtouch; regenerate it.
pub fn necrobite() -> CardDefinition {
    card(
        "Necrobite",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            grant_eot(target_filtered(R::Creature), Keyword::Deathtouch),
            Effect::Regenerate {
                what: Selector::Target(0),
            },
        ]),
    )
}

/// Weight of Memory — {3}{U}{U} sorcery. Draw three; target player mills three.
pub fn weight_of_memory() -> CardDefinition {
    card(
        "Weight of Memory",
        cost(&[generic(3), u(), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            draw(3),
            Effect::Mill {
                who: target_filtered(R::Player),
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Spell Syphon — {1}{U} instant. Counter target spell unless its controller pays {1} per blue
/// permanent you control.
pub fn spell_syphon() -> CardDefinition {
    card(
        "Spell Syphon",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::CounterUnlessPaid {
            what: target_filtered(R::IsSpellOnStack),
            mana_cost: ManaCost::default(),
            exile: false,
            extra_generic: Some(Value::CountOf(Arc::new(each(yours(R::HasColor(Color::Blue)))))),
            if_paid: None,
        },
    )
}

/// Cursebreak — {1}{W} instant. Destroy target enchantment and gain 2 life.
pub fn cursebreak() -> CardDefinition {
    card(
        "Cursebreak",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Enchantment),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Mammoth Growth — {2}{G} instant. Target creature gets +4/+4. Foretell {G}.
pub fn mammoth_growth() -> CardDefinition {
    CardDefinition {
        foretell_cost: Some(cost(&[g()])),
        ..card(
            "Mammoth Growth",
            cost(&[generic(2), g()]),
            CardType::Instant,
            pump(target_filtered(R::Creature), Value::Const(4), 4),
        )
    }
}

/// Fate Forgotten — {2}{W} instant. Exile target artifact or enchantment.
pub fn fate_forgotten() -> CardDefinition {
    card(
        "Fate Forgotten",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::Exile {
            what: target_filtered(R::Artifact.or(R::Enchantment)),
        },
    )
}

/// Deal Gone Bad — {3}{B} instant. Target creature gets -3/-3; target player mills three.
pub fn deal_gone_bad() -> CardDefinition {
    card(
        "Deal Gone Bad",
        cost(&[generic(3), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(-3), -3),
            Effect::Mill {
                who: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Player,
                },
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Reckless Air Strike — {R} sorcery. 3 damage to target flyer, or destroy target artifact.
pub fn reckless_air_strike() -> CardDefinition {
    card(
        "Reckless Air Strike",
        cost(&[r()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))),
                amount: Value::Const(3),
            },
            Effect::Destroy {
                what: target_filtered(R::Artifact),
            },
        ]),
    )
}

/// Harsh Scrutiny — {B} sorcery. Take a creature card from target opponent's hand; scry 1.
pub fn harsh_scrutiny() -> CardDefinition {
    card(
        "Harsh Scrutiny",
        cost(&[b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DiscardChosen {
                from: target_filtered(R::OpponentPlayer),
                count: Value::ONE,
                filter: R::Creature,
            },
            Effect::Scry {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        ]),
    )
}

/// Abzan Advantage — {1}{W} instant. Target player sacrifices an enchantment; bolster 1.
pub fn abzan_advantage() -> CardDefinition {
    card(
        "Abzan Advantage",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Sacrifice {
                who: target_filtered(R::Player),
                count: Value::ONE,
                filter: R::Enchantment,
            },
            bolster(1),
        ]),
    )
}

/// Vanquish the Weak — {2}{B} instant. Destroy target creature with power 3 or less.
pub fn vanquish_the_weak() -> CardDefinition {
    card(
        "Vanquish the Weak",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(R::Creature.and(R::PowerAtMost(3))),
        },
    )
}

/// Double Negative — {U}{U}{R} instant. Counter up to two target spells.
pub fn double_negative() -> CardDefinition {
    card(
        "Double Negative",
        cost(&[u(), u(), r()]),
        CardType::Instant,
        Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::IsSpellOnStack,
            effect: Box::new(Effect::CounterSpell {
                what: Selector::Target(0),
            }),
        },
    )
}

/// Strength of Arms — {W} instant. Target creature gets +2/+2; with an Equipment, a 1/1 white Human
/// Soldier.
pub fn strength_of_arms() -> CardDefinition {
    card(
        "Strength of Arms",
        cost(&[w()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 2),
            Effect::If {
                cond: Predicate::SelectorExists(each(yours(R::HasArtifactSubtype(ArtifactSubtype::Equipment)))),
                then: Box::new(mint(
                    Value::ONE,
                    token(
                        "Human Soldier",
                        1,
                        1,
                        vec![Color::White],
                        vec![CreatureType::Human, CreatureType::Soldier],
                    ),
                )),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Whitesun's Passage — {1}{W} instant. Gain 5 life.
pub fn whitesuns_passage() -> CardDefinition {
    card(
        "Whitesun's Passage",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(5),
        },
    )
}

/// Shape the Sands — {G} instant. Target creature gets +0/+5 and reach.
pub fn shape_the_sands() -> CardDefinition {
    card(
        "Shape the Sands",
        cost(&[g()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::ZERO, 5),
            grant_eot(Selector::Target(0), Keyword::Reach),
        ]),
    )
}

/// Banners Raised — {R} instant. Your creatures get +1/+0.
pub fn banners_raised() -> CardDefinition {
    card(
        "Banners Raised",
        cost(&[r()]),
        CardType::Instant,
        pump(each(yours(R::Creature)), Value::ONE, 0),
    )
}

/// Inescapable Blaze — {4}{R}{R} instant. Can't be countered. 6 damage to any target.
pub fn inescapable_blaze() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        ..card(
            "Inescapable Blaze",
            cost(&[generic(4), r(), r()]),
            CardType::Instant,
            Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(6),
            },
        )
    }
}

/// Mass Production — {5}{W} sorcery. Four 1/1 colorless Soldier artifact creatures.
pub fn mass_production() -> CardDefinition {
    card(
        "Mass Production",
        cost(&[generic(5), w()]),
        CardType::Sorcery,
        mint(
            Value::Const(4),
            TokenDefinition {
                card_types: vec![CardType::Artifact, CardType::Creature],
                ..token("Soldier", 1, 1, vec![], vec![CreatureType::Soldier])
            },
        ),
    )
}

/// Lash of Thorns — {B} instant. Target creature gets +2/+1 and deathtouch.
pub fn lash_of_thorns() -> CardDefinition {
    card(
        "Lash of Thorns",
        cost(&[b()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 1),
            grant_eot(Selector::Target(0), Keyword::Deathtouch),
        ]),
    )
}

/// Survive the Night — {2}{W} instant. Target creature gets +1/+0 and indestructible; investigate.
pub fn survive_the_night() -> CardDefinition {
    card(
        "Survive the Night",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::ONE, 0),
            grant_eot(Selector::Target(0), Keyword::Indestructible),
            investigate(1),
        ]),
    )
}

/// Take Heart — {W} instant. Target creature gets +2/+2; gain 1 life per attacking creature you
/// control.
pub fn take_heart() -> CardDefinition {
    card(
        "Take Heart",
        cost(&[w()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 2),
            Effect::GainLife {
                who: Selector::You,
                amount: Value::CountOf(Arc::new(each(yours(R::Creature.and(R::IsAttacking))))),
            },
        ]),
    )
}

/// Absorb Vis — {6}{B} sorcery. Target player loses 4 life and you gain 4. Basic landcycling
/// {1}{B}.
pub fn absorb_vis() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Typecycling(Box::new((
            cost(&[generic(1), b()]),
            R::IsBasicLand,
        )))],
        ..card(
            "Absorb Vis",
            cost(&[generic(6), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::LoseLife {
                    who: target_filtered(R::Player),
                    amount: Value::Const(4),
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(4),
                },
            ]),
        )
    }
}
