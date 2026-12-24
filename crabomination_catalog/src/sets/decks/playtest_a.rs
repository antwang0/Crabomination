//! Playtest cards (Unknown Event, Mystery Booster): the first hundred the ordinary rules carry. Tests in
//! `tests/recent_b/playtest_a.rs`.

use super::alchemy_kit::{enters_yours, instant_or_sorcery, legend, once_per_batch};
use super::cmdr_kit::{
    act, arc, card, creature, destroy, discards, dmg, each, equipment, filtered, gain, grant_eot, grow, how_many, kind,
    lose, mana_of, may, mint, n, named, on, on_self, only_if, player, pump, put, sac_act, seq, stat, subject, tap_act,
    target_player, tgt, to_hand, token, upkeep, when, you_cast, yours,
};
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C,
    DynamicPt, EquipBonus, EventKind, EventScope, Keyword, LandType, MayPlayDuration, Predicate,
    SelectionRequirement as R, SpellSubtype, SplitCard, SplitHalf, Subtypes, Supertype, TokenDefinition, WardCost,
};
use crate::effect::shortcut::{
    etb, investigate, on_attack, on_dies, partner_with_search, prowess, target_any,
};
use crate::effect::{
    CounteredSpellZone, Duration, Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value,
};
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w, x};
use crate::sets::{enters_tapped, tap_add, tap_add_any_color, tap_add_colorless};

fn food(d: CardDefinition) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Food], ..d.subtypes.clone() },
        ..d
    }
}

fn vehicle(name: &'static str, mana: crate::mana::ManaCost, power: i32, toughness: i32, crew: u32) -> CardDefinition {
    CardDefinition {
        power,
        toughness,
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Crew(crew)],
        ..card(name, mana, CardType::Artifact, Effect::Noop)
    }
}

fn enchantment(name: &'static str, mana: crate::mana::ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

fn artifact(name: &'static str, mana: crate::mana::ManaCost) -> CardDefinition {
    card(name, mana, CardType::Artifact, Effect::Noop)
}

fn land(name: &'static str) -> CardDefinition {
    card(name, cost(&[]), CardType::Land, Effect::Noop)
}

fn with_keywords(t: TokenDefinition, keywords: &[Keyword]) -> TokenDefinition {
    TokenDefinition { keywords: keywords.to_vec(), ..t }
}

/// Phyrexian Ornithopter — {1} 0/2 flying, toxic 1.
pub fn phyrexian_ornithopter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Toxic(1)],
        ..also(CardType::Artifact, creature("Phyrexian Ornithopter", cost(&[generic(1)]), vec![C::Thopter], 0, 2))
    }
}

/// Colossal Dreadmaw and Storm Crow — {5}{U}{G} 7/8 flying, trample.
pub fn colossal_dreadmaw_and_storm_crow() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample],
        ..legend(creature(
            "Colossal Dreadmaw and Storm Crow",
            cost(&[generic(5), u(), g()]),
            vec![C::Dinosaur, C::Bird],
            7,
            8,
        ))
    }
}

/// Riven Turnbull and Princess Lucrezia — {5}{U}{B} 10/11. {T}: Add {U}{B}.
pub fn riven_turnbull_and_princess_lucrezia() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), mana_of(vec![Color::Blue, Color::Black]))],
        ..legend(creature(
            "Riven Turnbull and Princess Lucrezia",
            cost(&[generic(5), u(), b()]),
            vec![C::Human, C::Advisor, C::Wizard],
            10,
            11,
        ))
    }
}

/// Golgari Death Swarm — {3}{B}{G} 4/4 flying, vigilance.
pub fn golgari_death_swarm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        ..creature("Golgari Death Swarm", cost(&[generic(3), b(), g()]), vec![C::Bat, C::Fungus, C::Horror], 4, 4)
    }
}

/// One with Death — {B} Instant. You lose the game.
pub fn one_with_death() -> CardDefinition {
    instant("One with Death", cost(&[b()]), Effect::LoseGame { who: PlayerRef::You })
}

/// Manakin and Millikin — {3} 1/2. {T}, mill a card: {C}{C}.
pub fn manakin_and_millikin() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            mill_cost: 1,
            ..tap_act(cost(&[]), add(ManaPayload::Colorless(n(2))))
        }],
        ..also(CardType::Artifact, creature("Manakin and Millikin", cost(&[generic(3)]), vec![C::Construct], 1, 2))
    }
}

/// Imaginary Friends — {1}{W} Arcane sorcery. Three 0/0 white flying Spirits.
pub fn imaginary_friends() -> CardDefinition {
    let friend = with_keywords(token("Spirit", 0, 0, vec![Color::White], vec![C::Spirit]), &[Keyword::Flying]);
    CardDefinition {
        subtypes: Subtypes { spell_subtypes: vec![SpellSubtype::Arcane], ..Default::default() },
        ..sorcery("Imaginary Friends", cost(&[generic(1), w()]), mint(n(3), friend))
    }
}

/// Mox Poison — {0}. {T}: one mana of any color and two poison counters.
pub fn mox_poison() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                add(ManaPayload::AnyOneColor(n(1))),
                Effect::AddPoison { who: Selector::You, amount: n(2) },
            ]),
        )],
        ..artifact("Mox Poison", cost(&[generic(0)]))
    }
}

/// Generated Horizons — {2}{G}{G}. Your upkeep: a Forest land token.
pub fn generated_horizons() -> CardDefinition {
    let forest = TokenDefinition {
        name: "Forest".into(),
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(Color::Green)],
        subtypes: Subtypes { land_types: vec![LandType::Forest], ..Default::default() },
        ..Default::default()
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(mint(n(1), forest))],
        ..enchantment("Generated Horizons", cost(&[generic(2), g(), g()]))
    }
}

/// Penance Stare — {W} Instant. Destroy target attacking creature of mana value 3 or less.
pub fn penance_stare() -> CardDefinition {
    instant(
        "Penance Stare",
        cost(&[w()]),
        destroy(tgt(R::Creature.and(R::IsAttacking).and(R::ManaValueAtMost(3)))),
    )
}

/// Where We're Going... — {U} Instant. A flying counter on target creature or Vehicle; draw a card.
pub fn where_were_going() -> CardDefinition {
    instant(
        "Where We're Going...",
        cost(&[u()]),
        seq(vec![
            Effect::AddKeywordCounter {
                what: tgt(R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle))),
                keyword: Keyword::Flying,
                amount: n(1),
            },
            draw(1),
        ]),
    )
}

/// Timmy, Power Gamer — {2}{G}{G} 1/1. {4}: you may put a creature card from your hand onto the battlefield.
pub fn timmy_power_gamer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(4)]),
            Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::Creature,
                count: n(1),
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            },
        )],
        ..legend(creature("Timmy, Power Gamer", cost(&[generic(2), g(), g()]), vec![C::Human, C::Gamer], 1, 1))
    }
}

/// Johnny, Combo Player — {2}{U}{U} 1/1. {4}: search your library for a card.
pub fn johnny_combo_player() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(4)]), tutor_to_hand(R::Any))],
        ..legend(creature("Johnny, Combo Player", cost(&[generic(2), u(), u()]), vec![C::Human, C::Gamer], 1, 1))
    }
}

/// "Creatures named [prey] can't attack or block.", on a 4/3 for {4}.
fn roshambo(name: &'static str, ty: C, prey: &str) -> CardDefinition {
    let holds = |keyword| StaticEffect::GrantKeyword { applies_to: each(R::Creature.and(named(prey))), keyword };
    CardDefinition {
        static_abilities: vec![
            stat("Creatures of that name can't attack.", holds(Keyword::CantAttack)),
            stat("Creatures of that name can't block.", holds(Keyword::CantBlock)),
        ],
        ..also(CardType::Artifact, creature(name, cost(&[generic(4)]), vec![ty], 4, 3))
    }
}

/// Paper Tiger — {4} 4/3. Creatures named Rock Lobster can't attack or block.
pub fn paper_tiger() -> CardDefinition {
    roshambo("Paper Tiger", C::Cat, "Rock Lobster")
}

/// Rock Lobster — {4} 4/3. Creatures named Scissors Lizard can't attack or block.
pub fn rock_lobster() -> CardDefinition {
    roshambo("Rock Lobster", C::Lobster, "Scissors Lizard")
}

/// Scissors Lizard — {4} 4/3. Creatures named Paper Tiger can't attack or block.
pub fn scissors_lizard() -> CardDefinition {
    roshambo("Scissors Lizard", C::Lizard, "Paper Tiger")
}

/// Amateur Auteur — {1}{W} 2/2. Sacrifice it: destroy target enchantment.
pub fn amateur_auteur() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(cost(&[]), destroy(tgt(R::Enchantment)))],
        ..creature("Amateur Auteur", cost(&[generic(1), w()]), vec![C::Human], 2, 2)
    }
}

/// Novellamental — {1}{U} 2/1 flier that blocks only fliers.
pub fn novellamental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CanBlockOnlyFlying],
        ..creature("Novellamental", cost(&[generic(1), u()]), vec![C::Elemental], 2, 1)
    }
}

/// How to Keep an Izzet Mage Busy — {U/R} Sorcery that returns to its owner's hand.
pub fn how_to_keep_an_izzet_mage_busy() -> CardDefinition {
    sorcery(
        "How to Keep an Izzet Mage Busy",
        cost(&[hybrid(Color::Blue, Color::Red)]),
        Effect::ReturnResolvingSpellToHand,
    )
}

/// Domesticated Mammoth — {1}{G} snow 5/4 that enters with a Pacifism token attached.
pub fn domesticated_mammoth() -> CardDefinition {
    let pacifism = token_of(super::cmdr_kit::aura(
        "Pacifism",
        cost(&[generic(1), w()]),
        R::Creature,
        EquipBonus { keywords: vec![Keyword::CantAttack, Keyword::CantBlock], ..Default::default() },
    ));
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        as_enters_effect: Some(Effect::CreateTokenAttachedTo { target: Selector::This, definition: arc(pacifism) }),
        ..creature("Domesticated Mammoth", cost(&[generic(1), g()]), vec![C::Mammoth], 5, 4)
    }
}

/// Then, Dreadmaws Ate Everyone — {X}{4}{G}{G} Sorcery. X 6/6 tramplers named Colossal Dreadmaw.
pub fn then_dreadmaws_ate_everyone() -> CardDefinition {
    let maw = with_keywords(token("Colossal Dreadmaw", 6, 6, vec![Color::Green], vec![C::Dinosaur]), &[Keyword::Trample]);
    sorcery("Then, Dreadmaws Ate Everyone", cost(&[x(), generic(4), g(), g()]), mint(Value::XFromCost, maw))
}

/// Unicycle — {2} 3/1 Equipment Vehicle: first strike and haste, for itself and its bearer. Equip {1}, crew 1.
pub fn unicycle() -> CardDefinition {
    let quick = || vec![Keyword::FirstStrike, Keyword::Haste];
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment, ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords: [quick(), vec![Keyword::Equip(cost(&[generic(1)])), Keyword::Crew(1)]].concat(),
        equipped_bonus: Some(EquipBonus { keywords: quick(), ..Default::default() }),
        ..vehicle("Unicycle", cost(&[generic(2)]), 3, 1, 1)
    }
}

/// Lantern of Undersight — {1}. You draw from the bottom of your library.
pub fn lantern_of_undersight() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "You draw cards from the bottom of your library instead of the top of your library.",
            StaticEffect::ControllerDrawsFromBottom,
        )],
        ..artifact("Lantern of Undersight", cost(&[generic(1)]))
    }
}

/// Recycla-bird — {U} 1/1 flier. Dies: a flying counter on target creature you control.
pub fn recycla_bird() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(Effect::AddKeywordCounter {
            what: tgt(yours(R::Creature)),
            keyword: Keyword::Flying,
            amount: n(1),
        })],
        ..creature("Recycla-bird", cost(&[u()]), vec![C::Bird], 1, 1)
    }
}

/// White Rhystic Study — {2}{W}. An opponent casts a spell: you may draw a card unless they pay {1}.
pub fn white_rhystic_study() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::SpellCast,
            EventScope::OpponentControl,
            Effect::UnlessPlayerPays {
                who: PlayerRef::Triggerer,
                cost: WardCost::generic(1),
                then: Box::new(may("Draw a card?", draw(1))),
                if_paid: None,
            },
        )],
        ..enchantment("White Rhystic Study", cost(&[generic(2), w()]))
    }
}

/// Patient Turtle — {2}{G}{G} 3/3 with two +1/+1 counters if you didn't go first.
pub fn patient_turtle() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::IfPred {
                pred: Box::new(super::alchemy_kit::on_the_draw()),
                then: arc(n(2)),
                else_: arc(n(0)),
            },
        )),
        ..creature("Patient Turtle", cost(&[generic(2), g(), g()]), vec![C::Turtle], 3, 3)
    }
}

/// Wrath of Leknif — {1}{W}{W}{U} Sorcery. Destroy all creatures, no regeneration; untap up to four lands you control.
pub fn wrath_of_leknif() -> CardDefinition {
    sorcery(
        "Wrath of Leknif",
        cost(&[generic(1), w(), w(), u()]),
        seq(vec![
            Effect::DestroyNoRegen { what: each(R::Creature) },
            Effect::Untap { what: each(yours(R::Land)), up_to: Some(n(4)) },
        ]),
    )
}

/// Corrupted Key — {B}. While it's tapped, creatures you control have menace and deathtouch.
pub fn corrupted_key() -> CardDefinition {
    let turned = |keyword| StaticEffect::WhileCondition {
        condition: Predicate::EntityMatches { what: Selector::This, filter: R::Tapped },
        inner: Box::new(StaticEffect::GrantKeyword { applies_to: each(yours(R::Creature)), keyword }),
    };
    CardDefinition {
        static_abilities: vec![
            stat("While this is tapped, creatures you control have menace.", turned(Keyword::Menace)),
            stat("While this is tapped, creatures you control have deathtouch.", turned(Keyword::Deathtouch)),
        ],
        ..artifact("Corrupted Key", cost(&[b()]))
    }
}

/// Original Skullclamp — {1}. +1/+1; equipped creature dies: draw two cards. Equip {1}.
pub fn original_skullclamp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        ..equipment(
            "Original Skullclamp",
            cost(&[generic(1)]),
            EquipBonus {
                power: 1,
                toughness: 1,
                triggered_abilities: vec![on_dies(draw(2))],
                triggers_on_equipment: true,
                ..Default::default()
            },
        )
    }
}

/// Red Priest of Yawgmoth — {1}{R} 1/2. {T}, sacrifice an artifact: {R} for each of its mana value.
pub fn red_priest_of_yawgmoth() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact, 1)),
            sac_other_may_be_source: true,
            ..tap_act(cost(&[]), add(ManaPayload::OfColor(Color::Red, Value::SacrificedManaValue)))
        }],
        ..also(
            CardType::Artifact,
            creature("Red Priest of Yawgmoth", cost(&[generic(1), r()]), vec![C::Phyrexian, C::Cleric], 1, 2),
        )
    }
}

/// Welcome to Mini-apolis — {3}{U}{U}. An opponent casts a creature spell: a token copy of it, 1/1.
pub fn welcome_to_mini_apolis() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::OpponentControl,
                Effect::CreateTokenCopyOf {
                    who: PlayerRef::You,
                    count: n(1),
                    source: Selector::TriggerSource,
                    extra_creature_types: vec![],
                    extra_card_types: vec![],
                    override_pt: Some((1, 1)),
                    override_colors: None,
                    enters_tapped: false,
                    non_legendary: false,
                    legendary: false,
                    extra_keywords: vec![],
                    no_mana_cost: false,
                    enters_with_counters: None,
                    remove_keywords: vec![],
                },
            ),
            subject(R::Creature),
        )],
        ..enchantment("Welcome to Mini-apolis", cost(&[generic(3), u(), u()]))
    }
}

/// Swarm of Locus — {1}{B} 1/1 flier, a Locus itself. Attacks: +1/+0 for each Locus you control.
pub fn swarm_of_locus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        subtypes: Subtypes { creature_types: vec![C::Insect], land_types: vec![LandType::Locus], ..Default::default() },
        triggered_abilities: vec![on_attack(super::cmdr_kit::pump_by(
            Selector::This,
            how_many(yours(R::HasLandType(LandType::Locus))),
            n(0),
        ))],
        ..creature("Swarm of Locus", cost(&[generic(1), b()]), vec![], 1, 1)
    }
}

/// My Deck is About a Seven — {3}{R} Instant. 6, 7 or 8 damage, as you choose, to target creature.
pub fn my_deck_is_about_a_seven() -> CardDefinition {
    let hit = |k| dmg(Selector::Target(0), n(k));
    instant(
        "My Deck is About a Seven",
        cost(&[generic(3), r()]),
        Effect::WithTargets {
            what: tgt(R::Creature),
            body: Box::new(choose_among(vec![("Eight", hit(8)), ("Seven", hit(7)), ("Six", hit(6))])),
        },
    )
}

/// Jeska and Kamahl — {3}{R} 4/1 haste, first strike. {T}: 2 damage to target opponent, battle, or planeswalker.
pub fn jeska_and_kamahl() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste, Keyword::FirstStrike],
        activated_abilities: vec![tap_act(
            cost(&[]),
            dmg(tgt(R::OpponentPlayer.or(R::Planeswalker).or(R::HasCardType(CardType::Battle))), n(2)),
        )],
        ..legend(creature(
            "Jeska and Kamahl",
            cost(&[generic(3), r()]),
            vec![C::Human, C::Barbarian, C::Warrior],
            4,
            1,
        ))
    }
}

/// Taiga Stadium — enters tapped unless you control a white, blue, or black permanent. {T}: {R} or {G}.
pub fn taiga_stadium() -> CardDefinition {
    let off_color = [Color::White, Color::Blue, Color::Black].map(R::HasColor).into_iter().reduce(R::or).unwrap();
    CardDefinition {
        static_abilities: vec![stat(
            "This land enters tapped unless you control a white, blue, or black permanent.",
            StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: super::cmdr_kit::control(off_color),
            },
        )],
        activated_abilities: vec![tap_add(Color::Red), tap_add(Color::Green)],
        ..land("Taiga Stadium")
    }
}

/// Leisure Bicycle — {2} 2/1 Vehicle. Attacks: target creature that crewed it this turn explores. Crew 1, cycling {2}.
pub fn leisure_bicycle() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Crew(1), Keyword::Cycling(cost(&[generic(2)]))],
        triggered_abilities: vec![on_attack(Effect::Explore { who: tgt(R::Creature.and(R::CrewedSourceThisTurn)) })],
        ..vehicle("Leisure Bicycle", cost(&[generic(2)]), 2, 1, 1)
    }
}

/// Doctor Strange, Master of Magic — {2}{W}{U} 2/3 flying, vigilance, prowess. {T}: draw, after a noncreature spell.
pub fn doctor_strange_master_of_magic() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Prowess],
        triggered_abilities: vec![prowess()],
        activated_abilities: vec![only_if(
            Predicate::NoncreatureSpellsCastThisTurnAtLeast { who: PlayerRef::You, at_least: n(1) },
            tap_act(cost(&[]), draw(1)),
        )],
        ..legend(creature(
            "Doctor Strange, Master of Magic",
            cost(&[generic(2), w(), u()]),
            vec![C::Human, C::Sorcerer, C::Hero],
            2,
            3,
        ))
    }
}

/// The Massive Zatcatl — {5}{G}{G} 6/6. You cast a creature spell: draw. Tap three untapped creatures you control: {G}{G}{G}.
pub fn the_massive_zatcatl() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![you_cast(R::Creature, draw(1))],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((R::Creature, 3)),
            ..act(cost(&[]), mana_of(vec![Color::Green; 3]))
        }],
        ..legend(creature(
            "The Massive Zatcatl",
            cost(&[generic(5), g(), g()]),
            vec![C::Elf, C::Cat, C::Wizard],
            6,
            6,
        ))
    }
}

/// Knowing // Half the Battle — {3}{U}{U}: draw three cards. // {2}{R}: search for a battle card.
pub fn knowing_half_the_battle() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(2), r()]),
                card_types: vec![CardType::Sorcery],
                effect: tutor_to_hand(R::HasCardType(CardType::Battle)),
            },
            ..Default::default()
        })),
        ..sorcery("Knowing // Half the Battle", cost(&[generic(3), u(), u()]), draw(3))
    }
}

/// Wurmcoil Broodmother — {9} 9/9 deathtouch, lifelink. Dies: a Wurmcoil Engine and a Wurmcoil Larva.
pub fn wurmcoil_broodmother() -> CardDefinition {
    let worm = |name: &str, p, t, colors, keywords: &[Keyword]| TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..with_keywords(token(name, p, t, colors, vec![C::Phyrexian, C::Wurm]), keywords)
    };
    let halves = |p, t, q, s, colors: Vec<Color>| {
        seq(vec![
            mint(n(1), worm("Phyrexian Wurm", p, t, colors.clone(), &[Keyword::Deathtouch])),
            mint(n(1), worm("Phyrexian Wurm", q, s, colors, &[Keyword::Lifelink])),
        ])
    };
    let engine = TokenDefinition {
        cost: cost(&[generic(6)]),
        triggered_abilities: vec![on_dies(halves(3, 3, 3, 3, vec![]))],
        ..worm("Wurmcoil Engine", 6, 6, vec![], &[Keyword::Deathtouch, Keyword::Lifelink])
    };
    let larva = TokenDefinition {
        cost: cost(&[generic(3), b(), b()]),
        triggered_abilities: vec![on_dies(halves(1, 2, 2, 1, vec![Color::Black]))],
        ..worm("Wurmcoil Larva", 3, 3, vec![Color::Black], &[Keyword::Deathtouch, Keyword::Lifelink])
    };
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::Lifelink],
        triggered_abilities: vec![on_dies(seq(vec![mint(n(1), engine), mint(n(1), larva)]))],
        ..also(CardType::Artifact, creature("Wurmcoil Broodmother", cost(&[generic(9)]), vec![C::Wurm], 9, 9))
    }
}

/// The Juzam Master — {2}{B}{B} 4/5. Your creatures get +1/+0 and deal you 1 damage each upkeep of yours.
pub fn the_juzam_master() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            stat(
                "Creatures you control get +1/+0.",
                StaticEffect::PumpPT { applies_to: each(yours(R::Creature)), power: 1, toughness: 0 },
            ),
            stat(
                "Creatures you control have \"At the beginning of your upkeep, this creature deals 1 damage to you.\"",
                StaticEffect::GrantTriggeredAbility {
                    filter: yours(R::Creature),
                    ability: Box::new(upkeep(dmg(Selector::You, n(1)))),
                },
            ),
        ],
        ..legend(creature("The Juzam Master", cost(&[generic(2), b(), b()]), vec![C::Human, C::Wizard], 4, 5))
    }
}

/// Goblin Savant — {2} 2/1. {T}: exile your top card; a Goblin or an artifact, you may play it this turn.
pub fn goblin_savant() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[]),
            seq(vec![
                Effect::ExileTopOfLibrary { who: Selector::You, amount: n(1), link_to_source: false, face_down: false },
                Effect::GrantMayPlay {
                    what: Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: kind(C::Goblin).or(R::Artifact) },
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ]),
        )],
        ..also(CardType::Artifact, creature("Goblin Savant", cost(&[generic(2)]), vec![C::Goblin, C::Wizard], 2, 1))
    }
}

/// The Alright Henge — {3}{G}. {T}: {G}{G}. A nontoken creature of yours enters: a +1/+1 counter on it.
pub fn the_alright_henge() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), mana_of(vec![Color::Green; 2]))],
        triggered_abilities: vec![enters_yours(R::Creature.and(R::NotToken), grow(Selector::TriggerSource, 1))],
        ..artifact("The Alright Henge", cost(&[generic(3), g()]))
    }
}

/// Establishing Shot — {R} Instant. 2 damage to any target, 3 as your first spell of the game.
pub fn establishing_shot() -> CardDefinition {
    instant(
        "Establishing Shot",
        cost(&[r()]),
        dmg(
            target_any(),
            Value::IfPred {
                pred: Box::new(Predicate::ThisSpellWasYourFirstThisGame),
                then: arc(n(3)),
                else_: arc(n(2)),
            },
        ),
    )
}

/// Fear of Fear Itself — {2}{B}{B} 4/4 enchantment. {2}: target creature gains fear.
pub fn fear_of_fear_itself() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(2)]), grant_eot(tgt(R::Creature), Keyword::Fear))],
        ..also(
            CardType::Enchantment,
            creature("Fear of Fear Itself", cost(&[generic(2), b(), b()]), vec![C::Nightmare], 4, 4),
        )
    }
}

/// Super-Duper Death Ray — {2}{R} Instant. 4 damage to target creature, the excess to its controller.
pub fn super_duper_death_ray() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        ..instant(
            "Super-Duper Death Ray",
            cost(&[generic(2), r()]),
            Effect::DealDamageExcessToController { to: tgt(R::Creature), amount: n(4) },
        )
    }
}

/// Math is for Blockers — {4}{R}{R} Sorcery. No damage is prevented this turn; your creatures double strike, trample and
/// must attack.
pub fn math_is_for_blockers() -> CardDefinition {
    sorcery(
        "Math is for Blockers",
        cost(&[generic(4), r(), r()]),
        seq(vec![
            Effect::DamageCantBePreventedThisTurn,
            Effect::GrantKeywords {
                what: each(yours(R::Creature)),
                keywords: vec![Keyword::DoubleStrike, Keyword::Trample, Keyword::MustAttack],
                duration: Duration::EndOfTurn,
            },
        ]),
    )
}

/// Sliv-Mizzet, Hivemind — {2}{U}{U}{R}{R} 4/4. Your Slivers fly, ping any target for each card you draw, and tap to draw.
pub fn sliv_mizzet_hivemind() -> CardDefinition {
    let slivers = || yours(kind(C::Sliver));
    CardDefinition {
        static_abilities: vec![
            stat(
                "Slivers you control have flying.",
                StaticEffect::GrantKeyword { applies_to: each(slivers()), keyword: Keyword::Flying },
            ),
            stat(
                "Slivers you control have \"Whenever you draw a card, this creature deals 1 damage to any target.\"",
                StaticEffect::GrantTriggeredAbility {
                    filter: slivers(),
                    ability: Box::new(on(EventKind::CardDrawn, EventScope::YourControl, dmg(target_any(), n(1)))),
                },
            ),
            stat(
                "Slivers you control have \"{T}: Draw a card.\"",
                StaticEffect::GrantActivatedAbility {
                    applies_to: each(slivers()),
                    ability: tap_act(cost(&[]), draw(1)),
                    condition: None,
                },
            ),
        ],
        ..legend(creature(
            "Sliv-Mizzet, Hivemind",
            cost(&[generic(2), u(), u(), r(), r()]),
            vec![C::Dragon, C::Sliver],
            4,
            4,
        ))
    }
}

/// Start // Fire — {2}{W}: two 1/1 vigilant Warriors. // {1}{R}: 2 damage divided among one or two targets.
pub fn start_fire() -> CardDefinition {
    let warrior = with_keywords(token("Warrior", 1, 1, vec![Color::White], vec![C::Warrior]), &[Keyword::Vigilance]);
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(1), r()]),
                card_types: vec![CardType::Instant],
                effect: Effect::DealDamageDivided {
                    total: n(2),
                    filter: R::Creature.or(R::Planeswalker).or(R::Player).or(R::HasCardType(CardType::Battle)),
                    max_targets: 2,
                    retaliate_to_source: false,
                },
            },
            ..Default::default()
        })),
        ..instant("Start // Fire", cost(&[generic(2), w()]), mint(n(2), warrior))
    }
}

/// Uktabi Kong — {5}{G}{G}{G} 8/8 trample. Enters: destroy all artifacts. Tap two untapped Apes you control: a 1/1 Ape.
pub fn uktabi_kong() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(destroy(each(R::Artifact)))],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((kind(C::Ape), 2)),
            ..act(cost(&[]), mint(n(1), token("Ape", 1, 1, vec![Color::Green], vec![C::Ape])))
        }],
        ..creature("Uktabi Kong", cost(&[generic(5), g(), g(), g()]), vec![C::Ape], 8, 8)
    }
}

/// First Stage of Magic Design — {W}{U}{B}{R}{G} Instant. The five boons: 3 life, three cards, {B}{B}{B}, 3 damage, +3/+3.
pub fn first_stage_of_magic_design() -> CardDefinition {
    instant(
        "First Stage of Magic Design",
        cost(&[w(), u(), b(), r(), g()]),
        seq(vec![
            gain(3),
            draw(3),
            mana_of(vec![Color::Black; 3]),
            dmg(target_any(), n(3)),
            pump(Selector::TargetFiltered { slot: 1, filter: R::Creature }, 3, 3),
        ]),
    )
}

/// Wrath of Oko — {2}{U}{U} Sorcery. All creatures become plain green 3/3 Elks, for good.
pub fn wrath_of_oko() -> CardDefinition {
    let all = || each(R::Creature);
    sorcery(
        "Wrath of Oko",
        cost(&[generic(2), u(), u()]),
        seq(vec![
            Effect::LoseAllAbilities { what: all(), duration: Duration::Permanent },
            Effect::BecomeColor {
                what: all(),
                colors: vec![Color::Green],
                duration: Duration::Permanent,
                additive: false,
            },
            Effect::ResetCreature {
                what: all(),
                power: n(3),
                toughness: n(3),
                creature_types: vec![C::Elk],
                duration: Duration::Permanent,
            },
        ]),
    )
}

/// Enchantmentize — {3}{U} Aura on a creature or enchantment, which is an enchantment and nothing else.
pub fn enchantmentize() -> CardDefinition {
    super::cmdr_kit::aura(
        "Enchantmentize",
        cost(&[generic(3), u()]),
        R::Creature.or(R::Enchantment),
        EquipBonus { set_card_types: Some(vec![CardType::Enchantment]), ..Default::default() },
    )
}

/// Life Cloud — {X}{W}{W}{W} Sorcery. Each player gains X life, draws X cards, and returns X creatures, then X lands.
pub fn life_cloud() -> CardDefinition {
    let back = |filter| {
        Effect::MoveChosen {
            from: super::alchemy_kit::in_graveyard(R::Any),
            filter: Some(filter),
            count: Value::XFromCost,
            up_to: false,
            to: onto_yours(false),
        }
    };
    let every = |body| Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(body) };
    sorcery(
        "Life Cloud",
        cost(&[x(), w(), w(), w()]),
        seq(vec![
            Effect::GainLife { who: player(PlayerRef::EachPlayer), amount: Value::XFromCost },
            Effect::Draw { who: player(PlayerRef::EachPlayer), amount: Value::XFromCost },
            every(back(R::Creature)),
            every(back(R::Land)),
        ]),
    )
}

/// Teferi, Druid of Argoth — {2}{G}{G}{G} 3/4 flash. Your creature spells have flash; opponents cast at sorcery speed.
pub fn teferi_druid_of_argoth() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        static_abilities: vec![
            stat(
                "Creature cards you own that aren't on the battlefield have flash.",
                StaticEffect::ControllerSpellsHaveFlash { filter: R::Creature },
            ),
            stat(
                "Each opponent can cast spells only any time they could cast a sorcery.",
                StaticEffect::OpponentsSorceryTimingOnly,
            ),
        ],
        ..legend(creature(
            "Teferi, Druid of Argoth",
            cost(&[generic(2), g(), g(), g()]),
            vec![C::Human, C::Druid],
            3,
            4,
        ))
    }
}

/// Search Elemental — {U} 1/1. You search your library: scry 1. You scry: a +1/+1 counter, and it's unblockable this turn.
pub fn search_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on(
                EventKind::PlayerSearchedLibrary,
                EventScope::YourControl,
                Effect::Scry { who: PlayerRef::You, amount: n(1) },
            ),
            on(
                EventKind::Scried,
                EventScope::YourControl,
                seq(vec![grow(Selector::This, 1), grant_eot(Selector::This, Keyword::Unblockable)]),
            ),
        ],
        ..creature("Search Elemental", cost(&[u()]), vec![C::Elemental], 1, 1)
    }
}

/// Rat of God — {3}{B}{B} Kindred Sorcery. Destroy all non-Rats, no regeneration; each player amasses Rats for their Rats.
pub fn rat_of_god() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { creature_types: vec![C::Rat], ..Default::default() },
        ..also(
            CardType::Kindred,
            sorcery(
                "Rat of God",
                cost(&[generic(3), b(), b()]),
                seq(vec![
                    Effect::DestroyNoRegen { what: each(R::Creature.and(kind(C::Rat).negate())) },
                    Effect::EachPlayerDoes {
                        who: PlayerRef::EachPlayer,
                        body: Box::new(Effect::Amass {
                            who: PlayerRef::You,
                            count: how_many(yours(kind(C::Rat))),
                            extra_type: Some(C::Rat),
                        }),
                    },
                ]),
            ),
        )
    }
}

/// Elemental, My Dear — {X}{U}{U} Sorcery. Investigate X times; a 0/0 blue Elemental with a counter for each Clue.
pub fn elemental_my_dear() -> CardDefinition {
    sorcery(
        "Elemental, My Dear",
        cost(&[x(), u(), u()]),
        seq(vec![
            Effect::Repeat { count: Value::XFromCost, body: Box::new(investigate(1)) },
            mint(
                n(1),
                TokenDefinition {
                    enters_with_counters: Some((
                        CounterType::PlusOnePlusOne,
                        how_many(yours(R::HasArtifactSubtype(ArtifactSubtype::Clue))),
                    )),
                    ..token("Elemental", 0, 0, vec![Color::Blue], vec![C::Elemental])
                },
            ),
        ]),
    )
}

/// Red Smothering Tithe — {3}{R}. An opponent draws a card: 2 damage to them if they'll have it, or you make a Treasure.
pub fn red_smothering_tithe() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::CardDrawn,
            EventScope::OpponentControl,
            Effect::UnlessPlayerPays {
                who: PlayerRef::Triggerer,
                cost: WardCost::DamageFromSource(2),
                then: Box::new(mint(n(1), crabomination_base::tokens::treasure_token())),
                if_paid: None,
            },
        )],
        ..enchantment("Red Smothering Tithe", cost(&[generic(3), r()]))
    }
}

/// A land that eats a land and leaves its controller `gift`.
fn trade(target: R, gift: TokenDefinition) -> Effect {
    seq(vec![
        destroy(tgt(target)),
        Effect::CreateToken {
            who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
            count: n(1),
            definition: arc(gift),
        },
    ])
}

/// Dwarven Confluencer — {2}{R} 1/1. {T}: destroy target nontoken land; its controller creates a Mana Confluence.
pub fn dwarven_confluencer() -> CardDefinition {
    let confluence = TokenDefinition {
        name: "Mana Confluence".into(),
        card_types: vec![CardType::Land],
        activated_abilities: vec![ActivatedAbility { life_cost: 1, ..tap_add_any_color() }],
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), trade(R::Land.and(R::NotToken), confluence))],
        ..creature("Dwarven Confluencer", cost(&[generic(2), r()]), vec![C::Dwarf], 1, 1)
    }
}

/// Waste Land — {T}: {C}. {T}, sacrifice it: destroy target nonbasic land; its controller creates a Wastes.
pub fn waste_land() -> CardDefinition {
    let wastes = TokenDefinition {
        name: "Wastes".into(),
        supertypes: vec![Supertype::Basic],
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add_colorless()],
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility { tap_cost: true, ..sac_act(cost(&[]), trade(R::IsNonbasicLand, wastes)) },
        ],
        ..land("Waste Land")
    }
}

/// Pulse of the Hunter Maze — {1}{G}{G} Instant. Target opponent gets a poison counter; back to hand if you have more.
pub fn pulse_of_the_hunter_maze() -> CardDefinition {
    let poison = |who| Value::PoisonCountersOf(who);
    instant(
        "Pulse of the Hunter Maze",
        cost(&[generic(1), g(), g()]),
        target_player(
            R::OpponentPlayer,
            seq(vec![
                Effect::AddPoison { who: player(PlayerRef::Target(0)), amount: n(1) },
                when(
                    super::cmdr_kit::not(Predicate::ValueAtMost(poison(PlayerRef::You), poison(PlayerRef::Target(0)))),
                    Effect::ReturnResolvingSpellToHand,
                ),
            ]),
        ),
    )
}

/// Crow Storm — {2}{U} Sorcery, storm. A 1/2 blue flier named Storm Crow.
pub fn crow_storm() -> CardDefinition {
    let crow = with_keywords(token("Storm Crow", 1, 2, vec![Color::Blue], vec![C::Bird]), &[Keyword::Flying]);
    CardDefinition {
        keywords: vec![Keyword::Storm],
        ..sorcery("Crow Storm", cost(&[generic(2), u()]), mint(n(1), crow))
    }
}

/// Stormscale Wurm — {4}{G}{G} 6/6 trample, storm. Other Wurms you control get +1/+1.
pub fn stormscale_wurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Storm],
        static_abilities: vec![stat(
            "Other Wurms you control get +1/+1.",
            StaticEffect::PumpPT {
                applies_to: each(yours(kind(C::Wurm)).and(R::OtherThanSource)),
                power: 1,
                toughness: 1,
            },
        )],
        ..creature("Stormscale Wurm", cost(&[generic(4), g(), g()]), vec![C::Wurm], 6, 6)
    }
}

/// Char-Dog — {2}{R} 1/1 Food Dog, protection from red. Enters: 4 damage to any target and 2 to you. {G}, {T}, sacrifice:
/// 3 life.
pub fn char_dog() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            creature_types: vec![C::Dog],
            artifact_subtypes: vec![ArtifactSubtype::Food],
            ..Default::default()
        },
        keywords: vec![Keyword::Protection(Color::Red)],
        triggered_abilities: vec![etb(seq(vec![dmg(target_any(), n(4)), dmg(Selector::You, n(2))]))],
        activated_abilities: vec![eat(cost(&[g()]), gain(3))],
        ..also(CardType::Artifact, creature("Char-Dog", cost(&[generic(2), r()]), vec![], 1, 1))
    }
}

/// Glorious Dragon-Kin — {7} 6/6 flier. As it enters, choose a color: your artifact creatures and Dragons have protection
/// from it.
pub fn glorious_dragon_kin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        as_enters_effect: Some(Effect::ChooseColorForSelf),
        static_abilities: vec![stat(
            "Artifact creatures and Dragons you control have protection from the chosen color.",
            StaticEffect::GrantProtectionFromChosenColor {
                applies_to: each(yours(R::Artifact.and(R::Creature).or(kind(C::Dragon)))),
            },
        )],
        ..also(CardType::Artifact, creature("Glorious Dragon-Kin", cost(&[generic(7)]), vec![C::Dragon], 6, 6))
    }
}

/// Toe-Breaking Helmet — {1}. +1/+1. {2}, {T}, sacrifice it, sorcery speed: two -1/-1 counters on target creature. Equip {1}.
pub fn toe_breaking_helmet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..eat(cost(&[generic(2)]), put(tgt(R::Creature), CounterType::MinusOneMinusOne, 2))
        }],
        ..equipment(
            "Toe-Breaking Helmet",
            cost(&[generic(1)]),
            EquipBonus { power: 1, toughness: 1, ..Default::default() },
        )
    }
}

/// Avacyn and Griselbrand — {4}{W}{W}{B}{B} 8/8 flying, vigilance, lifelink. Pay 8 life: your creatures are indestructible
/// this turn, then a card for each.
pub fn avacyn_and_griselbrand() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Lifelink],
        activated_abilities: vec![ActivatedAbility {
            life_cost: 8,
            ..act(
                cost(&[]),
                seq(vec![
                    grant_eot(each(yours(R::Creature)), Keyword::Indestructible),
                    draw_by(how_many(yours(R::Creature))),
                ]),
            )
        }],
        ..legend(creature(
            "Avacyn and Griselbrand",
            cost(&[generic(4), w(), w(), b(), b()]),
            vec![C::Angel, C::Demon],
            8,
            8,
        ))
    }
}

/// The Roaring Toeclaws — {3}{G}{G} 5/5. It, or another creature of yours of mana value 5 or more, untaps: +1/+1 counters
/// on it equal to its power.
pub fn the_roaring_toeclaws() -> CardDefinition {
    let roar = Effect::AddCounter {
        what: Selector::TriggerSource,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::PowerOf(arc(Selector::TriggerSource)),
    };
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::BecomesUntapped, EventScope::YourControl, roar),
            subject(R::IsSource.or(R::Creature.and(R::ManaValueAtLeast(5)))),
        )],
        ..legend(creature("The Roaring Toeclaws", cost(&[generic(3), g(), g()]), vec![C::Dinosaur], 5, 5))
    }
}

/// Isamaru and Yoshimaru — {W} 2/2. Another legendary creature, or one of mana value 1, enters: a +1/+1 counter.
pub fn isamaru_and_yoshimaru() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::AnotherOfYours, grow(Selector::This, 1)),
            subject(R::Creature.and(R::HasSupertype(Supertype::Legendary).or(R::ManaValueExactly(1)))),
        )],
        ..legend(creature("Isamaru and Yoshimaru", cost(&[w()]), vec![C::Dog], 2, 2))
    }
}

/// Incisor Steed — {1}{W} 1/4 vigilance; +3/+0 with three artifacts and an opponent at three poison.
pub fn incisor_steed() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        static_abilities: vec![stat(
            "Corrupted Metalcraft — with three or more artifacts and an opponent at three or more poison, it gets +3/+0.",
            StaticEffect::PumpSelfIf {
                condition: both(
                    Predicate::MetalcraftActive { who: PlayerRef::You },
                    Predicate::CorruptedActive { who: PlayerRef::You },
                ),
                power: 3,
                toughness: 0,
                keywords: vec![],
            },
        )],
        ..also(
            CardType::Artifact,
            creature("Incisor Steed", cost(&[generic(1), w()]), vec![C::Phyrexian, C::Horse], 1, 4),
        )
    }
}

/// Tarkir Charm — {3}{R} Sorcery. 4 damage to a creature; or three 1/1 Goblins; or a Dragon creature card to hand.
pub fn tarkir_charm() -> CardDefinition {
    sorcery(
        "Tarkir Charm",
        cost(&[generic(3), r()]),
        Effect::ChooseMode(vec![
            dmg(tgt(R::Creature), n(4)),
            mint(n(3), token("Goblin", 1, 1, vec![Color::Red], vec![C::Goblin])),
            tutor_to_hand(R::Creature.and(kind(C::Dragon))),
        ]),
    )
}

/// Potatoes — {0} Food. {2}, {T}, sacrifice it: 1 damage to any target; or two Foods; or 3 life and a card.
pub fn potatoes() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![eat(
            cost(&[generic(2)]),
            Effect::ChooseMode(vec![
                dmg(target_any(), n(1)),
                mint(n(2), crabomination_base::tokens::food_token()),
                seq(vec![gain(3), draw(1)]),
            ]),
        )],
        ..food(artifact("Potatoes", cost(&[generic(0)])))
    }
}

/// Tarkiran Towelsbane — {5}{R}{W} 2/2. Enters: five 1/1 red Human Rebels. Rebels of yours connect: 2 life.
pub fn tarkiran_towelsbane() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(5), token("Human Rebel", 1, 1, vec![Color::Red], vec![C::Human, C::Rebel]))),
            once_per_batch(filtered(
                on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, gain(2)),
                subject(kind(C::Rebel)),
            )),
        ],
        ..legend(creature("Tarkiran Towelsbane", cost(&[generic(5), r(), w()]), vec![C::Shark, C::Rebel], 2, 2))
    }
}

/// Cyclopean Titan — {4}{B}{B}{B}{B} 8/4. Dies: two target lands become Swamps, and exile it. {3}, {T}: tap target creature,
/// then return it to its owner's hand.
pub fn cyclopean_titan() -> CardDefinition {
    let sink = Effect::BecomeBasicLand {
        what: Selector::Target(0),
        land_type: LandType::Swamp,
        duration: Duration::Permanent,
    };
    CardDefinition {
        triggered_abilities: vec![on_dies(seq(vec![
            super::cmdr_kit::targets(2, 2, R::Land, sink),
            Effect::Exile { what: Selector::This },
        ]))],
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            seq(vec![Effect::Tap { what: tgt(R::Creature) }, to_hand(Selector::This)]),
        )],
        ..creature("Cyclopean Titan", cost(&[generic(4), b(), b(), b(), b()]), vec![C::Zombie, C::Giant], 8, 4)
    }
}

/// The Forgotten Place — Locus Sphere, tapped. {T}: {C}. {2}, {T}, sacrifice it: a card for each Locus and Sphere in your
/// graveyard.
pub fn the_forgotten_place() -> CardDefinition {
    let places = R::HasLandType(LandType::Locus).or(R::HasLandType(LandType::Sphere));
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::Locus, LandType::Sphere], ..Default::default() },
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![
            tap_add_colorless(),
            eat(
                cost(&[generic(2)]),
                draw_by(Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: places }),
            ),
        ],
        ..land("The Forgotten Place")
    }
}

/// Rin and Seri, Inseparabler — {R/G}{G/W} 3/2. Your Cats are Dogs, your Dogs are Cats, and they have haste.
pub fn rin_and_seri_inseparabler() -> CardDefinition {
    let pets = || kind(C::Cat).or(kind(C::Dog));
    let is_too = |of, creature_type| StaticEffect::AddCreatureTypeToMatching {
        applies_to: each(yours(kind(of))),
        creature_type,
    };
    CardDefinition {
        static_abilities: vec![
            stat("All Cats you control are Dogs in addition to their other types.", is_too(C::Cat, C::Dog)),
            stat("All Dogs you control are Cats in addition to their other types.", is_too(C::Dog, C::Cat)),
            stat(
                "Cats and Dogs you control have haste.",
                StaticEffect::GrantKeyword { applies_to: each(yours(pets())), keyword: Keyword::Haste },
            ),
        ],
        ..legend(creature(
            "Rin and Seri, Inseparabler",
            cost(&[hybrid(Color::Red, Color::Green), hybrid(Color::Green, Color::White)]),
            vec![C::Dog, C::Cat, C::Scientist],
            3,
            2,
        ))
    }
}

/// Locus Cobra — {1}{G} 1/1. Landfall: one mana of any color, and a +1/+1 counter for a Locus or Sphere.
pub fn locus_cobra() -> CardDefinition {
    let places = R::HasLandType(LandType::Locus).or(R::HasLandType(LandType::Sphere));
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            R::Land,
            seq(vec![add(ManaPayload::AnyOneColor(n(1))), when(subject(places), grow(Selector::This, 1))]),
        )],
        ..creature("Locus Cobra", cost(&[generic(1), g()]), vec![C::Phyrexian, C::Snake], 1, 1)
    }
}

/// More of That Strange Oil... — {2}{U} Instant. Proliferate and draw; or counter target creature, artifact, or
/// planeswalker spell and scry 1.
pub fn more_of_that_strange_oil() -> CardDefinition {
    let spell = R::IsSpellOnStack.and(R::Creature.or(R::Artifact).or(R::Planeswalker));
    instant(
        "More of That Strange Oil...",
        cost(&[generic(2), u()]),
        Effect::ChooseMode(vec![
            seq(vec![Effect::Proliferate, draw(1)]),
            seq(vec![
                Effect::CounterSpell { what: tgt(spell) },
                Effect::Scry { who: PlayerRef::You, amount: n(1) },
            ]),
        ]),
    )
}

/// Believe in the Cleave — {3}{R} Instant, {1} less for each attacker of yours. +1/+1, double strike and trample.
pub fn believe_in_the_cleave() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This spell costs {1} less to cast for each attacking creature you control.",
            StaticEffect::SelfCostReducedPerPermanentMatching { filter: yours(R::Creature.and(R::IsAttacking)), per: 1 },
        )],
        ..instant(
            "Believe in the Cleave",
            cost(&[generic(3), r()]),
            seq(vec![
                pump(tgt(R::Creature), 1, 1),
                Effect::GrantKeywords {
                    what: Selector::Target(0),
                    keywords: vec![Keyword::DoubleStrike, Keyword::Trample],
                    duration: Duration::EndOfTurn,
                },
            ]),
        )
    }
}

/// Cat Oven — {1}. Enters: a Food. {T}, sacrifice a Food: a 1/1 black Cat, and drain each opponent for 1.
pub fn cat_oven() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(mint(n(1), crabomination_base::tokens::food_token()))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Food), 1)),
            ..tap_act(
                cost(&[]),
                seq(vec![
                    mint(n(1), token("Cat", 1, 1, vec![Color::Black], vec![C::Cat])),
                    lose(opponents(), 1),
                    gain(1),
                ]),
            )
        }],
        ..artifact("Cat Oven", cost(&[generic(1)]))
    }
}

fn at_your_combat(effect: Effect) -> crate::card::TriggeredAbility {
    super::alchemy_kit::begin_combat(effect)
}

/// Halana, Covering Fire — {2}{G} 1/2 reach, partner with Alena. Your combat: her power in +1/+1 counters on another
/// creature of yours.
pub fn halana_covering_fire() -> CardDefinition {
    const ALENA: &str = "Alena, Frontline Rush";
    CardDefinition {
        keywords: vec![Keyword::PartnerWith(ALENA.into()), Keyword::Reach],
        triggered_abilities: vec![
            partner_with_search(ALENA),
            at_your_combat(Effect::AddCounter {
                what: tgt(yours(R::Creature).and(R::OtherThanSource)),
                kind: CounterType::PlusOnePlusOne,
                amount: Value::PowerOf(arc(Selector::This)),
            }),
        ],
        ..legend(creature("Halana, Covering Fire", cost(&[generic(2), g()]), vec![C::Human, C::Archer], 1, 2))
    }
}

/// Alena, Frontline Rush — {1}{R} 1/1 first strike, partner with Halana. Your combat: another creature of yours gets +1/+0
/// and haste.
pub fn alena_frontline_rush() -> CardDefinition {
    const HALANA: &str = "Halana, Covering Fire";
    CardDefinition {
        keywords: vec![Keyword::PartnerWith(HALANA.into()), Keyword::FirstStrike],
        triggered_abilities: vec![
            partner_with_search(HALANA),
            at_your_combat(seq(vec![
                pump(tgt(yours(R::Creature).and(R::OtherThanSource)), 1, 0),
                grant_eot(Selector::Target(0), Keyword::Haste),
            ])),
        ],
        ..legend(creature("Alena, Frontline Rush", cost(&[generic(1), r()]), vec![C::Human, C::Scout], 1, 1))
    }
}

/// "{T}, Sacrifice this token: Add {R} or {G}. You gain 2 life.", named Banana.
pub(super) fn banana() -> TokenDefinition {
    let peel = seq(vec![add(ManaPayload::OfColors(vec![Color::Red, Color::Green], n(1))), gain(2)]);
    TokenDefinition {
        name: "Banana".into(),
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![eat(cost(&[]), peel)],
        ..Default::default()
    }
}

/// Peel Out — {1}{G} Instant. No combat damage this turn; a Banana.
pub fn peel_out() -> CardDefinition {
    instant(
        "Peel Out",
        cost(&[generic(1), g()]),
        seq(vec![Effect::PreventAllCombatDamageThisTurn, mint(n(1), banana())]),
    )
}

/// Force of Rowan — {3}{R}{R} Instant, or 1 life and a red card from hand. Copy target instant or sorcery spell.
pub fn force_of_rowan() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            life_cost: 1,
            exile_filter: Some(R::HasColor(Color::Red)),
            ..Default::default()
        }),
        ..instant(
            "Force of Rowan",
            cost(&[generic(3), r(), r()]),
            Effect::CopySpellMayChooseTargets { what: tgt(R::IsSpellOnStack.and(instant_or_sorcery())), count: n(1) },
        )
    }
}

/// The Bear Force Pilot — {1}{G} 2/2. Enters: a 0/0 flying Vehicle with crew 2 that grows with your Bears.
pub fn the_bear_force_pilot() -> CardDefinition {
    let plane = TokenDefinition {
        name: "Vehicle".into(),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Flying, Keyword::Crew(2)],
        static_abilities: vec![stat(
            "This creature gets +1/+1 for each Bear you control.",
            StaticEffect::PumpSelfByControlledPermanents { filter: kind(C::Bear), per_power: 1, per_toughness: 1 },
        )],
        ..Default::default()
    };
    CardDefinition {
        triggered_abilities: vec![etb(mint(n(1), plane))],
        ..legend(creature("The Bear Force Pilot", cost(&[generic(1), g()]), vec![C::Bear, C::Pilot], 2, 2))
    }
}

/// Black Tulip — {0}. {T}, exile it: three mana of any one color, from your sixth turn on.
pub fn black_tulip() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::ValueAtLeast(Value::TurnsBegunBy(PlayerRef::You), n(6)),
            ActivatedAbility { exile_self_cost: true, ..tap_act(cost(&[]), add(ManaPayload::AnyOneColor(n(3)))) },
        )],
        ..artifact("Black Tulip", cost(&[generic(0)]))
    }
}

/// The Bearded Teakeeper — {2}{R}{W} 4/4. Enters or attacks: a Food. Your Foods can scald: {2}, {T}, sacrifice: 2 damage to
/// target opponent.
pub fn the_bearded_teakeeper() -> CardDefinition {
    let brew = || mint(n(1), crabomination_base::tokens::food_token());
    CardDefinition {
        triggered_abilities: vec![etb(brew()), on_attack(brew())],
        static_abilities: vec![stat(
            "Foods you control have \"Scald — {2}, {T}, Sacrifice this artifact: It deals 2 damage to target opponent.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::HasArtifactSubtype(ArtifactSubtype::Food))),
                ability: eat(cost(&[generic(2)]), dmg(tgt(R::OpponentPlayer), n(2))),
                condition: None,
            },
        )],
        ..legend(creature(
            "The Bearded Teakeeper",
            cost(&[generic(2), r(), w()]),
            vec![C::Human, C::Advisor],
            4,
            4,
        ))
    }
}

/// Chatterstorm and Awaken the Woods — {1}{G} Sorcery, storm. A 1/1 green Forest Dryad Squirrel land creature.
pub fn chatterstorm_and_awaken_the_woods() -> CardDefinition {
    let chatter = token("Forest Dryad Squirrel", 1, 1, vec![Color::Green], vec![C::Dryad, C::Squirrel]);
    let chatter = TokenDefinition {
        card_types: vec![CardType::Land, CardType::Creature],
        activated_abilities: vec![tap_add(Color::Green)],
        subtypes: Subtypes { land_types: vec![LandType::Forest], ..chatter.subtypes.clone() },
        ..chatter
    };
    CardDefinition {
        keywords: vec![Keyword::Storm],
        ..sorcery("Chatterstorm and Awaken the Woods", cost(&[generic(1), g()]), mint(n(1), chatter))
    }
}

/// Stone Drake — {3}{U}{B} 4/4 flier. Enters: tap target land and draw; or target player discards a card for each spell
/// you've cast this turn.
pub fn stone_drake() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            seq(vec![Effect::Tap { what: tgt(R::Land) }, draw(1)]),
            Effect::Discard {
                who: tgt(R::Player),
                amount: Value::SpellsCastThisTurn(PlayerRef::You),
                random: false,
            },
        ]))],
        ..creature("Stone Drake", cost(&[generic(3), u(), b()]), vec![C::Drake], 4, 4)
    }
}

/// The Dilu Horse — {2}{G} 2/2 horsemanship, partner. Commanders you control have horsemanship.
pub fn the_dilu_horse() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Horsemanship, Keyword::Partner],
        static_abilities: vec![stat(
            "Commanders you control have horsemanship.",
            StaticEffect::GrantKeyword { applies_to: each(yours(R::IsCommander)), keyword: Keyword::Horsemanship },
        )],
        ..legend(creature("The Dilu Horse", cost(&[generic(2), g()]), vec![C::Horse], 2, 2))
    }
}

/// Deep Dish Pizza — Food with no mana cost, suspend 2—{2}. {2}, sacrifice it: 3 life, three cards, 3 damage to each opponent.
pub fn deep_dish_pizza() -> CardDefinition {
    CardDefinition {
        no_mana_cost: true,
        keywords: vec![Keyword::Suspend(2, cost(&[generic(2)]))],
        activated_abilities: vec![sac_act(cost(&[generic(2)]), seq(vec![gain(3), draw(3), dmg(opponents(), n(3))]))],
        ..food(artifact("Deep Dish Pizza", cost(&[])))
    }
}

/// The Dogronmaster — {2}{W}{R}{G} 3/2 flier. It or another Dragon or Dog of yours enters: an Armadillo Cloak on it.
pub fn the_dogronmaster() -> CardDefinition {
    let cloak = token_of(super::cmdr_kit::aura(
        "Armadillo Cloak",
        cost(&[generic(1), g(), w()]),
        R::Creature,
        EquipBonus {
            power: 2,
            toughness: 2,
            keywords: vec![Keyword::Trample],
            triggers_on_equipment: true,
            triggered_abilities: vec![on_self(
                EventKind::DealsDamage,
                super::cmdr_kit::gain_by(Value::TriggerEventAmount),
            )],
            ..Default::default()
        },
    ));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                Effect::CreateTokenAttachedTo { target: Selector::TriggerSource, definition: arc(cloak) },
            ),
            subject(R::IsSource.or(kind(C::Dragon)).or(kind(C::Dog))),
        )],
        ..legend(creature(
            "The Dogronmaster",
            cost(&[generic(2), w(), r(), g()]),
            vec![C::Dragon, C::Dog],
            3,
            2,
        ))
    }
}

/// Oilskelion — {5} 4/4 with an oil counter for each color of mana spent. Remove one: 1 damage to any target.
pub fn oilskelion() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::Oil, Value::ConvergedValue)),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Oil, 1)),
            ..act(cost(&[]), dmg(target_any(), n(1)))
        }],
        ..creature("Oilskelion", cost(&[generic(5)]), vec![C::Construct], 4, 4)
    }
}

/// Ulgrotha Charm — {2}{U} Instant. A blue instant to hand; or counter a spell onto its owner's library; or target player
/// discards two cards, then draws that many.
pub fn ulgrotha_charm() -> CardDefinition {
    instant(
        "Ulgrotha Charm",
        cost(&[generic(2), u()]),
        Effect::ChooseMode(vec![
            tutor_to_hand(R::HasCardType(CardType::Instant).and(R::HasColor(Color::Blue))),
            Effect::CounterSpellToZone { what: tgt(R::IsSpellOnStack), zone: CounteredSpellZone::OwnerLibraryTop },
            target_player(
                R::Player,
                seq(vec![
                    discards(player(PlayerRef::Target(0)), 2, false),
                    Effect::Draw { who: player(PlayerRef::Target(0)), amount: Value::CardsDiscardedThisEffect },
                ]),
            ),
        ]),
    )
}

/// Forestfolk — {2}{U}{G} 2/2. Enters: you may fetch a tapped basic. Leaves: draw a card.
pub fn forestfolk() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(may("Search for a basic land?", tutor(R::IsBasicLand, onto_yours(true)))),
            on_self(EventKind::PermanentLeavesBattlefield, draw(1)),
        ],
        ..creature("Forestfolk", cost(&[generic(2), u(), g()]), vec![C::Elf, C::Wizard], 2, 2)
    }
}

/// Theros Charm — {3}{W} Instant. An enchantment card to hand; or exile an artifact or enchantment; or destroy a creature of
/// power 4 or more, no regeneration.
pub fn theros_charm() -> CardDefinition {
    instant(
        "Theros Charm",
        cost(&[generic(3), w()]),
        Effect::ChooseMode(vec![
            tutor_to_hand(R::Enchantment),
            Effect::Exile { what: tgt(R::Artifact.or(R::Enchantment)) },
            Effect::DestroyNoRegen { what: tgt(R::Creature.and(R::PowerAtLeast(4))) },
        ]),
    )
}

/// Kamigawa Charm — {1}{G}{G} Sorcery. 6 life and a card; or Kodama's Reach; or a legendary creature card to hand.
pub fn kamigawa_charm() -> CardDefinition {
    sorcery(
        "Kamigawa Charm",
        cost(&[generic(1), g(), g()]),
        Effect::ChooseMode(vec![
            seq(vec![gain(6), draw(1)]),
            Effect::OneSearch {
                body: Box::new(seq(vec![tutor(R::IsBasicLand, onto_yours(true)), tutor_to_hand(R::IsBasicLand)])),
            },
            tutor_to_hand(R::Creature.and(R::HasSupertype(Supertype::Legendary))),
        ]),
    )
}

/// Phyrexian Broodstar — {6}{U}{U} flier, affinity for Phyrexians, as large as their number.
pub fn phyrexian_broodstar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        affinity_filter: Some(yours(kind(C::Phyrexian))),
        dynamic_pt: Some(DynamicPt::PermanentsControlledMatching {
            base_p: 0,
            base_t: 0,
            filter: arc(kind(C::Phyrexian)),
        }),
        ..creature("Phyrexian Broodstar", cost(&[generic(6), u(), u()]), vec![C::Phyrexian, C::Beast], 0, 0)
    }
}

/// The Wiley Speedster — {3}{R} 3/2. Your combat, choose one: +1/+0 and haste; 1 damage to any target; a Treasure.
pub fn the_wiley_speedster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![at_your_combat(Effect::ChooseMode(vec![
            seq(vec![pump(tgt(R::Creature), 1, 0), grant_eot(Selector::Target(0), Keyword::Haste)]),
            dmg(target_any(), n(1)),
            mint(n(1), crabomination_base::tokens::treasure_token()),
        ]))],
        ..legend(creature("The Wiley Speedster", cost(&[generic(3), r()]), vec![C::Human, C::Artificer], 3, 2))
    }
}

/// Eldest Dragon Highlander — {W}{W}{U}{U}{B}{B}{R}{R}{G}{G} 7/7 flying, trample, rampage 2. {W}{U}{B}{R}{G}: your Elder
/// Dragons get +7/+7. Upkeep {W}{U}{B}{R}{G}, or it's sacrificed.
pub fn eldest_dragon_highlander() -> CardDefinition {
    let rainbow = || cost(&[w(), u(), b(), r(), g()]);
    let elders = yours(kind(C::Dragon).and(kind(C::Elder)));
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample, Keyword::Rampage(2)],
        activated_abilities: vec![act(rainbow(), pump(each(elders), 7, 7))],
        triggered_abilities: vec![super::cmdr_kit::upkeep_toll(rainbow())],
        ..legend(creature(
            "Eldest Dragon Highlander",
            cost(&[w(), w(), u(), u(), b(), b(), r(), r(), g(), g()]),
            vec![C::Elder, C::Dragon],
            7,
            7,
        ))
    }
}

/// Color Pie — {1} Food. {2}, {T}, sacrifice it: 3 life, a card, exile up to one graveyard card, 1 damage to each opponent,
/// and a mana of any color for target player.
pub fn color_pie() -> CardDefinition {
    let slice = seq(vec![
        gain(3),
        draw(1),
        Effect::Exile { what: Selector::TargetFiltered { slot: 1, filter: R::InGraveyard } },
        dmg(opponents(), n(1)),
        Effect::AddMana { who: PlayerRef::Target(0), pool: ManaPayload::AnyOneColor(n(1)) },
    ]);
    CardDefinition {
        activated_abilities: vec![eat(
            cost(&[generic(2)]),
            target_player(R::Player, Effect::OptionalTargets { min: 1, body: Box::new(slice) }),
        )],
        ..food(artifact("Color Pie", cost(&[generic(1)])))
    }
}

/// Ate-o'-Clock — {2}{G} Instant, replicate {2}{G}. Populate, proliferate, investigate, regenerate target creature.
pub fn ate_o_clock() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Replicate(cost(&[generic(2), g()]))],
        ..instant(
            "Ate-o'-Clock",
            cost(&[generic(2), g()]),
            seq(vec![
                Effect::Populate { who: PlayerRef::You },
                Effect::Proliferate,
                investigate(1),
                Effect::Regenerate { what: tgt(R::Creature) },
            ]),
        )
    }
}
