//! EDHREC-ranked Commander cards no list had yet (ranks 22,000-29,000), seventh
//! batch: commons that need no new mechanic. Tests in
//! `tests/recent_b/cmdr_dec22_e.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector,
    StaticAbility, Subtypes, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    battle_cry, blocks, connive, etb, exalted, on_attack, on_dies, target_any, target_filtered,
};
use crate::effect::{Duration, Effect, LibraryPosition, PlayerRef, Predicate, StaticEffect, Value, ZoneDest};
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};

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

/// Scaled Wurm — {7}{G} 7/6.
pub fn scaled_wurm() -> CardDefinition {
    creature("Scaled Wurm", cost(&[generic(7), g()]), vec![CreatureType::Wurm], 7, 6)
}

/// Woolly Thoctar — {R}{G}{W} 5/4.
pub fn woolly_thoctar() -> CardDefinition {
    creature(
        "Woolly Thoctar",
        cost(&[r(), g(), w()]),
        vec![CreatureType::Beast],
        5,
        4,
    )
}

/// Silvercoat Lion — {1}{W} 2/2.
pub fn silvercoat_lion() -> CardDefinition {
    creature(
        "Silvercoat Lion",
        cost(&[generic(1), w()]),
        vec![CreatureType::Cat],
        2,
        2,
    )
}

/// Harrier Naga — {2}{G} 3/3.
pub fn harrier_naga() -> CardDefinition {
    creature(
        "Harrier Naga",
        cost(&[generic(2), g()]),
        vec![CreatureType::Snake, CreatureType::Warrior],
        3,
        3,
    )
}

/// Thornhide Wolves — {4}{G} 4/5.
pub fn thornhide_wolves() -> CardDefinition {
    creature(
        "Thornhide Wolves",
        cost(&[generic(4), g()]),
        vec![CreatureType::Wolf],
        4,
        5,
    )
}

/// Kindercatch — {3}{G}{G}{G} 6/6.
pub fn kindercatch() -> CardDefinition {
    creature(
        "Kindercatch",
        cost(&[generic(3), g(), g(), g()]),
        vec![CreatureType::Spirit],
        6,
        6,
    )
}

/// Whiptail Wurm — {6}{G} 8/5.
pub fn whiptail_wurm() -> CardDefinition {
    creature(
        "Whiptail Wurm",
        cost(&[generic(6), g()]),
        vec![CreatureType::Wurm],
        8,
        5,
    )
}

/// Ancient Carp — {4}{U} 2/5.
pub fn ancient_carp() -> CardDefinition {
    creature("Ancient Carp", cost(&[generic(4), u()]), vec![CreatureType::Fish], 2, 5)
}

/// Great Sable Stag — {1}{G}{G} 3/3. CantBeCountered, Protection, Protection.
pub fn great_sable_stag() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CantBeCountered,
            Keyword::Protection(Color::Blue),
            Keyword::Protection(Color::Black),
        ],
        ..creature(
            "Great Sable Stag",
            cost(&[generic(1), g(), g()]),
            vec![CreatureType::Elk],
            3,
            3,
        )
    }
}

/// Zodiac Rabbit — {G} 1/1. Landwalk.
pub fn zodiac_rabbit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Forest)],
        ..creature("Zodiac Rabbit", cost(&[g()]), vec![CreatureType::Rabbit], 1, 1)
    }
}

/// Ukud Cobra — {3}{B} 2/5. Deathtouch.
pub fn ukud_cobra() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        ..creature("Ukud Cobra", cost(&[generic(3), b()]), vec![CreatureType::Snake], 2, 5)
    }
}

/// Story Seeker — {1}{W} 2/2. Lifelink.
pub fn story_seeker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Story Seeker",
            cost(&[generic(1), w()]),
            vec![CreatureType::Dwarf, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Swift Spinner — {3}{G} 2/3. Flash, Reach.
pub fn swift_spinner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Reach],
        ..creature(
            "Swift Spinner",
            cost(&[generic(3), g()]),
            vec![CreatureType::Spider],
            2,
            3,
        )
    }
}

/// Woolly Loxodon — {5}{G}{G} 6/7. Morph.
pub fn woolly_loxodon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[generic(5), g()]))],
        ..creature(
            "Woolly Loxodon",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Elephant, CreatureType::Warrior],
            6,
            7,
        )
    }
}

/// Sanguinary Mage — {1}{R} 1/3. Prowess.
pub fn sanguinary_mage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        ..creature(
            "Sanguinary Mage",
            cost(&[generic(1), r()]),
            vec![CreatureType::Vampire, CreatureType::Wizard],
            1,
            3,
        )
    }
}

/// Rustrazor Butcher — {1}{R} 1/2. FirstStrike, Wither.
pub fn rustrazor_butcher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Wither],
        ..creature(
            "Rustrazor Butcher",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            2,
        )
    }
}

/// Iroas's Champion — {1}{R}{W} 2/2. DoubleStrike.
pub fn iroass_champion() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        ..creature(
            "Iroas's Champion",
            cost(&[generic(1), r(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Cloudcrown Oak — {2}{G}{G} 3/4. Reach.
pub fn cloudcrown_oak() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        ..creature(
            "Cloudcrown Oak",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Treefolk, CreatureType::Warrior],
            3,
            4,
        )
    }
}

/// Hand of Silumgar — {1}{B} 2/1. Deathtouch.
pub fn hand_of_silumgar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        ..creature(
            "Hand of Silumgar",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            1,
        )
    }
}

/// Tundra Wall — {1}{W} 0/4. Defender.
pub fn tundra_wall() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        ..creature("Tundra Wall", cost(&[generic(1), w()]), vec![CreatureType::Wall], 0, 4)
    }
}

/// Oversoul of Dusk — {G/W}{G/W}{G/W}{G/W}{G/W} 5/5. Protection, Protection, Protection.
pub fn oversoul_of_dusk() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Protection(Color::Blue),
            Keyword::Protection(Color::Black),
            Keyword::Protection(Color::Red),
        ],
        ..creature(
            "Oversoul of Dusk",
            cost(&[
                hybrid(Color::Green, Color::White),
                hybrid(Color::Green, Color::White),
                hybrid(Color::Green, Color::White),
                hybrid(Color::Green, Color::White),
                hybrid(Color::Green, Color::White),
            ]),
            vec![CreatureType::Spirit, CreatureType::Avatar],
            5,
            5,
        )
    }
}

/// Moat Piranhas — {1}{U} 3/3. Defender.
pub fn moat_piranhas() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        ..creature(
            "Moat Piranhas",
            cost(&[generic(1), u()]),
            vec![CreatureType::Fish],
            3,
            3,
        )
    }
}

/// Deranged Whelp — {1}{R} 2/1. Menace.
pub fn deranged_whelp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        ..creature(
            "Deranged Whelp",
            cost(&[generic(1), r()]),
            vec![CreatureType::Wolf],
            2,
            1,
        )
    }
}

/// Jeskai Windscout — {2}{U} 2/1. Flying, Prowess.
pub fn jeskai_windscout() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Prowess],
        ..creature(
            "Jeskai Windscout",
            cost(&[generic(2), u()]),
            vec![CreatureType::Bird, CreatureType::Scout],
            2,
            1,
        )
    }
}

/// Wrecking Crew — {4}{R} 4/5. Reach, Trample.
pub fn wrecking_crew() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Trample],
        ..creature(
            "Wrecking Crew",
            cost(&[generic(4), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            4,
            5,
        )
    }
}

/// Armored Pegasus — {1}{W} 1/2. Flying.
pub fn armored_pegasus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature(
            "Armored Pegasus",
            cost(&[generic(1), w()]),
            vec![CreatureType::Pegasus],
            1,
            2,
        )
    }
}

/// Wall of Torches — {1}{R} 4/1. Defender.
pub fn wall_of_torches() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        ..creature(
            "Wall of Torches",
            cost(&[generic(1), r()]),
            vec![CreatureType::Wall],
            4,
            1,
        )
    }
}

/// Smoldering Butcher — {3}{B} 4/2. Wither.
pub fn smoldering_butcher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        ..creature(
            "Smoldering Butcher",
            cost(&[generic(3), b()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            4,
            2,
        )
    }
}

/// Goblin Glider — {1}{R} 1/1. Flying, CantBlock.
pub fn goblin_glider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CantBlock],
        ..creature(
            "Goblin Glider",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin],
            1,
            1,
        )
    }
}

/// Vampire Outcasts — {2}{B}{B} 2/2. Bloodthirst, Lifelink.
pub fn vampire_outcasts() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Bloodthirst(2), Keyword::Lifelink],
        ..creature(
            "Vampire Outcasts",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Vampire],
            2,
            2,
        )
    }
}

/// Wing Commando — {2}{U} 2/2. Flying, Prowess.
pub fn wing_commando() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Prowess],
        ..creature(
            "Wing Commando",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// Accursed Spirit — {3}{B} 3/2. Intimidate.
pub fn accursed_spirit() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Intimidate],
        ..creature(
            "Accursed Spirit",
            cost(&[generic(3), b()]),
            vec![CreatureType::Spirit],
            3,
            2,
        )
    }
}

/// Thunder-Thrash Elder — {2}{R} 1/1. Devour.
pub fn thunder_thrash_elder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Devour(3)],
        ..creature(
            "Thunder-Thrash Elder",
            cost(&[generic(2), r()]),
            vec![CreatureType::Lizard, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Gods' Hall Guardian — {5}{W} 3/6. Vigilance. Foretell {3}{W}.
pub fn gods_hall_guardian() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        foretell_cost: Some(cost(&[generic(3), w()])),
        ..creature(
            "Gods' Hall Guardian",
            cost(&[generic(5), w()]),
            vec![CreatureType::Cat],
            3,
            6,
        )
    }
}

/// Hill Giant Herdgorger — {4}{G}{G} 7/6. ETB: gain 3 life.
pub fn hill_giant_herdgorger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Hill Giant Herdgorger",
            cost(&[generic(4), g(), g()]),
            vec![CreatureType::Giant],
            7,
            6,
        )
    }
}

/// Koala-Sheep — {2}{W} 3/2. ETB: gain 3 life.
pub fn koala_sheep() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Koala-Sheep",
            cost(&[generic(2), w()]),
            vec![CreatureType::Bear, CreatureType::Sheep],
            3,
            2,
        )
    }
}

/// Savannah Sage — {1}{W} 2/2. ETB: gain 2 life.
pub fn savannah_sage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Savannah Sage",
            cost(&[generic(1), w()]),
            vec![CreatureType::Cat, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Echo Inspector — {3}{U} 2/3. Flying. ETB: connives.
pub fn echo_inspector() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(connive(1))],
        ..creature(
            "Echo Inspector",
            cost(&[generic(3), u()]),
            vec![CreatureType::Bird, CreatureType::Rogue],
            2,
            3,
        )
    }
}

/// Homarid Explorer — {3}{U} 3/3. ETB: target player mills four.
pub fn homarid_explorer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Mill {
            who: target_filtered(R::Player),
            amount: Value::Const(4),
        })],
        ..creature(
            "Homarid Explorer",
            cost(&[generic(3), u()]),
            vec![CreatureType::Homarid, CreatureType::Scout],
            3,
            3,
        )
    }
}

/// Howling Giant — {5}{G}{G} 5/5. Reach. ETB: two 2/2 Wolves.
pub fn howling_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(mint(
            Value::Const(2),
            token("Wolf", 2, 2, vec![Color::Green], vec![CreatureType::Wolf]),
        ))],
        ..creature(
            "Howling Giant",
            cost(&[generic(5), g(), g()]),
            vec![CreatureType::Giant, CreatureType::Druid],
            5,
            5,
        )
    }
}

/// Dimir Informant — {2}{U} 1/4. ETB: surveil 2.
pub fn dimir_informant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Surveil {
            who: PlayerRef::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Dimir Informant",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            1,
            4,
        )
    }
}

/// Howling Banshee — {2}{B}{B} 3/3. Flying. ETB: each player loses 3 life.
pub fn howling_banshee() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::LoseLife {
            who: Selector::Player(PlayerRef::EachPlayer),
            amount: Value::Const(3),
        })],
        ..creature(
            "Howling Banshee",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Crossway Vampire — {1}{R}{R} 3/2. ETB: target creature can't block this turn.
pub fn crossway_vampire() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(grant_eot(target_filtered(R::Creature), Keyword::CantBlock))],
        ..creature(
            "Crossway Vampire",
            cost(&[generic(1), r(), r()]),
            vec![CreatureType::Vampire],
            3,
            2,
        )
    }
}

/// Stromkirk Mentor — {3}{B} 4/2. ETB: a +1/+1 counter on another target Vampire you control.
pub fn stromkirk_mentor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(counters(
            target_filtered(yours(R::HasCreatureType(CreatureType::Vampire).and(R::OtherThanSource))),
            1,
        ))],
        ..creature(
            "Stromkirk Mentor",
            cost(&[generic(3), b()]),
            vec![CreatureType::Vampire, CreatureType::Soldier],
            4,
            2,
        )
    }
}

/// Plundering Predator — {4}{R} 3/3. Flying. ETB: you may discard a card to draw one.
pub fn plundering_predator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::MayDiscard {
            description: "Discard a card to draw a card?".into(),
            count: Value::ONE,
            then: Box::new(draw(1)),
            else_: None,
        })],
        ..creature(
            "Plundering Predator",
            cost(&[generic(4), r()]),
            vec![CreatureType::Dragon],
            3,
            3,
        )
    }
}

/// Timbermare — {3}{G} 5/5. Haste, echo {5}{G}. ETB: tap all other creatures.
pub fn timbermare() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste, Keyword::Echo(cost(&[generic(5), g()]))],
        triggered_abilities: vec![etb(Effect::Tap {
            what: each(R::Creature.and(R::OtherThanSource)),
        })],
        ..creature(
            "Timbermare",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elemental, CreatureType::Horse],
            5,
            5,
        )
    }
}

/// Somberwald Stag — {3}{G}{G} 4/3. ETB: you may have it fight target creature you don't control.
pub fn somberwald_stag() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Fight target creature?".into(),
            body: Box::new(Effect::Fight {
                attacker: Selector::This,
                defender: target_filtered(R::Creature.and(R::ControlledByYou.negate())),
            }),
        })],
        ..creature(
            "Somberwald Stag",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Elk],
            4,
            3,
        )
    }
}

/// Apothecary Geist — {3}{W} 2/3. Flying. ETB: with another Spirit, gain 3 life.
pub fn apothecary_geist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource).with_filter(
                Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Spirit).and(R::OtherThanSource),
                ))),
            ),
            effect: Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
        })],
        ..creature(
            "Apothecary Geist",
            cost(&[generic(3), w()]),
            vec![CreatureType::Spirit],
            2,
            3,
        )
    }
}

/// Krosan Druid — {2}{G} 2/3. Kicker {4}{G}. ETB, if kicked: gain 10 life.
pub fn krosan_druid() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(4), g()]))],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource)
                .with_filter(Predicate::SpellWasKicked),
            effect: Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(10),
            },
        }],
        ..creature(
            "Krosan Druid",
            cost(&[generic(2), g()]),
            vec![CreatureType::Centaur, CreatureType::Druid],
            2,
            3,
        )
    }
}

/// Spinal Centipede — {2}{B} 3/2. Dies: a +1/+1 counter on target creature you control.
pub fn spinal_centipede() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(counters(target_filtered(yours(R::Creature)), 1))],
        ..creature(
            "Spinal Centipede",
            cost(&[generic(2), b()]),
            vec![CreatureType::Insect],
            3,
            2,
        )
    }
}

/// Pitchburn Devils — {4}{R} 3/3. Dies: 3 damage to any target.
pub fn pitchburn_devils() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::DealDamage {
            to: target_any(),
            amount: Value::Const(3),
        })],
        ..creature(
            "Pitchburn Devils",
            cost(&[generic(4), r()]),
            vec![CreatureType::Devil],
            3,
            3,
        )
    }
}

/// Polluted Dead — {4}{B} 3/3. Dies: destroy target land.
pub fn polluted_dead() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::Destroy {
            what: target_filtered(R::Land),
        })],
        ..creature(
            "Polluted Dead",
            cost(&[generic(4), b()]),
            vec![CreatureType::Zombie],
            3,
            3,
        )
    }
}

/// Spirit of Malevolence — {1}{B} 2/1. Dies: each opponent loses 1 life and you gain 1.
pub fn spirit_of_malevolence() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::Seq(vec![
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::ONE,
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ONE,
            },
        ]))],
        ..creature(
            "Spirit of Malevolence",
            cost(&[generic(1), b()]),
            vec![CreatureType::Spirit],
            2,
            1,
        )
    }
}

/// Graceful Cat — {2}{W} 2/2. Attacks: +1/+1.
pub fn graceful_cat() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(Selector::This, Value::ONE, 1))],
        ..creature("Graceful Cat", cost(&[generic(2), w()]), vec![CreatureType::Cat], 2, 2)
    }
}

/// Mardu Roughrider — {2}{R}{W}{B} 5/4. Attacks: target creature can't block this turn.
pub fn mardu_roughrider() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(grant_eot(target_filtered(R::Creature), Keyword::CantBlock))],
        ..creature(
            "Mardu Roughrider",
            cost(&[generic(2), r(), w(), b()]),
            vec![CreatureType::Orc, CreatureType::Warrior],
            5,
            4,
        )
    }
}

/// Goblin Locksmith — {1}{R} 2/1. Attacks: creatures with defender can't block this turn.
pub fn goblin_locksmith() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::MatchingCantBlockThisTurn {
            filter: R::Creature.and(R::HasKeyword(Keyword::Defender)),
            live: true,
        })],
        ..creature(
            "Goblin Locksmith",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Rogue],
            2,
            1,
        )
    }
}

/// Rhox Veteran — {3}{W} 2/4. Battle cry. Attacks: tap target creature an opponent controls.
pub fn rhox_veteran() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            battle_cry(1),
            on_attack(Effect::Tap {
                what: target_filtered(R::Creature.and(R::ControlledByOpponent)),
            }),
        ],
        ..creature(
            "Rhox Veteran",
            cost(&[generic(3), w()]),
            vec![CreatureType::Rhino, CreatureType::Soldier],
            2,
            4,
        )
    }
}

/// Merfolk Skyscout — {2}{U}{U} 2/3. Flying. Attacks or blocks: untap target permanent.
pub fn merfolk_skyscout() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            on_attack(Effect::Untap {
                what: target_filtered(R::Permanent),
                up_to: None,
            }),
            blocks(Effect::Untap {
                what: target_filtered(R::Permanent),
                up_to: None,
            }),
        ],
        ..creature(
            "Merfolk Skyscout",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Scout],
            2,
            3,
        )
    }
}

/// Waveskimmer Aven — {2}{G}{W}{U} 2/4. Flying, exalted.
pub fn waveskimmer_aven() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![exalted()],
        ..creature(
            "Waveskimmer Aven",
            cost(&[generic(2), g(), w(), u()]),
            vec![CreatureType::Bird, CreatureType::Soldier],
            2,
            4,
        )
    }
}

/// Gloryscale Viashino — {1}{R}{G}{W} 3/3. Casting a multicolored spell: +3/+3.
pub fn gloryscale_viashino() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: you_cast(R::Multicolored),
            effect: pump(Selector::This, Value::Const(3), 3),
        }],
        ..creature(
            "Gloryscale Viashino",
            cost(&[generic(1), r(), g(), w()]),
            vec![CreatureType::Lizard, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Territorial Gorger — {3}{R} 2/2. Trample. Getting {E}: +2/+2.
pub fn territorial_gorger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EnergyGained, EventScope::YourControl),
            effect: pump(Selector::This, Value::Const(2), 2),
        }],
        ..creature(
            "Territorial Gorger",
            cost(&[generic(3), r()]),
            vec![CreatureType::Gremlin],
            2,
            2,
        )
    }
}

/// Thraben Standard Bearer — {W} 1/1. {1}{W}, {T}, discard a card: a 1/1 white Human Soldier.
pub fn thraben_standard_bearer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), w()]),
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            effect: mint(
                Value::ONE,
                token(
                    "Human Soldier",
                    1,
                    1,
                    vec![Color::White],
                    vec![CreatureType::Human, CreatureType::Soldier],
                ),
            ),
            ..Default::default()
        }],
        ..creature(
            "Thraben Standard Bearer",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Fan Bearer — {W} 1/2. {2}, {T}: tap target creature.
pub fn fan_bearer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            tap_cost: true,
            effect: Effect::Tap {
                what: target_filtered(R::Creature),
            },
            ..Default::default()
        }],
        ..creature("Fan Bearer", cost(&[w()]), vec![CreatureType::Zombie], 1, 2)
    }
}

/// Locthwain Gargoyle — {1} 0/3. {4}: +2/+0 and flying.
pub fn locthwain_gargoyle() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(4)]),
            effect: Effect::Seq(vec![
                pump(Selector::This, Value::Const(2), 0),
                grant_eot(Selector::This, Keyword::Flying),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Locthwain Gargoyle",
            cost(&[generic(1)]),
            vec![CreatureType::Gargoyle],
            0,
            3,
        )
    }
}

/// Welder Automaton — {2} 2/1. {3}{R}: 1 damage to each opponent.
pub fn welder_automaton() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), r()]),
            effect: Effect::DealDamage {
                to: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Welder Automaton",
            cost(&[generic(2)]),
            vec![CreatureType::Construct],
            2,
            1,
        )
    }
}

/// Kin-Tree Warden — {G} 1/1. {2}: regenerate. Morph {G}.
pub fn kin_tree_warden() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[g()]))],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            effect: Effect::Regenerate { what: Selector::This },
            ..Default::default()
        }],
        ..creature(
            "Kin-Tree Warden",
            cost(&[g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Dwarven Lieutenant — {R}{R} 1/2. {1}{R}: target Dwarf gets +1/+0.
pub fn dwarven_lieutenant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            effect: pump(
                target_filtered(R::Creature.and(R::HasCreatureType(CreatureType::Dwarf))),
                Value::ONE,
                0,
            ),
            ..Default::default()
        }],
        ..creature(
            "Dwarven Lieutenant",
            cost(&[r(), r()]),
            vec![CreatureType::Dwarf, CreatureType::Soldier],
            1,
            2,
        )
    }
}

/// Lim-Dûl's High Guard — {1}{B}{B} 2/1. First strike. {1}{B}: regenerate.
pub fn lim_duls_high_guard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            effect: Effect::Regenerate { what: Selector::This },
            ..Default::default()
        }],
        ..creature(
            "Lim-Dûl's High Guard",
            cost(&[generic(1), b(), b()]),
            vec![CreatureType::Skeleton],
            2,
            1,
        )
    }
}

/// Merfolk Mesmerist — {1}{U} 1/2. {U}, {T}: target player mills two.
pub fn merfolk_mesmerist() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            tap_cost: true,
            effect: Effect::Mill {
                who: target_filtered(R::Player),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Merfolk Mesmerist",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            1,
            2,
        )
    }
}

/// Flame-Chain Mauler — {1}{R} 2/2. {1}{R}: +1/+0 and menace.
pub fn flame_chain_mauler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), r()]),
            effect: Effect::Seq(vec![
                pump(Selector::This, Value::ONE, 0),
                grant_eot(Selector::This, Keyword::Menace),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Flame-Chain Mauler",
            cost(&[generic(1), r()]),
            vec![CreatureType::Elemental, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Juniper Order Druid — {2}{G} 1/1. {T}: untap target land.
pub fn juniper_order_druid() -> CardDefinition {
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
            "Juniper Order Druid",
            cost(&[generic(2), g()]),
            vec![CreatureType::Human, CreatureType::Cleric, CreatureType::Druid],
            1,
            1,
        )
    }
}

/// Bold Impaler — {R} 1/2. {2}{R}: +2/+0.
pub fn bold_impaler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), r()]),
            effect: pump(Selector::This, Value::Const(2), 0),
            ..Default::default()
        }],
        ..creature(
            "Bold Impaler",
            cost(&[r()]),
            vec![CreatureType::Vampire, CreatureType::Knight],
            1,
            2,
        )
    }
}

/// Beacon Behemoth — {3}{G}{G} 5/3. {1}: target creature with power 5 or greater gains vigilance.
pub fn beacon_behemoth() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            effect: grant_eot(target_filtered(R::Creature.and(R::PowerAtLeast(5))), Keyword::Vigilance),
            ..Default::default()
        }],
        ..creature(
            "Beacon Behemoth",
            cost(&[generic(3), g(), g()]),
            vec![CreatureType::Beast],
            5,
            3,
        )
    }
}

/// Vagrant Plowbeasts — {5}{G}{W} 6/6. {1}: regenerate target creature with power 5 or greater.
pub fn vagrant_plowbeasts() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            effect: Effect::Regenerate {
                what: target_filtered(R::Creature.and(R::PowerAtLeast(5))),
            },
            ..Default::default()
        }],
        ..creature(
            "Vagrant Plowbeasts",
            cost(&[generic(5), g(), w()]),
            vec![CreatureType::Beast],
            6,
            6,
        )
    }
}

/// Duergar Assailant — {R/W} 1/1. Sacrifice: 1 damage to target attacking or blocking creature.
pub fn duergar_assailant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            effect: Effect::DealDamage {
                to: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Duergar Assailant",
            cost(&[hybrid(Color::Red, Color::White)]),
            vec![CreatureType::Dwarf, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Duergar Mine-Captain — {2}{R/W} 2/1. {1}{R/W}, {Q}: attacking creatures get +1/+0.
pub fn duergar_mine_captain() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), hybrid(Color::Red, Color::White)]),
            untap_self_cost: true,
            effect: pump(each(R::Creature.and(R::IsAttacking)), Value::ONE, 0),
            ..Default::default()
        }],
        ..creature(
            "Duergar Mine-Captain",
            cost(&[generic(2), hybrid(Color::Red, Color::White)]),
            vec![CreatureType::Dwarf, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Fyndhorn Brownie — {2}{G} 1/1. {2}{G}, {T}: untap target creature.
pub fn fyndhorn_brownie() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), g()]),
            tap_cost: true,
            effect: Effect::Untap {
                what: target_filtered(R::Creature),
                up_to: None,
            },
            ..Default::default()
        }],
        ..creature(
            "Fyndhorn Brownie",
            cost(&[generic(2), g()]),
            vec![CreatureType::Ouphe],
            1,
            1,
        )
    }
}

/// Magmaw — {3}{R}{R} 4/4. {1}, sacrifice a nonland permanent: 1 damage to any target.
pub fn magmaw() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            sac_other_filter: Some((R::Permanent.and(R::Nonland), 1)),
            sac_other_may_be_source: true,
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Magmaw",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Tar Pitcher — {3}{R} 2/2. {T}, sacrifice a Goblin: 2 damage to any target.
pub fn tar_pitcher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_filter: Some((R::HasCreatureType(CreatureType::Goblin), 1)),
            sac_other_may_be_source: true,
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Tar Pitcher",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Bog Naughty — {3}{B}{B} 3/3. Flying. {2}{B}, sacrifice a Food: target creature gets -3/-3.
pub fn bog_naughty() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), b()]),
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Food), 1)),
            effect: pump(target_filtered(R::Creature), Value::Const(-3), -3),
            ..Default::default()
        }],
        ..creature(
            "Bog Naughty",
            cost(&[generic(3), b(), b()]),
            vec![CreatureType::Faerie],
            3,
            3,
        )
    }
}

/// Caged Zombie — {2}{B} 2/3. {1}{B}, {T}, only if a creature died this turn: each opponent loses 2
/// life.
pub fn caged_zombie() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            tap_cost: true,
            condition: Some(Predicate::CreatureDiedThisTurnMatching { filter: R::Creature }),
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Caged Zombie",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie],
            2,
            3,
        )
    }
}

/// Militant Inquisitor — {2}{W} 2/3. +1/+0 per Equipment you control.
pub fn militant_inquisitor() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature gets +1/+0 for each Equipment you control.",
            StaticEffect::PumpPTByValue {
                applies_to: Selector::This,
                power: Value::CountOf(Arc::new(each(yours(R::HasArtifactSubtype(ArtifactSubtype::Equipment))))),
                toughness: Value::ZERO,
            },
        )],
        ..creature(
            "Militant Inquisitor",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Ainok Artillerist — {2}{G} 4/1. Reach with a +1/+1 counter.
pub fn ainok_artillerist() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature has reach as long as it has a +1/+1 counter on it.",
            StaticEffect::WhileCondition {
                condition: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::WithCounter(CounterType::PlusOnePlusOne),
                },
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Reach,
                }),
            },
        )],
        ..creature(
            "Ainok Artillerist",
            cost(&[generic(2), g()]),
            vec![CreatureType::Dog, CreatureType::Archer],
            4,
            1,
        )
    }
}

/// Sun-Crested Pterodon — {4}{W} 2/5. Flying; vigilance beside another Dinosaur.
pub fn sun_crested_pterodon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![static_ab(
            "This creature has vigilance as long as you control another Dinosaur.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Dinosaur).and(R::OtherThanSource),
                ))),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Vigilance,
                }),
            },
        )],
        ..creature(
            "Sun-Crested Pterodon",
            cost(&[generic(4), w()]),
            vec![CreatureType::Dinosaur],
            2,
            5,
        )
    }
}

/// Foundry Screecher — {2}{B} 2/1. Flying; +1/+0 with an artifact.
pub fn foundry_screecher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![static_ab(
            "This creature gets +1/+0 as long as you control an artifact.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(R::Artifact))),
                inner: Box::new(StaticEffect::PumpPT {
                    applies_to: Selector::This,
                    power: 1,
                    toughness: 0,
                }),
            },
        )],
        ..creature(
            "Foundry Screecher",
            cost(&[generic(2), b()]),
            vec![CreatureType::Bat],
            2,
            1,
        )
    }
}

/// Daggersail Aeronaut — {3}{R} 3/2. Flying during your turn.
pub fn daggersail_aeronaut() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "During your turn, this creature has flying.",
            StaticEffect::WhileCondition {
                condition: Predicate::IsTurnOf(PlayerRef::You),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Flying,
                }),
            },
        )],
        ..creature(
            "Daggersail Aeronaut",
            cost(&[generic(3), r()]),
            vec![CreatureType::Goblin],
            3,
            2,
        )
    }
}

/// Fresh-Faced Recruit — {1}{R/W} 2/1. First strike during your turn.
pub fn fresh_faced_recruit() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "During your turn, this creature has first strike.",
            StaticEffect::WhileCondition {
                condition: Predicate::IsTurnOf(PlayerRef::You),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::FirstStrike,
                }),
            },
        )],
        ..creature(
            "Fresh-Faced Recruit",
            cost(&[generic(1), hybrid(Color::Red, Color::White)]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Crew Captain — {B}{R}{G} 4/2. Haste; indestructible the turn it enters.
pub fn crew_captain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        static_abilities: vec![static_ab(
            "This creature has indestructible as long as it entered this turn.",
            StaticEffect::WhileCondition {
                condition: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::EnteredThisTurn,
                },
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Indestructible,
                }),
            },
        )],
        ..creature(
            "Crew Captain",
            cost(&[b(), r(), g()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            4,
            2,
        )
    }
}

/// Swooping Protector — {3}{W} 2/1. Flash, flying. Enters with a shield counter.
pub fn swooping_protector() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        enters_with_counters: Some((CounterType::Shield, Value::ONE)),
        ..creature(
            "Swooping Protector",
            cost(&[generic(3), w()]),
            vec![CreatureType::Bird, CreatureType::Citizen],
            2,
            1,
        )
    }
}

/// Jackhammer — {1}{R} artifact. Equipment, equip {2}: +2/+0.
pub fn jackhammer() -> CardDefinition {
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
        ..permanent("Jackhammer", cost(&[generic(1), r()]), CardType::Artifact)
    }
}

/// Marble Chalice — {2}{W} artifact. {T}: gain 1 life.
pub fn marble_chalice() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::GainLife {
                who: Selector::You,
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..permanent("Marble Chalice", cost(&[generic(2), w()]), CardType::Artifact)
    }
}

/// Onyx Goblet — {2}{B} artifact. {T}: target player loses 1 life.
pub fn onyx_goblet() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::LoseLife {
                who: target_filtered(R::Player),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..permanent("Onyx Goblet", cost(&[generic(2), b()]), CardType::Artifact)
    }
}

/// Vial of Poison — {1} artifact. {1}, sacrifice: target creature gains deathtouch.
pub fn vial_of_poison() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            sac_cost: true,
            effect: grant_eot(target_filtered(R::Creature), Keyword::Deathtouch),
            ..Default::default()
        }],
        ..permanent("Vial of Poison", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Tower of Calamities — {4} artifact. {8}, {T}: 12 damage to target creature.
pub fn tower_of_calamities() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(8)]),
            tap_cost: true,
            effect: Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::Const(12),
            },
            ..Default::default()
        }],
        ..permanent("Tower of Calamities", cost(&[generic(4)]), CardType::Artifact)
    }
}

/// Soul Net — {1} artifact. A creature dies: you may pay {1} to gain 1 life.
pub fn soul_net() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer),
            effect: Effect::MayPay {
                description: "Pay {1} to gain 1 life?".into(),
                mana_cost: cost(&[generic(1)]),
                body: Box::new(Effect::GainLife {
                    who: Selector::You,
                    amount: Value::ONE,
                }),
                else_: None,
            },
        }],
        ..permanent("Soul Net", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Vessel of Paramnesia — {1}{U} enchantment. {U}, sacrifice: target player mills three; draw a
/// card.
pub fn vessel_of_paramnesia() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            sac_cost: true,
            effect: Effect::Seq(vec![
                Effect::Mill {
                    who: target_filtered(R::Player),
                    amount: Value::Const(3),
                },
                draw(1),
            ]),
            ..Default::default()
        }],
        ..permanent("Vessel of Paramnesia", cost(&[generic(1), u()]), CardType::Enchantment)
    }
}

/// Mantle of Webs — {1}{G} Aura. +1/+3 and reach.
pub fn mantle_of_webs() -> CardDefinition {
    aura(
        "Mantle of Webs",
        cost(&[generic(1), g()]),
        R::Creature,
        EquipBonus {
            power: 1,
            toughness: 3,
            keywords: vec![Keyword::Reach],
            ..Default::default()
        },
    )
}

/// Boon of Emrakul — {2}{B} Aura. +3/-3.
pub fn boon_of_emrakul() -> CardDefinition {
    aura(
        "Boon of Emrakul",
        cost(&[generic(2), b()]),
        R::Creature,
        EquipBonus {
            power: 3,
            toughness: -3,
            ..Default::default()
        },
    )
}

/// Siegecraft — {3}{W} Aura. +2/+4.
pub fn siegecraft() -> CardDefinition {
    aura(
        "Siegecraft",
        cost(&[generic(3), w()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 4,
            ..Default::default()
        },
    )
}

/// Outwit — {U} instant. Counter target spell that targets a player.
pub fn outwit() -> CardDefinition {
    card(
        "Outwit",
        cost(&[u()]),
        CardType::Instant,
        Effect::CounterSpell {
            what: target_filtered(R::IsSpellOnStack.and(R::SpellTargetsMatching(Arc::new(R::Player)))),
        },
    )
}

/// Deadly Visit — {3}{B}{B} sorcery. Destroy target creature; surveil 2.
pub fn deadly_visit() -> CardDefinition {
    card(
        "Deadly Visit",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature),
            },
            Effect::Surveil {
                who: PlayerRef::You,
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Lich's Caress — {3}{B}{B} sorcery. Destroy target creature; gain 3 life.
pub fn lichs_caress() -> CardDefinition {
    card(
        "Lich's Caress",
        cost(&[generic(3), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Impale — {2}{B}{B} sorcery. Destroy target creature.
pub fn impale() -> CardDefinition {
    card(
        "Impale",
        cost(&[generic(2), b(), b()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Creature),
        },
    )
}

/// Craterize — {3}{R} sorcery. Destroy target land.
pub fn craterize() -> CardDefinition {
    card(
        "Craterize",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Destroy {
            what: target_filtered(R::Land),
        },
    )
}

/// Finishing Blow — {4}{B} instant. Destroy target creature or planeswalker.
pub fn finishing_blow() -> CardDefinition {
    card(
        "Finishing Blow",
        cost(&[generic(4), b()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(R::Creature.or(R::Planeswalker)),
        },
    )
}

/// Certain Death — {5}{B} sorcery. Destroy target creature; its controller loses 2 life and you
/// gain 2.
pub fn certain_death() -> CardDefinition {
    card(
        "Certain Death",
        cost(&[generic(5), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature),
            },
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                amount: Value::Const(2),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Geist Snatch — {2}{U}{U} instant. Counter target creature spell; a 1/1 flying Spirit.
pub fn geist_snatch() -> CardDefinition {
    card(
        "Geist Snatch",
        cost(&[generic(2), u(), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell {
                what: target_filtered(R::IsSpellOnStack.and(R::Creature)),
            },
            mint(
                Value::ONE,
                TokenDefinition {
                    keywords: vec![Keyword::Flying],
                    ..token("Spirit", 1, 1, vec![Color::Blue], vec![CreatureType::Spirit])
                },
            ),
        ]),
    )
}

/// False Summoning — {1}{U} instant. Counter target creature spell.
pub fn false_summoning() -> CardDefinition {
    card(
        "False Summoning",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::CounterSpell {
            what: target_filtered(R::IsSpellOnStack.and(R::Creature)),
        },
    )
}

/// Lost in the Mist — {3}{U}{U} instant. Counter target spell; return target permanent to its
/// owner's hand.
pub fn lost_in_the_mist() -> CardDefinition {
    card(
        "Lost in the Mist",
        cost(&[generic(3), u(), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterSpell {
                what: target_filtered(R::IsSpellOnStack),
            },
            Effect::Move {
                what: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Permanent,
                },
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            },
        ]),
    )
}

/// Regenerate — {1}{G} instant. Regenerate target creature.
pub fn regenerate() -> CardDefinition {
    card(
        "Regenerate",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Regenerate {
            what: target_filtered(R::Creature),
        },
    )
}

/// Heal the Scars — {3}{G} instant. Regenerate target creature; gain life equal to its toughness.
pub fn heal_the_scars() -> CardDefinition {
    card(
        "Heal the Scars",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Regenerate {
                what: target_filtered(R::Creature),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ToughnessOf(Arc::new(Selector::Target(0))),
            },
        ]),
    )
}

/// Springsage Ritual — {3}{G} instant. Destroy target artifact or enchantment; gain 4 life.
pub fn springsage_ritual() -> CardDefinition {
    card(
        "Springsage Ritual",
        cost(&[generic(3), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Artifact.or(R::Enchantment)),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(4),
            },
        ]),
    )
}

/// Tortoise Formation — {3}{U} instant. Your creatures gain shroud.
pub fn tortoise_formation() -> CardDefinition {
    card(
        "Tortoise Formation",
        cost(&[generic(3), u()]),
        CardType::Instant,
        grant_eot(each(yours(R::Creature)), Keyword::Shroud),
    )
}

/// Emergent Growth — {3}{G} sorcery. Target creature gets +5/+5 and must be blocked.
pub fn emergent_growth() -> CardDefinition {
    card(
        "Emergent Growth",
        cost(&[generic(3), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(5), 5),
            grant_eot(Selector::Target(0), Keyword::MustBeBlocked),
        ]),
    )
}

/// Nature's Cloak — {2}{G} sorcery. Your green creatures gain forestwalk.
pub fn natures_cloak() -> CardDefinition {
    card(
        "Nature's Cloak",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        grant_eot(
            each(yours(R::Creature.and(R::HasColor(Color::Green)))),
            Keyword::Landwalk(LandType::Forest),
        ),
    )
}

/// Volcanic Rush — {4}{R} instant. Attacking creatures get +2/+0 and trample.
pub fn volcanic_rush() -> CardDefinition {
    card(
        "Volcanic Rush",
        cost(&[generic(4), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(each(R::Creature.and(R::IsAttacking)), Value::Const(2), 0),
            grant_eot(each(R::Creature.and(R::IsAttacking)), Keyword::Trample),
        ]),
    )
}

/// Pursue Glory — {3}{R} instant. Attacking creatures get +2/+0. Cycling {2}.
pub fn pursue_glory() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Pursue Glory",
            cost(&[generic(3), r()]),
            CardType::Instant,
            pump(each(R::Creature.and(R::IsAttacking)), Value::Const(2), 0),
        )
    }
}

/// Clip Wings — {1}{G} instant. Each opponent sacrifices a flyer.
pub fn clip_wings() -> CardDefinition {
    card(
        "Clip Wings",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Sacrifice {
            who: Selector::Player(PlayerRef::EachOpponent),
            count: Value::ONE,
            filter: R::Creature.and(R::HasKeyword(Keyword::Flying)),
        },
    )
}

/// Mindstab — {5}{B} sorcery. Target player discards three. Suspend 4—{B}.
pub fn mindstab() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Suspend(4, cost(&[b()]))],
        ..card(
            "Mindstab",
            cost(&[generic(5), b()]),
            CardType::Sorcery,
            Effect::Discard {
                who: target_filtered(R::Player),
                amount: Value::Const(3),
                random: false,
            },
        )
    }
}

/// Death Rattle — {5}{B} instant. Delve. Destroy target nongreen creature, no regeneration.
pub fn death_rattle() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Delve],
        ..card(
            "Death Rattle",
            cost(&[generic(5), b()]),
            CardType::Instant,
            Effect::DestroyNoRegen {
                what: target_filtered(R::Creature.and(R::HasColor(Color::Green).negate())),
            },
        )
    }
}

/// Join Forces — {2}{W} instant. Untap up to two target creatures; each gets +2/+2.
pub fn join_forces() -> CardDefinition {
    card(
        "Join Forces",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::Creature,
            effect: Box::new(Effect::Seq(vec![
                Effect::Untap {
                    what: Selector::Target(0),
                    up_to: None,
                },
                pump(Selector::Target(0), Value::Const(2), 2),
            ])),
        },
    )
}

/// Jaya's Firenado — {4}{R} sorcery. 5 damage to target creature or planeswalker; scry 1.
pub fn jayas_firenado() -> CardDefinition {
    card(
        "Jaya's Firenado",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature.or(R::Planeswalker)),
                amount: Value::Const(5),
            },
            Effect::Scry {
                who: PlayerRef::You,
                amount: Value::ONE,
            },
        ]),
    )
}

/// Wistful Thinking — {2}{U} sorcery. Target player draws two, then discards four.
pub fn wistful_thinking() -> CardDefinition {
    card(
        "Wistful Thinking",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Draw {
                who: target_filtered(R::Player),
                amount: Value::Const(2),
            },
            Effect::Discard {
                who: Selector::Target(0),
                amount: Value::Const(4),
                random: false,
            },
        ]),
    )
}

/// Command the Storm — {4}{R} instant. 5 damage to target creature.
pub fn command_the_storm() -> CardDefinition {
    card(
        "Command the Storm",
        cost(&[generic(4), r()]),
        CardType::Instant,
        Effect::DealDamage {
            to: target_filtered(R::Creature),
            amount: Value::Const(5),
        },
    )
}

/// Electrify — {3}{R} instant. 4 damage to target creature.
pub fn electrify() -> CardDefinition {
    card(
        "Electrify",
        cost(&[generic(3), r()]),
        CardType::Instant,
        Effect::DealDamage {
            to: target_filtered(R::Creature),
            amount: Value::Const(4),
        },
    )
}

/// Sylvan Bounty — {5}{G} instant. Target player gains 8 life. Basic landcycling {1}{G}.
pub fn sylvan_bounty() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Typecycling(Box::new((
            cost(&[generic(1), g()]),
            R::IsBasicLand,
        )))],
        ..card(
            "Sylvan Bounty",
            cost(&[generic(5), g()]),
            CardType::Instant,
            Effect::GainLife {
                who: target_filtered(R::Player),
                amount: Value::Const(8),
            },
        )
    }
}

/// Déjà Vu — {2}{U} sorcery. Return target sorcery card from your graveyard to hand.
pub fn deja_vu() -> CardDefinition {
    card(
        "Déjà Vu",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::Move {
            what: target_filtered(R::HasCardType(CardType::Sorcery).from_your_graveyard()),
            to: ZoneDest::Hand(PlayerRef::You),
        },
    )
}

/// Hymn of Rebirth — {3}{G}{W} sorcery. Reanimate target creature card from any graveyard.
pub fn hymn_of_rebirth() -> CardDefinition {
    card(
        "Hymn of Rebirth",
        cost(&[generic(3), g(), w()]),
        CardType::Sorcery,
        Effect::Move {
            what: target_filtered(R::Creature.from_any_graveyard()),
            to: ZoneDest::Battlefield {
                controller: PlayerRef::You,
                tapped: false,
            },
        },
    )
}

/// Wild Hunger — {2}{G} instant. Target creature gets +3/+1 and trample. Flashback {3}{R}.
pub fn wild_hunger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(3), r()]))],
        ..card(
            "Wild Hunger",
            cost(&[generic(2), g()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), Value::Const(3), 1),
                grant_eot(Selector::Target(0), Keyword::Trample),
            ]),
        )
    }
}

/// Blood Feud — {4}{R}{R} sorcery. Target creature fights another target creature.
pub fn blood_feud() -> CardDefinition {
    card(
        "Blood Feud",
        cost(&[generic(4), r(), r()]),
        CardType::Sorcery,
        Effect::Fight {
            attacker: target_filtered(R::Creature),
            defender: Selector::TargetFiltered {
                slot: 1,
                filter: R::Creature.and(R::OtherThanTargetSlot(0)),
            },
        },
    )
}

/// Cradle to Grave — {1}{B} instant. Destroy target nonblack creature that entered this turn.
pub fn cradle_to_grave() -> CardDefinition {
    card(
        "Cradle to Grave",
        cost(&[generic(1), b()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(
                R::Creature
                    .and(R::HasColor(Color::Black).negate())
                    .and(R::EnteredThisTurn),
            ),
        },
    )
}

/// Inner Struggle — {3}{R} instant. Target creature deals its power in damage to itself.
pub fn inner_struggle() -> CardDefinition {
    card(
        "Inner Struggle",
        cost(&[generic(3), r()]),
        CardType::Instant,
        Effect::DealDamageEqualToPower {
            source: target_filtered(R::Creature),
            target: Selector::Target(0),
        },
    )
}

/// Bright Reprisal — {4}{W} instant. Destroy target attacking creature; draw a card.
pub fn bright_reprisal() -> CardDefinition {
    card(
        "Bright Reprisal",
        cost(&[generic(4), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature.and(R::IsAttacking)),
            },
            draw(1),
        ]),
    )
}

/// Syphon Life — {1}{B}{B} sorcery. Target player loses 2 life and you gain 2. Retrace.
pub fn syphon_life() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Retrace],
        ..card(
            "Syphon Life",
            cost(&[generic(1), b(), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::LoseLife {
                    who: target_filtered(R::Player),
                    amount: Value::Const(2),
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: Value::Const(2),
                },
            ]),
        )
    }
}

/// Hideous Visage — {2}{B} sorcery. Your creatures gain intimidate.
pub fn hideous_visage() -> CardDefinition {
    card(
        "Hideous Visage",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        grant_eot(each(yours(R::Creature)), Keyword::Intimidate),
    )
}

/// Broken Dam — {U} sorcery. Tap one or two target creatures without horsemanship.
pub fn broken_dam() -> CardDefinition {
    card(
        "Broken Dam",
        cost(&[u()]),
        CardType::Sorcery,
        Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 1,
            filter: R::Creature.and(R::HasKeyword(Keyword::Horsemanship).negate()),
            effect: Box::new(Effect::Tap {
                what: Selector::Target(0),
            }),
        },
    )
}

/// Inferno Jet — {5}{R} sorcery. 6 damage to target opponent or planeswalker. Cycling {2}.
pub fn inferno_jet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Inferno Jet",
            cost(&[generic(5), r()]),
            CardType::Sorcery,
            Effect::DealDamage {
                to: target_filtered(R::OpponentPlayer.or(R::Planeswalker)),
                amount: Value::Const(6),
            },
        )
    }
}

/// Stand United — {1}{G/W} instant. Target creature gets +2/+2; scry 2 if it's an Ally.
pub fn stand_united() -> CardDefinition {
    card(
        "Stand United",
        cost(&[generic(1), hybrid(Color::Green, Color::White)]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 2),
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::HasCreatureType(CreatureType::Ally),
                },
                then: Box::new(Effect::Scry {
                    who: PlayerRef::You,
                    amount: Value::Const(2),
                }),
                else_: Box::new(Effect::Noop),
            },
        ]),
    )
}

/// Show of Valor — {1}{W} instant. Target creature gets +2/+4.
pub fn show_of_valor() -> CardDefinition {
    card(
        "Show of Valor",
        cost(&[generic(1), w()]),
        CardType::Instant,
        pump(target_filtered(R::Creature), Value::Const(2), 4),
    )
}

/// Great Teacher's Decree — {3}{W} sorcery. Your creatures get +2/+1. Rebound.
pub fn great_teachers_decree() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Rebound],
        ..card(
            "Great Teacher's Decree",
            cost(&[generic(3), w()]),
            CardType::Sorcery,
            pump(each(yours(R::Creature)), Value::Const(2), 1),
        )
    }
}

/// Natural Obsolescence — {1}{G} instant. Target artifact to the bottom of its owner's library.
pub fn natural_obsolescence() -> CardDefinition {
    card(
        "Natural Obsolescence",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Move {
            what: target_filtered(R::Artifact),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOfMoved,
                pos: LibraryPosition::Bottom,
            },
        },
    )
}

/// Enhanced Awareness — {4}{U} instant. Draw three, then discard a card.
pub fn enhanced_awareness() -> CardDefinition {
    card(
        "Enhanced Awareness",
        cost(&[generic(4), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            draw(3),
            Effect::Discard {
                who: Selector::You,
                amount: Value::ONE,
                random: false,
            },
        ]),
    )
}
