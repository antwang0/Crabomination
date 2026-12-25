//! EDHREC-ranked Commander cards no list had yet (ranks 25,000-29,000), eighth
//! batch: commons that need no new mechanic. Tests in
//! `tests/recent_b/cmdr_dec22_e.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R, Selector,
    StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    bolster, control_enchanted, etb, exalted, investigate, on_attack, on_dies, renown, target_any, target_filtered,
    unearth,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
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

/// Tusked Colossodon — {4}{G}{G} 6/5.
pub fn tusked_colossodon() -> CardDefinition {
    creature(
        "Tusked Colossodon",
        cost(&[generic(4), g(), g()]),
        vec![CreatureType::Beast],
        6,
        5,
    )
}

/// Knight of the Keep — {2}{W} 3/2.
pub fn knight_of_the_keep() -> CardDefinition {
    creature(
        "Knight of the Keep",
        cost(&[generic(2), w()]),
        vec![CreatureType::Human, CreatureType::Knight],
        3,
        2,
    )
}

/// Skeletal Crocodile — {3}{B} 5/1.
pub fn skeletal_crocodile() -> CardDefinition {
    creature(
        "Skeletal Crocodile",
        cost(&[generic(3), b()]),
        vec![CreatureType::Crocodile, CreatureType::Skeleton],
        5,
        1,
    )
}

/// Feral Krushok — {4}{G} 5/4.
pub fn feral_krushok() -> CardDefinition {
    creature(
        "Feral Krushok",
        cost(&[generic(4), g()]),
        vec![CreatureType::Beast],
        5,
        4,
    )
}

/// Zodiac Rooster — {1}{G} 2/1. Landwalk.
pub fn zodiac_rooster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Plains)],
        ..creature(
            "Zodiac Rooster",
            cost(&[generic(1), g()]),
            vec![CreatureType::Bird],
            2,
            1,
        )
    }
}

/// Archers of Qarsi — {3}{G} 5/2. Defender, Reach.
pub fn archers_of_qarsi() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Reach],
        ..creature(
            "Archers of Qarsi",
            cost(&[generic(3), g()]),
            vec![CreatureType::Snake, CreatureType::Archer],
            5,
            2,
        )
    }
}

/// Serra Sphinx — {3}{U}{U} 4/4. Flying, Vigilance.
pub fn serra_sphinx() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        ..creature(
            "Serra Sphinx",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Sphinx],
            4,
            4,
        )
    }
}

/// Yotian Medic — {2}{W} 1/4. Lifelink.
pub fn yotian_medic() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Yotian Medic",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Cleric, CreatureType::Soldier],
            1,
            4,
        )
    }
}

/// Marisi's Twinclaws — {2}{R/W}{G} 2/4. DoubleStrike.
pub fn marisis_twinclaws() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        ..creature(
            "Marisi's Twinclaws",
            cost(&[generic(2), hybrid(Color::Red, Color::White), g()]),
            vec![CreatureType::Cat, CreatureType::Warrior],
            2,
            4,
        )
    }
}

/// Champion of Arashin — {3}{W} 3/2. Lifelink.
pub fn champion_of_arashin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        ..creature(
            "Champion of Arashin",
            cost(&[generic(3), w()]),
            vec![CreatureType::Dog, CreatureType::Warrior],
            3,
            2,
        )
    }
}

/// Scuzzback Scrapper — {R/G} 1/1. Wither.
pub fn scuzzback_scrapper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        ..creature(
            "Scuzzback Scrapper",
            cost(&[hybrid(Color::Red, Color::Green)]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Dragon Bell Monk — {2}{W} 2/2. Vigilance, Prowess.
pub fn dragon_bell_monk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::Prowess],
        ..creature(
            "Dragon Bell Monk",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Monk],
            2,
            2,
        )
    }
}

/// Bog Raiders — {2}{B} 2/2. Landwalk.
pub fn bog_raiders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Swamp)],
        ..creature(
            "Bog Raiders",
            cost(&[generic(2), b()]),
            vec![CreatureType::Zombie],
            2,
            2,
        )
    }
}

/// Vengeful Vampire — {4}{B}{B} 3/2. Flying, Undying.
pub fn vengeful_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Undying],
        ..creature(
            "Vengeful Vampire",
            cost(&[generic(4), b(), b()]),
            vec![CreatureType::Vampire],
            3,
            2,
        )
    }
}

/// Alley Strangler — {2}{B} 2/3. Menace.
pub fn alley_strangler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        ..creature(
            "Alley Strangler",
            cost(&[generic(2), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Rogue],
            2,
            3,
        )
    }
}

/// Stormbound Geist — {1}{U}{U} 2/2. Flying, CanBlockOnlyFlying, Undying.
pub fn stormbound_geist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying, Keyword::Undying],
        ..creature(
            "Stormbound Geist",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Spirit],
            2,
            2,
        )
    }
}

/// Aerie Bowmasters — {2}{G}{G} 3/4. Reach, Megamorph.
pub fn aerie_bowmasters() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Megamorph(cost(&[generic(5), g()]))],
        ..creature(
            "Aerie Bowmasters",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Dog, CreatureType::Archer],
            3,
            4,
        )
    }
}

/// Deathgaze Cockatrice — {2}{B}{B} 2/2. Flying, Deathtouch.
pub fn deathgaze_cockatrice() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Deathtouch],
        ..creature(
            "Deathgaze Cockatrice",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Cockatrice],
            2,
            2,
        )
    }
}

/// Shining Aerosaur — {4}{W} 3/4. Flying.
pub fn shining_aerosaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature(
            "Shining Aerosaur",
            cost(&[generic(4), w()]),
            vec![CreatureType::Dinosaur],
            3,
            4,
        )
    }
}

/// Feral Abomination — {5}{B} 5/5. Deathtouch.
pub fn feral_abomination() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        ..creature(
            "Feral Abomination",
            cost(&[generic(5), b()]),
            vec![CreatureType::Thrull],
            5,
            5,
        )
    }
}

/// Feiyi Snake — {1}{G} 2/1. Reach.
pub fn feiyi_snake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        ..creature("Feiyi Snake", cost(&[generic(1), g()]), vec![CreatureType::Snake], 2, 1)
    }
}

/// Yoked Plowbeast — {5}{W}{W} 5/5. Cycling.
pub fn yoked_plowbeast() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..creature(
            "Yoked Plowbeast",
            cost(&[generic(5), w(), w()]),
            vec![CreatureType::Beast],
            5,
            5,
        )
    }
}

/// Bitterbow Sharpshooters — {4}{G} 4/4. Reach, Vigilance.
pub fn bitterbow_sharpshooters() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Vigilance],
        ..creature(
            "Bitterbow Sharpshooters",
            cost(&[generic(4), g()]),
            vec![CreatureType::Jackal, CreatureType::Archer],
            4,
            4,
        )
    }
}

/// Spectral Rider — {W}{W} 2/2. Intimidate.
pub fn spectral_rider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Intimidate],
        ..creature(
            "Spectral Rider",
            cost(&[w(), w()]),
            vec![CreatureType::Spirit, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Goblin Deathraiders — {B}{R} 3/1. Trample.
pub fn goblin_deathraiders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        ..creature(
            "Goblin Deathraiders",
            cost(&[b(), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            3,
            1,
        )
    }
}

/// Turtle-Seals — {3}{U} 2/4. Vigilance.
pub fn turtle_seals() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        ..creature(
            "Turtle-Seals",
            cost(&[generic(3), u()]),
            vec![CreatureType::Turtle, CreatureType::Seal],
            2,
            4,
        )
    }
}

/// Shimmerscale Drake — {4}{U} 3/4. Flying, Cycling.
pub fn shimmerscale_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Cycling(cost(&[generic(2)]))],
        ..creature(
            "Shimmerscale Drake",
            cost(&[generic(4), u()]),
            vec![CreatureType::Drake],
            3,
            4,
        )
    }
}

/// Bloodfire Expert — {2}{R} 3/1. Prowess.
pub fn bloodfire_expert() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        ..creature(
            "Bloodfire Expert",
            cost(&[generic(2), r()]),
            vec![CreatureType::Efreet, CreatureType::Monk],
            3,
            1,
        )
    }
}

/// Uktabi Drake — {G} 2/1. Flying, Haste, Echo.
pub fn uktabi_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Flying,
            Keyword::Haste,
            Keyword::Echo(cost(&[generic(1), g(), g()])),
        ],
        ..creature("Uktabi Drake", cost(&[g()]), vec![CreatureType::Drake], 2, 1)
    }
}

/// Faerie Invaders — {4}{U} 3/3. Flash, Flying.
pub fn faerie_invaders() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        ..creature(
            "Faerie Invaders",
            cost(&[generic(4), u()]),
            vec![CreatureType::Faerie, CreatureType::Rogue],
            3,
            3,
        )
    }
}

/// Ridge Rannet — {5}{R}{R} 6/4. Cycling.
pub fn ridge_rannet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..creature(
            "Ridge Rannet",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Beast],
            6,
            4,
        )
    }
}

/// Wildslayer Elves — {3}{G} 3/3. Wither.
pub fn wildslayer_elves() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        ..creature(
            "Wildslayer Elves",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Outrider of Jhess — {3}{U} 2/2. Exalted.
pub fn outrider_of_jhess() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exalted()],
        ..creature(
            "Outrider of Jhess",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Pharika's Disciple — {3}{G} 2/3. Deathtouch, renown 1.
pub fn pharikas_disciple() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![renown(1)],
        ..creature(
            "Pharika's Disciple",
            cost(&[generic(3), g()]),
            vec![CreatureType::Centaur, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Mishra's Juggernaut — {5} 5/3. Trample; attacks each combat if able. Unearth {5}{R}.
pub fn mishras_juggernaut() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample, Keyword::MustAttack],
        activated_abilities: vec![unearth(cost(&[generic(5), r()]))],
        ..creature(
            "Mishra's Juggernaut",
            cost(&[generic(5)]),
            vec![CreatureType::Juggernaut],
            5,
            3,
        )
    }
}

/// Keldon Raider — {2}{R}{R} 4/3. ETB: you may discard a card to draw one.
pub fn keldon_raider() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDiscard {
            description: "Discard a card to draw a card?".into(),
            count: Value::ONE,
            then: Box::new(draw(1)),
            else_: None,
        })],
        ..creature(
            "Keldon Raider",
            cost(&[generic(2), r(), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            4,
            3,
        )
    }
}

/// Separatist Voidmage — {3}{U} 2/2. ETB: you may return target creature to its owner's hand.
pub fn separatist_voidmage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MayDo {
            description: "Return target creature to its owner's hand?".into(),
            body: Box::new(Effect::Move {
                what: target_filtered(R::Creature),
                to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
            }),
        })],
        ..creature(
            "Separatist Voidmage",
            cost(&[generic(3), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Aven of Enduring Hope — {4}{W} 3/3. Flying. ETB: gain 3 life.
pub fn aven_of_enduring_hope() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Aven of Enduring Hope",
            cost(&[generic(4), w()]),
            vec![CreatureType::Bird, CreatureType::Cleric],
            3,
            3,
        )
    }
}

/// Laboratory Brute — {3}{U} 3/3. ETB: mill four.
pub fn laboratory_brute() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Mill {
            who: Selector::You,
            amount: Value::Const(4),
        })],
        ..creature(
            "Laboratory Brute",
            cost(&[generic(3), u()]),
            vec![CreatureType::Zombie, CreatureType::Horror],
            3,
            3,
        )
    }
}

/// Merrow Witsniper — {U} 1/1. ETB: target player mills a card.
pub fn merrow_witsniper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Mill {
            who: target_filtered(R::Player),
            amount: Value::ONE,
        })],
        ..creature(
            "Merrow Witsniper",
            cost(&[u()]),
            vec![CreatureType::Merfolk, CreatureType::Rogue],
            1,
            1,
        )
    }
}

/// Markov Warlord — {5}{R} 4/4. Haste. ETB: up to two target creatures can't block.
pub fn markov_warlord() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 0,
            filter: R::Creature,
            effect: Box::new(grant_eot(Selector::Target(0), Keyword::CantBlock)),
        })],
        ..creature(
            "Markov Warlord",
            cost(&[generic(5), r()]),
            vec![CreatureType::Vampire, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Rhox Bodyguard — {3}{G}{W} 2/3. Exalted. ETB: gain 3 life.
pub fn rhox_bodyguard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            exalted(),
            etb(Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            }),
        ],
        ..creature(
            "Rhox Bodyguard",
            cost(&[generic(3), g(), w()]),
            vec![CreatureType::Rhino, CreatureType::Monk, CreatureType::Soldier],
            2,
            3,
        )
    }
}

/// Mardu Warshrieker — {3}{R} 3/3. Raid — ETB, if you attacked: add {R}{W}{B}.
pub fn mardu_warshrieker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource)
                .with_filter(Predicate::PlayerAttackedThisTurn { who: PlayerRef::You }),
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![Color::Red, Color::White, Color::Black]),
            },
        }],
        ..creature(
            "Mardu Warshrieker",
            cost(&[generic(3), r()]),
            vec![CreatureType::Orc, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Lawless Broker — {2}{B} 3/2. Dies: a +1/+1 counter on target creature you control.
pub fn lawless_broker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(counters(target_filtered(yours(R::Creature)), 1))],
        ..creature(
            "Lawless Broker",
            cost(&[generic(2), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Rogue],
            3,
            2,
        )
    }
}

/// Guul Draz Mucklord — {2}{B} 2/3. Dies: a +1/+1 counter on target creature you control.
pub fn guul_draz_mucklord() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(counters(target_filtered(yours(R::Creature)), 1))],
        ..creature(
            "Guul Draz Mucklord",
            cost(&[generic(2), b()]),
            vec![CreatureType::Crocodile],
            2,
            3,
        )
    }
}

/// Noxious Toad — {2}{B} 1/1. Dies: each opponent discards a card.
pub fn noxious_toad() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::Discard {
            who: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::ONE,
            random: false,
        })],
        ..creature("Noxious Toad", cost(&[generic(2), b()]), vec![CreatureType::Frog], 1, 1)
    }
}

/// Rottenheart Ghoul — {3}{B} 2/4. Dies: target player discards a card.
pub fn rottenheart_ghoul() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::Discard {
            who: target_filtered(R::Player),
            amount: Value::ONE,
            random: false,
        })],
        ..creature(
            "Rottenheart Ghoul",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie],
            2,
            4,
        )
    }
}

/// Guardian Automaton — {4} 3/3. Dies: gain 3 life.
pub fn guardian_automaton() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![on_dies(Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(3),
        })],
        ..creature(
            "Guardian Automaton",
            cost(&[generic(4)]),
            vec![CreatureType::Construct],
            3,
            3,
        )
    }
}

/// Perimeter Sergeant — {2}{W} 3/2. Attacks: your other Humans get +1/+0.
pub fn perimeter_sergeant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(pump(
            each(yours(
                R::Creature
                    .and(R::HasCreatureType(CreatureType::Human))
                    .and(R::OtherThanSource),
            )),
            Value::ONE,
            0,
        ))],
        ..creature(
            "Perimeter Sergeant",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Dromoka Captain — {2}{W} 1/1. First strike. Attacks: bolster 1.
pub fn dromoka_captain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![on_attack(bolster(1))],
        ..creature(
            "Dromoka Captain",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            1,
            1,
        )
    }
}

/// Star-Crowned Stag — {3}{W} 3/3. Attacks: tap target creature defending player controls.
pub fn star_crowned_stag() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::Tap {
            what: target_filtered(R::Creature.and(R::ControlledByDefendingPlayer)),
        })],
        ..creature(
            "Star-Crowned Stag",
            cost(&[generic(3), w()]),
            vec![CreatureType::Elk],
            3,
            3,
        )
    }
}

/// Village Cannibals — {2}{B} 2/2. Another Human creature dies: a +1/+1 counter.
pub fn village_cannibals() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCreatureType(CreatureType::Human).and(R::OtherThanSource),
                },
            ),
            effect: counters(Selector::This, 1),
        }],
        ..creature(
            "Village Cannibals",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human],
            2,
            2,
        )
    }
}

/// Mummy Paramount — {1}{W} 2/2. Another Zombie of yours enters: +1/+1.
pub fn mummy_paramount() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::AnotherOfYours).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCreatureType(CreatureType::Zombie),
                },
            ),
            effect: pump(Selector::This, Value::ONE, 1),
        }],
        ..creature(
            "Mummy Paramount",
            cost(&[generic(1), w()]),
            vec![CreatureType::Zombie],
            2,
            2,
        )
    }
}

/// Phantasmal Abomination — {1}{U}{U} 5/5. Defender. Becomes a target: sacrifice it.
pub fn phantasmal_abomination() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecameTarget, EventScope::SelfSource),
            effect: Effect::SacrificeSource,
        }],
        ..creature(
            "Phantasmal Abomination",
            cost(&[generic(1), u(), u()]),
            vec![CreatureType::Illusion],
            5,
            5,
        )
    }
}

/// Pendelhaven Elder — {1}{G} 1/1. {T}: your 1/1 creatures get +1/+2.
pub fn pendelhaven_elder() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: pump(
                each(yours(
                    R::Creature
                        .and(R::PowerAtLeast(1))
                        .and(R::PowerAtMost(1))
                        .and(R::ToughnessAtLeast(1))
                        .and(R::ToughnessAtMost(1)),
                )),
                Value::ONE,
                2,
            ),
            ..Default::default()
        }],
        ..creature(
            "Pendelhaven Elder",
            cost(&[generic(1), g()]),
            vec![CreatureType::Elf, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Jungle Delver — {G} 1/1. {3}{G}: a +1/+1 counter.
pub fn jungle_delver() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), g()]),
            effect: counters(Selector::This, 1),
            ..Default::default()
        }],
        ..creature(
            "Jungle Delver",
            cost(&[g()]),
            vec![CreatureType::Merfolk, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Tattermunge Witch — {1}{R/G} 2/1. {R}{G}: blocked creatures get +1/+0 and trample.
pub fn tattermunge_witch() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r(), g()]),
            effect: Effect::Seq(vec![
                pump(each(R::Creature.and(R::IsBlocked)), Value::ONE, 0),
                grant_eot(each(R::Creature.and(R::IsBlocked)), Keyword::Trample),
            ]),
            ..Default::default()
        }],
        ..creature(
            "Tattermunge Witch",
            cost(&[generic(1), hybrid(Color::Red, Color::Green)]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Crimson Mage — {1}{R} 2/1. {R}: target creature you control gains haste.
pub fn crimson_mage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[r()]),
            effect: grant_eot(target_filtered(yours(R::Creature)), Keyword::Haste),
            ..Default::default()
        }],
        ..creature(
            "Crimson Mage",
            cost(&[generic(1), r()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            2,
            1,
        )
    }
}

/// Llanowar Envoy — {2}{G} 3/2. {1}{G}: one mana of any color.
pub fn llanowar_envoy() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), g()]),
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::AnyOneColor(Value::ONE),
            },
            ..Default::default()
        }],
        ..creature(
            "Llanowar Envoy",
            cost(&[generic(2), g()]),
            vec![CreatureType::Elf, CreatureType::Scout],
            3,
            2,
        )
    }
}

/// Simian Brawler — {3}{G} 3/3. Discard a land card: +1/+1.
pub fn simian_brawler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Land, 1)),
            effect: pump(Selector::This, Value::ONE, 1),
            ..Default::default()
        }],
        ..creature(
            "Simian Brawler",
            cost(&[generic(3), g()]),
            vec![CreatureType::Ape, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Quilled Wolf — {1}{G} 2/2. {5}{G}: +4/+4.
pub fn quilled_wolf() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5), g()]),
            effect: pump(Selector::This, Value::Const(4), 4),
            ..Default::default()
        }],
        ..creature("Quilled Wolf", cost(&[generic(1), g()]), vec![CreatureType::Wolf], 2, 2)
    }
}

/// Fireborn Knight — {R/W}{R/W}{R/W}{R/W} 2/3. Double strike. {R/W}{R/W}{R/W}{R/W}: +1/+1.
pub fn fireborn_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[
                hybrid(Color::Red, Color::White),
                hybrid(Color::Red, Color::White),
                hybrid(Color::Red, Color::White),
                hybrid(Color::Red, Color::White),
            ]),
            effect: pump(Selector::This, Value::ONE, 1),
            ..Default::default()
        }],
        ..creature(
            "Fireborn Knight",
            cost(&[
                hybrid(Color::Red, Color::White),
                hybrid(Color::Red, Color::White),
                hybrid(Color::Red, Color::White),
                hybrid(Color::Red, Color::White),
            ]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            3,
        )
    }
}

/// Ingenious Skaab — {2}{U} 2/3. Prowess. {U}: +1/-1.
pub fn ingenious_skaab() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[u()]),
            effect: pump(Selector::This, Value::ONE, -1),
            ..Default::default()
        }],
        ..creature(
            "Ingenious Skaab",
            cost(&[generic(2), u()]),
            vec![CreatureType::Zombie, CreatureType::Horror],
            2,
            3,
        )
    }
}

/// Orcish Vandal — {1}{R} 1/1. {T}, sacrifice an artifact: 2 damage to any target.
pub fn orcish_vandal() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Artifact, 1)),
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Orcish Vandal",
            cost(&[generic(1), r()]),
            vec![CreatureType::Orc, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Trespasser il-Vec — {2}{B} 3/1. Discard a card: shadow until end of turn.
pub fn trespasser_il_vec() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            effect: grant_eot(Selector::This, Keyword::Shadow),
            ..Default::default()
        }],
        ..creature(
            "Trespasser il-Vec",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            3,
            1,
        )
    }
}

/// Elder Druid — {3}{G} 2/2. {3}{G}, {T}: tap or untap target artifact, creature, or land.
pub fn elder_druid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(3), g()]),
            tap_cost: true,
            effect: Effect::TapOrUntap {
                what: target_filtered(R::Artifact.or(R::Creature).or(R::Land)),
            },
            ..Default::default()
        }],
        ..creature(
            "Elder Druid",
            cost(&[generic(3), g()]),
            vec![CreatureType::Elf, CreatureType::Cleric, CreatureType::Druid],
            2,
            2,
        )
    }
}

/// Blazing Hellhound — {2}{B}{R} 4/3. {1}, sacrifice another creature: 1 damage to any target.
pub fn blazing_hellhound() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            sac_other_filter: Some((R::Creature.and(R::OtherThanSource), 1)),
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Blazing Hellhound",
            cost(&[generic(2), b(), r()]),
            vec![CreatureType::Elemental, CreatureType::Dog],
            4,
            3,
        )
    }
}

/// Sootstoke Kindler — {1}{B/R} 1/1. Haste. {T}: target black or red creature gains haste.
pub fn sootstoke_kindler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: grant_eot(
                target_filtered(R::Creature.and(R::HasColor(Color::Black).or(R::HasColor(Color::Red)))),
                Keyword::Haste,
            ),
            ..Default::default()
        }],
        ..creature(
            "Sootstoke Kindler",
            cost(&[generic(1), hybrid(Color::Black, Color::Red)]),
            vec![CreatureType::Elemental, CreatureType::Shaman],
            1,
            1,
        )
    }
}

/// Hand of Justice — {5}{W} 2/6. {T}, tap three untapped white creatures you control: destroy
/// target creature.
pub fn hand_of_justice() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            tap_n_filter: Some((R::Creature.and(R::HasColor(Color::White)), 3)),
            effect: Effect::Destroy {
                what: target_filtered(R::Creature),
            },
            ..Default::default()
        }],
        ..creature(
            "Hand of Justice",
            cost(&[generic(5), w()]),
            vec![CreatureType::Avatar],
            2,
            6,
        )
    }
}

/// Scalding Devil — {1}{R} 1/1. {2}{R}: 1 damage to target player or planeswalker.
pub fn scalding_devil() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), r()]),
            effect: Effect::DealDamage {
                to: target_filtered(R::Player.or(R::Planeswalker)),
                amount: Value::ONE,
            },
            ..Default::default()
        }],
        ..creature(
            "Scalding Devil",
            cost(&[generic(1), r()]),
            vec![CreatureType::Devil],
            1,
            1,
        )
    }
}

/// Skirsdag Supplicant — {2}{B} 2/3. {B}, {T}, discard a card: each player loses 2 life.
pub fn skirsdag_supplicant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[b()]),
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            effect: Effect::LoseLife {
                who: Selector::Player(PlayerRef::EachPlayer),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..creature(
            "Skirsdag Supplicant",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            3,
        )
    }
}

/// Selfless Cathar — {W} 1/1. {1}{W}, sacrifice: your creatures get +1/+1.
pub fn selfless_cathar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), w()]),
            sac_cost: true,
            effect: pump(each(yours(R::Creature)), Value::ONE, 1),
            ..Default::default()
        }],
        ..creature(
            "Selfless Cathar",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Darkthicket Wolf — {1}{G} 2/2. {2}{G}, once each turn: +2/+2.
pub fn darkthicket_wolf() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), g()]),
            once_per_turn: true,
            effect: pump(Selector::This, Value::Const(2), 2),
            ..Default::default()
        }],
        ..creature(
            "Darkthicket Wolf",
            cost(&[generic(1), g()]),
            vec![CreatureType::Wolf],
            2,
            2,
        )
    }
}

/// Yew Spirit — {4}{G} 3/3. {2}{G}{G}: +X/+X, X its power.
pub fn yew_spirit() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2), g(), g()]),
            effect: Effect::PumpPT {
                what: Selector::This,
                power: Value::NonNeg(std::sync::Arc::new(Value::PowerOf(Arc::new(Selector::This)))),
                toughness: Value::NonNeg(std::sync::Arc::new(Value::PowerOf(Arc::new(Selector::This)))),
                duration: Duration::EndOfTurn,
            },
            ..Default::default()
        }],
        ..creature(
            "Yew Spirit",
            cost(&[generic(4), g()]),
            vec![CreatureType::Spirit, CreatureType::Treefolk],
            3,
            3,
        )
    }
}

/// Expedition Champion — {2}{R} 2/3. +2/+0 beside another Warrior.
pub fn expedition_champion() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature gets +2/+0 as long as you control another Warrior.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Warrior).and(R::OtherThanSource),
                ))),
                inner: Box::new(StaticEffect::PumpPT {
                    applies_to: Selector::This,
                    power: 2,
                    toughness: 0,
                }),
            },
        )],
        ..creature(
            "Expedition Champion",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Expedition Healer — {1}{W} 2/2. Vigilance; lifelink beside another Cleric.
pub fn expedition_healer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        static_abilities: vec![static_ab(
            "This creature has lifelink as long as you control another Cleric.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(
                    R::HasCreatureType(CreatureType::Cleric).and(R::OtherThanSource),
                ))),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::Lifelink,
                }),
            },
        )],
        ..creature(
            "Expedition Healer",
            cost(&[generic(1), w()]),
            vec![CreatureType::Kor, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Dhund Operative — {1}{B} 2/2. With an artifact: +1/+0 and deathtouch.
pub fn dhund_operative() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            static_ab(
                "As long as you control an artifact, this creature gets +1/+0 and has deathtouch.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SelectorExists(each(yours(R::Artifact))),
                    inner: Box::new(StaticEffect::PumpPT {
                        applies_to: Selector::This,
                        power: 1,
                        toughness: 0,
                    }),
                },
            ),
            static_ab(
                "As long as you control an artifact, this creature gets +1/+0 and has deathtouch.",
                StaticEffect::WhileCondition {
                    condition: Predicate::SelectorExists(each(yours(R::Artifact))),
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: Selector::This,
                        keyword: Keyword::Deathtouch,
                    }),
                },
            ),
        ],
        ..creature(
            "Dhund Operative",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            2,
        )
    }
}

/// Mesa Lynx — {1}{W} 2/1. +0/+2 off your turn.
pub fn mesa_lynx() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "During turns other than yours, this creature gets +0/+2.",
            StaticEffect::WhileCondition {
                condition: Predicate::Not(Box::new(Predicate::IsTurnOf(PlayerRef::You))),
                inner: Box::new(StaticEffect::PumpPT {
                    applies_to: Selector::This,
                    power: 0,
                    toughness: 2,
                }),
            },
        )],
        ..creature("Mesa Lynx", cost(&[generic(1), w()]), vec![CreatureType::Cat], 2, 1)
    }
}

/// Thorned Moloch — {2}{R} 2/2. Prowess; first strike while attacking.
pub fn thorned_moloch() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        static_abilities: vec![static_ab(
            "This creature has first strike as long as it's attacking.",
            StaticEffect::WhileCondition {
                condition: Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::IsAttacking,
                },
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::This,
                    keyword: Keyword::FirstStrike,
                }),
            },
        )],
        ..creature(
            "Thorned Moloch",
            cost(&[generic(2), r()]),
            vec![CreatureType::Lizard],
            2,
            2,
        )
    }
}

/// Gallows Warden — {4}{W} 3/3. Flying. Your other Spirits get +0/+1.
pub fn gallows_warden() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![static_ab(
            "Other Spirit creatures you control get +0/+1.",
            StaticEffect::PumpPT {
                applies_to: each(yours(
                    R::Creature
                        .and(R::HasCreatureType(CreatureType::Spirit))
                        .and(R::OtherThanSource),
                )),
                power: 0,
                toughness: 1,
            },
        )],
        ..creature(
            "Gallows Warden",
            cost(&[generic(4), w()]),
            vec![CreatureType::Spirit],
            3,
            3,
        )
    }
}

/// Benalish Honor Guard — {1}{W} 2/2. +1/+0 per legendary creature you control.
pub fn benalish_honor_guard() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "This creature gets +1/+0 for each legendary creature you control.",
            StaticEffect::PumpPTByValue {
                applies_to: Selector::This,
                power: Value::CountOf(Arc::new(each(yours(
                    R::Creature.and(R::HasSupertype(Supertype::Legendary)),
                )))),
                toughness: Value::ZERO,
            },
        )],
        ..creature(
            "Benalish Honor Guard",
            cost(&[generic(1), w()]),
            vec![CreatureType::Human, CreatureType::Knight],
            2,
            2,
        )
    }
}

/// Torch Gauntlet — {2} artifact. Equipment, equip {2}: +2/+0.
pub fn torch_gauntlet() -> CardDefinition {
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
        ..permanent("Torch Gauntlet", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Skull Catapult — {4} artifact. {1}, {T}, sacrifice a creature: 2 damage to any target.
pub fn skull_catapult() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Creature, 1)),
            effect: Effect::DealDamage {
                to: target_any(),
                amount: Value::Const(2),
            },
            ..Default::default()
        }],
        ..permanent("Skull Catapult", cost(&[generic(4)]), CardType::Artifact)
    }
}

/// Scepter of Fugue — {B}{B} artifact. {1}{B}, {T}, during your turn: target player discards a
/// card.
pub fn scepter_of_fugue() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1), b()]),
            tap_cost: true,
            condition: Some(Predicate::IsTurnOf(PlayerRef::You)),
            effect: Effect::Discard {
                who: target_filtered(R::Player),
                amount: Value::ONE,
                random: false,
            },
            ..Default::default()
        }],
        ..permanent("Scepter of Fugue", cost(&[b(), b()]), CardType::Artifact)
    }
}

/// The Hive — {5} artifact. {5}, {T}: a 1/1 flying Insect artifact creature named Wasp.
pub fn the_hive() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(5)]),
            tap_cost: true,
            effect: mint(
                Value::ONE,
                TokenDefinition {
                    card_types: vec![CardType::Artifact, CardType::Creature],
                    keywords: vec![Keyword::Flying],
                    ..token("Wasp", 1, 1, vec![], vec![CreatureType::Insect])
                },
            ),
            ..Default::default()
        }],
        ..permanent("The Hive", cost(&[generic(5)]), CardType::Artifact)
    }
}

/// Conquer — {3}{R}{R} Aura on a land: you control it.
pub fn conquer() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![control_enchanted()],
        ..aura("Conquer", cost(&[generic(3), r(), r()]), R::Land, EquipBonus::default())
    }
}

/// Feebleness — {1}{B} Aura. Flash. -2/-1.
pub fn feebleness() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..aura(
            "Feebleness",
            cost(&[generic(1), b()]),
            R::Creature,
            EquipBonus {
                power: -2,
                toughness: -1,
                ..Default::default()
            },
        )
    }
}

/// Debilitating Injury — {1}{B} Aura. -2/-2.
pub fn debilitating_injury() -> CardDefinition {
    aura(
        "Debilitating Injury",
        cost(&[generic(1), b()]),
        R::Creature,
        EquipBonus {
            power: -2,
            toughness: -2,
            ..Default::default()
        },
    )
}

/// Tread Upon — {1}{G} instant. Target creature gets +2/+2 and trample.
pub fn tread_upon() -> CardDefinition {
    card(
        "Tread Upon",
        cost(&[generic(1), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(target_filtered(R::Creature), Value::Const(2), 2),
            grant_eot(Selector::Target(0), Keyword::Trample),
        ]),
    )
}

/// Floodwaters — {4}{U}{U} sorcery. Return up to two target creatures to their owners' hands.
/// Cycling {2}.
pub fn floodwaters() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Floodwaters",
            cost(&[generic(4), u(), u()]),
            CardType::Sorcery,
            Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 0,
                filter: R::Creature,
                effect: Box::new(Effect::Move {
                    what: Selector::Target(0),
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                }),
            },
        )
    }
}

/// Run Aground — {3}{U} instant. Target artifact or creature to the top of its owner's library.
pub fn run_aground() -> CardDefinition {
    card(
        "Run Aground",
        cost(&[generic(3), u()]),
        CardType::Instant,
        Effect::Move {
            what: target_filtered(R::Artifact.or(R::Creature)),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOfMoved,
                pos: LibraryPosition::Top,
            },
        },
    )
}

/// Sacred Nectar — {1}{W} sorcery. Gain 4 life.
pub fn sacred_nectar() -> CardDefinition {
    card(
        "Sacred Nectar",
        cost(&[generic(1), w()]),
        CardType::Sorcery,
        Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(4),
        },
    )
}

/// Spreading Rot — {4}{B} sorcery. Destroy target land; its controller loses 2 life.
pub fn spreading_rot() -> CardDefinition {
    card(
        "Spreading Rot",
        cost(&[generic(4), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Land),
            },
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))),
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Taste of Blood — {B} sorcery. 1 damage to target player or planeswalker; gain 1 life.
pub fn taste_of_blood() -> CardDefinition {
    card(
        "Taste of Blood",
        cost(&[b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Player.or(R::Planeswalker)),
                amount: Value::ONE,
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ONE,
            },
        ]),
    )
}

/// Join the Maestros — {4}{B} sorcery. Casualty 2. A 4/3 black Ogre Warrior.
pub fn join_the_maestros() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Casualty(2)],
        ..card(
            "Join the Maestros",
            cost(&[generic(4), b()]),
            CardType::Sorcery,
            mint(
                Value::ONE,
                token(
                    "Ogre Warrior",
                    4,
                    3,
                    vec![Color::Black],
                    vec![CreatureType::Ogre, CreatureType::Warrior],
                ),
            ),
        )
    }
}

/// Light 'Em Up — {1}{R} sorcery. Casualty 2. 2 damage to target creature or planeswalker.
pub fn light_em_up() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Casualty(2)],
        ..card(
            "Light 'Em Up",
            cost(&[generic(1), r()]),
            CardType::Sorcery,
            Effect::DealDamage {
                to: target_filtered(R::Creature.or(R::Planeswalker)),
                amount: Value::Const(2),
            },
        )
    }
}

/// Offering to Asha — {2}{W}{U} instant. Counter target spell unless its controller pays {4}; gain
/// 4 life.
pub fn offering_to_asha() -> CardDefinition {
    card(
        "Offering to Asha",
        cost(&[generic(2), w(), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: cost(&[generic(4)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(4),
            },
        ]),
    )
}

/// Run Afoul — {G} instant. Target opponent sacrifices a flyer.
pub fn run_afoul() -> CardDefinition {
    card(
        "Run Afoul",
        cost(&[g()]),
        CardType::Instant,
        Effect::Sacrifice {
            who: target_filtered(R::OpponentPlayer),
            count: Value::ONE,
            filter: R::Creature.and(R::HasKeyword(Keyword::Flying)),
        },
    )
}

/// Maw of the Mire — {4}{B} sorcery. Destroy target land; gain 4 life.
pub fn maw_of_the_mire() -> CardDefinition {
    card(
        "Maw of the Mire",
        cost(&[generic(4), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Land),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(4),
            },
        ]),
    )
}

/// Wicked Pact — {1}{B}{B} sorcery. Destroy two target nonblack creatures; lose 5 life.
pub fn wicked_pact() -> CardDefinition {
    card(
        "Wicked Pact",
        cost(&[generic(1), b(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::ApplyToTargets {
                max_targets: 2,
                min_targets: 2,
                filter: R::Creature.and(R::HasColor(Color::Black).negate()),
                effect: Box::new(Effect::Destroy {
                    what: Selector::Target(0),
                }),
            },
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::Const(5),
            },
        ]),
    )
}

/// Wrack with Madness — {3}{R} sorcery. Target creature deals its power in damage to itself.
pub fn wrack_with_madness() -> CardDefinition {
    card(
        "Wrack with Madness",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::DealDamageEqualToPower {
            source: target_filtered(R::Creature),
            target: Selector::Target(0),
        },
    )
}

/// Hydrosurge — {U} instant. Target creature gets -5/-0.
pub fn hydrosurge() -> CardDefinition {
    card(
        "Hydrosurge",
        cost(&[u()]),
        CardType::Instant,
        pump(target_filtered(R::Creature), Value::Const(-5), 0),
    )
}

/// Honor's Reward — {2}{W} instant. Gain 4 life; bolster 2.
pub fn honors_reward() -> CardDefinition {
    card(
        "Honor's Reward",
        cost(&[generic(2), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(4),
            },
            bolster(2),
        ]),
    )
}

/// Collar the Culprit — {3}{W} instant. Destroy target creature with toughness 4 or greater.
pub fn collar_the_culprit() -> CardDefinition {
    card(
        "Collar the Culprit",
        cost(&[generic(3), w()]),
        CardType::Instant,
        Effect::Destroy {
            what: target_filtered(R::Creature.and(R::ToughnessAtLeast(4))),
        },
    )
}

/// Sizzling Barrage — {1}{R} instant. 4 damage to target creature that blocked this turn.
pub fn sizzling_barrage() -> CardDefinition {
    card(
        "Sizzling Barrage",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::DealDamage {
            to: target_filtered(R::Creature.and(R::BlockedThisTurn)),
            amount: Value::Const(4),
        },
    )
}

/// Shadowfeed — {B} instant. Exile target card from a graveyard; gain 3 life.
pub fn shadowfeed() -> CardDefinition {
    card(
        "Shadowfeed",
        cost(&[b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Exile {
                what: target_filtered(R::InGraveyard),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Humble the Brute — {4}{W} instant. Destroy target creature with power 4 or greater; investigate.
pub fn humble_the_brute() -> CardDefinition {
    card(
        "Humble the Brute",
        cost(&[generic(4), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(R::Creature.and(R::PowerAtLeast(4))),
            },
            investigate(1),
        ]),
    )
}

/// Serpent's Gift — {2}{G} instant. Target creature gains deathtouch.
pub fn serpents_gift() -> CardDefinition {
    card(
        "Serpent's Gift",
        cost(&[generic(2), g()]),
        CardType::Instant,
        grant_eot(target_filtered(R::Creature), Keyword::Deathtouch),
    )
}

/// Last Kiss — {2}{B} instant. 2 damage to target creature; gain 2 life.
pub fn last_kiss() -> CardDefinition {
    card(
        "Last Kiss",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::DealDamage {
                to: target_filtered(R::Creature),
                amount: Value::Const(2),
            },
            Effect::GainLife {
                who: Selector::You,
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Pack's Favor — {2}{G} instant. Convoke. Target creature gets +3/+3.
pub fn packs_favor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        ..card(
            "Pack's Favor",
            cost(&[generic(2), g()]),
            CardType::Instant,
            pump(target_filtered(R::Creature), Value::Const(3), 3),
        )
    }
}

/// Righteous Blow — {W} instant. 2 damage to target attacking or blocking creature.
pub fn righteous_blow() -> CardDefinition {
    card(
        "Righteous Blow",
        cost(&[w()]),
        CardType::Instant,
        Effect::DealDamage {
            to: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
            amount: Value::Const(2),
        },
    )
}

/// Drown in Shapelessness — {1}{U} instant. Return target creature to its owner's hand.
pub fn drown_in_shapelessness() -> CardDefinition {
    card(
        "Drown in Shapelessness",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Move {
            what: target_filtered(R::Creature),
            to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
        },
    )
}

/// Breath of Fire — {1}{R} instant. 2 damage to target creature.
pub fn breath_of_fire() -> CardDefinition {
    card(
        "Breath of Fire",
        cost(&[generic(1), r()]),
        CardType::Instant,
        Effect::DealDamage {
            to: target_filtered(R::Creature),
            amount: Value::Const(2),
        },
    )
}

/// Thermokarst — {1}{G}{G} sorcery. Destroy target land; gain 1 life if it was snow.
pub fn thermokarst() -> CardDefinition {
    card(
        "Thermokarst",
        cost(&[generic(1), g(), g()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::If {
                cond: Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::IsSnow,
                },
                then: Box::new(Effect::GainLife {
                    who: Selector::You,
                    amount: Value::ONE,
                }),
                else_: Box::new(Effect::Noop),
            },
            Effect::Destroy {
                what: target_filtered(R::Land),
            },
        ]),
    )
}
