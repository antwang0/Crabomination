//! Commander-legal cards every earlier "last missing" list had passed over:
//! mana that may only come from somewhere, an X the card names, two chosen
//! land types, blockers that must pay for a strong attacker.
//! Tests in `tests/recent_b/cmdr_dec23_h.rs`.

use super::cmdr_kit::{act, arc, card, creature, not, on_self, only_if, pump, stat};
use crate::card::{
    ActivatedAbility, AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CreatureType, CumulativeUpkeepCost, EventKind,
    Keyword, ManaFrom, SelectionRequirement as R, StateTriggeredAbility, Subtypes,
};
use crate::effect::shortcut::target_any;
use crate::effect::{Effect, Predicate, Selector, StaticEffect, Value};
use crate::mana::{Color, b, cost, g, generic, r, u, w, x};

/// Sunglasses of Urza — {3}. You may spend white mana as though it were red mana.
pub fn sunglasses_of_urza() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "You may spend white mana as though it were red mana.",
            StaticEffect::YouMaySpendColorAsColor { from: Color::White, to: Color::Red },
        )],
        ..card("Sunglasses of Urza", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Hipparion — {1}{W} 1/3. This creature can't block creatures with power 3 or greater unless you pay {1}.
pub fn hipparion() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature can't block creatures with power 3 or greater unless you pay {1}.",
            StaticEffect::BlockTaxAgainstPower { power: 3, amount: 1 },
        )],
        ..creature("Hipparion", cost(&[generic(1), w()]), vec![CreatureType::Horse], 1, 3)
    }
}

/// Soul Burn — {X}{2}{B}. Spend only black and/or red mana on X. / Soul Burn deals X damage to any target. You gain
/// life equal to the damage dealt, but not more than the amount of {B} spent on X, the player's life total before the
/// damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness.
pub fn soul_burn() -> CardDefinition {
    let dealt = || arc(Value::DamageDealtThisResolution);
    let target = || arc(Selector::Target(0));
    let is = |filter| Box::new(Predicate::EntityMatches { what: Selector::Target(0), filter });
    let min = |a, c| Value::Min(arc(a), arc(c));
    // The caster says which {B} went where: all but the printed one may have been X's.
    let black = Value::NonNeg(arc(Value::Diff(arc(Value::SourceCastManaOfColor(Color::Black)), arc(Value::ONE))));
    let life_before = Value::Sum(vec![
        Value::LifeOf(crate::effect::PlayerRef::Target(0)),
        Value::DamageDealtThisResolution,
    ]);
    CardDefinition {
        x_mana_color: Some(Color::Black),
        x_mana_also: Some(Color::Red),
        ..card(
            "Soul Burn",
            cost(&[x(), generic(2), b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                Effect::DealDamage { to: target_any(), amount: Value::XFromCost },
                Effect::GainLife {
                    who: Selector::You,
                    amount: min(
                        min(black, Value::XFromCost),
                        // Read after the damage, as Drain Life does.
                        Value::IfPred {
                            pred: is(R::Creature),
                            then: arc(min(Value::DamageDealtThisResolution, Value::ToughnessOf(target()))),
                            else_: arc(Value::IfPred {
                                pred: is(R::Planeswalker),
                                then: arc(Value::Diff(dealt(), arc(Value::ExcessDamageDealtThisResolution))),
                                else_: arc(min(Value::DamageDealtThisResolution, Value::NonNeg(arc(life_before)))),
                            }),
                        },
                    ),
                },
            ]),
        )
    }
}

/// Spoils of War — {X}{B}. X is the number of artifact and/or creature cards in an opponent's graveyard as you cast
/// this spell. / Distribute X +1/+1 counters among any number of target creatures. (The fullest graveyard.)
pub fn spoils_of_war() -> CardDefinition {
    CardDefinition {
        x_exact: Some(Value::MostCardsInAnOpponentsGraveyard { filter: R::Artifact.or(R::Creature) }),
        ..card(
            "Spoils of War",
            cost(&[x(), b()]),
            CardType::Sorcery,
            Effect::DistributeCounters {
                counter: crate::card::CounterType::PlusOnePlusOne,
                total: Value::XFromCost,
                filter: R::Creature,
                max_targets: 20,
            },
        )
    }
}

/// Illusionary Terrain — {U}{U}. Cumulative upkeep {2} / As this enchantment enters, choose two basic land types. /
/// Basic lands of the first chosen type are the second chosen type.
pub fn illusionary_terrain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CumulativeUpkeep(CumulativeUpkeepCost::Mana(cost(&[generic(2)])))],
        as_enters_effect: Some(Effect::Seq(vec![
            Effect::ChooseBasicLandTypeForSource,
            Effect::ChooseSecondBasicLandTypeForSource,
        ])),
        static_abilities: vec![stat(
            "Basic lands of the first chosen type are the second chosen type.",
            StaticEffect::ChosenBasicsAreSecondType,
        )],
        ..card("Illusionary Terrain", cost(&[u(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Illuminated Folio — {5}. {1}, {T}, Reveal two cards from your hand that share a color: Draw a card.
pub fn illuminated_folio() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Book], ..Default::default() },
        activated_abilities: vec![only_if(
            Predicate::TwoCardsInHandShareAColor,
            ActivatedAbility {
                tap_cost: true,
                ..act(cost(&[generic(1)]), Effect::Draw { who: Selector::You, amount: Value::ONE })
            },
        )],
        ..card("Illuminated Folio", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}

/// Raiding Party — {2}{R}. This enchantment can't be the target of white spells or abilities from white sources. /
/// Sacrifice an Orc: Each player may tap any number of untapped white creatures they control. For each creature tapped
/// this way, that player chooses up to two Plains. Then destroy all Plains that weren't chosen this way by any player.
pub fn raiding_party() -> CardDefinition {
    let white = || arc(R::HasColor(Color::White));
    CardDefinition {
        keywords: vec![
            Keyword::CantBeTargetedBySpellsMatching(white()),
            Keyword::CantBeTargetedByAbilitiesFromMatching(white()),
        ],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::HasCreatureType(CreatureType::Orc), 1)),
            ..act(cost(&[]), Effect::RaidingParty)
        }],
        ..card("Raiding Party", cost(&[generic(2), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Vodalian War Machine — {1}{U}{U} 0/4. Defender / Tap an untapped Merfolk you control: This creature can attack this
/// turn as though it didn't have defender. / Tap an untapped Merfolk you control: This creature gets +2/+1 until end of
/// turn. / When this creature dies, destroy all Merfolk tapped this turn to pay for its abilities.
pub fn vodalian_war_machine() -> CardDefinition {
    let crewed = |effect| ActivatedAbility {
        tap_other_filter: Some(R::HasCreatureType(CreatureType::Merfolk)),
        remembers_tapped: true,
        ..act(cost(&[]), effect)
    };
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![
            crewed(Effect::AttackDespiteDefenderThisTurn { what: Selector::This }),
            crewed(pump(Selector::This, 2, 1)),
        ],
        triggered_abilities: vec![on_self(
            EventKind::CreatureDied,
            Effect::Destroy {
                what: Selector::MatchingAmong {
                    inner: arc(Selector::TappedToPayForSourceThisTurn),
                    filter: R::HasCreatureType(CreatureType::Merfolk),
                },
            },
        )],
        ..creature("Vodalian War Machine", cost(&[generic(1), u(), u()]), vec![CreatureType::Wall], 0, 4)
    }
}

/// Call to Arms — {1}{W}. As this enchantment enters, choose a color and an opponent. / White creatures get +1/+1 as
/// long as the chosen color is the most common color among nontoken permanents the chosen player controls but isn't
/// tied for most common. / When the chosen color isn't the most common color among nontoken permanents the chosen
/// player controls or is tied for most common, sacrifice this enchantment.
pub fn call_to_arms() -> CardDefinition {
    let leads = Predicate::ChosenColorLeadsForChosenPlayer;
    CardDefinition {
        as_enters_effect: Some(Effect::Seq(vec![
            Effect::ChoosePlayerForSource { opponent: true },
            Effect::ChooseColorForSelf,
        ])),
        static_abilities: vec![stat(
            "White creatures get +1/+1 as long as the chosen color is the most common color among nontoken permanents \
             the chosen player controls but isn't tied for most common.",
            StaticEffect::WhileCondition {
                condition: leads.clone(),
                inner: Box::new(StaticEffect::PumpPT {
                    applies_to: Selector::EachPermanent(R::Creature.and(R::HasColor(Color::White))),
                    power: 1,
                    toughness: 1,
                }),
            },
        )],
        state_trigger: Some(StateTriggeredAbility { condition: not(leads), effect: Effect::SacrificeSource }),
        ..card("Call to Arms", cost(&[generic(1), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Imperiosaur — {2}{G}{G} 5/5. Spend only mana produced by basic lands to cast this spell.
pub fn imperiosaur() -> CardDefinition {
    CardDefinition {
        only_mana_from: Some(ManaFrom::BasicLands),
        ..creature("Imperiosaur", cost(&[generic(2), g(), g()]), vec![CreatureType::Dinosaur], 5, 5)
    }
}

/// Security Rhox — {2}{R}{G} 5/4. You may pay {R}{G} rather than pay this spell's mana cost. Spend only mana produced
/// by Treasures to cast it this way.
pub fn security_rhox() -> CardDefinition {
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[r(), g()]),
            only_mana_from: Some(ManaFrom::Treasures),
            ..Default::default()
        }),
        ..creature(
            "Security Rhox",
            cost(&[generic(2), r(), g()]),
            vec![CreatureType::Rhino, CreatureType::Warrior],
            5,
            4,
        )
    }
}
