//! CR 508.4 — a creature put onto the battlefield attacking was never
//! declared as an attacker, so "whenever ~ attacks" abilities don't trigger
//! for it. General Kreat's "whenever a Goblin you control attacks, create a
//! Goblin that's tapped and attacking" used to fire again for each token it
//! made: 922 Goblins on one seat by turn 57 of a 15-seat pod game.
//!
//! CR 102.2 — "an opponent controls four or more nonbasic lands" asks each
//! opponent on their own (`Predicate::AnOpponentControlsAtLeast`).
//!
//! CR 506.3 — "creatures attacking you" are those whose defender is you, not
//! every attacker at the table (`SelectionRequirement::IsAttackingYou`).
//!
//! CR 701.14 — "each of those tokens fights a different one of those
//! creatures" (`Effect::CreateTokensToFightEach`, Ezuri's Predation).
//!
//! CR 903.3 — "the greatest mana value among your commanders" reads every
//! commander in every zone (`Value::GreatestCommanderManaValue`).
//!
//! CR 603.2c — "whenever one or more creatures deal combat damage to you" is
//! one event per damage step, and its filter applies: the combat hook for
//! `ControllerDealtCombatDamage` fired once per dealer with both dropped.
//!
//! CR 800.4 — a value that reads ONE player can't be handed "each opponent":
//! `resolve_player` answers the first seat and drops the rest (a 21-seat
//! debug pod aborted on Phyrexian Swarmlord's `PoisonCountersOf(EachOpponent)`).
//! The same holds for a predicate's `who`; "if an opponent …" is
//! `Predicate::ForAnyPlayer`.
//!
//! CR 608.2 — a per-player loop whose body asks a prompting seat parks the
//! rest of that body; it must resume bound to the same player. Six loops
//! resumed it under the stack item's context (`ForEachOpponent` lost its
//! `Triggerer`, five others their seat as controller).
//!
//! CR 205.4e — a legendary instant or sorcery needs a legendary creature or
//! planeswalker under its caster's control (`legendary_spell_castable`).
//!
//! CR 608.3 — a resolving permanent spell enters the battlefield, so it
//! counts toward Celebration's "two or more nonland permanents entered under
//! your control this turn" and the artifact entry tally; only tokens and
//! effect moves were counted.
//!
//! CR 712.2 — a transforming double-faced card's back face has no mana cost
//! and is never cast; only a modal DFC's back face is. `CastSpellBack` took
//! Insectile Aberration from hand for nothing.

use crabomination::card::SelectionRequirement;
use crabomination::catalog;
use crabomination::effect::Predicate;
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, TurnStep};
use crabomination::game::*;

#[test]
fn cr_508_4_a_token_entering_attacking_does_not_trigger_attacks() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    let kreat = g.add_card_to_battlefield(0, catalog::general_kreat_the_boltbringer());
    g.clear_sickness(kreat);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: kreat,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    drain_stack(&mut g);
    let goblins: Vec<_> =
        g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Goblin").map(|c| c.id).collect();
    assert_eq!(goblins.len(), 1, "one declared Goblin, one token");
    let tok = goblins[0];
    assert!(g.battlefield_find(tok).unwrap().tapped);
    assert!(g.attacking().iter().any(|a| a.attacker == tok), "still an attacking creature");
}

#[test]
fn cr_102_2_an_opponent_controls_at_least_counts_per_opponent() {
    let mut g = multi_player_game(4);
    let pred = Predicate::AnOpponentControlsAtLeast { filter: SelectionRequirement::IsNonbasicLand, n: 4 };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    // Three opponents with two nonbasics each: six across the table, four
    // under no one.
    for seat in 1..4 {
        for _ in 0..2 {
            g.add_card_to_battlefield(seat, catalog::tundra());
        }
    }
    // Basics and your own nonbasics don't count.
    for _ in 0..4 {
        g.add_card_to_battlefield(1, catalog::plains());
        g.add_card_to_battlefield(0, catalog::tundra());
    }
    assert!(!g.evaluate_predicate(&pred, &ctx), "summed across the table, not per opponent");
    for _ in 0..2 {
        g.add_card_to_battlefield(2, catalog::tundra());
    }
    assert!(g.evaluate_predicate(&pred, &ctx), "one opponent has four");
}

#[test]
fn cr_506_3_attacking_you_is_not_attacking_someone_else() {
    use crabomination::card::Value;
    use crabomination::effect::Selector;
    let mut g = multi_player_game(3);
    g.active_player_idx = 1;
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.set_attacking(vec![
        Attack { attacker: a, target: AttackTarget::Player(0) },
        Attack { attacker: b, target: AttackTarget::Player(2) },
    ]);
    let count = Value::CountMatching {
        sel: std::sync::Arc::new(Selector::EachPermanent(SelectionRequirement::IsAttackingYou)),
        filter: SelectionRequirement::Creature,
    };
    for seat in [0, 2] {
        let ctx = EffectContext::for_spell(seat, None, 0, 0);
        let one = Predicate::ValueEquals(count.clone(), Value::Const(1));
        assert!(g.evaluate_predicate(&one, &ctx), "seat {seat} is attacked by one");
    }
    let ctx = EffectContext::for_spell(1, None, 0, 0);
    let none = Predicate::ValueEquals(count, Value::Const(0));
    assert!(g.evaluate_predicate(&none, &ctx), "the attacker is attacked by none");
}

#[test]
fn cr_701_14_each_token_fights_a_different_creature() {
    use crabomination::card::{CardType, TokenDefinition};
    use crabomination::effect::Effect;
    use std::sync::Arc;
    let mut g = multi_player_game(3);
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(2, catalog::hill_giant());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let beast = Arc::new(TokenDefinition {
        name: "Phyrexian Beast".into(),
        power: 4,
        toughness: 4,
        card_types: vec![CardType::Creature],
        ..Default::default()
    });
    let effect = Effect::CreateTokensToFightEach {
        filter: SelectionRequirement::Creature.and(SelectionRequirement::ControlledByOpponent),
        definition: beast,
    };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let evs = g.resolve_effect(&effect, &ctx).expect("resolve");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none(), "4 damage kills the Bears");
    assert!(g.battlefield_find(giant).is_none(), "and the 3/3 Giant");
    assert!(g.battlefield_find(mine).is_some(), "your own creatures aren't prey");
    let beasts: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Phyrexian Beast").collect();
    assert_eq!(beasts.len(), 2, "one per opposing creature");
    let damage: Vec<u32> = beasts.iter().map(|c| c.damage).collect();
    assert!(damage.contains(&2) && damage.contains(&3), "each fought a different one: {damage:?}");
}

#[test]
fn cr_903_3_greatest_commander_mana_value_reads_every_zone() {
    use crabomination::card::Value;
    use crabomination::effect::PlayerRef;
    let mut g = two_player_game();
    let v = Value::GreatestCommanderManaValue(PlayerRef::You);
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let is = |g: &GameState, n| g.evaluate_predicate(&Predicate::ValueEquals(v.clone(), Value::Const(n)), &ctx);
    assert!(is(&g, 0), "no commander");
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
    g.players[0].commanders.extend([bears, angel]);
    assert!(is(&g, 5), "the Angel in the graveyard still counts");
}

#[test]
fn cr_603_2c_damage_to_you_triggers_once_per_swing() {
    use crabomination::card::{
        CardDefinition, CardType, EventKind, EventScope, EventSpec, SelectionRequirement, TriggeredAbility, Value,
    };
    use crabomination::effect::{Effect, Selector};
    // "Whenever one or more creatures an opponent controls deal combat damage
    // to you, you gain 1 life."
    let ward = CardDefinition {
        name: "Batch Ward (test)",
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::ControllerDealtCombatDamage, EventScope::SelfSource)
                .with_filter(Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: SelectionRequirement::ControlledByOpponent,
                })
                .once_per_batch(),
            effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
        }],
        ..Default::default()
    };
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, ward);
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(a);
    g.clear_sickness(b);
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(0) },
        Attack { attacker: b, target: AttackTarget::Player(0) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    while g.step != TurnStep::EndCombat {
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].life, 20 - 4 + 1, "both connected; one trigger for the swing");
}

/// The `Value` variants whose evaluator reads a single player
/// (`resolve_player`). Given a multi-player ref they silently read one seat.
const SINGLE_PLAYER_VALUES: &[&str] = &[
    "ArtifactsEnteredThisTurn",
    "CardTypesInGraveyard",
    "CardsDrawnThisStep",
    "CardsDrawnThisTurn",
    "CreatureCountControlledBy",
    "CreaturesDiedThisTurn",
    "DistinctManaValuesInGraveyard",
    "DistinctPowersAmongCreaturesControlled",
    "DistinctTwoColorPairsControlled",
    "DomainCount",
    "GreatestManaValueAmongPermanents",
    "GreatestManaValueInGraveyard",
    "GreatestToxicAmongControlled",
    "HalfLibrarySizeRoundedUp",
    "HalfLifeRoundedUp",
    "LandsPlayedThisTurn",
    "LibrarySizeOf",
    "LifeOf",
    "MountsVehiclesEnteredThisTurn",
    "MulticoloredSpellsCastThisTurn",
    "NonbasicLandCountControlledBy",
    "PermanentCountControlledBy",
    // `PermanentsSacrificedThisTurn` sums a many-player ref (The Balrog,
    // Durin's Bane: "each permanent sacrificed this turn"), so it is not here.
    "PlayerSpeed",
    "PoisonCountersOf",
    "SnowPermanentCountControlledBy",
    "UnlockedDoorsControlled",
];
/// The `Predicate` variants whose `who` field is read as a single player.
const SINGLE_PLAYER_PREDICATES: &[&str] = &[
    "ActivatedLoyaltyThisTurn",
    "AnotherCreatureEnteredThisTurn",
    "ArtifactEnteredThisTurn",
    "AttackedDefenderWithCountAtLeast",
    "AttackedWithCountAtLeast",
    "AttackedWithCreatureMatching",
    "AttackedWithTotalPowerAtLeast",
    "CelebrationActive",
    "CommittedCrimeThisTurn",
    "ControlsEachGreatestPowerCreature",
    "ControlsGreatestPowerCreature",
    "ControlsOutlaw",
    "CorruptedActive",
    "CovenActive",
    "CreatureEnteredThisTurn",
    "CreaturesCastThisTurnAtLeast",
    "CreaturesDiedThisTurnAtLeast",
    "DeliriumActive",
    "DescendActive",
    "DescendedThisTurn",
    "DistinctCounterKindsAmongCreaturesAtLeast",
    "DistinctUnlockedDoorNamesAtLeast",
    "FaceDownActivityThisTurn",
    "FerociousActive",
    "FirstLifeGainThisTurn",
    "FormidableActive",
    "HellbentActive",
    "InstantsOrSorceriesCastThisTurnAtLeast",
    "LifeGainedThisTurnAtLeast",
    "MetalcraftActive",
    "NoSpellCastFromHandThisTurn",
    "NoncreatureSpellsCastThisTurnAtLeast",
    "OilActivityThisTurn",
    "OwnsSourceNamedCardInEveryZone",
    "PermanentsSacrificedThisTurnAtLeast",
    "PlaneswalkerEnteredThisTurn",
    "PlayerIsOpponent",
    "RevoltActive",
    "SacrificedArtifactThisTurn",
    "SpellsCastThisTurnAtLeast",
    "SpellsCastThisTurnEquals",
    "ThresholdActive",
    "UnlockedDoorsControlledAtLeast",
    "VoidActive",
];
const MULTI_PLAYER_REFS: &[&str] =
    &["EachOpponent", "EachPlayer", "EachTeammate", "EachOpponentExceptTriggerer", "EachPlayerWithoutMaxSpeed"];

fn single_player_value_misuse(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, inner) in map {
                if SINGLE_PLAYER_VALUES.contains(&k.as_str())
                    && let serde_json::Value::String(r) = inner
                    && MULTI_PLAYER_REFS.contains(&r.as_str())
                {
                    out.push(format!("{k}({r})"));
                }
                if SINGLE_PLAYER_PREDICATES.contains(&k.as_str())
                    && let Some(serde_json::Value::String(r)) = inner.get("who")
                    && MULTI_PLAYER_REFS.contains(&r.as_str())
                {
                    out.push(format!("{k} {{ who: {r} }}"));
                }
                single_player_value_misuse(inner, out);
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|i| single_player_value_misuse(i, out)),
        _ => {}
    }
}

#[test]
fn cr_800_4_no_single_player_value_or_predicate_reads_each_opponent() {
    let mut bad = Vec::new();
    for factory in catalog::all_known_factories() {
        let def = factory();
        let json = serde_json::to_value(&def).expect("definition serializes");
        let mut hits = Vec::new();
        single_player_value_misuse(&json, &mut hits);
        for h in hits {
            bad.push(format!("{}: {h}", def.name));
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "single-player values given a multi-player ref ({}): {bad:#?}", bad.len());
}

/// CR 800.4 — "each opponent loses 1 life for each creature *they* control"
/// is per opponent: Netherborn Phalanx used to charge everyone the first
/// opponent's creature count.
#[test]
fn cr_800_4_netherborn_phalanx_charges_each_opponent_their_own_count() {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for _ in 0..2 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    let (l1, l2) = (g.players[1].life, g.players[2].life);
    let id = g.add_card_to_battlefield_entering(0, catalog::netherborn_phalanx());
    g.fire_self_etb_triggers(id, 0);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, l1 - 2);
    assert_eq!(g.players[2].life, l2, "no creatures, no loss");
}

/// CR 800.4 — "if an opponent cast three or more spells this turn" asks every
/// opponent: Mindbreak Trap's alternative cost used to read only the first.
#[test]
fn cr_800_4_for_any_player_asks_every_opponent() {
    use crabomination::card::Value;
    use crabomination::effect::PlayerRef;
    let mut g = multi_player_game(3);
    let pred = Predicate::ForAnyPlayer {
        who: PlayerRef::EachOpponent,
        pred: Box::new(Predicate::SpellsCastThisTurnAtLeast { who: PlayerRef::Triggerer, at_least: Value::Const(3) }),
    };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    assert!(!g.evaluate_predicate(&pred, &ctx));
    g.players[2].spells_cast_this_turn = 3;
    g.players[2].spells_cast_this_game_turn = 3;
    assert!(g.evaluate_predicate(&pred, &ctx), "the second opponent counts");
}

/// A per-opponent resolution-time pick (the shape Geth's Summons had before
/// it took targets) parks and resumes bound to its own opponent.
#[test]
fn cr_608_2_a_parked_per_opponent_body_resumes_bound_to_its_opponent() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R, Value, Zone};
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
    let one_from = |who: PlayerRef| Effect::MoveChosen {
        from: Selector::CardsInZone { who, zone: Zone::Graveyard, filter: R::Creature },
        filter: None,
        count: Value::ONE,
        up_to: true,
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    let summons = CardDefinition {
        name: "Parked Summons",
        card_types: vec![CardType::Sorcery],
        effect: Effect::Seq(vec![
            one_from(PlayerRef::You),
            Effect::ForEachOpponent {
                body: Box::new(Effect::If {
                    cond: Predicate::ValueAtLeast(Value::PoisonCountersOf(PlayerRef::Triggerer), Value::Const(3)),
                    then: Box::new(one_from(PlayerRef::Triggerer)),
                    else_: Box::new(Effect::Noop),
                }),
            },
        ]),
        ..Default::default()
    };
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[1].poison_counters = 3;
    let mine = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_graveyard(1, catalog::serra_angel());
    let spell = g.add_card_to_hand(0, summons);
    g.players[0].wants_ui = true;
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    let mut asked = 0;
    for _ in 0..12 {
        let Some(p) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
            continue;
        };
        let answer = match &p.decision {
            Decision::ChooseCards { candidates, .. } => {
                asked += 1;
                DecisionAnswer::Cards(candidates.iter().take(1).map(|(id, _)| *id).collect())
            }
            other => panic!("unexpected ask {other:?}"),
        };
        g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
    }
    g.players[0].wants_ui = false;
    assert_eq!(asked, 2, "one pick from each graveyard");
    assert_eq!(g.battlefield_find(mine).map(|c| c.controller), Some(0));
    assert_eq!(g.battlefield_find(theirs).map(|c| c.controller), Some(0), "the corrupted opponent's Angel");
}

/// CR 603.7c — a delayed trigger's X is the X its creating effect had
/// ("reveal until you reveal that many creature cards"), not the zero a
/// fire-time context carries. `Effect::RevealUntilMatchingToBattlefield`
/// puts every hit onto the battlefield and shuffles the misses back.
#[test]
fn cr_603_7c_a_delayed_trigger_keeps_its_x() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = two_player_game();
    let yours = || Selector::EachPermanent(R::Creature.and(R::ControlledByYou));
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Delayed Destiny",
        card_types: vec![CardType::Sorcery],
        effect: Effect::WithX {
            x: Value::CountOf(std::sync::Arc::new(yours())),
            body: Box::new(Effect::Seq(vec![
                Effect::Exile { what: yours() },
                Effect::AtNextEndStep {
                    body: Box::new(Effect::RevealUntilMatchingToBattlefield {
                        filter: R::Creature,
                        count: Value::XFromCost,
                        rest_bottom: false,
                        any_number: false,
                    }),
                },
            ])),
        },
        ..Default::default()
    });
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for def in [catalog::forest(), catalog::grizzly_bears(), catalog::forest(), catalog::grizzly_bears(), catalog::grizzly_bears()] {
        g.add_card_to_library(0, def);
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 0, "both exiled");
    while g.step != TurnStep::End {
        let _ = g.advance_step(Vec::new());
        drain_stack(&mut g);
    }
    drain_stack(&mut g);
    let bears = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Grizzly Bears").count();
    assert_eq!(bears, 2, "two exiled, so two creature cards come back — not zero, not three");
    assert_eq!(g.players[0].library.len(), 3, "the two Forests and the third Bears are shuffled back");
}

/// Answer every `ChooseCards` ask by taking the first candidate; returns how
/// many were asked.
fn answer_first_cards(g: &mut GameState) -> usize {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut asked = 0;
    for _ in 0..12 {
        let Some(p) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
            continue;
        };
        let answer = match &p.decision {
            Decision::ChooseCards { candidates, .. } => {
                asked += 1;
                DecisionAnswer::Cards(candidates.iter().take(1).map(|(id, _)| *id).collect())
            }
            other => panic!("unexpected ask {other:?}"),
        };
        g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
    }
    asked
}

/// CR 608.2 — a body parked for a prompt resumes with the X its `WithX` bound
/// (Kodama of the East Tree resumed at X = 0 in a pod, matched nothing and
/// leaked its answer).
#[test]
fn cr_608_2_a_parked_with_x_body_keeps_its_x() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::effect::{Effect, PlayerRef, Value};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Measured Arrival",
        card_types: vec![CardType::Sorcery],
        effect: Effect::WithX {
            x: Value::Const(3),
            body: Box::new(Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::PermanentCard.and(R::ManaValueAtMostXFromCost),
                count: Value::Const(1),
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            }),
        },
        ..Default::default()
    });
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::serra_angel());
    g.players[0].wants_ui = true;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    let asked = answer_first_cards(&mut g);
    g.players[0].wants_ui = false;
    assert_eq!(asked, 1);
    assert!(g.battlefield_find(bear).is_some(), "the Bears (MV 2 <= 3) came down on resume");
}

/// CR 608.2 — `Effect::AsPlayer` asks the chosen player, and their parked
/// pick resumes as them: the card goes to *their* hand from *their* graveyard.
#[test]
fn cr_608_2_a_parked_as_player_body_resumes_as_that_player() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::effect::{Effect, PlayerRef, Value};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Gift of Memory",
        card_types: vec![CardType::Sorcery],
        effect: Effect::AsPlayer {
            who: PlayerRef::Seat(1),
            body: Box::new(Effect::ReturnGraveyardCardsToHand { filter: R::Any, max: Value::Const(1) }),
        },
        ..Default::default()
    });
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_graveyard(1, catalog::serra_angel());
    g.players[1].wants_ui = true;
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast");
    let asked = answer_first_cards(&mut g);
    g.players[1].wants_ui = false;
    assert_eq!(asked, 1);
    assert!(g.players[1].hand.iter().any(|c| c.id == theirs));
}

/// CR 702.74a — an evoked creature's controller *sacrifices* it: its
/// leave-the-battlefield trigger fires (it used to be moved to the
/// graveyard, outside the sacrifice funnel, and the trigger was lost).
#[test]
fn cr_702_74a_an_evoked_creature_is_sacrificed() {
    use crabomination::card::{CardDefinition, CardType, EventKind, EventScope, EventSpec, TriggeredAbility};
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let evoker = g.add_card_to_hand(0, CardDefinition {
        name: "Parting Gift",
        cost: crabomination::mana::cost(&[crabomination::mana::generic(5)]),
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        alternative_cost: Some(crabomination::effect::shortcut::evoke(crabomination::mana::cost(&[crabomination::mana::generic(1)]))),
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
            effect: Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
        }],
        ..Default::default()
    });
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: evoker, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("evoke");
    drain_stack(&mut g);
    assert!(g.battlefield_find(evoker).is_none());
    assert_eq!(g.players[0].life, 23, "the leave trigger fired");
}

/// CR 205.4e — a legendary sorcery may be cast only while its caster controls
/// a legendary creature or planeswalker (Jaya's Immolating Inferno); a
/// nonlegendary creature does not count.
#[test]
fn cr_205_4e_a_legendary_sorcery_needs_a_legendary_creature_or_planeswalker() {
    use crabomination::card::{CardDefinition, CardType, Supertype};
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::island());
    }
    let spell = || CardDefinition {
        name: "Legendary Insight",
        cost: crabomination::mana::cost(&[crabomination::mana::generic(1)]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Sorcery],
        effect: Effect::Draw { who: Selector::You, amount: Value::Const(1) },
        ..Default::default()
    };
    let cast = |g: &mut GameState, id| {
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
    };
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let first = g.add_card_to_hand(0, spell());
    assert!(cast(&mut g, first).is_err(), "a nonlegendary creature is not enough");
    g.players[0].mana_pool = Default::default();
    g.add_card_to_battlefield(0, catalog::isamaru_hound_of_konda());
    cast(&mut g, first).expect("a legendary creature lets it be cast");
    drain_stack(&mut g);
}

/// CR 608.2 — once every seat has answered a table choice, its replay log is
/// spent. Dredge the Mire and Explosion of Riches left their answers behind,
/// which a strict debug pod caught (seed 9291). Nextest runs each test in its
/// own process, so the strict leak check (read once) is switched on here.
#[test]
fn cr_608_2_table_choices_spend_their_answer_log() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    // SAFETY: set before any thread reads the environment.
    unsafe { std::env::set_var("CRAB_ANSWER_LOG", "strict") };
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    for seat in 0..3 {
        g.add_card_to_library(seat, catalog::plains());
        g.add_card_to_graveyard(seat, catalog::grizzly_bears());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    for spell in [catalog::explosion_of_riches(), catalog::dredge_the_mire()] {
        let id = g.add_card_to_hand(0, spell);
        for c in [crabomination::mana::Color::Blue, crabomination::mana::Color::Black, crabomination::mana::Color::Red] {
            g.players[0].mana_pool.add(c, 10);
        }
        g.players[0].mana_pool.add_colorless(10);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("cast");
        drain_stack(&mut g);
    }
}

/// CR 901.9 / 701.31 — the planar die rolled as an effect (Fractured
/// Powerstone) planeswalks on its Planeswalker face, and `Effect::Planeswalk`
/// turns the next plane up without a roll.
#[test]
fn cr_901_9_an_effect_rolls_the_planar_die_and_planeswalks() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, PlayerRef};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.seat_planar_deck(0, vec![catalog::naar_isle(), catalog::the_hippodrome()]);
    g.set_starting_plane(0);
    let plane = |g: &GameState| g.face_up_planes().first().and_then(|&id| g.find_card_anywhere(id)).map(|c| c.definition.name);
    assert_eq!(plane(&g), Some("Naar Isle"));
    let spell = |effect| CardDefinition { name: "Planar Test", card_types: vec![CardType::Sorcery], effect, ..Default::default() };
    let roll = g.add_card_to_hand(0, spell(Effect::RollPlanarDie { who: PlayerRef::You }));
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::DieRoll(1)]));
    g.perform_action(GameAction::CastSpell { card_id: roll, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(plane(&g), Some("The Hippodrome"), "the Planeswalker face planeswalked");
    let walk = g.add_card_to_hand(0, spell(Effect::Planeswalk { who: PlayerRef::You }));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: walk, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(plane(&g), Some("Naar Isle"));
}

/// CR 601.2c / 700.2 — a multi-mode cast validates each target against the
/// mode that owns it: choosing modes 1 and 2 of a "choose two" spell puts
/// mode 1's player target in slot 0, not under mode 0's spell filter.
#[test]
fn cr_700_2_each_chosen_mode_validates_its_own_target() {
    use crabomination::card::{CardDefinition, CardType, CounterType};
    use crabomination::effect::{Effect, Value};
    use crabomination::game::types::Target;
    use crabomination::effect::shortcut::target_filtered;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Two-Mode Test",
        card_types: vec![CardType::Instant],
        effect: Effect::ChooseModesCast {
            modes: vec![
                Effect::CounterSpell { what: target_filtered(SelectionRequirement::IsSpellOnStack) },
                Effect::GainLife { who: target_filtered(SelectionRequirement::Player), amount: Value::Const(3) },
                Effect::AddCounter {
                    what: target_filtered(SelectionRequirement::Creature),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
            ],
            min: 2,
            max: 2,
            allow_repeats: false,
        },
        ..Default::default()
    });
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpellSpree {
        card_id: spell,
        spree_modes: vec![1, 2],
        target: Some(Target::Player(1)),
        additional_targets: vec![Target::Permanent(bear)],
        x_value: None,
    })
    .expect("each target is checked against its own mode");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life + 3);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// CR 107.3 — a look-and-pick's "mana value X or less" reads the resolving
/// X, including one bound by `Effect::WithX` rather than a cast (Emergent
/// Woodwurm's "X is its power").
#[test]
fn cr_107_3_a_look_and_pick_filter_reads_the_resolving_x() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, LookPick, PlayerRef, Value};
    use crabomination::game::types::GameAction;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_library(0, catalog::serra_angel());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::plains());
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "X Dig Test",
        card_types: vec![CardType::Sorcery],
        effect: Effect::WithX {
            x: Value::Const(2),
            body: Box::new(Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(3),
                pick_filter: Some(SelectionRequirement::Creature.and(SelectionRequirement::ManaValueAtMostXFromCost)),
                take: Some(Value::ONE),
                ..Default::default()
            }))),
        },
        ..Default::default()
    });
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![bear])]));
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "a 2-drop fits under X = 2");
}

/// CR 611.3a — a static over "creatures that attacked this turn" follows the
/// combat history live: the pump lands once the creature has attacked.
#[test]
fn cr_611_3a_a_static_over_attacked_this_turn_is_live() {
    use crabomination::card::{CardDefinition, CardType, StaticAbility, StaticEffect};
    use crabomination::effect::Selector;
    use crabomination::game::types::{Attack, AttackTarget, GameAction};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, CardDefinition {
        name: "Attack History Test",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Creatures you control that attacked this turn get +1/+0.",
            effect: StaticEffect::PumpPT {
                applies_to: Selector::EachPermanent(
                    SelectionRequirement::Creature
                        .and(SelectionRequirement::ControlledByYou)
                        .and(SelectionRequirement::AttackedThisTurn),
                ),
                power: 1,
                toughness: 0,
            },
        }],
        ..Default::default()
    });
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3);
}

fn peace_main() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn run_as_spell(g: &mut GameState, effect: crabomination::effect::Effect) {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::game::types::GameAction;
    let id = g.add_card_to_hand(0, CardDefinition {
        name: "Primitive Test",
        card_types: vec![CardType::Sorcery],
        effect,
        ..Default::default()
    });
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(g);
}

fn plain_token(name: &str, p: i32, t: i32) -> crabomination::card::TokenDefinition {
    use crabomination::card::{CardType, TokenDefinition};
    TokenDefinition { name: name.into(), power: p, toughness: t, card_types: vec![CardType::Creature], ..Default::default() }
}

/// CR 614.1a / 614.5 — "if you would create a Fish, create a Shark instead"
/// chains into "if you would create a Shark, create an Octopus instead",
/// each replacement applying once (Fisher's Talent at level 3).
#[test]
fn cr_614_5_named_token_replacements_chain_once_each() {
    use crabomination::card::{CardDefinition, CardType, StaticAbility, StaticEffect};
    use crabomination::effect::{Effect, PlayerRef, Value};
    let mut g = peace_main();
    let rule = |from: &str, into| StaticAbility {
        description: "token replacement",
        effect: StaticEffect::TokenNamedBecomes { name: from.into(), into },
    };
    g.add_card_to_battlefield(0, CardDefinition {
        name: "Token Chain Test",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![rule("Fish", plain_token("Shark", 3, 3)), rule("Shark", plain_token("Octopus", 8, 8))],
        ..Default::default()
    });
    run_as_spell(&mut g, Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::ONE,
        definition: std::sync::Arc::new(plain_token("Fish", 1, 1)),
    });
    let names: Vec<&str> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.definition.name).collect();
    assert_eq!(names, vec!["Octopus"]);
}

/// CR 105.4 — "choose a color other than green" never names green.
#[test]
fn cr_105_4_a_color_other_than_x_excludes_x() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::effect::Effect;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut g = peace_main();
    let land = g.add_card_to_hand(0, CardDefinition {
        name: "Other Color Test",
        card_types: vec![CardType::Land],
        as_enters_effect: Some(Effect::ChooseColorForSelfOtherThan(Color::Green)),
        ..Default::default()
    });
    g.perform_action(GameAction::PlayLand(land)).expect("play");
    drain_stack(&mut g);
    let chosen = g.battlefield_find(land).and_then(|c| c.chosen_color);
    assert!(chosen.is_some_and(|c| c != Color::Green), "chose {chosen:?}");
}

/// CR 105.4 — "choose black or red" (Mangara's Equity) names one of the two:
/// an answer off the list falls back to a legal colour, one on it stands.
#[test]
fn cr_105_4_a_choice_among_listed_colors_stays_on_the_list() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::Effect;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    for (answer, want) in [(Color::Green, None), (Color::Red, Some(Color::Red))] {
        let mut g = peace_main();
        let land = g.add_card_to_hand(0, CardDefinition {
            name: "Listed Color Test",
            card_types: vec![CardType::Land],
            as_enters_effect: Some(Effect::ChooseColorForSelfAmong(vec![Color::Black, Color::Red])),
            ..Default::default()
        });
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(answer)]));
        g.perform_action(GameAction::PlayLand(land)).expect("play");
        drain_stack(&mut g);
        let chosen = g.battlefield_find(land).and_then(|c| c.chosen_color);
        assert!(chosen.is_some_and(|c| matches!(c, Color::Black | Color::Red)), "chose {chosen:?}");
        if want.is_some() {
            assert_eq!(chosen, want);
        }
    }
}

/// Kwain's offer: each player may draw; only the takers gain the life.
#[test]
fn cr_101_4_each_player_may_draw_and_takers_gain_life() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::Effect;
    let mut g = peace_main();
    for p in 0..2 {
        g.add_card_to_library(p, catalog::plains());
    }
    let (l0, l1) = (g.players[0].life, g.players[1].life);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(false)]));
    run_as_spell(&mut g, Effect::EachPlayerMayDrawThenTakersGainLife { life: 1 });
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (1, l0 + 1));
    assert_eq!((g.players[1].hand.len(), g.players[1].life), (0, l1));
}

/// Turtles in Time's offer: each player may shuffle hand and graveyard into
/// their library; only the takers draw (seven), the decliner keeps all.
#[test]
fn cr_101_4_each_player_may_shuffle_hand_and_graveyard_then_draw() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::Effect;
    let mut g = peace_main();
    for p in 0..2 {
        for _ in 0..8 {
            g.add_card_to_library(p, catalog::plains());
        }
        g.add_card_to_hand(p, catalog::grizzly_bears());
        g.add_card_to_graveyard(p, catalog::lightning_bolt());
    }
    let lib1 = g.players[1].library.len();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(false)]));
    run_as_spell(&mut g, Effect::EachPlayerMayShuffleHandAndGraveyardThenDraw { draw: 7 });
    assert_eq!(g.players[0].hand.len(), 7);
    assert!(!g.players[0].graveyard.iter().any(|c| c.definition.name == "Lightning Bolt"));
    assert_eq!(g.players[0].library.len(), 10 - 7);
    assert_eq!((g.players[1].hand.len(), g.players[1].graveyard.len(), g.players[1].library.len()), (1, 1, lib1));
}

/// CR 114.4 — an emblem's "cast spells from your hand without paying their
/// mana costs" works from the command zone.
#[test]
fn cr_114_4_an_emblem_grants_free_casting_from_hand() {
    use crabomination::card::{StaticAbility, StaticEffect};
    use crabomination::effect::{Effect, PlayerRef};
    use crabomination::game::types::GameAction;
    let mut g = peace_main();
    run_as_spell(&mut g, Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Free Cast Test".into(),
        triggered: vec![],
        statics: vec![StaticAbility { description: "free", effect: StaticEffect::CastHandSpellsFree }],
    });
    let angel = g.add_card_to_hand(0, catalog::serra_angel());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: angel,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("no mana needed");
    drain_stack(&mut g);
    assert!(g.battlefield_find(angel).is_some());
}

/// CR 603.3d — a "whenever you cast a spell" trigger with two target slots
/// binds both as it goes on the stack.
#[test]
fn cr_603_3d_a_cast_trigger_fills_every_target_slot() {
    use crabomination::card::{
        CardDefinition, CardType, CounterType, EventKind, EventScope, EventSpec, TriggeredAbility,
    };
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = peace_main();
    g.add_card_to_library(1, catalog::plains());
    g.add_card_to_battlefield(0, CardDefinition {
        name: "Two Slot Cast Test",
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl),
            effect: Effect::Seq(vec![
                Effect::Draw {
                    who: Selector::TargetFiltered { slot: 0, filter: SelectionRequirement::OpponentPlayer },
                    amount: Value::ONE,
                },
                Effect::AddCounter {
                    what: Selector::TargetFiltered { slot: 1, filter: SelectionRequirement::Creature },
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
            ]),
        }],
        ..Default::default()
    });
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
    run_as_spell(&mut g, Effect::Noop);
    assert_eq!(g.players[1].hand.len(), 1);
    assert_eq!(g.battlefield_find(angel).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// CR 508.1a — Mystic Barrier: each player may attack only the nearest
/// opponent in the chosen direction, skipping a player who has left.
#[test]
fn cr_508_1a_mystic_barrier_points_attacks_one_way() {
    use crabomination::card::{CardDefinition, CardType, StaticAbility, StaticEffect};
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::Effect;
    use crabomination::game::types::{Attack, AttackTarget, GameAction};
    let mut g = multi_player_game(4);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let barrier = CardDefinition {
        name: "Barrier Test",
        card_types: vec![CardType::Enchantment],
        as_enters_effect: Some(Effect::ChooseAttackDirection),
        static_abilities: vec![StaticAbility {
            description: "attack only the nearest opponent in the chosen direction",
            effect: StaticEffect::AttackOnlyNearestOpponentInChosenDirection,
        }],
        ..Default::default()
    };
    let id = g.add_card_to_hand(0, barrier);
    g.players[0].mana_pool.add_colorless(5);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.attackable_players_for(0), vec![3], "right is the previous seat");
    g.players[3].eliminated = true;
    assert_eq!(g.attackable_players_for(0), vec![2], "the nearest living one");
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    let at = |p| GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(p) }]);
    assert!(g.perform_action(at(1)).is_err());
    g.perform_action(at(2)).expect("the nearest opponent to the right");
}

#[test]
fn cr_608_3_resolved_permanent_spells_count_toward_celebration() {
    use crabomination::effect::PlayerRef;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let pred = Predicate::CelebrationActive { who: PlayerRef::You };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    for card in [catalog::sol_ring(), catalog::grizzly_bears()] {
        assert!(!g.evaluate_predicate(&pred, &ctx));
        let id = g.add_card_to_hand(0, card);
        g.players[0].mana_pool.add_colorless(1);
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        drain_stack(&mut g);
    }
    assert!(g.evaluate_predicate(&pred, &ctx), "two spells resolved into permanents");
    assert_eq!(g.players[0].artifacts_entered_this_turn, 1, "Sol Ring");
}

#[test]
fn cr_712_2_a_transform_back_face_is_never_cast() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let id = g.add_card_to_hand(0, catalog::delver_of_secrets());
    let back = GameAction::CastSpellBack { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(back).is_err(), "Insectile Aberration has no mana cost");
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == id).map(|c| c.definition.name), Some("Delver of Secrets"));
}

/// CR 400.7 — a permanent that leaves the battlefield becomes a new object
/// with no memory of it: a keyword or trigger an effect granted "for as long
/// as it's on the battlefield" (a `Duration::Permanent` grant) must not ride
/// the card into its hand, graveyard or exile, nor back onto the battlefield.
#[test]
fn cr_400_7_permanent_grants_end_when_the_object_leaves() {
    use crabomination::card::{EventKind, EventScope, EventSpec, Keyword, TriggeredAbility};
    use crabomination::effect::{Duration, Effect, Selector, Value};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let all = Selector::EachPermanent(SelectionRequirement::Creature);
    g.resolve_effect(&Effect::GrantKeyword { what: all.clone(), keyword: Keyword::Flying, duration: Duration::Permanent }, &ctx)
        .unwrap();
    let dies_draw = TriggeredAbility {
        event: EventSpec::new(EventKind::CreatureDied, EventScope::SelfSource),
        effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
    };
    g.resolve_effect(&Effect::GrantTriggeredAbility { what: all, trigger: Box::new(dies_draw), duration: Duration::Permanent }, &ctx)
        .unwrap();
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Flying));
    g.remove_from_battlefield_to_hand(bear);
    let card = g.players[0].hand.iter().find(|c| c.id == bear).expect("bounced");
    assert!(!card.definition.keywords.contains(&Keyword::Flying), "the grant stayed with the old object");
    assert!(card.definition.triggered_abilities.is_empty(), "so did the granted trigger");

    // The granted dies trigger still sees its own death (CR 603.10a).
    let bear2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::forest());
    let all = Selector::EachPermanent(SelectionRequirement::Creature);
    let dies_draw = TriggeredAbility {
        event: EventSpec::new(EventKind::CreatureDied, EventScope::SelfSource),
        effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
    };
    g.resolve_effect(&Effect::GrantTriggeredAbility { what: all, trigger: Box::new(dies_draw), duration: Duration::Permanent }, &ctx)
        .unwrap();
    let hand = g.players[0].hand.len();
    let evs = g.resolve_effect(&Effect::Destroy { what: Selector::EachPermanent(SelectionRequirement::Creature) }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "the granted trigger fired on the death");
    let dead = g.players[0].graveyard.iter().find(|c| c.id == bear2).expect("died");
    assert!(dead.definition.triggered_abilities.is_empty(), "and stayed with the dead object");
}

/// CR 400.7 — the same for a TIMED grant ("until end of turn, target
/// creature gains 'When this creature dies, draw a card'" — Rabid Attack,
/// Feign Death): it fires on the object's death, and a card that returns the
/// same turn is a new object, so its second death draws nothing.
#[test]
fn cr_400_7_a_timed_trigger_grant_ends_with_the_object() {
    use crabomination::card::{EventKind, EventScope, EventSpec, TriggeredAbility};
    use crabomination::effect::{Duration, Effect, Selector, Value, ZoneDest};
    use crabomination::effect::PlayerRef;
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::forest());
    }
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let all = Selector::EachPermanent(SelectionRequirement::Creature);
    let dies_draw = TriggeredAbility {
        event: EventSpec::new(EventKind::CreatureDied, EventScope::SelfSource),
        effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
    };
    g.resolve_effect(&Effect::GrantTriggeredAbility { what: all, trigger: Box::new(dies_draw), duration: Duration::EndOfTurn }, &ctx)
        .unwrap();
    let kill = |g: &mut GameState| {
        let evs = g
            .resolve_effect(&Effect::Destroy { what: Selector::EachPermanent(SelectionRequirement::Creature) }, &ctx)
            .unwrap();
        g.dispatch_triggers_for_events(&evs);
        drain_stack(g);
    };
    let hand = g.players[0].hand.len();
    kill(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "the grant fired on the first death");
    let back = Effect::Move {
        what: Selector::EachMatching {
            zone: crabomination::effect::ZoneRef::Graveyard(PlayerRef::You),
            filter: SelectionRequirement::Creature,
        },
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    g.resolve_effect(&back, &ctx).unwrap();
    assert!(g.battlefield_find(bear).is_some(), "returned");
    kill(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "a new object: the old grant is gone");
}

/// CR 601.2f — a may-play grant that bills the card's own cost ("you may
/// cast it this turn", impulse) is a paid cast: cost increases apply. Such
/// casts paid the stamped cost untaxed, so an opposing Thalia never charged
/// for an impulse-drawn Lightning Bolt.
#[test]
fn cr_601_2f_a_paid_may_play_cast_is_taxed() {
    use crabomination::card::{MayPlayDuration, MayPlayPermission};
    use crabomination::mana::{Color, ManaCost, ManaSymbol};
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
    let bolt = g.add_card_to_exile(0, catalog::lightning_bolt());
    {
        let c = g.exile.iter_mut().find(|c| c.id == bolt).unwrap();
        c.may_play_until = Some(MayPlayPermission {
            player: 0,
            granted_turn: g.turn_number,
            duration: MayPlayDuration::EndOfThisTurn,
            exile_after: false,
            miracle: false,
            pay_life: false,
            cast_only: false,
            locks_further_casts: false,
            one_cast_group: None,
            bottom_after: false,
            undaunted: false,
            affinity_for_artifacts: false,
            enters_tapped: false,
        });
        c.granted_alt_cast_cost_eot = Some(ManaCost::new(vec![ManaSymbol::Colored(Color::Red)]));
    }
    let cast = |g: &mut GameState| {
        g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: bolt,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
    };
    g.players[0].mana_pool.add(Color::Red, 1);
    assert!(cast(&mut g).is_err(), "{{R}} alone no longer pays: Thalia adds {{1}}");
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g).expect("{1}{R} pays the taxed Bolt");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 601.2c — each "target" word is its own slot. These spells wrote a
/// second printed target on slot 0 as well, so Plague Spores wanted one
/// permanent that was both a nonblack creature and a land (the slot-reuse
/// scan, 2026-09-28).
fn main_phase_106() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for c in [crabomination::mana::Color::White, crabomination::mana::Color::Black,
              crabomination::mana::Color::Red, crabomination::mana::Color::Green] {
        g.players[0].mana_pool.add(c, 5);
    }
    g.players[0].mana_pool.add_colorless(5);
    g
}

fn cast_two(g: &mut GameState, id: crabomination::card::CardId, a: Target, b: Target) {
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(a), additional_targets: vec![b], mode: None, x_value: None,
    }).expect("cast with two targets");
    drain_stack(g);
}

#[test]
fn cr_601_2c_plague_spores_takes_a_creature_and_a_land() {
    let mut g = main_phase_106();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::plague_spores());
    cast_two(&mut g, id, Target::Permanent(bear), Target::Permanent(land));
    assert!(g.battlefield_find(bear).is_none() && g.battlefield_find(land).is_none());
}

#[test]
fn cr_601_2c_bond_of_passion_burns_another_target() {
    let mut g = main_phase_106();
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::bond_of_passion());
    let life = g.players[1].life;
    cast_two(&mut g, id, Target::Permanent(angel), Target::Player(1));
    assert_eq!(g.players[1].life, life - 2);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    assert_eq!(g.battlefield_find(angel).unwrap().damage, 0, "the stolen creature is not the other target");
}

#[test]
fn cr_601_2c_mabels_mettle_pumps_two_creatures() {
    let mut g = main_phase_106();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::mabels_mettle());
    cast_two(&mut g, id, Target::Permanent(a), Target::Permanent(b));
    assert_eq!(g.computed_permanent(a).unwrap().power, 4);
    assert_eq!(g.computed_permanent(b).unwrap().power, 3);
}

#[test]
fn cr_601_2c_planeswalkers_favor_pumps_a_creature_not_the_opponent() {
    let mut g = main_phase_106();
    let fav = g.add_card_to_battlefield(0, catalog::planeswalkers_favor());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::serra_angel());
    g.perform_action(GameAction::ActivateAbility {
        card_id: fav, ability_index: 0, target: Some(Target::Player(1)),
        additional_targets: vec![Target::Permanent(bear)], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2 + 5, "Serra Angel is mana value 5");
}

/// CR 601.2f — a graveyard cast is a cast: flashback, escape, retrace,
/// harmonize, disturb, foretell and an adventurer's creature half from exile
/// pay cost increases. Every one of those paths applied the reductions and
/// skipped the taxes, so Thalia never charged a flashed-back Think Twice.
#[test]
fn cr_601_2f_flashback_pays_thalias_tax() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let tt = g.add_card_to_graveyard(0, catalog::think_twice());
    let fb = |g: &mut GameState| {
        g.perform_action(GameAction::CastFlashback {
            card_id: tt, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
    };
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    assert!(fb(&mut g).is_err(), "flashback {{2}}{{U}} alone no longer pays under Thalia");
    g.players[0].mana_pool.add_colorless(1);
    fb(&mut g).expect("{3}{U} pays the taxed flashback");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 601.2f / 716.3 — an Adventure is a noncreature spell with only the
/// adventure's characteristics, so Thalia taxes Stomp though Bonecrusher
/// Giant is a creature card. The half-card paths (adventure, omen, split,
/// aftermath) paid neither taxes nor reductions.
#[test]
fn cr_716_3_thalia_taxes_an_adventure() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
    let giant = g.add_card_to_hand(0, catalog::bonecrusher_giant());
    let stomp = |g: &mut GameState| {
        g.perform_action(GameAction::CastAdventure {
            card_id: giant, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
        })
    };
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(stomp(&mut g).is_err(), "Stomp's {{1}}{{R}} alone no longer pays under Thalia");
    g.players[0].mana_pool.add_colorless(1);
    stomp(&mut g).expect("{2}{R} pays the taxed Stomp");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 611.3a — a static ability's effect applies while its condition holds.
/// Three read sites matched only the bare effect and never peeled the gate
/// (`GameState::active_static`), so the gated abilities did nothing:
/// Festival of Embers' "during your turn" graveyard casts, Artist's Talent's
/// level-3 "+2 damage", and Gruul Spellbreaker's "you have hexproof".
fn gate_game() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

#[test]
fn cr_611_3a_festival_of_embers_casts_from_the_graveyard_on_your_turn() {
    use crabomination::mana::Color;
    let mut g = gate_game();
    g.add_card_to_battlefield(0, catalog::festival_of_embers());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let (me, them) = (g.players[0].life, g.players[1].life);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt from the graveyard for {R} and 1 life");
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (me - 1, them - 3));
}

#[test]
fn cr_611_3a_artists_talent_level_three_adds_two() {
    use crabomination::mana::Color;
    let mut g = gate_game();
    let talent = g.add_card_to_battlefield(0, catalog::artists_talent());
    g.battlefield_find_mut(talent).unwrap().class_level = 3;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let them = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, them - 5);
}

#[test]
fn cr_611_3a_gruul_spellbreaker_gives_you_hexproof_on_your_turn() {
    let mut g = gate_game();
    g.add_card_to_battlefield(0, catalog::gruul_spellbreaker());
    assert!(g.player_has_static_hexproof(0), "your turn");
    g.active_player_idx = 1;
    assert!(!g.player_has_static_hexproof(0), "not an opponent's");
}

/// CR 305.2 / 611.3a — Limited Resources: "players can't play lands as long
/// as ten or more lands are on the battlefield". Its `WhileCondition` was
/// invisible to the land-play lane and walk alike.
#[test]
fn cr_611_3a_limited_resources_locks_land_drops_at_ten() {
    let mut g = gate_game();
    g.add_card_to_battlefield(1, catalog::limited_resources());
    for _ in 0..9 {
        g.add_card_to_battlefield(1, catalog::plains());
    }
    assert!(g.can_player_play_land(0), "nine lands: no lock");
    g.add_card_to_battlefield(0, catalog::plains());
    assert!(!g.can_player_play_land(0), "ten lands: locked");
}

/// CR 122.2 / 400.7 — counters an exiled card carries don't follow it out of
/// exile. Karn, the Great Creator's −2 took a Rayami-exiled artifact creature
/// back to hand still holding its blood counter (pod seed 59438 game 4).
#[test]
fn cr_122_2_a_card_leaving_exile_drops_its_counters() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let canonist = g.add_card_to_exile(0, catalog::ethersworn_canonist());
    g.exile.iter_mut().find(|c| c.id == canonist).unwrap().add_counters(CounterType::Blood, 1);
    let karn = g.add_card_to_battlefield(0, catalog::karn_the_great_creator());
    g.battlefield_find_mut(karn).unwrap().add_counters(CounterType::Loyalty, 5);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: karn, ability_index: 1, target: None, x_value: None })
        .expect("-2");
    drain_stack(&mut g);
    let card = g.players[0].hand.iter().find(|c| c.id == canonist).expect("wished into hand");
    assert_eq!(card.counter_count(CounterType::Blood), 0);
}

/// CR 601.2b / 107.4 — Drought's "Spells cost an additional 'Sacrifice a
/// Swamp' for each black mana symbol": every player's spells, one Swamp per
/// symbol; too few Swamps and the spell can't be cast; no black, no cost.
#[test]
fn cr_601_2b_a_static_adds_a_swamp_sacrifice_per_black_symbol() {
    use crabomination::card::{CardDefinition, CardType, StaticAbility};
    use crabomination::effect::StaticEffect;
    use crabomination::game::types::{GameAction, Target};
    use crabomination::mana::Color;
    let mut g = peace_main();
    g.add_card_to_battlefield(1, CardDefinition {
        name: "Drought Test",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Spells cost an additional \"Sacrifice a Swamp\" per black symbol.",
            effect: StaticEffect::SacrificeSwampPerBlackSymbolToCast,
        }],
        ..Default::default()
    });
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let cast = |g: &mut GameState, id, target| {
        g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
    };
    // {1}{B}{B}, no Swamp: can't be cast, and it stays in hand.
    let hymn = g.add_card_to_hand(0, catalog::hymn_to_tourach());
    g.players[0].mana_pool.add(Color::Black, 3);
    assert!(cast(&mut g, hymn, Some(Target::Player(1))).is_err());
    assert!(g.players[0].hand.iter().any(|c| c.id == hymn));
    // Two Swamps pay its two symbols.
    let swamps: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::swamp())).collect();
    for &s in &swamps {
        g.battlefield_find_mut(s).unwrap().tapped = true;
    }
    cast(&mut g, hymn, Some(Target::Player(1))).expect("two Swamps");
    drain_stack(&mut g);
    let left = swamps.iter().filter(|s| g.battlefield_find(**s).is_some()).count();
    assert_eq!(left, 1, "two sacrificed");
    // A spell without black costs nothing extra.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, bolt, Some(Target::Permanent(bear))).expect("no black symbol");
    drain_stack(&mut g);
    assert_eq!(swamps.iter().filter(|s| g.battlefield_find(**s).is_some()).count(), 1);
}

/// CR 602.2b — Drought's second sentence: an activated ability costs one
/// "Sacrifice a Swamp" per black symbol in its activation cost; no Swamp,
/// no activation (and the mana stays unspent).
#[test]
fn cr_602_2b_a_static_adds_a_swamp_sacrifice_to_black_activations() {
    use crabomination::card::{CardDefinition, CardType, StaticAbility};
    use crabomination::effect::StaticEffect;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut g = peace_main();
    g.add_card_to_battlefield(1, CardDefinition {
        name: "Drought Test",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Activated abilities cost an additional \"Sacrifice a Swamp\" per black symbol.",
            effect: StaticEffect::SacrificeSwampPerBlackSymbolToCast,
        }],
        ..Default::default()
    });
    let shade = g.add_card_to_battlefield(0, catalog::nantuko_shade());
    let pump = |g: &mut GameState| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: shade,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
    };
    g.players[0].mana_pool.add(Color::Black, 1);
    assert!(pump(&mut g).is_err(), "no Swamp to sacrifice");
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 1, "nothing paid");
    let swamp = g.add_card_to_battlefield(0, catalog::swamp());
    g.battlefield_find_mut(swamp).unwrap().tapped = true;
    pump(&mut g).expect("one Swamp pays the one symbol");
    drain_stack(&mut g);
    assert!(g.battlefield_find(swamp).is_none(), "sacrificed");
    assert_eq!(g.computed_permanent(shade).unwrap().power, 3);
}

/// CR 602.2b / 601.2f — "Activated abilities of white enchantments cost {3}
/// more" (Gloom): a matching source pays the tax, another source does not.
#[test]
fn cr_602_2b_a_filtered_activation_tax_hits_only_matching_sources() {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R, StaticAbility};
    use crabomination::effect::StaticEffect;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut g = peace_main();
    g.add_card_to_battlefield(1, CardDefinition {
        name: "Gloom Test",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Activated abilities of white enchantments cost {3} more.",
            effect: StaticEffect::FilteredActivationTax {
                filter: R::HasCardType(CardType::Enchantment).and(R::HasColor(Color::White)),
                amount: 3,
            },
        }],
        ..Default::default()
    });
    let activate = |g: &mut GameState, id| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
    };
    let shade = g.add_card_to_battlefield(0, catalog::nantuko_shade());
    g.players[0].mana_pool.add(Color::Black, 1);
    activate(&mut g, shade).expect("a black creature: untaxed");
    drain_stack(&mut g);
    let mesa = g.add_card_to_battlefield(0, catalog::sacred_mesa());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(activate(&mut g, mesa).is_err(), "{{1}}{{W}} without the tax");
    g.players[0].mana_pool.add_colorless(3);
    activate(&mut g, mesa).expect("{1}{W} + {3}");
}

/// CR 603.8 — "When you control no Islands, sacrifice this" is a state
/// trigger: losing the last Island sacrifices it at once, not at the next
/// upkeep (Dandân and five siblings used to wait for one).
#[test]
fn cr_603_8_control_no_islands_sacrifices_without_waiting_for_upkeep() {
    type Factory = fn() -> crabomination::card::CardDefinition;
    let cases: [(Factory, Factory); 6] = [
        (catalog::dandan, catalog::island),
        (catalog::sea_serpent, catalog::island),
        (catalog::merchant_ship, catalog::island),
        (catalog::island_fish_jasconius, catalog::island),
        (catalog::kukemssa_serpent, catalog::island),
        (catalog::serendib_djinn, catalog::plains),
    ];
    for (card, land) in cases {
        let mut g = peace_main();
        let land = g.add_card_to_battlefield(0, land());
        let c = g.add_card_to_battlefield(0, card());
        g.check_state_based_actions();
        assert!(g.battlefield_find(c).is_some(), "the land keeps it");
        let _ = g.remove_to_graveyard_with_triggers(land);
        g.check_state_based_actions();
        drain_stack(&mut g);
        assert!(g.battlefield_find(c).is_none(), "sacrificed in the main phase");
    }
}

/// CR 702.33 — a spell kicked with its single kicker cost was kicked once, so
/// "two +1/+1 counters for each time it was kicked" / `TimesKicked` read 1
/// (Skyclave Sentinel and Skyclave Shade entered with none, 2026-10-25).
#[test]
fn cr_702_33_a_kicked_spell_counts_one_kick() {
    use crabomination::card::CounterType;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let defs: [(Def, u32); 2] = [(catalog::skyclave_sentinel, 2), (catalog::skyclave_shade, 2)];
    for (def, want) in defs {
        for kicked in [false, true] {
            let mut g = peace_main();
            let id = g.add_card_to_hand(0, def());
            for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
                g.players[0].mana_pool.add(c, 2);
            }
            g.players[0].mana_pool.add_colorless(6);
            let (card_id, target, additional_targets, mode, x_value) = (id, None, vec![], None, None);
            let act = if kicked {
                GameAction::CastSpellKicked { card_id, target, additional_targets, mode, x_value }
            } else {
                GameAction::CastSpell { card_id, target, additional_targets, mode, x_value }
            };
            g.perform_action(act).expect("cast");
            drain_stack(&mut g);
            let n = g.battlefield_find(id).map(|c| c.counter_count(CounterType::PlusOnePlusOne));
            assert_eq!(n, Some(if kicked { want } else { 0 }), "{} kicked={kicked}", def().name);
        }
    }
}

/// CR 205.1b — "isn't a Human" removes that one creature type until end of
/// turn and leaves the others (Werewolf Pack Leader's {3}{G}: base 5/3,
/// trample, a Werewolf that isn't a Human).
#[test]
fn cr_205_1b_isnt_a_type_removes_only_that_type() {
    use crabomination::card::CreatureType;
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let mut g = peace_main();
    let leader = g.add_card_to_battlefield(0, catalog::werewolf_pack_leader());
    g.clear_sickness(leader);
    g.players[0].mana_pool.add(Color::Green, 4);
    g.perform_action(GameAction::ActivateAbility {
        card_id: leader,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    let types = |g: &GameState| g.computed_permanent(leader).unwrap().subtypes().creature_types.clone();
    assert_eq!(types(&g), vec![CreatureType::Werewolf]);
    let c = g.computed_permanent(leader).unwrap();
    assert_eq!((c.power, c.toughness), (5, 3));
    let mut events = Vec::new();
    g.do_cleanup(&mut events);
    assert!(types(&g).contains(&CreatureType::Human), "until end of turn");
}

/// CR 601.2b / 601.2f — "sacrifice a creature or pay {3}{B}": with nothing to
/// sacrifice the pay half is paid as printed, coloured pip included (it was
/// generic {4}; Morkrut Behemoth's {1}{B} was {2}).
#[test]
fn cr_601_2f_a_sacrifice_or_pay_alternative_keeps_its_colored_pip() {
    use crabomination::game::types::{GameAction, Target};
    use crabomination::mana::Color;
    let cards: [(Def, u32, bool); 3] = [
        (catalog::eaten_alive, 3, true),
        (catalog::spark_harvest, 3, true),
        (catalog::morkrut_behemoth, 5, false),
    ];
    for (def, generic, targeted) in cards {
        let name = def().name;
        for (blacks, ok) in [(1, false), (2, true)] {
            let mut g = peace_main();
            let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let id = g.add_card_to_hand(0, def());
            g.players[0].mana_pool.add(Color::Black, blacks);
            // Enough generic either way: only the black pip decides.
            g.players[0].mana_pool.add_colorless(generic + 2 - blacks);
            let r = g.perform_action(GameAction::CastSpell {
                card_id: id,
                target: targeted.then_some(Target::Permanent(foe)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            });
            assert_eq!(r.is_ok(), ok, "{name} with {blacks} black");
        }
    }
}

/// CR 602.2b / 605.3a — Drought taxes a mana ability's {B/R} too, including
/// when the auto-tapper fires it to pay a spell: Graven Cairns' filter needs a
/// Swamp to sacrifice before it makes the {R}{R} (its {B/R} paid from the pool).
#[test]
fn cr_602_2b_drought_taxes_a_filter_land_the_auto_tapper_fires() {
    use crabomination::card::{CardDefinition, CardType, StaticAbility};
    use crabomination::effect::StaticEffect;
    use crabomination::game::types::{GameAction, Target};
    for swamps in [0, 1] {
        let mut g = peace_main();
        g.add_card_to_battlefield(1, CardDefinition {
            name: "Drought Test",
            card_types: vec![CardType::Enchantment],
            static_abilities: vec![StaticAbility {
                description: "Activated abilities cost an additional \"Sacrifice a Swamp\" per black symbol.",
                effect: StaticEffect::SacrificeSwampPerBlackSymbolToCast,
            }],
            ..Default::default()
        });
        g.add_card_to_battlefield(0, catalog::graven_cairns());
        let lands: Vec<_> = (0..swamps).map(|_| g.add_card_to_battlefield(0, catalog::swamp())).collect();
        for &s in &lands {
            g.battlefield_find_mut(s).unwrap().tapped = true;
        }
        g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        // {R}{R}: only the Cairns' filter can make red.
        let spell = g.add_card_to_hand(0, CardDefinition {
            name: "Red Red Test",
            cost: crabomination::mana::cost(&[crabomination::mana::r(), crabomination::mana::r()]),
            card_types: vec![CardType::Instant],
            effect: crabomination::effect::Effect::Destroy {
                what: crabomination::effect::shortcut::target_filtered(crabomination::card::SelectionRequirement::Creature),
            },
            ..Default::default()
        });
        let r = g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(Target::Permanent(bear)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        if swamps == 0 {
            assert!(r.is_err(), "no Swamp to sacrifice: the filter can't fire");
        } else {
            r.expect("the Swamp is sacrificed, the filter makes {R}{R}");
            assert!(g.battlefield_find(lands[0]).is_none(), "sacrificed");
        }
    }
}

/// CR 605.3b / 106.1 — the auto-tapper pays {R}{R} with one filter land: both
/// of Graven Cairns' pips are the colour it was fired for (the second used to
/// fall to the first legal colour, black).
#[test]
fn cr_605_3b_the_auto_tapper_takes_both_of_a_filter_lands_pips() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::game::types::{GameAction, Target};
    let mut g = peace_main();
    g.add_card_to_battlefield(0, catalog::graven_cairns());
    g.add_card_to_battlefield(0, catalog::swamp());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, CardDefinition {
        name: "Red Red Test",
        cost: crabomination::mana::cost(&[crabomination::mana::r(), crabomination::mana::r()]),
        card_types: vec![CardType::Instant],
        effect: crabomination::effect::Effect::Destroy {
            what: crabomination::effect::shortcut::target_filtered(crabomination::card::SelectionRequirement::Creature),
        },
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Swamp pays {B/R}, Cairns makes {R}{R}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 205.3 / 613.6 — "equipped / enchanted creature is every creature type"
/// is a layer-4 type: the host is every type, and stays so after losing all
/// its abilities (a granted changeling keyword would go with them).
#[test]
fn cr_613_6_an_attachments_every_creature_type_survives_a_strip() {
    use crabomination::card::Keyword;
    use crabomination::effect::{Duration, Effect, Selector};
    let cards: [Def; 3] = [catalog::runed_stalactite, catalog::amorphous_axe, catalog::arachnoform];
    for def in cards {
        let mut g = peace_main();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let gear = g.add_card_to_battlefield(0, def());
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(bear);
        let every = |g: &GameState| g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Changeling);
        assert!(every(&g), "{}", def().name);
        let ctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
        g.resolve_effect(&Effect::LoseAllAbilities { what: Selector::ExactObjects(vec![bear]), duration: Duration::EndOfTurn }, &ctx)
            .expect("strip");
        assert!(every(&g), "{} after the strip", def().name);
    }
}

/// CR 205.3 / 613.6 — a man-land's "becomes a creature with all creature
/// types" is a layer-4 type too: still every type after it loses all its
/// abilities (Mutavault, Soulstone Sanctuary).
#[test]
fn cr_613_6_an_animated_lands_every_creature_type_survives_a_strip() {
    use crabomination::card::Keyword;
    use crabomination::effect::{Duration, Effect, Selector};
    use crabomination::game::types::GameAction;
    let lands: [(Def, u32); 2] = [(catalog::mutavault, 1), (catalog::soulstone_sanctuary, 4)];
    for (def, mana) in lands {
        let mut g = peace_main();
        let land = g.add_card_to_battlefield(0, def());
        g.players[0].mana_pool.add_colorless(mana);
        g.perform_action(GameAction::ActivateAbility {
            card_id: land,
            ability_index: 1,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("animate");
        drain_stack(&mut g);
        let every = |g: &GameState| g.computed_permanent(land).unwrap().keywords().contains(&Keyword::Changeling);
        assert!(every(&g), "{}", def().name);
        let ctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
        g.resolve_effect(&Effect::LoseAllAbilities { what: Selector::ExactObjects(vec![land]), duration: Duration::EndOfTurn }, &ctx)
            .expect("strip");
        assert!(every(&g), "{} after the strip", def().name);
    }
}

/// A catalog factory, for the table-driven tests above.
type Def = fn() -> crabomination::card::CardDefinition;
