//! Playtest, Pride and holiday cards that one line of rules carries, and a few that needed a small rule each. Tests in
//! `tests/recent_b/playtest_q.rs`.

use super::alchemy_kit::{conjure_n, enters_yours, once_per_batch};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype,
    EntersAsCopy, EventKind, EventScope, Keyword, Predicate, SelectionRequirement as R, Supertype,
};
use crate::effect::shortcut::{etb, on_attack, on_cast};
use crate::effect::{Duration, Effect, LibraryPosition, ManaPayload, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

/// Yahenni, Slayer — {2}{B} 2/2. Vanishing 4. An opponent attacks someone with less life than theirs: 3 life, and proliferate.
pub fn yahenni_slayer() -> CardDefinition {
    let punish = || seq(vec![lose(player(PlayerRef::Target(0)), 3), Effect::Proliferate]);
    let attacks = |scope, attacker: PlayerRef, victim| {
        let weaker = Predicate::ValueAtLeast(Value::LifeOf(attacker.clone()), Value::Sum(vec![Value::LifeOf(victim), n(1)]));
        filtered(on(EventKind::Attacks, scope, punish()), both(Predicate::PlayerIsOpponent { who: attacker }, weaker))
    };
    let swinger = PlayerRef::ControllerOf(arc(Selector::TriggerSource));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Vanishing(4)],
        triggered_abilities: vec![
            attacks(EventScope::OpponentOfYoursAttacked, PlayerRef::Target(0), PlayerRef::Triggerer),
            once_per_batch(attacks(EventScope::ControllerAttackedDirectlyByOpponent, swinger, PlayerRef::You)),
        ],
        ..creature("Yahenni, Slayer", cost(&[generic(2), b()]), vec![C::Aetherborn, C::Vampire], 2, 2)
    }
}

/// Season's Beatings — {R}{R}{R}{R} sorcery. Each creature of a player's deals its power to another of theirs at random.
pub fn seasons_beatings() -> CardDefinition {
    let family = || Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature };
    let blow = Effect::ForEach {
        selector: family(),
        body: Box::new(Effect::DealDamageEqualToPower {
            source: Selector::TriggerSource,
            target: Selector::RandomOf(arc(Selector::Except(arc(family()), arc(Selector::TriggerSource)))),
        }),
    };
    sorcery("Season's Beatings", cost(&[r(), r(), r(), r()]), target_player(R::Player, blow))
}

/// Snow Mercy — {2}{W}{W} snow enchantment. A creature that damages you gets a globe counter. {T}, {Q}, {T}, {Q}, {T} (it
/// starts untapped and ends tapped): tap them all.
pub fn snow_mercy() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        triggered_abilities: vec![filtered(
            on(EventKind::PlayerDamaged, EventScope::SourceDamagedYou, put(Selector::TriggerSource, CounterType::Globe, 1)),
            subject(R::Creature),
        )],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::Tap { what: each(R::Creature.and(R::WithCounter(CounterType::Globe))) },
        )],
        ..card("Snow Mercy", cost(&[generic(2), w(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Muraganda Eldrazi — {4}{W} 6/5. Devoid; "deworded" is reminder text for what R::HasNoAbilities can't read off it. Cast: a
/// creature loses its abilities for as long as it has a primeval counter.
pub fn muraganda_eldrazi() -> CardDefinition {
    let lost = seq(vec![
        put(tgt(R::Creature), CounterType::Primeval, 1),
        Effect::LoseAllAbilities { what: Selector::Target(0), duration: Duration::WhileHasCounter(CounterType::Primeval) },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Devoid],
        triggered_abilities: vec![on_cast(lost)],
        ..creature("Muraganda Eldrazi", cost(&[generic(4), w()]), vec![C::Eldrazi, C::Dinosaur], 6, 5)
    }
}

/// Phyrexian Seedling — {2}{G} 0/0 with a +1/+1 counter. Proliferatelink: proliferate once for each damage it deals.
pub fn phyrexian_seedling() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, n(1))),
        triggered_abilities: vec![on_self(
            EventKind::DealsDamage,
            Effect::Repeat { count: Value::TriggerEventAmount, body: Box::new(Effect::Proliferate) },
        )],
        ..creature("Phyrexian Seedling", cost(&[generic(2), g()]), vec![C::Phyrexian, C::Plant], 0, 0)
    }
}

/// A Good Thing — {4}{W}{B}. Your own spells and abilities can't aim at it. Upkeep: double your life; at 1,000 or more, you lose.
pub fn a_good_thing() -> CardDefinition {
    let too_much = when(Predicate::PlayerLifeAtLeast { who: PlayerRef::You, life: 1000 }, Effect::LoseGame { who: PlayerRef::You });
    CardDefinition {
        keywords: vec![
            Keyword::CantBeTargetedBySpellsMatching(arc(R::ControlledByYou)),
            Keyword::CantBeTargetedByAbilitiesFromMatching(arc(R::ControlledByYou)),
        ],
        triggered_abilities: vec![upkeep(seq(vec![Effect::DoubleLife { who: Selector::You }, too_much]))],
        ..card("A Good Thing", cost(&[generic(4), w(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Underdark Beholder — {4}{B}{B} 6/6 with ten eyestalk counters, which take its damage; out of them it is sacrificed. Attacks:
/// the first instant, sorcery or enchantment off the top with mana value under the counters, free.
pub fn underdark_beholder() -> CardDefinition {
    let eye = CounterType::Eyestalk;
    let gaze = R::HasCardType(CardType::Instant)
        .or(R::HasCardType(CardType::Sorcery))
        .or(R::Enchantment)
        .and(R::ManaValueLessThanCountersOnSource(eye));
    let ray = seq(vec![
        Effect::ExileTopUntilMatching { filter: gaze.clone() },
        Effect::CastAnyOrderWithoutPaying {
            what: Selector::ExiledThisResolution { filter: R::InExile },
            source_zone: crate::card::Zone::Exile,
            filter: Some(gaze),
            cap: Some(n(1)),
            total_mana_value: None,
            exile_after: false,
        },
        Effect::Move {
            what: Selector::ExiledThisResolution { filter: R::InExile },
            to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Shuffled },
        },
        Effect::ShuffleLibrary { who: PlayerRef::You },
    ]);
    CardDefinition {
        enters_with_counters: Some((eye, n(10))),
        static_abilities: vec![stat(
            "If this would be dealt damage, remove that many eyestalk counters from it instead. If you can't, sacrifice it.",
            StaticEffect::PreventDamageByRemovingCounters { kind: eye, single: false, even_without: true, deal_removed: false, or_sacrifice: true },
        )],
        triggered_abilities: vec![on_attack(ray)],
        ..creature("Underdark Beholder", cost(&[generic(4), b(), b()]), vec![C::Beholder], 6, 6)
    }
}

/// Old Way Phyrexian — {2}{B} 2/2 infect. Your creatures with toxic have infect instead.
pub fn old_way_phyrexian() -> CardDefinition {
    /// The most toxic printed on a card, and to spare.
    const TOXIC: u32 = 6;
    let toxic = || each(yours(R::Creature.and(R::HasToxic)));
    CardDefinition {
        keywords: vec![Keyword::Infect],
        static_abilities: (1..=TOXIC)
            .map(|k| StaticEffect::LoseKeyword { applies_to: toxic(), keyword: Keyword::Toxic(k) })
            .chain([StaticEffect::GrantKeyword { applies_to: toxic(), keyword: Keyword::Infect }])
            .map(|e| stat("Creatures you control with toxic lose toxic and gain infect.", e))
            .collect(),
        ..creature("Old Way Phyrexian", cost(&[generic(2), b()]), vec![C::Phyrexian, C::Cleric], 2, 2)
    }
}

/// Echoing Echo — {W} sorcery. A creature and its namesakes have echo {3} until the end of your next turn.
pub fn echoing_echo() -> CardDefinition {
    let all = Selector::Both(arc(tgt(R::Creature)), arc(Selector::SharingNameWith(arc(Selector::Target(0)))));
    let echo = Effect::GrantKeyword {
        what: all,
        keyword: Keyword::Echo(cost(&[generic(3)])),
        duration: Duration::UntilEndOfYourNextTurn,
    };
    sorcery("Echoing Echo", cost(&[w()]), echo)
}

/// Praetorhoof Behemoth — {4}{G}{G} 4/4 haste. Enters: your creatures get trample and +1/+1 for each Praetor in your hand,
/// library, graveyard and play (nobody shows fewer than all of them). Then shuffle.
pub fn praetorhoof_behemoth() -> CardDefinition {
    use crate::card::Zone;
    let praetors = || {
        let there = |zone| Value::CountOf(arc(Selector::CardsInZone { who: PlayerRef::You, zone, filter: kind(C::Praetor) }));
        Value::Sum(vec![how_many(yours(kind(C::Praetor))), there(Zone::Hand), there(Zone::Library), there(Zone::Graveyard)])
    };
    let team = || each(yours(R::Creature));
    let stampede = seq(vec![
        grant_eot(team(), Keyword::Trample),
        pump_by(team(), praetors(), praetors()),
        Effect::ShuffleLibrary { who: PlayerRef::You },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(stampede)],
        ..creature("Praetorhoof Behemoth", cost(&[generic(4), g(), g()]), vec![C::Phyrexian, C::Praetor, C::Beast], 4, 4)
    }
}

/// Groaaaaag, Hungry Monster — {4}{B}{G} 4/4. Suspend 4 for {B}{G}. Attacks: eat any number of your other creatures, for a card,
/// a life and a +1/+1 counter each.
pub fn groaaaaag_hungry_monster() -> CardDefinition {
    let bite = seq(vec![draw(1), gain(1), grow(Selector::This, 1)]);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Suspend(4, cost(&[b(), g()]))],
        triggered_abilities: vec![on_attack(Effect::SacrificeAnyNumber {
            who: PlayerRef::You,
            filter: R::Creature.and(R::OtherThanSource).and(R::ControlledByYou),
            per_each: Box::new(bite),
        })],
        ..creature("Groaaaaag, Hungry Monster", cost(&[generic(4), b(), g()]), vec![C::Ooze], 4, 4)
    }
}

/// The Multifaceted Phyrexian — {2}{B}{B} 2/4, protection from Elk. 1 life and another creature: an opponent's creature is a
/// 3/3 green Elk for good.
pub fn the_multifaceted_phyrexian() -> CardDefinition {
    let theirs = || tgt(theirs(R::Creature));
    let elk = seq(vec![
        Effect::BecomeCreature {
            what: theirs(),
            power: n(3),
            toughness: n(3),
            creature_types: vec![C::Elk],
            keywords: vec![],
            duration: Duration::Permanent,
        },
        Effect::BecomeCreatureType { what: theirs(), creature_types: vec![C::Elk], duration: Duration::Permanent },
        Effect::BecomeColor { what: theirs(), colors: vec![Color::Green], duration: Duration::Permanent, additive: false },
    ]);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::ProtectionFromCreatureType(C::Elk)],
        activated_abilities: vec![ActivatedAbility {
            life_cost: 1,
            sac_other_filter: Some((R::Creature, 1)),
            ..act(ManaCost::default(), elk)
        }],
        ..creature("The Multifaceted Phyrexian", cost(&[generic(2), b(), b()]), vec![C::Phyrexian, C::Ninja], 2, 4)
    }
}

/// Wrath of Sod — {2}{G}{W} sorcery. Every creature is a land with nothing but a tap for its own color while it has its counter.
pub fn wrath_of_sod() -> CardDefinition {
    let held = || Duration::WhileHasCounter(CounterType::Manabond);
    let sodden = || each(R::Creature.or(R::WithCounter(CounterType::Manabond)));
    let mana = tap_act(ManaCost::default(), add(ManaPayload::AnyColorOfSource));
    let steps = vec![
        put(each(R::Creature), CounterType::Manabond, 1),
        Effect::LoseAllAbilities { what: sodden(), duration: held() },
        Effect::GrantActivatedAbilityToMatching {
            filter: R::WithCounter(CounterType::Manabond),
            ability: Box::new(mana),
            duration: Duration::Permanent,
        },
        Effect::SetCardTypesFor { what: sodden(), card_types: vec![CardType::Land], duration: held() },
    ];
    sorcery("Wrath of Sod", cost(&[generic(2), g(), w()]), seq(steps))
}

/// Shen, Wish Granter — {1}{G}{U}{R} 6/6 defender, flying. The first time it enters, seven Dragonstorm Globes go into your
/// library. A Globe of yours enters: draw, and seven of them win the game.
pub fn shen_wish_granter() -> CardDefinition {
    const GLOBE: &str = "Dragonstorm Globe";
    let scatter = seq(vec![
        Effect::MarkTriggeredOnce,
        conjure_n(GLOBE, 7, ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Shuffled }),
    ]);
    let wish = when(control_n(named(GLOBE), 7), Effect::WinGame { who: PlayerRef::You });
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Defender, Keyword::Flying],
        triggered_abilities: vec![
            etb_if(not(Predicate::SourceTriggeredOnce), scatter),
            enters_yours(named(GLOBE), seq(vec![draw(1), wish])),
        ],
        ..creature("Shen, Wish Granter", cost(&[generic(1), g(), u(), r()]), vec![C::Dragon], 6, 6)
    }
}

/// Higher Level Zone Monster — {3}{U} 0/0. It may enter as a copy of a creature with one more +1/+1 counter.
pub fn higher_level_zone_monster() -> CardDefinition {
    CardDefinition {
        enters_as_copy: Some(EntersAsCopy {
            filter: R::Creature,
            extra_counters: vec![(R::Creature, CounterType::PlusOnePlusOne, 1)],
            ..Default::default()
        }),
        ..creature("Higher Level Zone Monster", cost(&[generic(3), u()]), vec![C::Shapeshifter], 0, 0)
    }
}

/// Bin Chicken — {3}{B}{B} 3/2. Your Foods are Junk too, and your Junk Foods. Enters: a Food, or amass Birds for each Food.
/// {3}{B}{B} and an artifact card out of your graveyard: it comes back.
pub fn bin_chicken() -> CardDefinition {
    use crabomination_base::tokens::{food_token, junk_token};
    let of = |s| R::HasArtifactSubtype(s).and(R::IsToken).and(R::ControlledByYou);
    let both_ways = |from: ArtifactSubtype, to: ArtifactSubtype, ability: ActivatedAbility| {
        [
            stat(
                "Your Food tokens are Junk too, and your Junk tokens Foods.",
                StaticEffect::AddCardTypeToMatching { applies_to: each(of(from)), card_type: CardType::Artifact, artifact_subtype: Some(to) },
            ),
            stat("And they have each other's ability.", StaticEffect::GrantActivatedAbility { applies_to: each(of(from)), ability, condition: None }),
        ]
    };
    let eats = |t: crate::card::TokenDefinition| t.activated_abilities.into_iter().next().expect("a token with an ability");
    let amass = Effect::Amass {
        who: PlayerRef::You,
        count: how_many(yours(R::HasArtifactSubtype(ArtifactSubtype::Food))),
        extra_type: Some(C::Bird),
    };
    let food = Effect::CreateToken { who: PlayerRef::You, count: n(1), definition: arc(food_token()) };
    CardDefinition {
        static_abilities: both_ways(ArtifactSubtype::Food, ArtifactSubtype::Junk, eats(junk_token()))
            .into_iter()
            .chain(both_ways(ArtifactSubtype::Junk, ArtifactSubtype::Food, eats(food_token())))
            .collect(),
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![food, amass]))],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_other_filter: Some((R::Artifact, 1)),
            ..act(cost(&[generic(3), b(), b()]), Effect::Move { what: Selector::This, to: onto_yours(false) })
        }],
        ..creature("Bin Chicken", cost(&[generic(3), b(), b()]), vec![C::Bird, C::Pest], 3, 2)
    }
}

/// Two target creature cards out of graveyards, as one creature of yours.
fn mash_up() -> Effect {
    let buried = |slot| Selector::TargetFiltered {
        slot,
        filter: if slot == 0 { R::Creature.from_any_graveyard() } else { R::Creature.from_any_graveyard().and(R::OtherThanTargetSlot(0)) },
    };
    Effect::MashTogether { a: buried(0), b: buried(1) }
}

/// Monster Mash-Up — {3}{B}{B} sorcery.
pub fn monster_mash_up() -> CardDefinition {
    sorcery("Monster Mash-Up", cost(&[generic(3), b(), b()]), mash_up())
}

/// Grusilda, Monster Masher — {3}{B}{R} 4/4. Your combined, enchanted and equipped creatures have menace. {3}{B}{R}, {T}: mash.
pub fn grusilda_monster_masher() -> CardDefinition {
    let dressed = R::Creature.and(R::IsCombined.or(R::IsEnchanted).or(R::IsEquipped));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![stat(
            "Combined, enchanted, and equipped creatures you control have menace.",
            StaticEffect::GrantKeyword { applies_to: each(yours(dressed)), keyword: Keyword::Menace },
        )],
        activated_abilities: vec![tap_act(cost(&[generic(3), b(), r()]), mash_up())],
        ..creature("Grusilda, Monster Masher", cost(&[generic(3), b(), r()]), vec![C::Zombie, C::Villain], 4, 4)
    }
}

/// Proud Parent — {1}{W} Background. Your commander creature spells have offspring {2}; those tokens aren't legendary.
pub fn proud_parent() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: crate::card::Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Background], ..Default::default() },
        static_abilities: vec![stat(
            "Commander creature spells you cast gain offspring {2}. Tokens created this way aren't legendary.",
            StaticEffect::CreatureSpellsGainOffspring { cost: cost(&[generic(2)]), commanders: true },
        )],
        ..card("Proud Parent", cost(&[generic(1), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Robby, Another Dwarf — {2}{W} 3/3. Your Dwarf creature, legendary creature and Equipment spells have squad {2}.
pub fn robby_another_dwarf() -> CardDefinition {
    let kin = R::Creature
        .and(kind(C::Dwarf).or(R::HasSupertype(Supertype::Legendary)))
        .or(R::HasArtifactSubtype(ArtifactSubtype::Equipment));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![stat(
            "Dwarf creature spells, legendary creature spells, and Equipment spells you cast have squad {2}.",
            StaticEffect::SpellsHaveSquad { filter: kin, cost: cost(&[generic(2)]) },
        )],
        ..creature("Robby, Another Dwarf", cost(&[generic(2), w()]), vec![C::Dwarf, C::Warrior], 3, 3)
    }
}

/// The Karst, Enchanted — {2}{U}{G} 4/4. {3}{U}, {T}, another creature: up to four cards with nothing in common, two of an
/// opponent's choice into your graveyard and the rest into your hand.
pub fn the_karst_enchanted() -> CardDefinition {
    let found = Effect::SearchSplitOpponentChooses {
        opponent: tgt(R::OpponentPlayer),
        count: 4,
        opponent_picks: 2,
        chosen_to: ZoneDest::Graveyard,
        rest_to: ZoneDest::Hand(PlayerRef::You),
        filter: None,
        exact: false,
        any_names: true,
        unlike: true,
    };
    also(
        CardType::Enchantment,
        CardDefinition {
            supertypes: vec![Supertype::Legendary],
            activated_abilities: vec![ActivatedAbility {
                sac_other_filter: Some((R::Creature, 1)),
                ..tap_act(cost(&[generic(3), u()]), found)
            }],
            ..creature("The Karst, Enchanted", cost(&[generic(2), u(), g()]), vec![C::Elemental], 4, 4)
        },
    )
}
