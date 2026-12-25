//! EDHREC-ranked Commander cards no list had yet (ranks 15,000-25,000), fifth
//! batch: commons that need no new mechanic. Tests in
//! `tests/recent_b/cmdr_dec22_e.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector,
    StaticAbility, Subtypes, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{blitz, bolster, etb, exalted, on_attack, on_dies, target_any, target_filtered, unearth};
use crate::effect::{
    Duration, Effect, LibraryPosition, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};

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

/// Gorilla Warrior — {2}{G} 3/2.
pub fn gorilla_warrior() -> CardDefinition {
    creature(
        "Gorilla Warrior",
        cost(&[generic(2), g()]),
        vec![CreatureType::Ape, CreatureType::Warrior],
        3,
        2,
    )
}

/// Ferocious Zheng — {2}{G}{G} 4/4.
pub fn ferocious_zheng() -> CardDefinition {
    creature(
        "Ferocious Zheng",
        cost(&[generic(2), g(), g()]),
        vec![CreatureType::Cat, CreatureType::Beast],
        4,
        4,
    )
}

/// Jwari Scuttler — {2}{U} 2/3.
pub fn jwari_scuttler() -> CardDefinition {
    creature(
        "Jwari Scuttler",
        cost(&[generic(2), u()]),
        vec![CreatureType::Crab],
        2,
        3,
    )
}

/// Murasa Brute — {2}{G} 3/3.
pub fn murasa_brute() -> CardDefinition {
    creature(
        "Murasa Brute",
        cost(&[generic(2), g()]),
        vec![CreatureType::Troll, CreatureType::Warrior],
        3,
        3,
    )
}

/// Kyoshi Warrior Guard — {1}{W} 2/3.
pub fn kyoshi_warrior_guard() -> CardDefinition {
    creature(
        "Kyoshi Warrior Guard",
        cost(&[generic(1), w()]),
        vec![CreatureType::Human, CreatureType::Warrior, CreatureType::Ally],
        2,
        3,
    )
}

/// Hollowhenge Beast — {3}{G}{G} 5/5.
pub fn hollowhenge_beast() -> CardDefinition {
    creature(
        "Hollowhenge Beast",
        cost(&[generic(3), g(), g()]),
        vec![CreatureType::Beast],
        5,
        5,
    )
}

/// Alpha Tyrranax — {4}{G}{G} 6/5.
pub fn alpha_tyrranax() -> CardDefinition {
    creature(
        "Alpha Tyrranax",
        cost(&[generic(4), g(), g()]),
        vec![CreatureType::Dinosaur, CreatureType::Beast],
        6,
        5,
    )
}

/// Wandering Tombshell — {3}{B} 1/6.
pub fn wandering_tombshell() -> CardDefinition {
    creature(
        "Wandering Tombshell",
        cost(&[generic(3), b()]),
        vec![CreatureType::Zombie, CreatureType::Turtle],
        1,
        6,
    )
}

/// Wicker Witch — {3} 3/1.
pub fn wicker_witch() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],

        ..creature("Wicker Witch", cost(&[generic(3)]), vec![CreatureType::Scarecrow], 3, 1)
    }
}

/// Prizefighter Construct — {5} 6/2.
pub fn prizefighter_construct() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],

        ..creature(
            "Prizefighter Construct",
            cost(&[generic(5)]),
            vec![CreatureType::Construct],
            6,
            2,
        )
    }
}

/// Duskdale Wurm — {5}{G}{G} 7/7. Trample.
pub fn duskdale_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        ..creature(
            "Duskdale Wurm",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Wurm],
            7,
            7,
        )
    }
}

/// Lightning Stormkin — {U}{R} 2/2. Flying, Haste.
pub fn lightning_stormkin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        ..creature(
            "Lightning Stormkin",
            cost(&[u(), r()]),
            vec![CreatureType::Elemental, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Steadfast Paladin — {1}{W} 2/2. Lifelink.
pub fn steadfast_paladin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Steadfast Paladin",
            cost(&[generic(1), w()]),
            vec![CreatureType::Dwarf, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Cursed Minotaur — {2}{B} 3/2. Menace.
pub fn cursed_minotaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        ..creature(
            "Cursed Minotaur",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Minotaur],
            3,
            2,
        )
    }
}

/// Latch Seeker — {1}{U}{U} 3/1. Unblockable.
pub fn latch_seeker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Unblockable],
        ..creature(
            "Latch Seeker",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Spirit],
            3,
            1,
        )
    }
}

/// Jungle Weaver — {5}{G}{G} 5/6. Reach, Cycling.
pub fn jungle_weaver() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Cycling(cost(&[generic(2)]))],
        ..creature(
            "Jungle Weaver",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Spider],
            5,
            6,
        )
    }
}

/// Markov Patrician — {2}{B} 3/1. Lifelink.
pub fn markov_patrician() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Markov Patrician",
            cost(&[generic(2), b()]),
            vec![CreatureType::Vampire],
            3,
            1,
        )
    }
}

/// Conifer Strider — {3}{G} 5/1. Hexproof.
pub fn conifer_strider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Hexproof],
        ..creature(
            "Conifer Strider",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elemental],
            5,
            1,
        )
    }
}

/// Arboretum Elemental — {7}{G}{G} 7/5. Convoke, Hexproof.
pub fn arboretum_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke, Keyword::Hexproof],
        ..creature(
            "Arboretum Elemental",
            cost(&[generic(7), g(), g()]),
            vec![CreatureType::Elemental],
            7,
            5,
        )
    }
}

/// Sickle Ripper — {1}{B} 2/1. Wither.
pub fn sickle_ripper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        ..creature(
            "Sickle Ripper",
            cost(&[generic(1), b()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Zodiac Rat — {B} 1/1. Landwalk.
pub fn zodiac_rat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Swamp)],
        ..creature("Zodiac Rat", cost(&[b()]), vec![CreatureType::Rat], 1, 1)
    }
}

/// Oona's Gatewarden — {U/B} 2/1. Defender, Flying, Wither.
pub fn oonas_gatewarden() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying, Keyword::Wither],
        ..creature(
            "Oona's Gatewarden",
            cost(&[hybrid(Color::Blue, Color::Black)]),
            vec![CreatureType::Faerie, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Daybreak Chaplain — {1}{W} 1/3. Lifelink.
pub fn daybreak_chaplain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Daybreak Chaplain",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            3,
        )
    }
}

/// Kalonian Behemoth — {5}{G}{G} 9/9. Shroud.
pub fn kalonian_behemoth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Shroud],
        ..creature(
            "Kalonian Behemoth",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Beast],
            9,
            9,
        )
    }
}

/// Blood Glutton — {4}{B} 4/3. Lifelink.
pub fn blood_glutton() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Blood Glutton",
            cost(&[generic(4), b()]),
            vec![CreatureType::Vampire],
            4,
            3,
        )
    }
}

/// Snare Thopter — {4} 3/2. Flying, haste.
pub fn snare_thopter() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying, Keyword::Haste],
        ..creature("Snare Thopter", cost(&[generic(4)]), vec![CreatureType::Thopter], 3, 2)
    }
}

/// Aesthir Glider — {3} 2/1. Flying, can't block.
pub fn aesthir_glider() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying, Keyword::CantBlock],
        ..creature(
            "Aesthir Glider",
            cost(&[generic(3)]),
            vec![CreatureType::Bird, CreatureType::Construct],
            2,
            1,
        )
    }
}

/// Bonded Construct — {1} 2/1. Can't attack alone.
pub fn bonded_construct() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::CantAttackAlone],
        ..creature(
            "Bonded Construct",
            cost(&[generic(1)]),
            vec![CreatureType::Construct],
            2,
            1,
        )
    }
}

/// Dregscape Zombie — {1}{B} 2/1. Unearth {B}.
pub fn dregscape_zombie() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![unearth(cost(&[b()]))],
        ..creature(
            "Dregscape Zombie",
            cost(&[generic(1), b()]),
            vec![CreatureType::Zombie],
            2,
            1,
        )
    }
}

/// Reconstructed Thopter — {3} 2/1. Flying, unearth {2}.
pub fn reconstructed_thopter() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![unearth(cost(&[generic(2)]))],
        ..creature(
            "Reconstructed Thopter",
            cost(&[generic(3)]),
            vec![CreatureType::Thopter],
            2,
            1,
        )
    }
}

/// Forge Devil — {R} 1/1. ETB: 1 damage to target creature and 1 to you.
pub fn forge_devil() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::ONE,
            },
            Effect::DealDamage {
                to: Selector::You,
                amount: Value::ONE,
            },
        ]))],
        ..creature("Forge Devil", cost(&[r()]), vec![CreatureType::Devil], 1, 1)
    }
}

/// Keen-Eyed Raven — {2}{W} 2/2. Flying. ETB: a +1/+1 counter on another target creature you
/// control.
pub fn keen_eyed_raven() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(counters(
            target_filtered(yours(R::Creature.and(R::OtherThanSource))),
            1,
        ))],
        ..creature(
            "Keen-Eyed Raven",
            cost(&[generic(2), w()]),
            vec![CreatureType::Bird],
            2,
            2,
        )
    }
}

/// Conclave Naturalists — {4}{G} 4/4. ETB: you may destroy target artifact or enchantment.
pub fn conclave_naturalists() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Destroy target artifact or enchantment?".into(),
            body: Box::new(Effect::Destroy {
                what: target_filtered(R::Artifact.or(R::Enchantment)),
            }),
        })],
        ..creature(
            "Conclave Naturalists",
            cost(&[generic(4), g()]),
            vec![CreatureType::Dryad],
            4,
            4,
        )
    }
}

/// Neurok Invisimancer — {1}{U}{U} 2/1. Unblockable. ETB: target creature can't be blocked this
/// turn.
pub fn neurok_invisimancer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Unblockable],
        triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::Unblockable))],
        ..creature(
            "Neurok Invisimancer",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Stratosoarer — {4}{U} 3/5. Flying. ETB: target creature gains flying. Basic landcycling {1}{U}.
pub fn stratosoarer() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::Typecycling(Box::new((cost(&[generic(1), u()]), R::IsBasicLand))),
        ],
        triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::Flying))],
        ..creature(
            "Stratosoarer",
            cost(&[generic(4), u()]),
            vec![CreatureType::Elemental],
            3,
            5,
        )
    }
}

/// Healer of the Glade — {G} 1/2. ETB: gain 3 life.
pub fn healer_of_the_glade() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature("Healer of the Glade", cost(&[g()]), vec![CreatureType::Elemental], 1, 2)
    }
}

/// Amateur Hero — {2}{W} 3/3. ETB: gain 2 life.
pub fn amateur_hero() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Amateur Hero",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Hero],
            3,
            3,
        )
    }
}

/// Mesa Cavalier — {2}{W} 2/1. Flying. ETB: gain 2 life.
pub fn mesa_cavalier() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Mesa Cavalier",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            1,
        )
    }
}

/// Chaos Maw — {5}{R}{R} 6/6. ETB: 3 damage to each other creature.
pub fn chaos_maw() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::DealDamage {
            to: each(R::Creature.and(R::OtherThanSource)),
            amount: Value::Const(3),
        })],
        ..creature(
            "Chaos Maw",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Hellion],
            6,
            6,
        )
    }
}

/// Quarry Beetle — {4}{G} 4/5. ETB: you may return target land card from your graveyard to the
/// battlefield.
pub fn quarry_beetle() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Return target land card to the battlefield?".into(),
            body: Box::new(Effect::Move {
                what: target_filtered(R::Land.from_your_graveyard()),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::You,
                    tapped: false,
                },
            }),
        })],
        ..creature(
            "Quarry Beetle",
            cost(&[generic(4), g()]),
            vec![CreatureType::Insect],
            4,
            5,
        )
    }
}

/// Jade Bearer — {G} 1/1. ETB: a +1/+1 counter on another target Merfolk you control.
pub fn jade_bearer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(counters(
            target_filtered(yours(R::HasCreatureType(CreatureType::Merfolk).and(R::OtherThanSource))),
            1,
        ))],
        ..creature(
            "Jade Bearer",
            cost(&[g()]),
            vec![CreatureType::Merfolk, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Affa Guard Hound — {2}{W} 2/2. Flash. ETB: target creature gets +0/+3.
pub fn affa_guard_hound() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(pump(target_filtered(R::Creature), Value::ZERO, 3))],
        ..creature(
            "Affa Guard Hound",
            cost(&[generic(2), w()]),
            vec![CreatureType::Dog],
            2,
            2,
        )
    }
}

/// Inspiring Captain — {3}{W} 3/3. ETB: your creatures get +1/+1.
pub fn inspiring_captain() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(pump(each(yours(R::Creature)), Value::ONE, 1))],
        ..creature(
            "Inspiring Captain",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            3,
            3,
        )
    }
}

/// Willow-Wind — {4}{U} 3/4. Flying. ETB: scry 2.
pub fn willow_wind() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Scry {
            who: PlayerRef::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Willow-Wind",
            cost(&[generic(4), u()]),
            vec![CreatureType::Elemental],
            3,
            4,
        )
    }
}

/// Caldera Hellion — {3}{R}{R} 3/3. Devour 1. ETB: 3 damage to each creature.
pub fn caldera_hellion() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Devour(1)],
        triggered_abilities: vec![etb(Effect::DealDamage {
            to: each(R::Creature),
            amount: Value::Const(3),
        })],
        ..creature(
            "Caldera Hellion",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Hellion],
            3,
            3,
        )
    }
}

/// Screeching Skaab — {1}{U} 2/1. ETB: mill two.
pub fn screeching_skaab() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Mill {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Screeching Skaab",
            cost(&[generic(1), u()]),
            vec![CreatureType::Zombie],
            2,
            1,
        )
    }
}

/// Reservoir Walker — {5} 3/3. ETB: gain 3 life and get {E}{E}{E}.
pub fn reservoir_walker() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![etb(Effect::Seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
            Effect::AddEnergy(Value::Const(3)),
        ]))],
        ..creature(
            "Reservoir Walker",
            cost(&[generic(5)]),
            vec![CreatureType::Construct],
            3,
            3,
        )
    }
}

/// Air-Cult Elemental — {4}{U}{U} 2/5. Flying. ETB: return up to one other target creature to its
/// owner's hand.
pub fn air_cult_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::ApplyToTargets {
            max_targets: 1,
            min_targets: 0,
            filter: R::Creature.and(R::OtherThanSource),
            effect: Box::new(Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            }),
        })],
        ..creature(
            "Air-Cult Elemental",
            cost(&[generic(4), u(), u()]),
            vec![CreatureType::Elemental],
            2,
            5,
        )
    }
}

/// Brinebarrow Intruder — {U} 1/2. Flash. ETB: target creature an opponent controls gets -2/-0.
pub fn brinebarrow_intruder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(pump(
            target_filtered(R::Creature.and(R::ControlledByOpponent)),
            Value::Const(-2),
            0,
        ))],
        ..creature(
            "Brinebarrow Intruder",
            cost(&[u()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            1,
            2,
        )
    }
}

/// Muse Drake — {3}{U} 1/3. Flying. ETB: draw a card.
pub fn muse_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(draw(1))],
        ..creature("Muse Drake", cost(&[generic(3), u()]), vec![CreatureType::Drake], 1, 3)
    }
}

/// Shore Lurker — {3}{W} 3/3. Flying. ETB: surveil 1.
pub fn shore_lurker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Surveil {
            who: PlayerRef::You,
            amount: Value::ONE,
        })],
        ..creature(
            "Shore Lurker",
            cost(&[generic(3), w()]),
            vec![CreatureType::Merfolk, CreatureType::Scout],
            3,
            3,
        )
    }
}

/// Sibsig Icebreakers — {2}{B} 2/3. ETB: each player discards a card.
pub fn sibsig_icebreakers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Discard {
            who: Selector::Player(PlayerRef::EachPlayer),
            amount: Value::ONE,
            random: false,
        })],
        ..creature(
            "Sibsig Icebreakers",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie],
            2,
            3,
        )
    }
}

/// Sibsig Muckdraggers — {8}{B} 3/6. Delve. ETB: return target creature card from your graveyard to
/// hand.
pub fn sibsig_muckdraggers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Delve],
        triggered_abilities: vec![etb(Effect::Move {
            what: target_filtered(R::Creature.from_your_graveyard()),
            to: ZoneDest::Hand(PlayerRef::You),
        })],
        ..creature(
            "Sibsig Muckdraggers",
            cost(&[generic(8), b()]),
            vec![CreatureType::Zombie],
            3,
            6,
        )
    }
}

/// Denizen of the Deep — {6}{U}{U} 11/11. ETB: return each other creature you control to its
/// owner's hand.
pub fn denizen_of_the_deep() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Move {
            what: each(yours(R::Creature.and(R::OtherThanSource))),
            to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
        })],
        ..creature(
            "Denizen of the Deep",
            cost(&[generic(6), u(), u()]),
            vec![CreatureType::Serpent],
            11,
            11,
        )
    }
}

/// Kjeldoran Dead — {B} 3/1. ETB: sacrifice a creature. {B}: regenerate.
pub fn kjeldoran_dead() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Sacrifice {
            who: Selector::You,
            count: Value::ONE,
            filter: R::Creature,
        })],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[b()]),
            effect: Effect::Regenerate { what: Selector::This },
            ..Default::default()
        }],
        ..creature("Kjeldoran Dead", cost(&[b()]), vec![CreatureType::Skeleton], 3, 1)
    }
}

/// Luminollusk — {3}{G} 2/4. Deathtouch. ETB: gain life equal to the colors among your permanents.
pub fn luminollusk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::DistinctColorsAmong(Arc::new(each(yours(R::Permanent)))),
        })],
        ..creature(
            "Luminollusk",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elemental],
            2,
            4,
        )
    }
}

/// Sedraxis Alchemist — {2}{B} 2/2. ETB: with a blue permanent, return target nonland permanent to
/// its owner's hand.
pub fn sedraxis_alchemist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource)
                .with_filter(Predicate::SelectorExists(each(yours(R::HasColor(Color::Blue))))),
            effect: Effect::Move {
                what: target_filtered(R::Permanent.and(R::Nonland)),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        })],
        ..creature(
            "Sedraxis Alchemist",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Soulcage Fiend — {1}{B}{B} 3/2. Dies: each player loses 3 life.
pub fn soulcage_fiend() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::LoseLife {
            who: Selector::Player(PlayerRef::EachPlayer),
            amount: Value::Const(3),
        })],
        ..creature(
            "Soulcage Fiend",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Demon],
            3,
            2,
        )
    }
}

/// Marauding Looter — {2}{U}{R} 4/3. Raid — your end step: you may draw, then discard.
pub fn marauding_looter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                .with_filter(Predicate::PlayerAttackedThisTurn { who: PlayerRef::You }),
            effect: Effect::MayDo {
                description: "Draw a card, then discard a card?".into(),
                body: Box::new(Effect::Seq(vec![
                    draw(1),
                    Effect::Discard {
                        who: Selector::You,
                        amount: Value::ONE,
                        random: false,
                    },
                ])),
            },
        }],
        ..creature(
            "Marauding Looter",
            cost(&[generic(2), u(), r()]),
            vec![CreatureType::Human, CreatureType::Pirate],
            4,
            3,
        )
    }
}

/// Boggart Prankster — {1}{B} 1/3. You attack: target attacking Goblin you control gets +1/+0.
pub fn boggart_prankster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::YouAttack, EventScope::YourControl),
            effect: pump(
                target_filtered(yours(R::HasCreatureType(CreatureType::Goblin).and(R::IsAttacking))),
                Value::ONE,
                0,
            ),
        }],
        ..creature(
            "Boggart Prankster",
            cost(&[generic(1), b()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            3,
        )
    }
}

/// Nine-Tail White Fox — {2}{U} 2/2. Combat damage to a player: draw a card.
pub fn nine_tail_white_fox() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: draw(1),
        }],
        ..creature(
            "Nine-Tail White Fox",
            cost(&[generic(2), u()]),
            vec![CreatureType::Fox, CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Rhox Charger — {3}{G} 3/3. Trample, exalted.
pub fn rhox_charger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![exalted()],
        ..creature(
            "Rhox Charger",
            cost(&[generic(3), g()]),
            vec![CreatureType::Rhino, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Goblin General — {1}{R}{R} 1/1. Attacks: your Goblins get +1/+1.
pub fn goblin_general() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(
            each(yours(R::HasCreatureType(CreatureType::Goblin).and(R::Creature))),
            Value::ONE,
            1,
        ))],
        ..creature(
            "Goblin General",
            cost(&[generic(1), r(), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Advocate of the Beast — {2}{G} 2/3. Your end step: a +1/+1 counter on target Beast you control.
pub fn advocate_of_the_beast() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
            effect: counters(
                target_filtered(yours(R::HasCreatureType(CreatureType::Beast).and(R::Creature))),
                1,
            ),
        }],
        ..creature(
            "Advocate of the Beast",
            cost(&[generic(2), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            2,
            3,
        )
    }
}

/// Fretwork Colony — {1}{B} 1/1. Can't block. Your upkeep: a +1/+1 counter and lose 1 life.
pub fn fretwork_colony() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::Seq(vec![
                counters(Selector::This, 1),
                Effect::LoseLife {
                    who: Selector::You,
                    amount: Value::ONE,
                },
            ]),
        }],
        ..creature(
            "Fretwork Colony",
            cost(&[generic(1), b()]),
            vec![CreatureType::Insect],
            1,
            1,
        )
    }
}

/// Pitiless Horde — {2}{B} 5/3. Your upkeep: lose 2 life. Dash {2}{B}{B}.
pub fn pitiless_horde() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(crate::effect::shortcut::dash(cost(&[generic(2), b(), b()]))),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl),
            effect: Effect::LoseLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        }],
        ..creature(
            "Pitiless Horde",
            cost(&[generic(2), b()]),
            vec![CreatureType::Orc, CreatureType::Berserker],
            5,
            3,
        )
    }
}

/// Mindscour Dragon — {4}{U}{U} 4/4. Flying. Combat damage to an opponent: target player mills
/// four.
pub fn mindscour_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::Mill {
                who: target_filtered(R::Player),
                amount: Value::Const(4),
            },
        }],
        ..creature(
            "Mindscour Dragon",
            cost(&[generic(4), u(), u()]),
            vec![CreatureType::Dragon],
            4,
            4,
        )
    }
}

/// Riptide Pilferer — {1}{U} 1/1. Combat damage to a player: they discard a card. Morph {U}.
pub fn riptide_pilferer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[u()]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
            effect: Effect::Discard {
                who: Selector::Player(PlayerRef::Target(0)),
                amount: Value::ONE,
                random: false,
            },
        }],
        ..creature(
            "Riptide Pilferer",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Llanowar Stalker — {G} 1/1. Another creature of yours enters: +1/+0.
pub fn llanowar_stalker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnotherOfYours).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::Creature,
                },
            ),
            effect: pump(Selector::This, Value::ONE, 0),
        }],
        ..creature(
            "Llanowar Stalker",
            cost(&[g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Scavenger Drake — {3}{B} 1/1. Flying. Another creature dies: you may put a +1/+1 counter on it.
pub fn scavenger_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::OtherThanSource,
                },
            ),
            effect: Effect::MayDo {
                description: "Put a +1/+1 counter on Scavenger Drake?".into(),
                body: Box::new(counters(Selector::This, 1)),
            },
        }],
        ..creature(
            "Scavenger Drake",
            cost(&[generic(3), b()]),
            vec![CreatureType::Drake],
            1,
            1,
        )
    }
}

/// Plasma Jockey — {3}{R} 3/1. Attacks: target creature an opponent controls can't block. Blitz
/// {2}{R}.
pub fn plasma_jockey() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(blitz(cost(&[generic(2), r()]))),
        triggered_abilities: vec![on_attack(grant_eot(
            target_filtered(R::Creature.and(R::ControlledByOpponent)),
            Keyword::CantBlock,
        ))],
        ..creature(
            "Plasma Jockey",
            cost(&[generic(3), r()]),
            vec![CreatureType::Lizard, CreatureType::Warrior],
            3,
            1,
        )
    }
}

/// Strongarm Monk — {4}{W} 3/3. Casting a noncreature spell: your creatures get +1/+1.
pub fn strongarm_monk() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: pump(each(yours(R::Creature)), Value::ONE, 1),
        }],
        ..creature(
            "Strongarm Monk",
            cost(&[generic(4), w()]),
            vec![CreatureType::Human, CreatureType::Monk],
            3,
            3,
        )
    }
}

/// Aven Wind Mage — {2}{U} 2/2. Flying. Casting an instant or sorcery: +1/+1.
pub fn aven_wind_mage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))),
            effect: pump(Selector::This, Value::ONE, 1),
        }],
        ..creature(
            "Aven Wind Mage",
            cost(&[generic(2), u()]),
            vec![CreatureType::Bird, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Cathar's Companion — {2}{W} 3/1. Casting a noncreature spell: indestructible.
pub fn cathars_companion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: grant_eot(Selector::This, Keyword::Indestructible),
        }],
        ..creature(
            "Cathar's Companion",
            cost(&[generic(2), w()]),
            vec![CreatureType::Dog],
            3,
            1,
        )
    }
}

/// Zephyr Scribe — {2}{U} 2/1. {U}, {T}: loot. Casting a noncreature spell untaps it.
pub fn zephyr_scribe() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Noncreature),
            effect: Effect::Untap {
                what: Selector::This,
                up_to: None,
            },
        }],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            tap_cost: true,
            effect: Effect::Seq(vec![
                draw(1),
                Effect::Discard {
                    who: Selector::You,
                    amount: Value::ONE,
                    random: false,
                },
            ]),
            ..Default::default()
        }],
        ..creature(
            "Zephyr Scribe",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Monk],
            2,
            1,
        )
    }
}

/// Savage Gorger — {1}{B}{B} 1/1. Flying. Your end step, if an opponent lost life: a +1/+1 counter.
pub fn savage_gorger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                .with_filter(Predicate::ValueAtLeast(Value::OpponentsWhoLostLifeThisTurn, Value::ONE)),
            effect: counters(Selector::This, 1),
        }],
        ..creature(
            "Savage Gorger",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Vampire],
            1,
            1,
        )
    }
}

/// Tributary Vaulter — {2}{W} 1/3. Flying. Becomes tapped: another target Merfolk you control gets
/// +2/+0.
pub fn tributary_vaulter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Tapped, EventScope::SelfSource),
            effect: pump(
                target_filtered(yours(R::HasCreatureType(CreatureType::Merfolk).and(R::OtherThanSource))),
                Value::Const(2),
                0,
            ),
        }],
        ..creature(
            "Tributary Vaulter",
            cost(&[generic(2), w()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            1,
            3,
        )
    }
}

/// Wanderwine Distracter — {3}{U} 4/3. Becomes tapped: target creature an opponent controls gets
/// -3/-0.
pub fn wanderwine_distracter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Tapped, EventScope::SelfSource),
            effect: pump(
                target_filtered(R::Creature.and(R::ControlledByOpponent)),
                Value::Const(-3),
                0,
            ),
        }],
        ..creature(
            "Wanderwine Distracter",
            cost(&[generic(3), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            4,
            3,
        )
    }
}

/// Swarm Guildmage — {B}{G} 2/2. {4}{B}, {T}: your creatures get +1/+0 and menace. {1}{G}, {T}:
/// gain 2 life.
pub fn swarm_guildmage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(4), b()]),
                tap_cost: true,
                effect: Effect::Seq(vec![
                    pump(each(yours(R::Creature)), Value::ONE, 0),
                    grant_eot(each(yours(R::Creature)), Keyword::Menace),
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(1), g()]),
                tap_cost: true,
                effect: Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(2),
                },
                ..Default::default()
            },
        ],
        ..creature(
            "Swarm Guildmage",
            cost(&[b(), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// House Guildmage — {U}{B} 2/2. {1}{U}, {T}: target creature skips its next untap. {2}{B}, {T}:
/// surveil 2.
pub fn house_guildmage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                mana_cost: cost(&[generic(1), u()]),
                tap_cost: true,
                effect: Effect::SkipNextUntap {
                    what: target_filtered(R::Creature),
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(2), b()]),
                tap_cost: true,
                effect: Effect::Surveil {
                    who: PlayerRef::You,
                    amount: Value::Const(2),
                },
                ..Default::default()
            },
        ],
        ..creature(
            "House Guildmage",
            cost(&[u(), b()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Tidepool Turtle — {3}{U} 2/5. {2}{U}: scry 1.
pub fn tidepool_turtle() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), u()]),
            effect: Effect::Scry {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Tidepool Turtle",
            cost(&[generic(3), u()]),
            vec![CreatureType::Turtle],
            2,
            5,
        )
    }
}

/// Grappling Sundew — {1}{G} 0/4. Defender, reach. {4}{G}: indestructible.
pub fn grappling_sundew() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Reach],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4), g()]),
            effect: grant_eot(Selector::This, Keyword::Indestructible),
            ..Default::default()
        }],
        ..creature(
            "Grappling Sundew",
            cost(&[generic(1), g()]),
            vec![CreatureType::Plant],
            0,
            4,
        )
    }
}

/// Ley Druid — {2}{G} 1/1. {T}: untap target land.
pub fn ley_druid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::Untap {
                what: target_filtered(R::Land),
                up_to: None,
            },
            ..Default::default()
        }],
        ..creature(
            "Ley Druid",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Druid],
            1,
            1,
        )
    }
}

/// Lavafume Invoker — {2}{R} 2/2. {8}: your creatures get +3/+0.
pub fn lavafume_invoker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(8)]),
            effect: pump(each(yours(R::Creature)), Value::Const(3), 0),
            ..Default::default()
        }],
        ..creature(
            "Lavafume Invoker",
            cost(&[generic(2), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Hoof Skulkin — {3} 2/2. {3}: target green creature gets +1/+1.
pub fn hoof_skulkin() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3)]),
            effect: pump(
                target_filtered(R::Creature.and(R::HasColor(Color::Green))),
                Value::ONE,
                1,
            ),
            ..Default::default()
        }],
        ..creature("Hoof Skulkin", cost(&[generic(3)]), vec![CreatureType::Scarecrow], 2, 2)
    }
}

/// Graveyard Marshal — {B}{B} 3/2. {2}{B}, exile a creature card from your graveyard: a tapped 2/2
/// Zombie.
pub fn graveyard_marshal() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), b()]),
            exile_other_filter: Some((R::Creature, 1)),
            effect: mint(
                Value::ONE,
                TokenDefinition {
                    tapped: true,
                    ..token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
                },
            ),
            ..Default::default()
        }],
        ..creature(
            "Graveyard Marshal",
            cost(&[b(), b()]),
            vec![CreatureType::Zombie, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Acolyte of Xathrid — {B} 0/1. {1}{B}, {T}: target player loses 1 life.
pub fn acolyte_of_xathrid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            tap_cost: true,
            effect: Effect::LoseLife {
                who: target_filtered(R::Player),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Acolyte of Xathrid",
            cost(&[b()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            0,
            1,
        )
    }
}

/// Oscorp Research Team — {3}{U} 1/5. {6}{U}: draw two cards.
pub fn oscorp_research_team() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(6), u()]),
            effect: draw(2),
            ..Default::default()
        }],
        ..creature(
            "Oscorp Research Team",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Scientist],
            1,
            5,
        )
    }
}

/// Teeterpeak Ambusher — {1}{R} 1/3. {2}{R}: +2/+0.
pub fn teeterpeak_ambusher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), r()]),
            effect: pump(Selector::This, Value::Const(2), 0),
            ..Default::default()
        }],
        ..creature(
            "Teeterpeak Ambusher",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            3,
        )
    }
}

/// Encampment Keeper — {W} 1/1. First strike. {7}{W}, {T}, sacrifice: your creatures get +2/+2.
pub fn encampment_keeper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(7), w()]),
            tap_cost: true,
            sac_cost: true,
            effect: pump(each(yours(R::Creature)), Value::Const(2), 2),
            ..Default::default()
        }],
        ..creature("Encampment Keeper", cost(&[w()]), vec![CreatureType::Dog], 1, 1)
    }
}

/// Wall of Faith — {3}{W} 0/5. Defender. {W}: +0/+1.
pub fn wall_of_faith() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w()]),
            effect: pump(Selector::This, Value::ZERO, 1),
            ..Default::default()
        }],
        ..creature(
            "Wall of Faith",
            cost(&[generic(3), w()]),
            vec![CreatureType::Wall],
            0,
            5,
        )
    }
}

/// Boggart Forager — {R} 1/1. {R}, sacrifice: target player shuffles their library.
pub fn boggart_forager() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            sac_cost: true,
            effect: Effect::TargetPlayerThen {
                filter: R::Player,
                then: Box::new(Effect::ShuffleLibrary {
                    who: PlayerRef::Target(0),
                }),
            },
            ..Default::default()
        }],
        ..creature(
            "Boggart Forager",
            cost(&[r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Skeletal Wurm — {7}{B} 7/6. {B}: regenerate.
pub fn skeletal_wurm() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[b()]),
            effect: Effect::Regenerate { what: Selector::This },
            ..Default::default()
        }],
        ..creature(
            "Skeletal Wurm",
            cost(&[generic(7), b()]),
            vec![CreatureType::Skeleton, CreatureType::Wurm],
            7,
            6,
        )
    }
}

/// Soliton — {5} 3/4. {U}: untap it.
pub fn soliton() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            effect: Effect::Untap {
                what: Selector::This,
                up_to: None,
            },
            ..Default::default()
        }],
        ..creature("Soliton", cost(&[generic(5)]), vec![CreatureType::Construct], 3, 4)
    }
}

/// Brain Weevil — {3}{B} 1/1. Intimidate. Sacrifice, as a sorcery: target player discards two
/// cards.
pub fn brain_weevil() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Intimidate],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            sorcery_speed: true,
            effect: Effect::Discard {
                who: target_filtered(R::Player),
                amount: Value::Const(2),
                random: false,
            },
            ..Default::default()
        }],
        ..creature(
            "Brain Weevil",
            cost(&[generic(3), b()]),
            vec![CreatureType::Insect],
            1,
            1,
        )
    }
}

/// Dire Wolf Prowler — {2}{G} 2/2. {1}{G}, once each turn: +2/+2 and haste.
pub fn dire_wolf_prowler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), g()]),
            once_per_turn: true,
            effect: Effect::Seq(vec![
                pump(Selector::This, Value::Const(2), 2),
                grant_eot(Selector::This, Keyword::Haste),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Dire Wolf Prowler",
            cost(&[generic(2), g()]),
            vec![CreatureType::Wolf],
            2,
            2,
        )
    }
}

/// Embraal Gear-Smasher — {2}{R} 2/3. {T}, sacrifice an artifact: 2 damage to each opponent.
pub fn embraal_gear_smasher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Artifact, 1)),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Embraal Gear-Smasher",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Facet Reader — {1}{U} 1/2. {1}, {T}: loot.
pub fn facet_reader() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            effect: Effect::Seq(vec![
                draw(1),
                Effect::Discard {
                    who: Selector::You,
                    amount: Value::ONE,
                    random: false,
                },
            ]),
            ..Default::default()
        }],
        ..creature(
            "Facet Reader",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            2,
        )
    }
}

/// Narnam Cobra — {2} 2/1. {G}: deathtouch.
pub fn narnam_cobra() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g()]),
            effect: grant_eot(Selector::This, Keyword::Deathtouch),
            ..Default::default()
        }],
        ..creature("Narnam Cobra", cost(&[generic(2)]), vec![CreatureType::Snake], 2, 1)
    }
}

/// Mad Prophet — {3}{R} 2/2. Haste. {T}, discard a card: draw a card.
pub fn mad_prophet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            effect: draw(1),
            ..Default::default()
        }],
        ..creature(
            "Mad Prophet",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Vodalian Mage — {2}{U} 1/1. {U}, {T}: counter target spell unless its controller pays {1}.
pub fn vodalian_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            tap_cost: true,
            effect: Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: cost(&[generic(1)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
            ..Default::default()
        }],
        ..creature(
            "Vodalian Mage",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            1,
            1,
        )
    }
}

/// Cutthroat Contender — {B} 1/1. Pay 1 life, once each turn: +1/+0.
pub fn cutthroat_contender() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            life_cost: 1,
            once_per_turn: true,
            effect: pump(Selector::This, Value::ONE, 0),
            ..Default::default()
        }],
        ..creature(
            "Cutthroat Contender",
            cost(&[b()]),
            vec![CreatureType::Vampire, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Spectral Hunt-Caller — {4}{G} 4/4. {5}{G}: your creatures get +1/+1 and trample.
pub fn spectral_hunt_caller() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5), g()]),
            effect: Effect::Seq(vec![
                pump(each(yours(R::Creature)), Value::ONE, 1),
                grant_eot(each(yours(R::Creature)), Keyword::Trample),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Spectral Hunt-Caller",
            cost(&[generic(4), g()]),
            vec![CreatureType::Wolf, CreatureType::Spirit],
            4,
            4,
        )
    }
}

/// Gilt-Leaf Seer — {2}{G} 2/2. {G}, {T}: rearrange your top two cards.
pub fn gilt_leaf_seer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[g()]),
            tap_cost: true,
            effect: Effect::RearrangeTop {
                who: PlayerRef::You,
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Gilt-Leaf Seer",
            cost(&[generic(2), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Sepulcher Ghoul — {1}{B} 2/1. Sacrifice another creature, once each turn: +2/+2.
pub fn sepulcher_ghoul() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature.and(R::OtherThanSource), 1)),
            once_per_turn: true,
            effect: pump(Selector::This, Value::Const(2), 2),
            ..Default::default()
        }],
        ..creature(
            "Sepulcher Ghoul",
            cost(&[generic(1), b()]),
            vec![CreatureType::Zombie],
            2,
            1,
        )
    }
}

/// Phyrexian Archivist — {6} 4/5. Reach. {2}, {T}: target card from a graveyard to the bottom of
/// its owner's library.
pub fn phyrexian_archivist() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Reach],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            tap_cost: true,
            effect: Effect::Move {
                what: target_filtered(R::InGraveyard),
                to: ZoneDest::Library {
                    who: PlayerRef::OwnerOfMoved,
                    pos: LibraryPosition::Bottom,
                },
            },
            ..Default::default()
        }],
        ..creature(
            "Phyrexian Archivist",
            cost(&[generic(6)]),
            vec![CreatureType::Phyrexian, CreatureType::Construct],
            4,
            5,
        )
    }
}

/// Dawnray Archer — {2}{U} 1/1. Exalted. {W}, {T}: 1 damage to target attacking or blocking
/// creature.
pub fn dawnray_archer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exalted()],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[w()]),
            tap_cost: true,
            effect: Effect::DealDamage {
                to: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Dawnray Archer",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Archer],
            1,
            1,
        )
    }
}

/// Janjeet Sentry — {2}{U} 2/3. ETB: {E}{E}. {T}, pay {E}{E}: tap or untap target artifact or
/// creature.
pub fn janjeet_sentry() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddEnergy(Value::Const(2)))],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            energy_cost: 2,
            effect: Effect::TapOrUntap {
                what: target_filtered(R::Artifact.or(R::Creature)),
            },
            ..Default::default()
        }],
        ..creature(
            "Janjeet Sentry",
            cost(&[generic(2), u()]),
            vec![CreatureType::Vedalken, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Goblin Blast-Runner — {R} 1/2. +2/+0 and menace while you sacrificed a permanent this turn.
pub fn goblin_blast_runner() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "This creature gets +2/+0 and has menace as long as you sacrificed a permanent this turn.",
                StaticEffect::WhileCondition {
                    condition: Predicate::PermanentsSacrificedThisTurnAtLeast {
                        who: PlayerRef::You,
                        at_least: Value::ONE,
                    },
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: Selector::This,
                        power: 2,
                        toughness: 0,
                    }),
                },
            ),
            static_ab(
                "This creature gets +2/+0 and has menace as long as you sacrificed a permanent this turn.",
                StaticEffect::WhileCondition {
                    condition: Predicate::PermanentsSacrificedThisTurnAtLeast {
                        who: PlayerRef::You,
                        at_least: Value::ONE,
                    },
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: Selector::This,
                        keyword: Keyword::Menace,
                    }),
                },
            ),
        ],
        ..creature("Goblin Blast-Runner", cost(&[r()]), vec![CreatureType::Goblin], 1, 2)
    }
}

/// Broodwarden — {3}{G}{G} 4/4. Your Eldrazi Spawn get +2/+1.
pub fn broodwarden() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Eldrazi Spawn creatures you control get +2/+1.",
            StaticEffect::PumpPT {
                applies_to: each(yours(
                    R::HasCreatureType(CreatureType::Eldrazi).and(R::HasCreatureType(CreatureType::Spawn)),
                )),
                power: 2,
                toughness: 1,
            },
        )],
        ..creature(
            "Broodwarden",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Eldrazi, CreatureType::Drone],
            4,
            4,
        )
    }
}

/// Warded Battlements — {2}{W} 0/3. Defender. Your attacking creatures get +1/+0.
pub fn warded_battlements() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: vec![static_ab(
            "Attacking creatures you control get +1/+0.",
            StaticEffect::PumpPT {
                applies_to: each(yours(R::Creature.and(R::IsAttacking))),
                power: 1,
                toughness: 0,
            },
        )],
        ..creature(
            "Warded Battlements",
            cost(&[generic(2), w()]),
            vec![CreatureType::Wall],
            0,
            3,
        )
    }
}

/// Expedition Skulker — {1}{B} 2/2. Deathtouch beside another Rogue.
pub fn expedition_skulker() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature has deathtouch as long as you control another Rogue.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Rogue).and(R::OtherThanSource),
                ))),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Deathtouch,
                }),
            },
        )],
        ..creature(
            "Expedition Skulker",
            cost(&[generic(1), b()]),
            vec![CreatureType::Vampire, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Shaper Apprentice — {1}{U} 2/1. Flying beside another Merfolk.
pub fn shaper_apprentice() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature has flying as long as you control another Merfolk.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Merfolk).and(R::OtherThanSource),
                ))),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Flying,
                }),
            },
        )],
        ..creature(
            "Shaper Apprentice",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            1,
        )
    }
}

/// Blood-Cursed Knight — {1}{W}{B} 3/2. With an enchantment: +1/+1 and lifelink.
pub fn blood_cursed_knight() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "As long as you control an enchantment, this creature gets +1/+1 and has lifelink.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SelectorExists(each(yours(R::Enchantment))),
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: Selector::This,
                        power: 1,
                        toughness: 1,
                    }),
                },
            ),
            static_ab(
                "As long as you control an enchantment, this creature gets +1/+1 and has lifelink.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SelectorExists(each(yours(R::Enchantment))),
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: Selector::This,
                        keyword: Keyword::Lifelink,
                    }),
                },
            ),
        ],
        ..creature(
            "Blood-Cursed Knight",
            cost(&[generic(1), w(), b()]),
            vec![CreatureType::Vampire, CreatureType::Knight],
            3,
            2,
        )
    }
}

/// Woodborn Behemoth — {3}{G}{G} 4/4. With eight lands: +4/+4 and trample.
pub fn woodborn_behemoth() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "As long as you control eight or more lands, this creature gets +4/+4 and has trample.",
                StaticEffect::WhileCondition {
                    condition: Predicate::ValueAtLeast(Value::CountOf(Arc::new(each(yours(R::Land)))), Value::Const(8)),
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: Selector::This,
                        power: 4,
                        toughness: 4,
                    }),
                },
            ),
            static_ab(
                "As long as you control eight or more lands, this creature gets +4/+4 and has trample.",
                StaticEffect::WhileCondition {
                    condition: Predicate::ValueAtLeast(Value::CountOf(Arc::new(each(yours(R::Land)))), Value::Const(8)),
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: Selector::This,
                        keyword: Keyword::Trample,
                    }),
                },
            ),
        ],
        ..creature(
            "Woodborn Behemoth",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Madrush Cyclops — {1}{B}{R}{G} 3/4. Your creatures have haste.
pub fn madrush_cyclops() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Creatures you control have haste.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature)),
                keyword: Keyword::Haste,
            },
        )],
        ..creature(
            "Madrush Cyclops",
            cost(&[generic(1), b(), r(), g()]),
            vec![CreatureType::Cyclops, CreatureType::Warrior],
            3,
            4,
        )
    }
}

/// Marauder's Axe — {2} artifact. Equipment, equip {2}: +2/+0.
pub fn marauders_axe() -> CardDefinition {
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
        ..permanent("Marauder's Axe", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Greatsword — {3} artifact. Equipment, equip {3}: +3/+0.
pub fn greatsword() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(3)]))],
        equipped_bonus: Some(EquipBonus {
            power: 3,
            ..Default::default()
        }),
        ..permanent("Greatsword", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Sylvok Lifestaff — {1} artifact. Equipment, equip {1}: +1/+0. Equipped creature dies: gain 3
/// life.
pub fn sylvok_lifestaff() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus {
            power: 1,
            triggers_on_equipment: true,
            triggered_abilities: vec![on_dies(Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            })],
            ..Default::default()
        }),
        ..permanent("Sylvok Lifestaff", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Irontread Crusher — {4} 6/6 Vehicle, crew 3. .
pub fn irontread_crusher() -> CardDefinition {
    vehicle("Irontread Crusher", cost(&[generic(4)]), vec![Keyword::Crew(3)], 6, 6)
}

/// Moonglove Extract — {3} artifact. Sacrifice: 2 damage to any target.
pub fn moonglove_extract() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..permanent("Moonglove Extract", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Leshrac's Rite — {B} Aura. Swampwalk.
pub fn leshracs_rite() -> CardDefinition {
    aura(
        "Leshrac's Rite",
        cost(&[b()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::Landwalk(LandType::Swamp)],
            ..Default::default()
        },
    )
}

/// Burrowing — {R} Aura. Mountainwalk.
pub fn burrowing() -> CardDefinition {
    aura(
        "Burrowing",
        cost(&[r()]),
        R::Creature,
        EquipBonus {
            keywords: vec![Keyword::Landwalk(LandType::Mountain)],
            ..Default::default()
        },
    )
}

/// Suppression Bonds — {3}{W} Aura. On a nonland permanent: it can't attack or block or activate
/// abilities.
pub fn suppression_bonds() -> CardDefinition {
    aura(
        "Suppression Bonds",
        cost(&[generic(3), w()]),
        R::Permanent.and(R::Nonland),
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
            ..Default::default()
        },
    )
}

/// Tall as a Beanstalk — {3}{G} Aura. +3/+3, reach, and a Giant as well.
pub fn tall_as_a_beanstalk() -> CardDefinition {
    aura(
        "Tall as a Beanstalk",
        cost(&[generic(3), g()]),
        R::Creature,
        EquipBonus {
            power: 3,
            toughness: 3,
            keywords: vec![Keyword::Reach],
            add_creature_types: vec![CreatureType::Giant],
            ..Default::default()
        },
    )
}

/// Emrakul's Influence — {2}{G}{G} enchantment. Casting an Eldrazi creature spell of mana value 7
/// or more: draw two.
pub fn emrakuls_influence() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(
                R::Creature
                    .and(R::HasCreatureType(CreatureType::Eldrazi))
                    .and(R::ManaValueAtLeast(7)),
            ),
            effect: draw(2),
        }],
        ..permanent(
            "Emrakul's Influence",
            cost(&[generic(2), g(), g()]),
            CardType::Enchantment,
        )
    }
}

/// Navigator's Ruin — {2}{U} enchantment. Raid — your end step: target opponent mills four.
pub fn navigators_ruin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl)
                .with_filter(Predicate::PlayerAttackedThisTurn { who: PlayerRef::You }),
            effect: Effect::Mill {
                who: target_filtered(R::OpponentPlayer),
                amount: Value::Const(4),
            },
        }],
        ..permanent("Navigator's Ruin", cost(&[generic(2), u()]), CardType::Enchantment)
    }
}

/// Failed Inspection — {2}{U}{U} instant. Counter target spell; loot.
pub fn failed_inspection() -> CardDefinition {
    card(
        "Failed Inspection",
        cost(&[generic(2), u(), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell {
                what: target_filtered(R::IsSpellOnStack),
            },
            draw(1),
            Effect::Discard {
                who: Selector::You,
                amount: Value::ONE,
                random: false,
            },
        ]),
    )
}

/// Revolutionary Rebuff — {1}{U} instant. Counter target nonartifact spell unless its controller
/// pays {2}.
pub fn revolutionary_rebuff() -> CardDefinition {
    card(
        "Revolutionary Rebuff",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::CounterUnlessPaid {
            what: target_filtered(R::IsSpellOnStack.and(R::Artifact.negate())),
            mana_cost: cost(&[generic(2)]),
            exile: false,
            extra_generic: None,
            if_paid: None,
        },
    )
}

/// Essence Extraction — {1}{B}{B} instant. 3 damage to target creature; gain 3 life.
pub fn essence_extraction() -> CardDefinition {
    card(
        "Essence Extraction",
        cost(&[generic(1), b(), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::Const(3),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Limits of Solidarity — {3}{R} sorcery. Steal, untap and haste target creature this turn. Cycling
/// {2}.
pub fn limits_of_solidarity() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Limits of Solidarity",
            cost(&[generic(3), r()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::GainControl {
                    what: target_filtered(R::Creature),
                    to: None,
                    duration: Duration::EndOfTurn,
                },
                Effect::Untap {
                    what: Selector::Target(0),
                    up_to: None,
                },
                grant_eot(Selector::Target(0), Keyword::Haste),
            ]),
        )
    }
}

/// Vault Skyward — {U} instant. Target creature gains flying; untap it.
pub fn vault_skyward() -> CardDefinition {
    card(
        "Vault Skyward",
        cost(&[u()]),
        CardType::Instant,
        Effect::Seq(vec![
            grant_eot(target_filtered(R::Creature), Keyword::Flying),
            Effect::Untap {
                what: Selector::Target(0),
                up_to: None,
            },
        ]),
    )
}

/// Blessed Wine — {1}{W} instant. Gain 1 life; draw a card next upkeep.
pub fn blessed_wine() -> CardDefinition {
    card(
        "Blessed Wine",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ONE,
            },
            Effect::AtNextTurnsUpkeep {
                body: Box::new(draw(1)),
            },
        ]),
    )
}

/// Untamed Might — {X}{G} instant. Target creature gets +X/+X.
pub fn untamed_might() -> CardDefinition {
    card(
        "Untamed Might",
        cost(&[x(), g()]),
        CardType::Instant,
        Effect::PumpPT {
            what: target_filtered(R::Creature),
            power: Value::XFromCost,
            toughness: Value::XFromCost,
            duration: Duration::EndOfTurn,
        },
    )
}

/// Hungry Flames — {2}{R} instant. 3 damage to target creature and 2 to target player or
/// planeswalker.
pub fn hungry_flames() -> CardDefinition {
    card(
        "Hungry Flames",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::Const(3),
            },
            Effect::DealDamage {
                to: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Player.or(R::Planeswalker),
                },
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Cunning Strike — {3}{U}{R} instant. 2 damage to target creature and 2 to target player or
/// planeswalker; draw a card.
pub fn cunning_strike() -> CardDefinition {
    card(
        "Cunning Strike",
        cost(&[generic(3), u(), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::Const(2),
            },
            Effect::DealDamage {
                to: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Player.or(R::Planeswalker),
                },
                amount: Value::Const(2),
            },
            draw(1),
        ]),
    )
}

/// Salvage — {G} sorcery. Target card from your graveyard to the top of your library.
pub fn salvage() -> CardDefinition {
    card(
        "Salvage",
        cost(&[g()]),
        CardType::Sorcery,
        Effect::Move {
            what: target_filtered(R::Any.from_your_graveyard()),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOfMoved,
                pos: LibraryPosition::Top,
            },
        },
    )
}

/// Blur of Blades — {1}{R} instant. A -1/-1 counter on target creature and 2 damage to its
/// controller.
pub fn blur_of_blades() -> CardDefinition {
    card(
        "Blur of Blades",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::AddCounter {
                what: target_filtered(R::Creature),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::ONE,
            },
            Effect::DealDamage {
                to: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Puncture Bolt — {1}{R} instant. 1 damage to target creature and a -1/-1 counter on it.
pub fn puncture_bolt() -> CardDefinition {
    card(
        "Puncture Bolt",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::ONE,
            },
            Effect::AddCounter {
                what: Selector::Target(0),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::ONE,
            },
        ]),
    )
}

/// Stinging Shot — {G} instant. Three -1/-1 counters on target flyer. Cycling {2}.
pub fn stinging_shot() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Stinging Shot",
            cost(&[g()]),
            CardType::Instant,
            Effect::AddCounter {
                what: target_filtered(R::Creature.and(R::HasKeyword(Keyword::Flying))),
                kind: CounterType::MinusOneMinusOne,
                amount: Value::Const(3),
            },
        )
    }
}

/// Saving Grasp — {U} instant. Return target creature you own to your hand. Flashback {W}.
pub fn saving_grasp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[w()]))],
        ..card(
            "Saving Grasp",
            cost(&[u()]),
            CardType::Instant,
            Effect::Move {
                what: target_filtered(R::Creature.and(R::OwnedByYou)),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        )
    }
}

/// Tail Slash — {2}{R} instant. Target creature you control hits target creature you don't control
/// for its power.
pub fn tail_slash() -> CardDefinition {
    card(
        "Tail Slash",
        cost(&[generic(2), r()]),
        CardType::Instant,
        Effect::DealDamageEqualToPower {
            source: target_filtered(yours(R::Creature)),
            target: Selector::TargetFiltered {
                slot: 1,
                filter: R::Creature.and(R::ControlledByYou.negate()),
            },
        },
    )
}

/// Fruition — {G} sorcery. Gain 1 life per Forest on the battlefield.
pub fn fruition() -> CardDefinition {
    card(
        "Fruition",
        cost(&[g()]),
        CardType::Sorcery,
        Effect::GainLife {
            who: Selector::You,
            amount: Value::CountOf(Arc::new(each(R::HasLandType(LandType::Forest)))),
        },
    )
}

/// Spidery Grasp — {2}{G} instant. Untap target creature; +2/+4 and reach.
pub fn spidery_grasp() -> CardDefinition {
    card(
        "Spidery Grasp",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Untap {
                what: target_filtered(R::Creature),
                up_to: None,
            },
            pump(Selector::Target(0), Value::Const(2), 4),
            grant_eot(Selector::Target(0), Keyword::Reach),
        ]),
    )
}

/// Shocking Grasp — {1}{U} instant. Target creature gets -2/-0; draw a card.
pub fn shocking_grasp() -> CardDefinition {
    card(
        "Shocking Grasp",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Seq(vec![pump(target_filtered(R::Creature), Value::Const(-2), 0), draw(1)]),
    )
}

/// Uncanny Speed — {1}{R} instant. Target creature gets +3/+0 and haste.
pub fn uncanny_speed() -> CardDefinition {
    card(
        "Uncanny Speed",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(3), 0),
            grant_eot(Selector::Target(0), Keyword::Haste),
        ]),
    )
}

/// Appeal to Eirdu — {3}{W} instant. Convoke. One or two target creatures get +2/+1.
pub fn appeal_to_eirdu() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        ..card(
            "Appeal to Eirdu",
            cost(&[generic(3), w()]),
            CardType::Instant,
            Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 1,
                filter: R::Creature,
                effect: Box::new(pump(Selector::Target(0), Value::Const(2), 1)),
            },
        )
    }
}

/// Stampede — {1}{G}{G} instant. Attacking creatures get +1/+0 and trample.
pub fn stampede() -> CardDefinition {
    card(
        "Stampede",
        cost(&[generic(1), g(), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(each(R::Creature.and(R::IsAttacking)), Value::ONE, 0),
            grant_eot(each(R::Creature.and(R::IsAttacking)), Keyword::Trample),
        ]),
    )
}

/// Set Adrift — {5}{U} sorcery. Delve. Target nonland permanent to the top of its owner's library.
pub fn set_adrift() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Delve],
        ..card(
            "Set Adrift",
            cost(&[generic(5), u()]),
            CardType::Sorcery,
            Effect::Move {
                what: target_filtered(R::Permanent.and(R::Nonland)),
                to: ZoneDest::Library {
                    who: PlayerRef::OwnerOfMoved,
                    pos: LibraryPosition::Top,
                },
            },
        )
    }
}

/// Whisk Away — {2}{U} instant. Target attacking or blocking creature to the top of its owner's
/// library.
pub fn whisk_away() -> CardDefinition {
    card(
        "Whisk Away",
        cost(&[generic(2), u()]),
        CardType::Instant,
        Effect::Move {
            what: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOfMoved,
                pos: LibraryPosition::Top,
            },
        },
    )
}

/// Thoughtweft Gambit — {4}{W/U}{W/U} instant. Tap your opponents' creatures and untap yours.
pub fn thoughtweft_gambit() -> CardDefinition {
    card(
        "Thoughtweft Gambit",
        cost(&[
            generic(4),
            hybrid(Color::White, Color::Blue),
            hybrid(Color::White, Color::Blue),
        ]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Tap {
                what: each(R::Creature.and(R::ControlledByOpponent)),
            },
            Effect::Untap {
                what: each(yours(R::Creature)),
                up_to: None,
            },
        ]),
    )
}

/// Take into Custody — {U} instant. Tap target creature; it skips its next untap.
pub fn take_into_custody() -> CardDefinition {
    card(
        "Take into Custody",
        cost(&[u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Tap {
                what: target_filtered(R::Creature),
            },
            Effect::SkipNextUntap {
                what: Selector::Target(0),
            },
        ]),
    )
}

/// Rooftop Nuisance — {2}{U} sorcery. Casualty 1. Tap target creature; it skips its next untap.
/// Draw a card.
pub fn rooftop_nuisance() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Casualty(1)],
        ..card(
            "Rooftop Nuisance",
            cost(&[generic(2), u()]),
            CardType::Sorcery,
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
}

/// Blessed Light — {4}{W} instant. Exile target creature or enchantment.
pub fn blessed_light() -> CardDefinition {
    card(
        "Blessed Light",
        cost(&[generic(4), w()]),
        CardType::Instant,
        Effect::Exile {
            what: target_filtered(R::Creature.or(R::Enchantment)),
        },
    )
}

/// Eviscerate — {3}{B} sorcery. Destroy target creature.
pub fn eviscerate() -> CardDefinition {
    card(
        "Eviscerate",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Creature),
        },
    )
}

/// Winter's Grasp — {1}{G}{G} sorcery. Destroy target land.
pub fn winters_grasp() -> CardDefinition {
    card(
        "Winter's Grasp",
        cost(&[generic(1), g(), g()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Land),
        },
    )
}

/// Melt Terrain — {2}{R}{R} sorcery. Destroy target land; 2 damage to its controller.
pub fn melt_terrain() -> CardDefinition {
    card(
        "Melt Terrain",
        cost(&[generic(2), r(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Land),
            },
            Effect::DealDamage {
                to: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Structural Distortion — {3}{R} sorcery. Exile target artifact or land; 2 damage to its
/// controller.
pub fn structural_distortion() -> CardDefinition {
    card(
        "Structural Distortion",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: Selector::Player(PlayerRef::ControllerOf(Arc::new(target_filtered(
                    R::Artifact.or(R::Land),
                )))),
                amount: Value::Const(2),
            },
            Effect::Exile {
                what: Selector::Target(0),
            },
        ]),
    )
}

/// Fry — {1}{R} instant. Can't be countered. 5 damage to target white or blue creature or
/// planeswalker.
pub fn fry() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        ..card(
            "Fry",
            cost(&[generic(1), r()]),
            CardType::Instant,
            Effect::DealDamage {
                to: target_filtered(
                    R::Creature
                        .or(R::Planeswalker)
                        .and(R::HasColor(Color::White).or(R::HasColor(Color::Blue))),
                ),
                amount: Value::Const(5),
            },
        )
    }
}

/// Bargain — {2}{W} sorcery. Target opponent draws a card; gain 7 life.
pub fn bargain() -> CardDefinition {
    card(
        "Bargain",
        cost(&[generic(2), w()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Draw {
                who: target_filtered(R::OpponentPlayer),
                amount: Value::ONE,
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(7),
            },
        ]),
    )
}

/// Leave in the Dust — {3}{U} instant. Return target nonland permanent to its owner's hand; draw a
/// card.
pub fn leave_in_the_dust() -> CardDefinition {
    card(
        "Leave in the Dust",
        cost(&[generic(3), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Move {
                what: target_filtered(R::Permanent.and(R::Nonland)),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
            draw(1),
        ]),
    )
}

/// Collective Nightmare — {2}{B} instant. Convoke. Target creature gets -3/-3.
pub fn collective_nightmare() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        ..card(
            "Collective Nightmare",
            cost(&[generic(2), b()]),
            CardType::Instant,
            pump(target_filtered(R::Creature), Value::Const(-3), -3),
        )
    }
}

/// Violet Pall — {4}{B} instant. Kindred — Faerie. Destroy target nonblack creature; a 1/1 flying
/// Faerie Rogue.
pub fn violet_pall() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Instant],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Faerie],
            ..Default::default()
        },
        ..card(
            "Violet Pall",
            cost(&[generic(4), b()]),
            CardType::Instant,
            Effect::Seq(vec![
                Effect::Destroy {
                    what: target_filtered(R::Creature.and(R::HasColor(Color::Black).negate())),
                },
                mint(
                    Value::ONE,
                    TokenDefinition {
                        keywords: vec![Keyword::Flying],
                        ..token(
                            "Faerie Rogue",
                            1,
                            1,
                            vec![Color::Black],
                            vec![CreatureType::Faerie, CreatureType::Rogue],
                        )
                    },
                ),
            ]),
        )
    }
}

/// Unagi's Spray — {U} instant. Target creature gets -4/-0; draw a card with a sea creature.
pub fn unagis_spray() -> CardDefinition {
    card(
        "Unagi's Spray",
        cost(&[u()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(-4), 0),
            Effect::If {
                cond: Predicate::SelectorExists(each(yours(R::HasCreatureType(CreatureType::Fish).or(
                    R::HasCreatureType(CreatureType::Octopus).or(
                        R::HasCreatureType(CreatureType::Otter).or(
                            R::HasCreatureType(CreatureType::Seal).or(
                                R::HasCreatureType(CreatureType::Serpent).or(R::HasCreatureType(CreatureType::Whale)),
                            ),
                        ),
                    ),
                )))),
                then: Box::new(draw(1)),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Scale Blessing — {3}{W} instant. Bolster 1, then a +1/+1 counter on each creature you control
/// with one.
pub fn scale_blessing() -> CardDefinition {
    card(
        "Scale Blessing",
        cost(&[generic(3), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            bolster(1),
            counters(
                each(yours(R::Creature.and(R::WithCounter(CounterType::PlusOnePlusOne)))),
                1,
            ),
        ]),
    )
}
