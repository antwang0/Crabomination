//! Mystery Booster and Unknown playtest cards that needed one small rule each. Tests in `tests/recent_b/playtest_o.rs`.

use super::alchemy_kit::{enters_yours, legend};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype, EventKind, EventScope, Keyword,
    LandType, LoyaltyAbility, PlaneswalkerSubtype, Predicate, SelectionRequirement as R, Subtypes, TokenDefinition,
};
use crate::effect::shortcut::{self, etb, on_attack, on_cast};
use crate::effect::{Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

/// Siege Elemental — {4}{R}{R} 6/6 trample. Untapped creatures can't block, and tapped ones can.
pub fn siege_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        static_abilities: vec![
            stat(
                "Untapped creatures can't block.",
                StaticEffect::GrantKeyword { applies_to: each(R::Creature.and(R::Untapped)), keyword: Keyword::CantBlock },
            ),
            stat("Tapped creatures can block.", StaticEffect::EveryTappedCreatureCanBlock),
        ],
        ..creature("Siege Elemental", cost(&[generic(4), r(), r()]), vec![C::Elemental], 6, 6)
    }
}

/// Scaled Destruction — {4}{W}{W} sorcery. One or more of: the small (power and toughness 4 or less in all), the medium, the large (9 up).
pub fn scaled_destruction() -> CardDefinition {
    let small = || R::PowerPlusToughnessAtMost(4);
    let sizes = [small(), R::PowerPlusToughnessAtMost(8).and(small().negate()), R::PowerPlusToughnessAtMost(8).negate()];
    let modes = sizes.into_iter().map(|size| destroy(each(R::Creature.and(size)))).collect();
    let choice = Effect::ChooseModesCast { modes, min: 1, max: 3, allow_repeats: false };
    sorcery("Scaled Destruction", cost(&[generic(4), w(), w()]), choice)
}

/// Plane-Merge Elf — {4}{G} 3/3. Your upkeep: a land on top, shown, makes an Elf Warrior. A creature of its kind entering for you pumps your team.
pub fn plane_merge_elf() -> CardDefinition {
    let top = || Selector::TopOfLibrary { who: PlayerRef::You, count: n(1) };
    let elf = mint(n(1), token("Elf Warrior", 1, 1, vec![Color::Green], vec![C::Elf, C::Warrior]));
    let landship = upkeep(seq(vec![
        Effect::LookAtTop { who: PlayerRef::You, amount: n(1) },
        when(
            Predicate::EntityMatches { what: top(), filter: R::Land },
            may("Reveal the land for an Elf Warrior?", seq(vec![Effect::RevealTopOfLibrary { who: PlayerRef::You }, elf])),
        ),
    ]));
    let kinfall = enters_yours(R::Creature.and(R::SharesCreatureTypeWithSource), pump(each(yours(R::Creature)), 1, 1));
    CardDefinition {
        triggered_abilities: vec![landship, kinfall],
        ..creature("Plane-Merge Elf", cost(&[generic(4), g()]), vec![C::Elf, C::Warrior], 3, 3)
    }
}

/// Personal Decoy — {5}{W}{U} planeswalker, your life total its loyalty. You can't be attacked. +1: 1 life. −4: a card. Leaving, it is exiled.
pub fn personal_decoy() -> CardDefinition {
    let ability = |loyalty_cost, effect| LoyaltyAbility { loyalty_cost, effect, ..Default::default() };
    CardDefinition {
        enters_with_counters: Some((CounterType::Loyalty, Value::LifeOf(PlayerRef::You))),
        as_enters_effect: Some(Effect::ExileIfLeavesBattlefield { what: Selector::This }),
        static_abilities: vec![stat(
            "You can't be attacked.",
            StaticEffect::CreaturesCantAttackController { protect_planeswalkers: false, filter: None },
        )],
        loyalty_abilities: vec![ability(1, gain(1)), ability(-4, draw(1))],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Duck], ..Default::default() },
        ..card("Personal Decoy", cost(&[generic(5), w(), u()]), CardType::Planeswalker, Effect::Noop)
    }
}

/// Loopy Lobster — {2}{U}, four stages, one on each time it becomes tapped: 1/4; 4/1 evolve; 2/4 with {U}: +1/-1; 4/4 vigilance with {T}: draw two.
pub fn loopy_lobster() -> CardDefinition {
    let stage = |k: i32| Predicate::ValueEquals(Value::ChosenNumberOfSource, n(k));
    let body = |k, power, toughness| stat("Its stage sets its size.", StaticEffect::SetBasePtIf { condition: stage(k), power, toughness });
    let next = Effect::If {
        cond: stage(4),
        then: Box::new(Effect::SetSourceChosenNumber(1)),
        else_: Box::new(Effect::BumpSourceChosenNumber),
    };
    let mut evolve = shortcut::evolve();
    evolve.event.filter = Some(match evolve.event.filter.take() {
        Some(f) => both(f, stage(2)),
        None => stage(2),
    });
    CardDefinition {
        as_enters_effect: Some(Effect::SetSourceChosenNumber(1)),
        triggered_abilities: vec![on_self(EventKind::Tapped, next), evolve],
        static_abilities: vec![
            body(2, 4, 1),
            body(3, 2, 4),
            body(4, 4, 4),
            stat("Stage 4 \u{2014} Vigilance.", StaticEffect::SelfHasKeywordWhilePredicate { keyword: Keyword::Vigilance, condition: stage(4) }),
        ],
        activated_abilities: vec![
            only_if(stage(3), act(cost(&[u()]), pump(Selector::This, 1, -1))),
            only_if(stage(4), tap_act(ManaCost::default(), draw(2))),
        ],
        ..creature("Loopy Lobster", cost(&[generic(2), u()]), vec![C::Lobster], 1, 4)
    }
}

/// Lazier Goblin — {R} 2/1. Neither attacks nor blocks until motivated ({3}{R}, once, as a sorcery). Enters: 2 damage to any target.
pub fn lazier_goblin() -> CardDefinition {
    let idle = |keyword| {
        stat(
            "This creature can't attack or block unless you have paid its motivate cost.",
            StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition: not(Predicate::SourceIsHarnessed) },
        )
    };
    CardDefinition {
        triggered_abilities: vec![etb(dmg(tgt(R::any_target()), n(2)))],
        static_abilities: vec![idle(Keyword::CantAttack), idle(Keyword::CantBlock)],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            condition: Some(not(Predicate::SourceIsHarnessed)),
            ..act(cost(&[generic(3), r()]), Effect::Harness { what: Selector::This })
        }],
        ..creature("Lazier Goblin", cost(&[r()]), vec![C::Goblin], 2, 1)
    }
}

/// Celestine Cave Witch — {3}{B} 2/3. Enters: two Insects. Attacks: may sacrifice an Insect to curse the defending player, 1 life each upkeep.
pub fn celestine_cave_witch() -> CardDefinition {
    let curse = TokenDefinition {
        name: "Curse".into(),
        card_types: vec![CardType::Enchantment],
        colors: vec![Color::Black],
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Curse],
            ..Default::default()
        },
        triggered_abilities: vec![filtered(
            on(
                EventKind::StepBegins(crate::game::types::TurnStep::Upkeep),
                EventScope::AnyPlayer,
                lose(player(PlayerRef::EnchantedPlayer), 1),
            ),
            Predicate::IsTurnOf(PlayerRef::EnchantedPlayer),
        )],
        ..Default::default()
    };
    let hex = Effect::CreateTokenAttachedTo { target: player(PlayerRef::DefendingPlayer), definition: arc(curse) };
    let rite = Effect::MaySacrifice {
        description: "Sacrifice an Insect to curse the defending player?".into(),
        filter: kind(C::Insect),
        count: n(1),
        then: Box::new(Effect::ReflexiveTrigger { body: Box::new(hex) }),
        else_: None,
    };
    CardDefinition {
        triggered_abilities: vec![etb(mint(n(2), token("Insect", 1, 1, vec![Color::Black], vec![C::Insect]))), on_attack(rite)],
        ..creature("Celestine Cave Witch", cost(&[generic(3), b()]), vec![C::Human, C::Warlock], 2, 3)
    }
}

/// Gold Mine — a land. {T}: {C}. {T}, mark one of its five nodes: any color.
pub fn gold_mine() -> CardDefinition {
    let marked = ActivatedAbility {
        remove_counter_cost: Some((CounterType::Mine, 1)),
        ..tap_act(ManaCost::default(), add(ManaPayload::AnyOneColor(n(1))))
    };
    CardDefinition {
        enters_with_counters: Some((CounterType::Mine, n(5))),
        activated_abilities: vec![tap_act(ManaCost::default(), add(ManaPayload::Colorless(n(1)))), marked],
        ..card("Gold Mine", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Witty Demon — {1}{B}{B} 4/3 flier. Enters: a tutor if your deck started thirteen cards over the minimum, else 4 damage to you.
pub fn witty_demon() -> CardDefinition {
    let wit = Effect::If {
        cond: Predicate::Any(vec![
            both(Predicate::YourStartingDeckHadAtLeast(73), not(Predicate::ValueAtLeast(Value::StartingLifeTotal, n(30)))),
            Predicate::YourStartingDeckHadAtLeast(113),
        ]),
        then: Box::new(tutor_to_hand(R::Any)),
        else_: Box::new(dmg(Selector::You, n(4))),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(wit)],
        ..creature("Witty Demon", cost(&[generic(1), b(), b()]), vec![C::Demon], 4, 3)
    }
}

/// Vuzzle Spaceship — {4}{R}{R} 0/0 with six +1/+1 counters that damage takes off instead. Flies at six; at three, 1 damage as it attacks.
pub fn vuzzle_spaceship() -> CardDefinition {
    let hull = |k: u32| Predicate::SourceHasCountersAtLeast { counter: CounterType::PlusOnePlusOne, n: k };
    also(
        CardType::Artifact,
        CardDefinition {
            enters_with_counters: Some((CounterType::PlusOnePlusOne, n(6))),
            static_abilities: vec![
                stat(
                    "If Vuzzle Spaceship would be dealt damage, remove that many +1/+1 counters from it instead.",
                    StaticEffect::PreventDamageByRemovingCounters {
                        kind: CounterType::PlusOnePlusOne,
                        single: false,
                        even_without: true,
                        deal_removed: false,
                        or_sacrifice: false,
                    },
                ),
                stat("Thrusters [6] \u{2192} Flying", StaticEffect::SelfHasKeywordWhilePredicate { keyword: Keyword::Flying, condition: hull(6) }),
            ],
            triggered_abilities: vec![filtered(on_attack(dmg(tgt(R::any_target()), n(1))), hull(3))],
            ..creature("Vuzzle Spaceship", cost(&[generic(4), r(), r()]), vec![C::Construct], 0, 0)
        },
    )
}

/// Mirrored Lotus — {0} artifact. Each opponent gets one as it enters. {T}, exile it: three mana of one color.
pub fn mirrored_lotus() -> CardDefinition {
    let bloom = ActivatedAbility {
        exile_self_cost: true,
        ..tap_act(ManaCost::default(), add(ManaPayload::AnyOneColor(n(3))))
    };
    let plain = CardDefinition { activated_abilities: vec![bloom], ..card("Mirrored Lotus", cost(&[generic(0)]), CardType::Artifact, Effect::Noop) };
    let reflect = Effect::EachPlayerDoes {
        who: PlayerRef::EachOpponent,
        body: Box::new(Effect::MayPay {
            description: "Pay {0} for a Mirrored Lotus of your own?".into(),
            mana_cost: ManaCost::default(),
            body: Box::new(mint(n(1), token_of(plain.clone()))),
            else_: None,
        }),
    };
    CardDefinition { triggered_abilities: vec![etb(reflect)], ..plain }
}

/// You're in Command — {1}{W} sorcery. A creature you own and control is your commander now, untaxed, and no other card is.
pub fn youre_in_command() -> CardDefinition {
    let promote = Effect::MakeCommander { what: tgt(yours(R::Creature.and(R::OwnedByYou))) };
    sorcery("You're in Command", cost(&[generic(1), w()]), promote)
}

/// Vazal, the Compleat — {3}{G}{G}{G} 7/7 vigilance, trample, with the activated abilities of every other permanent.
pub fn vazal_the_compleat() -> CardDefinition {
    legend(also(
        CardType::Artifact,
        CardDefinition {
            keywords: vec![Keyword::Vigilance, Keyword::Trample],
            static_abilities: vec![stat(
                "Vazal, the Compleat has the activated abilities of all other permanents on the battlefield.",
                StaticEffect::HasActivatedAbilitiesOfOtherPermanents,
            )],
            ..creature("Vazal, the Compleat", cost(&[generic(3), g(), g(), g()]), vec![C::Phyrexian], 7, 7)
        },
    ))
}

/// Everlasting Lich — {2}{B}{B}{B} 4/0. Can't block, and can't die: not by damage, sacrifice or having no toughness.
pub fn everlasting_lich() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock, Keyword::Indestructible, Keyword::CantBeSacrificed, Keyword::SurvivesZeroToughness],
        ..creature("Everlasting Lich", cost(&[generic(2), b(), b(), b()]), vec![C::Zombie], 4, 0)
    }
}

/// Priority Avenger — {3}{W} 3/4 flier. Nobody casts an instant onto an empty stack.
pub fn priority_avenger() -> CardDefinition {
    let held = StaticEffect::PlayersCantPlayMatching { filter: R::HasCardType(CardType::Instant) };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "Players can't cast instant spells unless a spell or ability is on the stack.",
            StaticEffect::WhileCondition { condition: Predicate::StackIsEmpty, inner: Box::new(held) },
        )],
        ..creature("Priority Avenger", cost(&[generic(3), w()]), vec![C::Bird, C::Wizard], 3, 4)
    }
}

/// Narod, the Beige Flower — {W}{U}{B} 0/5. Each creature assigns combat damage equal to its mana value.
pub fn narod_the_beige_flower() -> CardDefinition {
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Each creature assigns combat damage equal to its mana value rather than its power.",
            StaticEffect::GrantKeyword { applies_to: each(R::Creature), keyword: Keyword::AssignsCombatDamageByManaValue },
        )],
        ..creature("Narod, the Beige Flower", cost(&[w(), u(), b()]), vec![C::Plant, C::Rogue], 0, 5)
    })
}

/// Dairy Cow — {G} 2/1, five milk counters for each Forest or Plant you control.
pub fn dairy_cow() -> CardDefinition {
    let grass = how_many(yours(R::HasLandType(LandType::Forest).or(kind(C::Plant))));
    CardDefinition {
        enters_with_counters: Some((CounterType::Milk, Value::Times(arc(grass), arc(n(5))))),
        ..creature("Dairy Cow", cost(&[g()]), vec![C::Cow], 2, 1)
    }
}

/// Lightning Colt — {3}{R}{R} 3/3, an instant creature. Enters: 3 damage to any target.
pub fn lightning_colt() -> CardDefinition {
    also(
        CardType::Instant,
        CardDefinition {
            triggered_abilities: vec![etb(dmg(tgt(R::any_target()), n(3)))],
            ..creature("Lightning Colt", cost(&[generic(3), r(), r()]), vec![C::Horse], 3, 3)
        },
    )
}

/// Innocuous Insect — {1}{U}{U} 2/1 flash flier. Cast: a card. Buyback {1}{U}: it goes back to hand as it resolves.
pub fn innocuous_insect() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying, Keyword::Buyback(cost(&[generic(1), u()]))],
        triggered_abilities: vec![on_cast(draw(1))],
        ..creature("Innocuous Insect", cost(&[generic(1), u(), u()]), vec![C::Eldrazi, C::Insect], 2, 1)
    }
}

/// Bucket List — {1}{U}{R} enchantment, five boxes: artifact, creature, enchantment, instant, sorcery. A spell of an open type checks it off for a
/// card; all five, and it goes for one more.
pub fn bucket_list() -> CardDefinition {
    // A counter over each box; the kind tells which.
    let boxes = [
        (CardType::Artifact, CounterType::Charge),
        (CardType::Creature, CounterType::Page),
        (CardType::Enchantment, CounterType::Quest),
        (CardType::Instant, CounterType::Study),
        (CardType::Sorcery, CounterType::Verse),
    ];
    let open = |t: &CardType, k: CounterType| {
        both(subject(R::HasCardType(t.clone())), not(Predicate::SourceHasCountersAtLeast { counter: k, n: 1 }))
    };
    // Every open type the spell has is checked off, for one card (ruling).
    let check = when(
        Predicate::Any(boxes.iter().map(|(t, k)| open(t, *k)).collect()),
        seq(boxes.iter().map(|(t, k)| when(open(t, *k), put(Selector::This, *k, 1))).chain([draw(1)]).collect()),
    );
    let done = Predicate::All(boxes.iter().map(|&(_, counter)| Predicate::SourceHasCountersAtLeast { counter, n: 1 }).collect());
    let any_open = Predicate::Any(boxes.iter().map(|(t, k)| open(t, *k)).collect());
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::SpellCast, EventScope::YourControl, seq(vec![check, when(done, seq(vec![Effect::SacrificeSource, draw(1)]))])),
            any_open,
        )],
        ..card("Bucket List", cost(&[generic(1), u(), r()]), CardType::Enchantment, Effect::Noop)
    }
}
