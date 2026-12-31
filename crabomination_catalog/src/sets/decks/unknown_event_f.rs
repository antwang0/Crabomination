//! Unknown Event playtest cards, sixth file: seasons, favorites, invaders and what else the ordinary rules carry. Tests in
//! `tests/recent_b/unknown_event_b.rs`.

use super::alchemy_kit::{legend, once_per_batch, perpetual_trigger};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnterMode,
    EventKind, EventScope, Keyword, Predicate, SelectionRequirement as R,
};
use crate::effect::shortcut::{self, etb, on_attack, on_dies};
use crate::effect::{Effect, ManaPayload, PlayerRef, PlayerStaticTarget, Selector, StaticEffect, Value, ZoneDest};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w, x};

/// "[Season] — …": live while the source's chosen number says so.
fn season(k: i32) -> Predicate {
    Predicate::ValueEquals(Value::ChosenNumberOfSource, n(k))
}

/// I'm Going On An Adventure! — {W} sorcery. Exile target creature; its owner may cast it, and then it explores as it enters.
/// Flashback {4}{W}.
pub fn im_going_on_an_adventure() -> CardDefinition {
    let back = filtered(etb(shortcut::explore()), subject(R::WasCastFromExile));
    let sent = vec![
        Effect::Exile { what: tgt(R::Creature) },
        perpetual_trigger(Selector::Target(0), back),
        Effect::GrantMayPlay {
            what: Selector::Target(0),
            duration: crate::card::MayPlayDuration::WhileExiled,
            to_owner: true,
            exile_after: false,
            pay_own_cost: true,
            any_color: false,
        },
    ];
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(4), w()]))],
        ..sorcery("I'm Going On An Adventure!", cost(&[w()]), seq(sent))
    }
}

/// The Keeper of Favorite Cards — {2}{W} 2/3. Enters or attacks: a nonland name joins your favorites; favorite creatures get +1/+0 and
/// a favorite noncreature spell makes a Soldier.
pub fn the_keeper_of_favorite_cards() -> CardDefinition {
    let pick = || {
        seq(vec![
            Effect::NameCard { what: Selector::This, restrict_to: Some(R::Nonland) },
            Effect::RememberNamedCard { what: Selector::This },
        ])
    };
    let soldier = mint(n(1), token("Soldier", 1, 1, vec![Color::White], vec![C::Soldier]));
    legend(CardDefinition {
        triggered_abilities: vec![etb(pick()), on_attack(pick()), you_cast(R::Noncreature.and(R::NameChosenForSource), soldier)],
        static_abilities: vec![stat(
            "Your favorite creatures get +1/+0.",
            StaticEffect::PumpPT { applies_to: each(yours(R::Creature.and(R::NameChosenForSource))), power: 1, toughness: 0 },
        )],
        ..creature("The Keeper of Favorite Cards", cost(&[generic(2), w()]), vec![C::Human, C::Soldier], 2, 3)
    })
}

/// The Underworld Fantasy Queen — {2}{B} 3/3 God. It enters in spring, and each of your upkeeps brings the next season.
pub fn the_underworld_fantasy_queen() -> CardDefinition {
    let turn = Effect::If {
        cond: season(4),
        then: Box::new(Effect::SetSourceChosenNumber(1)),
        else_: Box::new(Effect::BumpSourceChosenNumber),
    };
    let offer = || Effect::MaySacrifice {
        description: "Sacrifice another creature to draw a card?".into(),
        filter: R::Creature,
        count: n(1),
        then: Box::new(draw(1)),
        else_: None,
    };
    let fall = seq(vec![lose(tgt(R::OpponentPlayer), 1), gain(1)]);
    let winter = |keyword| stat("Winter \u{2014} Her Majesty can't attack or block.", StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition: season(4) });
    legend(CardDefinition {
        as_enters_effect: Some(Effect::SetSourceChosenNumber(1)),
        triggered_abilities: vec![
            upkeep(turn),
            filtered(etb(offer()), season(1)),
            filtered(on_attack(offer()), season(1)),
            filtered(on(EventKind::CreatureDied, EventScope::OpponentControl, grow(Selector::This, 1)), season(2)),
            filtered(on(EventKind::CreatureDied, EventScope::AnyPlayer, fall), both(season(3), subject(R::OtherThanSource))),
        ],
        static_abilities: vec![winter(Keyword::CantAttack), winter(Keyword::CantBlock)],
        ..creature("The Underworld Fantasy Queen", cost(&[generic(2), b()]), vec![C::God], 3, 3)
    })
}

/// The Crimson Avenger — {3}{R}{R} 3/2 flash. Enters: an opponent's spell; reveal until a card of its mana value, and cast that free.
pub fn the_crimson_avenger() -> CardDefinition {
    let spell = || Selector::Target(0);
    let same = Effect::WithX {
        x: Value::ManaValueOf(arc(spell())),
        body: Box::new(Effect::RevealUntilFind {
            who: PlayerRef::You,
            find: R::ManaValueExactlyXFromCost.and(R::Nonland),
            to: ZoneDest::Exile,
            cap: Value::LibrarySizeOf(PlayerRef::You),
            life_per_revealed: 0,
            miss_dest: crate::effect::RevealMissDest::ShuffleIntoLibrary,
        }),
    };
    let volley = seq(vec![
        Effect::ApplyToTargets {
            max_targets: 1,
            min_targets: 1,
            filter: R::IsSpellOnStack.and(R::ControlledByOpponent),
            effect: Box::new(Effect::Noop),
        },
        same,
        Effect::CastWithoutPayingImmediate {
            what: Selector::LastMoved,
            source_zone: crate::card::Zone::Exile,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: false,
        },
        Effect::ShuffleLibrary { who: PlayerRef::You },
    ]);
    legend(CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(volley)],
        ..creature("The Crimson Avenger", cost(&[generic(3), r(), r()]), vec![C::Human, C::Wizard], 3, 2)
    })
}

/// Bringer of Green Zenith's Twilight — {X}{G}{G} 2/2, or {W}{U}{B}{R}{G} with X as 5. Enters with X +1/+1 counters, twice that from
/// 5 up. Dies: shuffled into its owner's library.
pub fn bringer_of_green_zeniths_twilight() -> CardDefinition {
    let twice = |v: Value| Value::Times(arc(v), arc(n(2)));
    let by_x = Value::IfPred {
        pred: Box::new(Predicate::ValueAtLeast(Value::XFromCost, n(5))),
        then: arc(twice(Value::XFromCost)),
        else_: arc(Value::XFromCost),
    };
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[w(), u(), b(), r(), g()]),
            marks_kicked: true,
            ..Default::default()
        }),
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::IfPred { pred: Box::new(Predicate::SpellWasKicked), then: arc(n(10)), else_: arc(by_x) },
        )),
        triggered_abilities: vec![on_dies(Effect::Move {
            what: Selector::This,
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOf(arc(Selector::This)),
                pos: crate::effect::LibraryPosition::Shuffled,
            },
        })],
        ..creature("Bringer of Green Zenith's Twilight", cost(&[x(), g(), g()]), vec![C::Phyrexian, C::Bringer], 2, 2)
    }
}

/// Phyrexian Cytoshaper — {2}{G} 3/3. Enters: incubate 1. Your Incubator tokens grow as a creature that outsizes their counters enters.
pub fn phyrexian_cytoshaper() -> CardDefinition {
    let held = || Value::Sum(vec![counters_on(Selector::This, CounterType::PlusOnePlusOne), Value::ONE]);
    let newcomer = || arc(Selector::TriggerSource);
    let bigger = Predicate::Any(vec![
        Predicate::ValueAtLeast(Value::PowerOf(newcomer()), held()),
        Predicate::ValueAtLeast(Value::ToughnessOf(newcomer()), held()),
    ]);
    let evolve = filtered(
        on(EventKind::EntersBattlefield, EventScope::AnotherOfYours, grow(Selector::This, 1)),
        both(subject(R::Creature), bigger),
    );
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Incubate { who: PlayerRef::You, amount: n(1) })],
        static_abilities: vec![stat(
            "Incubator tokens you control have artifact evolve.",
            StaticEffect::GrantTriggeredAbility { filter: yours(R::IsToken.and(named("Incubator"))), ability: Box::new(evolve) },
        )],
        ..creature("Phyrexian Cytoshaper", cost(&[generic(2), g()]), vec![C::Phyrexian, C::Mutant, C::Snake], 3, 3)
    }
}

/// Incubob — {1}{B} sorcery. Incubate Dark Confidant 1: an Incubator that turns into a Phyrexian Dark Confidant. Flashback {3}{B}, 3 life.
pub fn incubob() -> CardDefinition {
    let mut bob = token("Dark Confidant", 2, 1, vec![Color::Black], vec![C::Human, C::Wizard, C::Phyrexian]);
    bob.triggered_abilities = vec![upkeep(Effect::RevealTopToHandLoseMv { who: PlayerRef::You, you_gain: false })];
    let mut shell = crabomination_base::tokens::incubator_token();
    shell.back_face = Some(Box::new(bob));
    shell.enters_with_counters = Some((CounterType::PlusOnePlusOne, n(1)));
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(3), b()]))],
        flashback_additional_cost: vec![crate::card::AdditionalCastCost::PayLife { amount: 3 }],
        ..sorcery("Incubob", cost(&[generic(1), b()]), mint(n(1), shell))
    }
}

/// Quest Compleated Beast — {2}{B}{B} 4/4 menace, lifelink, toxic 2. No token blocks it; opponents gain no life and keep their poison;
/// what it deals a player it deals a battle that player protects.
pub fn quest_compleated_beast() -> CardDefinition {
    let raid = dmg(tgt(R::HasCardType(CardType::Battle).and(R::ProtectedByTriggerPlayer)), Value::TriggerEventAmount);
    legend(CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Lifelink, Keyword::Toxic(2), Keyword::CantBeBlockedBy(arc(R::IsToken))],
        static_abilities: vec![
            stat("Your opponents can't gain life.", StaticEffect::PlayerCannotGainLife { target: PlayerStaticTarget::EachOpponent }),
            stat("Your opponents can't remove poison counters.", StaticEffect::OpponentsKeepPoison),
        ],
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, raid)],
        ..creature("Quest Compleated Beast", cost(&[generic(2), b(), b()]), vec![C::Phyrexian, C::Beast], 4, 4)
    })
}

/// Ano'thr, Equipment Commander — {R}{W} 2/2. As it enters, two of four Equipment abilities.
pub fn anothr_equipment_commander() -> CardDefinition {
    let gear = || R::HasArtifactSubtype(ArtifactSubtype::Equipment);
    let armed = || each(yours(R::Creature.and(R::IsEquipped)));
    let options = || {
        [
            ("Equipment spells cost {1} less", StaticEffect::CostReduction { filter: gear(), amount: 1 }),
            ("equip costs {1} less", StaticEffect::EquipCostReduction { amount: 1 }),
            ("equipped creatures get +1/+1", StaticEffect::PumpPT { applies_to: armed(), power: 1, toughness: 1 }),
            ("equipped creatures have haste", StaticEffect::GrantKeyword { applies_to: armed(), keyword: Keyword::Haste }),
        ]
    };
    let mut modes = Vec::new();
    for i in 0..4 {
        for j in i + 1..4 {
            let [first, second] = [i, j].map(|k| options()[k].clone());
            modes.push(EnterMode {
                label: Box::leak(format!("{}; {}", first.0, second.0).into_boxed_str()),
                triggered_abilities: vec![],
                static_abilities: vec![stat(first.0, first.1), stat(second.0, second.1)],
                keywords: vec![],
            });
        }
    }
    legend(CardDefinition {
        enter_modes: Some(modes),
        ..creature("Ano'thr, Equipment Commander", cost(&[r(), w()]), vec![C::Kor, C::Warrior], 2, 2)
    })
}

/// Hosting Season — {4}{W} enchantment. (No longer October 2024: both hold.) Your commander, cast, brings a nonlegendary token copy;
/// tokens come doubled, a +1/+1 counter on each.
pub fn hosting_season() -> CardDefinition {
    let mut copy = shortcut::token_copy_of(PlayerRef::You, n(1), Selector::TriggerSource);
    if let Effect::CreateTokenCopyOf { non_legendary, .. } = &mut copy {
        *non_legendary = true;
    }
    CardDefinition {
        triggered_abilities: vec![you_cast(R::IsCommander.and(R::OwnedByYou), copy)],
        static_abilities: vec![
            stat("If one or more tokens would be created under your control, twice that many are created instead.", StaticEffect::DoubleTokens),
            stat(
                "Each of them enters with a +1/+1 counter on it.",
                StaticEffect::MatchingEntersWithExtraCounters { filter: R::IsToken, kind: CounterType::PlusOnePlusOne, amount: 1 },
            ),
        ],
        ..card("Hosting Season", cost(&[generic(4), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Seventh Stage of Magic Design — {4}{G}{U} enchantment. Every spell and ability of yours is copied, and your mana doubled.
pub fn seventh_stage_of_magic_design() -> CardDefinition {
    let spell = Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) };
    let ability = on(EventKind::AbilityActivated, EventScope::YourControl, Effect::CopyAbility { what: Selector::TriggerSource, times: n(1) });
    CardDefinition {
        triggered_abilities: vec![you_cast(R::Any, spell), ability],
        static_abilities: vec![
            stat(
                "Your triggered abilities trigger twice.",
                StaticEffect::DoubleControllerTriggersMatching { filter: R::Permanent.and(R::OtherThanSource), include_spells: false },
            ),
            stat("Mana abilities produce twice as much mana.", StaticEffect::ManaProductionDoubled),
        ],
        ..card("Seventh Stage of Magic Design", cost(&[generic(4), g(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Ham Sandwich — {5} Food. {T}: any color, 1 to each opponent, may take a counter off yours. It untaps as you untap, mill or play
/// creatures. {2}, {T}, sacrifice: 3 life.
pub fn ham_sandwich() -> CardDefinition {
    let bite = seq(vec![
        add(ManaPayload::AnyOneColor(n(1))),
        dmg(opponents(), n(1)),
        shortcut::choose_up_to_one_then(
            each(yours(R::Permanent.and(R::WithAnyCounter))),
            Effect::RemoveAnyCounter { what: shortcut::chosen_one() },
        ),
    ]);
    let again = || untap(Selector::This);
    let other = R::Permanent.and(R::OtherThanSource).and(R::HasArtifactSubtype(ArtifactSubtype::Food).negate());
    let off_step = both(subject(other), not(Predicate::CurrentStepIs(crate::game::types::TurnStep::Untap)));
    let mut d = CardDefinition {
        activated_abilities: vec![tap_act(ManaCost::default(), bite), eat(cost(&[generic(2)]), gain(3))],
        triggered_abilities: vec![
            filtered(on(EventKind::BecomesUntapped, EventScope::YourControl, again()), off_step),
            once_per_batch(on(EventKind::Milled, EventScope::YourControl, again())),
            once_per_batch(filtered(on(EventKind::EntersBattlefield, EventScope::YourControl, again()), subject(R::Creature))),
        ],
        ..card("Ham Sandwich", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    };
    d.subtypes.artifact_subtypes = vec![ArtifactSubtype::Food];
    d
}

/// Maître Tree — {2}{G} 0/2. Enters, a tempting offer from the menu: Treasure, Food, Squirrel or Beast, and one more of each opponent's pick.
pub fn maitre_tree() -> CardDefinition {
    let menu = || {
        [
            ("Treasure", crabomination_base::tokens::treasure_token()),
            ("Food", crabomination_base::tokens::food_token()),
            ("Squirrel", token("Squirrel", 1, 1, vec![Color::Green], vec![C::Squirrel])),
            ("Beast", token("Beast", 3, 3, vec![Color::Green], vec![C::Beast])),
        ]
    };
    let mine = choose_among(menu().into_iter().rev().map(|(label, t)| (label, mint(n(1), t))).collect());
    // The guest's own pick, and the host's one of the same type.
    let mut guest = vec![("Nothing", Effect::Noop)];
    guest.extend(menu().into_iter().map(|(label, t)| {
        let host = Effect::CreateToken {
            who: PlayerRef::ControllerOf(arc(Selector::This)),
            count: n(1),
            definition: arc(t.clone()),
        };
        (label, seq(vec![mint(n(1), t), host]))
    }));
    let guests = Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(choose_among(guest)) };
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![mine, guests]))],
        ..creature("Ma\u{ee}tre Tree", cost(&[generic(2), g()]), vec![C::Tree], 0, 2)
    }
}

/// Chancellor of the Mulligan — {7} 7/7 menace. From an opening hand: shuffled in at the first upkeep for a card. Enters: draw three,
/// and any number of players mulligan.
pub fn chancellor_of_the_mulligan() -> CardDefinition {
    let again = Effect::ApplyToTargets {
        max_targets: 20,
        min_targets: 0,
        filter: R::Player,
        effect: Box::new(Effect::AsPlayer {
            who: PlayerRef::Target(0),
            body: Box::new(seq(vec![
                Effect::ShuffleHandsDrawSame { who: PlayerRef::You },
                Effect::PutCardsFromHandOnBottom { who: Selector::You, count: n(1) },
            ])),
        }),
    };
    let tucked = seq(vec![
        Effect::Move {
            what: Selector::This,
            to: ZoneDest::Library { who: PlayerRef::You, pos: crate::effect::LibraryPosition::Shuffled },
        },
        draw(1),
    ]);
    also(
        CardType::Artifact,
        CardDefinition {
            opening_hand: Some(crate::effect::OpeningHandEffect::RevealForDelayedTrigger {
                kind: crate::effect::DelayedTriggerKind::NextUpkeep,
                body: tucked,
            }),
            keywords: vec![Keyword::Menace],
            triggered_abilities: vec![etb(seq(vec![draw(3), Effect::ReflexiveTrigger { body: Box::new(again) }]))],
            ..creature("Chancellor of the Mulligan", cost(&[generic(7)]), vec![C::Phyrexian, C::Construct], 7, 7)
        },
    )
}

/// Syr Konrad's Squire — {1}{B} 2/2. Each opponent takes 1 whenever it dies, hits a graveyard, leaves yours, is exiled, shuffled away,
/// returned to hand or phased out.
pub fn syr_konrads_squire() -> CardDefinition {
    use crate::effect::exile_from::LIBRARY;
    let sting = || dmg(opponents(), n(1));
    CardDefinition {
        triggered_abilities: vec![
            on_self(EventKind::PermanentLeavesBattlefield, sting()),
            filtered(on_self(EventKind::PutIntoGraveyard, sting()), subject(R::PutIntoGraveyardFromBattlefieldThisTurn.negate())),
            on_self(EventKind::CardLeftGraveyard, sting()),
            on_self(EventKind::CardExiledFrom(LIBRARY), sting()),
            on_self(EventKind::PhasesOut, sting()),
        ],
        ..creature("Syr Konrad's Squire", cost(&[generic(1), b()]), vec![C::Human, C::Knight], 2, 2)
    }
}

/// The No Mana Bard — {B}{B} 2/2. A Treasure anyone would make is 2 life off an opponent of yours instead. Attacks: may pay {5}{R}{G} for
/// a creature out of your hand, tapped and attacking.
pub fn the_no_mana_bard() -> CardDefinition {
    let guest = Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter: R::Creature,
        count: n(1),
        tapped: true,
        haste: false,
        sacrifice_eot: false,
        return_eot: false,
        then: Some(Box::new(Effect::JoinCombatAttacking { what: Selector::LastMoved })),
    };
    legend(CardDefinition {
        static_abilities: vec![stat(
            "If a player would create a Treasure token, instead an opponent of your choice loses 2 life.",
            StaticEffect::TreasuresBecomeLifeLoss { life: 2 },
        )],
        triggered_abilities: vec![on_attack(may_pay("Pay {5}{R}{G} to put a creature in, attacking?", cost(&[generic(5), r(), g()]), guest))],
        ..creature("The No Mana Bard", cost(&[b(), b()]), vec![C::Human, C::Bard], 2, 2)
    })
}
