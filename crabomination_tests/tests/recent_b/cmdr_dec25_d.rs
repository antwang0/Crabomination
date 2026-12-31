//! Seated cards 3,001-6,000 against their own rulings (two-hundred-twenty-seventh).

use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// Grievous Wound: two creatures connecting at the same time are one "is dealt damage".
#[test]
fn grievous_wound_triggers_once_a_combat() {
    let mut g = pod(2);
    cast(&mut g, catalog::grievous_wound(), &[Target::Player(1)]);
    let a = ready(&mut g, 0, bear());
    let b = ready(&mut g, 0, bear());
    let left = life(&g, 1) - 4;
    assert!(attack_all(&mut g, &[(a, 1), (b, 1)]));
    combat(&mut g);
    assert_eq!(life(&g, 1), left / 2);
}

/// Selvala's Stampede digs once for every wild vote: the library isn't shuffled between two finds.
#[test]
fn selvalas_stampede_digs_once_for_all_the_wild_votes() {
    let mut g = pod(2);
    for _ in 0..8 {
        g.add_card_to_library(0, catalog::serra_angel());
    }
    on_top(&mut g, 0, catalog::hill_giant());
    on_top(&mut g, 0, bear());
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(0)]);
    cast(&mut g, catalog::selvalas_stampede(), &[]);
    assert_eq!((named(&g, "Grizzly Bears"), named(&g, "Hill Giant"), named(&g, "Serra Angel")), (1, 1, 0));
}

/// "Whenever enchanted / equipped creature attacks, it …": the creature that attacked, though the
/// attachment has moved on by resolution (Scriv's Contract, Razorfield Ripper).
#[test]
fn an_attachments_attack_trigger_is_about_the_attacker() {
    use crabomination::game::types::{Attack, AttackTarget};
    for contract in [true, false] {
        let mut g = pod(3);
        let seat = usize::from(contract);
        let hit = ready(&mut g, seat, bear());
        let giant = ready(&mut g, seat, catalog::hill_giant());
        let on = if contract {
            enters(&mut g, 0, catalog::scriv_the_obligator());
            g.battlefield.iter().find(|c| c.definition.name == "Contract").unwrap().id
        } else {
            ready(&mut g, 0, catalog::razorfield_ripper())
        };
        g.battlefield_find_mut(on).unwrap().attached_to = Some(hit);
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: hit, target: AttackTarget::Player(2) }])).unwrap();
        g.battlefield_find_mut(on).unwrap().attached_to = Some(giant);
        drain_stack(&mut g);
        assert_eq!(pt(&g, hit), if contract { (4, 2) } else { (3, 3) });
        assert_eq!(pt(&g, giant), (3, 3));
    }
}

/// Emergent Sequence counts each land that entered this turn, one that has left since included.
#[test]
fn emergent_sequence_counts_a_land_that_left() {
    let mut g = pod(2);
    let wilds = enters(&mut g, 0, catalog::evolving_wilds());
    destroy(&mut g, wilds);
    let island = g.players[0].library.iter().next().unwrap().id;
    script(&mut g, [DecisionAnswer::Search(Some(island))]);
    cast(&mut g, catalog::emergent_sequence(), &[]);
    assert_eq!(count(&g, island, CounterType::PlusOnePlusOne), 2);
}

/// Under a token doubler the rider reaches every token made: Scouring Swarm's enter tapped, God-Pharaoh's
/// Gift's have haste.
#[test]
fn a_doubled_tokens_rider_reaches_both() {
    use crabomination::card::{Keyword, SelectionRequirement, Value};
    use crabomination::effect::Selector;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::parallel_lives());
    let swarm = ready(&mut g, 0, catalog::scouring_swarm());
    ready(&mut g, 0, catalog::forest());
    let sac = Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: SelectionRequirement::Land };
    resolve(&mut g, &sac, swarm, 0);
    let insects = tokens(&g, 0);
    assert_eq!(insects.len(), 2);
    assert!(insects.iter().all(|&t| tapped(&g, t)));

    let mut g = pod(2);
    ready(&mut g, 0, catalog::parallel_lives());
    ready(&mut g, 0, catalog::god_pharaohs_gift());
    bury(&mut g, 0, catalog::hill_giant());
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    let zombies = tokens(&g, 0);
    assert_eq!(zombies.len(), 2);
    assert!(zombies.iter().all(|&t| has(&g, t, Keyword::Haste)));
}

/// A target gone by resolution stops the whole ability: Immersturm Predator gets no counter, Vedalken
/// Plotter exchanges no other land.
#[test]
fn a_departed_target_stops_the_rest() {
    use crabomination::effect::{PlayerRef, Selector, ZoneDest};
    use crabomination::game::effects::EffectContext;
    let step = |g: &mut GameState, e: &Effect, src| {
        let ev = g.resolve_effect(e, &EffectContext::for_ability(src, 0, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
    };
    let mut g = pod(2);
    let predator = ready(&mut g, 0, catalog::immersturm_predator());
    let bolt = bury(&mut g, 1, catalog::lightning_bolt());
    step(&mut g, &Effect::Tap { what: Selector::This }, predator);
    step(&mut g, &Effect::Exile { what: Selector::This }, bolt);
    drain_stack(&mut g);
    assert_eq!(count(&g, predator, CounterType::PlusOnePlusOne), 0);

    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::mountain());
    let theirs = ready(&mut g, 1, catalog::island());
    let plotter = bury(&mut g, 0, catalog::vedalken_plotter());
    let enter = Effect::Move { what: Selector::This, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } };
    step(&mut g, &enter, plotter);
    let spare = ready(&mut g, 0, catalog::plains());
    step(&mut g, &Effect::Exile { what: Selector::This }, mine);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 1);
    assert_eq!(g.battlefield_find(spare).unwrap().controller, 0);
}

/// Trickster's Elk: the host is just an Elk creature, no longer an artifact.
#[test]
fn tricksters_elk_strips_the_other_card_types() {
    use crabomination::card::CardType;
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::juggernaut());
    let elk = hand(&mut g, 0, catalog::tricksters_elk());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastBestow { card_id: elk, target: Some(perm(host)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    let c = g.computed_permanent(host).unwrap();
    assert!(c.card_types().contains(&CardType::Creature) && !c.card_types().contains(&CardType::Artifact));
}

/// Madame Null reads the creature's power as her ability resolves, 0 as it entered or not.
#[test]
fn madame_null_reads_power_on_resolution() {
    use crabomination::effect::{PlayerRef, Selector, ZoneDest};
    use crabomination::game::effects::EffectContext;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::madame_null_power_broker());
    let thopter = bury(&mut g, 0, catalog::ornithopter());
    let enter = Effect::Move { what: Selector::This, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } };
    let ev = g.resolve_effect(&enter, &EffectContext::for_ability(thopter, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    g.battlefield_find_mut(thopter).unwrap().counters.insert(CounterType::PlusOnePlusOne, 2);
    let before = life(&g, 0);
    script(&mut g, [yes()]);
    drain_stack(&mut g);
    assert_eq!((count(&g, thopter, CounterType::PlusOnePlusOne), life(&g, 0)), (4, before - 2));
}

/// Endless Sands returns only creature cards: a land exiled while animated stays gone.
#[test]
fn endless_sands_keeps_an_animated_land() {
    use crabomination::card::Value;
    use crabomination::effect::{Duration, Selector};
    let mut g = pod(2);
    let sands = ready(&mut g, 0, catalog::endless_sands());
    let forest = ready(&mut g, 0, catalog::forest());
    let animate = Effect::BecomeCreature {
        what: Selector::This,
        power: Value::ONE,
        toughness: Value::ONE,
        creature_types: vec![],
        keywords: vec![],
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &animate, forest, 0);
    assert!(activate(&mut g, sands, 1, &[perm(forest)]));
    g.battlefield_find_mut(sands).unwrap().tapped = false;
    assert!(activate(&mut g, sands, 2, &[]));
    assert!(exiled(&g, forest));
}

/// Screams from Within looks for itself in its controller's graveyard: a stolen one, put into its
/// owner's, stays there.
#[test]
fn a_stolen_screams_from_within_does_not_return() {
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::hill_giant());
    ready(&mut g, 0, catalog::serra_angel());
    let screams = ready(&mut g, 0, catalog::screams_from_within());
    let c = g.battlefield_find_mut(screams).unwrap();
    c.controller = 1;
    c.attached_to = Some(host);
    destroy(&mut g, host);
    assert!(in_graveyard(&g, 0, screams));
}

/// Vanish into Memory: a Vehicle comes back a noncreature, with no toughness to discard for.
#[test]
fn vanish_into_memory_discards_nothing_for_a_vehicle() {
    use crabomination::effect::{Duration, Selector};
    let mut g = pod(2);
    let copter = ready(&mut g, 0, catalog::smugglers_copter());
    resolve(&mut g, &Effect::AnimateAsCreature { what: Selector::This, duration: Duration::EndOfTurn }, copter, 0);
    cast(&mut g, catalog::vanish_into_memory(), &[perm(copter)]);
    assert_eq!(cards(&g, 0), 3);
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(on_board(&g, copter));
    assert_eq!(cards(&g, 0), 3);
}

/// Tuya Bearclaw: X is 0 when the greatest other power is negative.
#[test]
fn tuya_bearclaws_x_is_never_negative() {
    let mut g = pod(2);
    let tuya = ready(&mut g, 0, catalog::tuya_bearclaw());
    let thopter = ready(&mut g, 0, catalog::ornithopter());
    g.battlefield_find_mut(thopter).unwrap().counters.insert(CounterType::MinusOneMinusOne, 1);
    assert!(attack(&mut g, tuya, 1));
    assert_eq!(pt(&g, tuya), (2, 2));
}

/// "It" is the creature that attacked, though the Equipment has moved on (Trepanation Blade, Fractal Harness).
#[test]
fn an_equipments_attack_trigger_is_about_the_attacker() {
    use crabomination::game::types::{Attack, AttackTarget};
    for gear in [catalog::trepanation_blade(), catalog::fractal_harness()] {
        let mut g = pod(2);
        let gear = ready(&mut g, 0, gear);
        let (attacker, other) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
        for c in [attacker, other] {
            g.battlefield_find_mut(c).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        }
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(attacker);
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }]))
            .unwrap();
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(other);
        drain_stack(&mut g);
        assert_eq!((pt(&g, attacker).0, pt(&g, other).0), (4, 3));
    }
}

/// Engulfing Slagwurm eats each blocker, and gains the toughness of one that has already gone.
#[test]
fn engulfing_slagwurm_triggers_for_each_blocker() {
    let mut g = pod(2);
    let worm = ready(&mut g, 0, catalog::engulfing_slagwurm());
    let small = ready(&mut g, 1, bear());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, worm, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(small, worm), (giant, worm)])).unwrap();
    destroy(&mut g, giant);
    assert!(!on_board(&g, small));
    assert_eq!(life(&g, 0), 25);
}

/// Two creatures arrive together: the second is compared once the first has grown the Rookie.
#[test]
fn sharp_eyed_rookie_compares_again_on_resolution() {
    use crabomination::game::GameEvent;
    let mut g = pod(2);
    let rookie = ready(&mut g, 0, catalog::sharp_eyed_rookie());
    let pair = [ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 0, catalog::hill_giant())];
    g.dispatch_triggers_for_events(&pair.map(|card_id| GameEvent::PermanentEntered { card_id }));
    assert_eq!(g.stack.len(), 2);
    drain_stack(&mut g);
    assert_eq!(count(&g, rookie, CounterType::PlusOnePlusOne), 1);
    assert_eq!(named(&g, "Clue"), 1);
}

/// "Each artifact destroyed this way" counts one that went to exile.
#[test]
fn red_suns_twilight_copies_an_artifact_destroyed_into_exile() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rest_in_peace());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let spell = hand(&mut g, 0, catalog::red_suns_twilight());
    assert!(cast_x(&mut g, spell, &[perm(ring)], Some(5), None));
    assert!(exiled(&g, ring));
    assert_eq!(tokens(&g, 0).len(), 1);
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
}

/// "When you do": a card no longer in the graveyard isn't exiled from it (Ugin's Binding, Paramecia Coloniex).
#[test]
fn nothing_follows_a_card_that_could_not_be_exiled() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, bear());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    script(&mut g, [yes(), yes()]);
    for (def, trigger) in [(catalog::ugins_binding(), 0), (catalog::paramecia_coloniex(), 1)] {
        let effect = def.triggered_abilities[trigger].effect.clone();
        let gone = g.add_card_to_exile(0, def);
        resolve(&mut g, &effect, gone, 0);
    }
    assert!(on_board(&g, foe));
    assert!(in_graveyard(&g, 0, angel));
}

/// CR 707.10c — nothing lets the Myojin's copies of an Aura spell take new targets.
#[test]
fn myojin_of_cryptic_dreams_keeps_the_auras_target() {
    let mut g = pod(2);
    let myojin = cast(&mut g, catalog::myojin_of_cryptic_dreams(), &[]);
    let (a, b) = (ready(&mut g, 0, bear()), ready(&mut g, 0, bear()));
    let aura = hand(&mut g, 0, catalog::holy_strength());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: aura,
        target: Some(perm(a)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    script(&mut g, [0; 3].map(|_| DecisionAnswer::Target(perm(b))));
    assert!(activate(&mut g, myojin, 0, &[perm(aura)]));
    assert_eq!((pt(&g, a), pt(&g, b)), ((6, 10), (2, 2)));
}

/// Verdant Command's second mode takes a loyalty ability, not the planeswalker.
#[test]
fn verdant_command_counters_a_loyalty_ability() {
    use crabomination::card::CardId;
    use crabomination::game::types::StackItem;
    let mut g = pod(2);
    let jace = ready(&mut g, 1, catalog::jace_beleren());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: None, x_value: None })
        .unwrap();
    let ability = g
        .stack
        .iter()
        .find_map(|i| match i {
            StackItem::Trigger { ability_id, .. } => Some(CardId(*ability_id)),
            _ => None,
        })
        .unwrap();
    let command = hand(&mut g, 0, catalog::verdant_command());
    let before = cards(&g, 1);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let mut cast_at = |target| {
        g.perform_action(GameAction::CastSpellSpree {
            card_id: command,
            spree_modes: vec![1, 3],
            target: Some(perm(target)),
            additional_targets: vec![Target::Player(0)],
            x_value: None,
        })
        .is_ok()
    };
    assert!(!cast_at(jace));
    assert!(cast_at(ability));
    drain_stack(&mut g);
    assert_eq!((cards(&g, 1), life(&g, 0)), (before, 23));
}

/// "Those creatures" are the declared attackers, not tokens put in attacking before the trigger resolves.
#[test]
fn gideon_the_oathsworn_counters_only_the_declared() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gideon_the_oathsworn());
    let hero = ready(&mut g, 0, catalog::grizzly_bears());
    let mate = ready(&mut g, 0, bear());
    g.step = TurnStep::DeclareAttackers;
    let list = [hero, mate].map(|attacker| Attack { attacker, target: AttackTarget::Player(1) });
    g.perform_action(GameAction::DeclareAttackers(list.to_vec())).unwrap();
    let soldiers = catalog::hero_of_bladehold().triggered_abilities[1].effect.clone();
    resolve(&mut g, &soldiers, hero, 0);
    assert_eq!(count(&g, hero, CounterType::PlusOnePlusOne), 1);
    let late = tokens(&g, 0);
    assert_eq!(late.len(), 2);
    assert!(late.iter().all(|t| count(&g, *t, CounterType::PlusOnePlusOne) == 0));
}

/// Desert Warfare brings back a Desert you sacrificed that wasn't yours.
#[test]
fn desert_warfare_returns_a_borrowed_desert() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::desert_warfare());
    let target = ready(&mut g, 0, bear());
    let oasis = ready(&mut g, 0, catalog::hashep_oasis());
    g.battlefield_find_mut(oasis).unwrap().owner = 1;
    assert!(activate(&mut g, oasis, 2, &[perm(target)]));
    assert!(in_graveyard(&g, 1, oasis));
    until(&mut g, 0, TurnStep::End);
    assert_eq!(g.battlefield_find(oasis).unwrap().controller, 0);
}

/// Conquest Mission reads the quest counters it last had.
#[test]
fn conquest_mission_reads_its_last_known_counters() {
    use crabomination::game::GameEvent;
    let mut g = pod(2);
    let mission = ready(&mut g, 0, catalog::conquest_mission());
    g.battlefield_find_mut(mission).unwrap().add_counters(CounterType::Quest, 6);
    let card_id = ready(&mut g, 0, catalog::sol_ring());
    g.dispatch_triggers_for_events(&[GameEvent::PermanentEntered { card_id }]);
    destroy(&mut g, mission);
    assert_eq!(named(&g, "Borg"), 2);
}

/// CR 604.3 / 613.4b — an effect setting base power and toughness replaces Wayfaring Temple's own.
#[test]
fn wayfaring_temples_size_is_a_characteristic() {
    use crabomination::effect::{Duration, Selector, Value};
    let mut g = pod(2);
    let temple = ready(&mut g, 0, catalog::wayfaring_temple());
    ready(&mut g, 0, bear());
    assert_eq!(pt(&g, temple), (2, 2));
    let set = Effect::SetBasePT {
        what: Selector::This,
        power: Value::Const(5),
        toughness: Value::Const(5),
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &set, temple, 0);
    assert_eq!(pt(&g, temple), (5, 5));
}

/// Timothar can't be paid for a card that has left the graveyard.
#[test]
fn timothar_does_not_charge_for_a_card_that_is_gone() {
    use crabomination::effect::{Selector, ZoneDest};
    use crabomination::game::effects::EffectContext;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::timothar_baron_of_bats());
    let vampire = ready(&mut g, 0, catalog::vampire_nighthawk());
    g.players[0].mana_pool.add_colorless(3);
    script(&mut g, [yes()]);
    let ctx = EffectContext::for_ability(vampire, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 1);
    resolve(&mut g, &Effect::Move { what: Selector::This, to: ZoneDest::Exile }, vampire, 0);
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 3);
    assert!(tokens(&g, 0).is_empty());
}

/// A creature wearing two Holds for Ransom buys off one of them at a time.
#[test]
fn hold_for_ransom_ransoms_one_at_a_time() {
    let mut g = pod(2);
    let captive = ready(&mut g, 1, bear());
    for _ in 0..2 {
        cast(&mut g, catalog::hold_for_ransom(), &[perm(captive)]);
    }
    let before = cards(&g, 0);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    flood(&mut g, 1);
    let paid = (0..4).any(|ability_index| {
        g.perform_action(GameAction::ActivateAbility {
            card_id: captive,
            ability_index,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .is_ok()
    });
    assert!(paid);
    drain_stack(&mut g);
    assert_eq!((named(&g, "Hold for Ransom"), cards(&g, 0)), (1, before + 1));
}

/// Vaan's cast happens as the trigger resolves or not at all: an exiled land is a Treasure at once.
#[test]
fn vaan_leaves_no_permission_behind() {
    let mut g = pod(2);
    let vaan = ready(&mut g, 0, catalog::vaan_street_thief());
    let land = on_top(&mut g, 1, catalog::island());
    assert!(attack(&mut g, vaan, 1));
    combat(&mut g);
    assert!(g.exile.iter().any(|c| c.id == land && c.may_play_until.is_none()));
    assert_eq!(named(&g, "Treasure"), 1);
}

/// "You may cast that card" is no permission to play a land (Hurl Through Hell, Norika Yamazaki,
/// King Narfi's Betrayal).
#[test]
fn a_cast_permission_does_not_play_a_land() {
    let mut g = pod(2);
    let arbor = ready(&mut g, 1, catalog::dryad_arbor());
    cast(&mut g, catalog::hurl_through_hell(), &[perm(arbor)]);
    assert!(g.exile.iter().any(|c| c.id == arbor && c.may_play_until.is_some_and(|p| p.cast_only)));
}

/// "When you do": The Royal Scions' burn needs all four cards drawn.
#[test]
fn royal_scions_short_draw_triggers_nothing() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::narset_parter_of_veils());
    let pw = ready(&mut g, 0, catalog::the_royal_scions());
    let ult = catalog::the_royal_scions().loyalty_abilities[2].effect.clone();
    resolve(&mut g, &ult, pw, 0);
    assert_eq!(cards(&g, 0), 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 20));
}

/// "Exactly two creatures": Spry and Mighty does nothing over one.
#[test]
fn spry_and_mighty_needs_two_creatures() {
    let mut g = pod(2);
    let b = ready(&mut g, 0, bear());
    cast(&mut g, catalog::spry_and_mighty(), &[]);
    assert_eq!((cards(&g, 0), pt(&g, b)), (0, (2, 2)));
}

/// A mill the library can't cover can't be chosen (CR 701.17b).
#[test]
fn cr_701_17b_a_short_library_cant_be_offered_as_a_mill() {
    for def in [catalog::rampant_frogantua(), catalog::barrowgoyf()] {
        let mut g = pod(2);
        for c in [bear(), catalog::island(), catalog::lightning_bolt()] {
            bury(&mut g, 1, c);
        }
        let it = ready(&mut g, 0, def);
        g.players[0].library.truncate(2);
        script(&mut g, [yes()]);
        assert!(attack(&mut g, it, 1));
        combat(&mut g);
        assert_eq!(g.players[0].library.len(), 2);
    }
}

/// CR 107.1b — "+X/+X, where X is its power" is +0/+0 off a negative power.
#[test]
fn cr_107_1b_negative_power_shrinks_nobody() {
    let throne = catalog::dragon_throne_of_tarkir().equipped_bonus.unwrap().activated_abilities[0].effect.clone();
    let mut g = pod(2);
    let rumbler = ready(&mut g, 0, catalog::char_rumbler());
    let b = ready(&mut g, 0, bear());
    resolve(&mut g, &throne, rumbler, 0);
    assert_eq!(pt(&g, b), (2, 2));
}

/// Phenax that stopped being a creature has no toughness to mill for.
#[test]
fn a_noncreature_phenax_mills_nothing() {
    use crabomination::effect::StaticEffect;
    let def = catalog::phenax_god_of_deception();
    let StaticEffect::GrantActivatedAbility { ability, .. } = &def.static_abilities[1].effect else {
        panic!("the granted mill")
    };
    let mill = ability.effect.clone();
    let mut g = pod(2);
    let phenax = ready(&mut g, 0, def);
    let ctx = crabomination::game::EffectContext::for_ability(phenax, 0, Some(Target::Player(1)));
    g.resolve_effect(&mill, &ctx).unwrap();
    assert_eq!(g.players[1].library.len(), 10);
}

/// CR 604.3 — Silverwing Squadron's size is a CDA, so a base P/T set later replaces it.
#[test]
fn cr_604_3_silverwing_squadron_size_is_a_cda() {
    use crabomination::effect::{Duration, Selector, Value};
    let mut g = pod(2);
    let sq = ready(&mut g, 0, catalog::silverwing_squadron());
    ready(&mut g, 0, bear());
    assert_eq!(pt(&g, sq), (2, 2));
    let set = Effect::SetBasePT {
        what: Selector::This,
        power: Value::ONE,
        toughness: Value::ONE,
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &set, sq, 0);
    assert_eq!(pt(&g, sq), (1, 1));
}

/// What left before its trigger resolved: Relic Seeker never becomes renowned and finds nothing,
/// Riders of the Mark isn't returned and leaves no Soldiers.
#[test]
fn a_departed_source_pays_nothing_out() {
    let mut g = pod(2);
    let cloak = on_top(&mut g, 0, catalog::haunted_cloak());
    let seeker = bury(&mut g, 0, catalog::relic_seeker());
    script(&mut g, [yes()]);
    resolve(&mut g, &catalog::relic_seeker().triggered_abilities[0].effect, seeker, 0);
    assert!(!in_hand(&g, 0, cloak));

    let riders = bury(&mut g, 0, catalog::riders_of_the_mark());
    resolve(&mut g, &catalog::riders_of_the_mark().triggered_abilities[0].effect, riders, 0);
    assert!(tokens(&g, 0).is_empty());
}

/// The Motherlode's "can't block this turn" is a rule: a creature that comes later can't either.
#[test]
fn the_motherlode_stops_later_ground_blockers() {
    let mut g = pod(2);
    let lode = ready(&mut g, 0, catalog::the_motherlode_excavator());
    ready(&mut g, 1, catalog::command_tower());
    g.players[0].energy = 4;
    script(&mut g, [yes()]);
    assert!(attack(&mut g, lode, 1));
    let ground = ready(&mut g, 1, bear());
    let flyer = ready(&mut g, 1, catalog::wind_drake());
    assert!(!block(&mut g, &[(ground, lode)]));
    assert!(block(&mut g, &[(flyer, lode)]));
}

/// A token Arcane Artisan makes after it left still goes at the next end step.
#[test]
fn arcane_artisan_takes_a_late_token_along() {
    let mut g = pod(2);
    let art = ready(&mut g, 0, catalog::arcane_artisan());
    hand(&mut g, 0, catalog::craw_wurm());
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: art,
        ability_index: 0,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    cast(&mut g, catalog::murder(), &[perm(art)]);
    assert_eq!(named(&g, "Craw Wurm"), 1);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(named(&g, "Craw Wurm"), 0);
}

/// Trickster's Talisman on another player's creature: they can't sacrifice it, so no copy.
#[test]
fn a_talisman_you_dont_control_makes_no_copy() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, bear());
    let tal = ready(&mut g, 0, catalog::tricksters_talisman());
    g.battlefield_find_mut(tal).unwrap().attached_to = Some(theirs);
    script(&mut g, [yes()]);
    let hit = catalog::tricksters_talisman().equipped_bonus.unwrap().triggered_abilities[0].effect.clone();
    resolve(&mut g, &hit, theirs, 1);
    assert!(on_board(&g, tal));
    assert!(tokens(&g, 1).is_empty());
}

/// Dockworker Drone puts its counters rather than moving them: Hardened Scales adds one.
#[test]
fn dockworker_drone_puts_its_counters() {
    let mut g = pod(2);
    let drone = enters(&mut g, 0, catalog::dockworker_drone());
    let b = ready(&mut g, 0, bear());
    ready(&mut g, 0, catalog::hardened_scales());
    destroy(&mut g, drone);
    assert_eq!(count(&g, b, CounterType::PlusOnePlusOne), 2);
}

/// Get Out's second mode takes one or two targets, not none.
#[test]
fn get_out_needs_a_target() {
    let mut g = pod(2);
    ready(&mut g, 0, bear());
    let id = hand(&mut g, 0, catalog::get_out());
    assert!(!cast_x(&mut g, id, &[], None, Some(1)));
}

/// Embalm exiles its card as the cost; Neerdiv still sees an ability of a graveyard card.
#[test]
fn neerdiv_sees_an_embalm() {
    let mut g = pod(2);
    let diver = ready(&mut g, 0, catalog::neerdiv_devious_diver());
    let cat = bury(&mut g, 0, catalog::sacred_cat());
    assert!(activate(&mut g, cat, 0, &[]));
    assert_eq!((cards(&g, 0), count(&g, diver, CounterType::PlusOnePlusOne)), (1, 1));
}

/// Sarulf's ruling — gone before its upkeep ability resolves, it has no counters to
/// remove, so nothing is exiled.
#[test]
fn a_departed_sarulf_exiles_nothing() {
    for gone in [false, true] {
        let mut g = pod(2);
        let sarulf = ready(&mut g, 0, catalog::sarulf_realm_eater());
        g.battlefield_find_mut(sarulf).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
        let theirs = ready(&mut g, 1, bear());
        script(&mut g, [yes()]);
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        if gone {
            destroy(&mut g, sarulf);
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, theirs), gone);
    }
}

/// Last Light of Durin's Day — two Mountains entering at once find one sacrifice's worth
/// of Dragon: the second trigger has nothing to sacrifice.
#[test]
fn last_light_pays_out_once() {
    use crabomination::card::{LandType, SelectionRequirement as R, Selector, Zone};
    use crabomination::effect::{PlayerRef, ZoneDest};
    let mut g = pod(2);
    let light = ready(&mut g, 0, catalog::last_light_of_durins_day());
    g.battlefield_find_mut(light).unwrap().add_counters(CounterType::Quest, 5);
    for _ in 0..2 {
        hand(&mut g, 0, catalog::shivan_dragon());
        bury(&mut g, 0, catalog::mountain());
    }
    let both = Effect::Move {
        what: Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::HasLandType(LandType::Mountain) },
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    resolve(&mut g, &both, light, 0);
    assert_eq!((named(&g, "Mountain"), named(&g, "Shivan Dragon")), (2, 1));
}

/// Orazca Relic — ascend is static: the blessing comes as the tenth permanent enters, and
/// stays when the count falls.
#[test]
fn orazca_relic_ascends_whenever_ten_are_reached() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::orazca_relic());
    assert!(!g.players[0].city_blessing);
    for _ in 0..9 {
        enters(&mut g, 0, catalog::island());
    }
    assert!(g.players[0].city_blessing);
}

/// Keep Safe needs a spell aimed at a permanent of yours; one aimed at you won't do.
#[test]
fn keep_safe_does_not_answer_a_spell_aimed_at_the_player() {
    for at_player in [false, true] {
        let mut g = pod(2);
        let mine = ready(&mut g, 0, bear());
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        let target = if at_player { Target::Player(0) } else { perm(mine) };
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(target), additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        assert_eq!(legal(&g, catalog::keep_safe(), &[perm(bolt)]), !at_player);
    }
}

/// Angrath's ruling — "if it has mana value 3 or less" is asked only at the end step.
#[test]
fn angrath_reads_the_mana_value_at_the_end_step() {
    use crabomination::card::Selector;
    use crabomination::effect::Duration;
    use crabomination::game::effects::EffectContext;
    for grown in [false, true] {
        let mut g = pod(2);
        let angrath = ready(&mut g, 0, catalog::angrath_the_flame_chained());
        let theirs = ready(&mut g, 1, bear());
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let minus_three = catalog::angrath_the_flame_chained().loyalty_abilities[1].effect.clone();
        g.resolve_effect(&minus_three, &EffectContext::for_ability(angrath, 0, Some(perm(theirs)))).unwrap();
        if grown {
            let copy = Effect::BecomeCopyOfFor {
                what: Selector::This,
                source: Selector::Target(0),
                duration: Duration::EndOfTurn,
                non_legendary: false,
            };
            g.resolve_effect(&copy, &EffectContext::for_ability(theirs, 0, Some(perm(giant)))).unwrap();
        }
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, theirs), grown);
    }
}

/// Storm Cauldron's ruling — a land tapped and sacrificed for the one mana ability is in
/// the graveyard before the Cauldron could return it.
#[test]
fn storm_cauldron_leaves_a_sacrificed_land_in_the_graveyard() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::storm_cauldron());
    let vein = ready(&mut g, 0, catalog::crystal_vein());
    assert!(activate(&mut g, vein, 1, &[]));
    assert!(in_graveyard(&g, 0, vein));
}

/// Raging Ravine's ruling — each activation grants another instance of the attack trigger.
#[test]
fn raging_ravine_grows_once_per_activation() {
    let mut g = pod(2);
    let ravine = ready(&mut g, 0, catalog::raging_ravine());
    assert!(activate(&mut g, ravine, 2, &[]) && activate(&mut g, ravine, 2, &[]));
    assert!(attack(&mut g, ravine, 1));
    assert_eq!(count(&g, ravine, CounterType::PlusOnePlusOne), 2);
}

/// "Exile target creature. Its controller gains 2 life" / "destroy target permanent … they
/// create a Treasure": the permanent is gone before its controller is paid.
#[test]
fn the_removed_permanent_does_not_see_the_payment() {
    use crabomination::game::effects::EffectContext;
    let mut g = pod(2);
    let ajani = ready(&mut g, 0, catalog::ajani_inspiring_leader());
    let vito = ready(&mut g, 1, catalog::vito_thorn_of_the_dusk_rose());
    let minus_three = catalog::ajani_inspiring_leader().loyalty_abilities[1].effect.clone();
    let ev = g.resolve_effect(&minus_three, &EffectContext::for_ability(ajani, 0, Some(perm(vito)))).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 22));

    let mut g = pod(2);
    for _ in 0..6 {
        ready(&mut g, 0, catalog::island());
    }
    let procession = ready(&mut g, 1, catalog::anointed_procession());
    enters(&mut g, 0, catalog::vraska_the_cutting_glare());
    assert!(!on_board(&g, procession));
    assert_eq!(tokens(&g, 1).len(), 1);
}

/// CR 107.1b — "+X/+0, where X is its power" is +0/+0 for a negative power.
#[test]
fn cr_107_1b_a_negative_power_pumps_by_zero() {
    use crabomination::card::{Selector, Value};
    use crabomination::effect::Duration;
    for def in [catalog::rush_of_blood(), catalog::fatal_frenzy()] {
        let mut g = pod(2);
        let it = ready(&mut g, 0, bear());
        let shrink =
            Effect::PumpPT { what: Selector::This, power: Value::Const(-5), toughness: Value::ZERO, duration: Duration::EndOfTurn };
        resolve(&mut g, &shrink, it, 0);
        cast(&mut g, def, &[perm(it)]);
        assert_eq!(pt(&g, it), (-3, 2));
    }
}

/// Reaper's Talisman — "defending player" is the lone attacker's, though it has died.
#[test]
fn reapers_talisman_drains_after_the_attacker_dies() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = pod(3);
    let it = ready(&mut g, 0, bear());
    let talisman = ready(&mut g, 0, catalog::reapers_talisman());
    g.battlefield_find_mut(talisman).unwrap().attached_to = Some(it);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: it, target: AttackTarget::Player(2) }])).unwrap();
    destroy(&mut g, it);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (22, 20, 18));
}

/// CR 110.2a — "return them to the battlefield" is under the ability's controller, not the owner.
#[test]
fn cr_110_2a_stolen_trolls_come_back_to_the_thief() {
    let mut g = pod(2);
    let trolls = ready(&mut g, 0, catalog::tom_bert_and_william());
    g.battlefield_find_mut(trolls).unwrap().controller = 1;
    destroy(&mut g, trolls);
    assert_eq!(g.battlefield_find(trolls).unwrap().controller, 1);
}

/// Shirei returns "that card" only from the graveyard it died to.
#[test]
fn shirei_leaves_an_exiled_card_exiled() {
    use crabomination::card::Selector;
    use crabomination::effect::ZoneDest;
    let mut g = pod(2);
    ready(&mut g, 0, catalog::shirei_shizos_caretaker());
    let it = ready(&mut g, 0, catalog::memnite());
    script(&mut g, [yes()]);
    destroy(&mut g, it);
    resolve(&mut g, &Effect::Move { what: Selector::This, to: ZoneDest::Exile }, it, 0);
    end_step(&mut g, 0);
    assert!(exiled(&g, it));
}

/// Steel Seraph's ruling — the keyword is chosen as the ability resolves.
#[test]
fn steel_seraph_chooses_on_resolution() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    let seraph = ready(&mut g, 0, catalog::steel_seraph());
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    script(&mut g, [DecisionAnswer::Amount(2)]);
    drain_stack(&mut g);
    assert!(has(&g, seraph, Keyword::Lifelink));
}

/// Soulfire Eruption — with the library empty a target takes nothing, not the last card's value again.
#[test]
fn soulfire_eruption_stops_with_the_library() {
    let mut g = pod(3);
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::hill_giant());
    cast(&mut g, catalog::soulfire_eruption(), &[Target::Player(1), Target::Player(2)]);
    assert_eq!(life(&g, 1) + life(&g, 2), 40 - 4);
}

/// Mythos of Illuna — the copy's fight is its own enters trigger; the spell has one target.
#[test]
fn mythos_of_illuna_targets_only_the_permanent() {
    use crabomination::mana::Color;
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let victim = ready(&mut g, 1, bear());
    let mythos = hand(&mut g, 0, catalog::mythos_of_illuna());
    for (c, n) in [(Color::Blue, 2), (Color::Red, 1), (Color::Green, 1)] {
        g.players[0].mana_pool.add(c, n);
    }
    g.perform_action(GameAction::CastSpell { card_id: mythos, target: Some(perm(angel)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(named(&g, "Serra Angel"), 2);
    assert!(!on_board(&g, victim));
}

/// No mana was spent on a copy of Blood on the Snow, so it returns mana value 0 only (ruling).
#[test]
fn a_copied_blood_on_the_snow_returns_nothing() {
    let mut g = pod(2);
    for _ in 0..6 {
        ready(&mut g, 0, catalog::snow_covered_swamp());
    }
    for _ in 0..2 {
        bury(&mut g, 0, catalog::elvish_visionary());
    }
    let blood = hand(&mut g, 0, catalog::blood_on_the_snow());
    g.perform_action(GameAction::CastSpell { card_id: blood, target: None, additional_targets: vec![], mode: Some(0), x_value: None })
        .unwrap();
    cast(&mut g, catalog::twincast(), &[perm(blood)]);
    assert_eq!(named(&g, "Elvish Visionary"), 1);
    assert_eq!(cards(&g, 0), 1, "one Visionary entered, off the original's six snow mana");
}

/// Sutina's "when you do" waits for a land that went back.
#[test]
fn sutina_without_a_land_returns_nothing_and_grows_nothing() {
    for land in [false, true] {
        let mut g = pod(2);
        let sutina = ready(&mut g, 0, catalog::sutina_speaker_of_the_tajuru());
        if land {
            ready(&mut g, 0, catalog::forest());
        }
        script(&mut g, [yes()]);
        assert!(attack(&mut g, sutina, 1));
        assert_eq!(cards(&g, 0), usize::from(land));
        assert_eq!(count(&g, sutina, CounterType::PlusOnePlusOne), u32::from(land));
    }
}

/// CR 603.4 — Lifeline asks for another creature again as it resolves (ruling).
#[test]
fn cr_603_4_lifeline_needs_another_creature_on_resolution() {
    for stays in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::lifeline());
        let victim = ready(&mut g, 0, catalog::grizzly_bears());
        let other = ready(&mut g, 1, catalog::hill_giant());
        let mut ev = vec![];
        g.destroy_permanent(victim, false, &mut ev);
        g.dispatch_triggers_for_events(&ev);
        if !stays {
            g.destroy_permanent(other, false, &mut vec![]);
        }
        drain_stack(&mut g);
        until(&mut g, 0, TurnStep::PostCombatMain);
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, victim), stays);
    }
}

/// Brutal Hordechief's "block this turn if able" reaches a creature that arrives later (ruling).
#[test]
fn brutal_hordechief_binds_later_blockers() {
    use crabomination::card::Keyword;
    let mut g = pod(2);
    let chief = ready(&mut g, 0, catalog::brutal_hordechief());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, chief, 0, &[]));
    let late = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(has(&g, late, Keyword::MustBlock));
    assert!(!has(&g, mine, Keyword::MustBlock));
}

/// Aerith's stun counter goes on one of the targets still there, chosen on resolution (ruling).
#[test]
fn aerith_rescue_mission_stuns_a_target_still_there() {
    let mut g = pod(2);
    let foes: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let spell = hand(&mut g, 0, catalog::aerith_rescue_mission());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(perm(foes[0])),
        additional_targets: vec![perm(foes[1]), perm(foes[2])],
        mode: Some(1),
        x_value: None,
    })
    .unwrap();
    g.destroy_permanent(foes[0], false, &mut vec![]);
    drain_stack(&mut g);
    assert!(tapped(&g, foes[1]) && tapped(&g, foes[2]));
    assert_eq!(count(&g, foes[1], CounterType::Stun) + count(&g, foes[2], CounterType::Stun), 1);
}

/// Sister Hospitaller gains the mana value the card had in the graveyard, not that of what it copies (ruling).
#[test]
fn sister_hospitaller_reads_the_card_in_the_graveyard() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::colossal_dreadmaw());
    bury(&mut g, 0, catalog::phyrexian_metamorph());
    enters(&mut g, 0, catalog::sister_hospitaller());
    assert_eq!(named(&g, "Colossal Dreadmaw"), 2);
    assert_eq!(life(&g, 0), 24);
}

/// Sarinth's Powerstone enters tapped; it doesn't become tapped.
#[test]
fn sarinth_greatwurms_powerstone_enters_tapped() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sarinth_greatwurm());
    ready(&mut g, 1, catalog::haunting_wind());
    enters(&mut g, 1, catalog::forest());
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 1);
    assert!(tapped(&g, made[0]));
    assert_eq!(life(&g, 0), 20);
}

/// Connecting the Dots gives each exiled card to its own owner.
#[test]
fn connecting_the_dots_returns_cards_to_their_own_owners() {
    let mut g = pod(2);
    let dots = ready(&mut g, 0, catalog::connecting_the_dots());
    let bank = catalog::connecting_the_dots().triggered_abilities[0].effect.clone();
    resolve(&mut g, &bank, dots, 0);
    resolve(&mut g, &bank, dots, 1);
    assert!(activate(&mut g, dots, 0, &[]));
    assert_eq!((cards(&g, 0), cards(&g, 1)), (1, 1));
}

/// Lasyd Prowler can't choose to mill more cards than the library holds (ruling).
#[test]
fn lasyd_prowler_mills_all_of_them_or_none() {
    for (lands, left) in [(10, 0), (11, 10)] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::forest());
        }
        script(&mut g, [yes()]);
        enters(&mut g, 0, catalog::lasyd_prowler());
        assert_eq!(g.players[0].library.len(), left);
    }
}

/// With no creature of yours, One Last Job returns the Equipment unattached (ruling); an Aura stays put.
#[test]
fn one_last_job_returns_equipment_with_no_creature() {
    for (def, back) in [(catalog::bonesplitter(), true), (catalog::rancor(), false)] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::hill_giant());
        let card = bury(&mut g, 0, def);
        let job = hand(&mut g, 0, catalog::one_last_job());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpellSpree {
            card_id: job,
            spree_modes: vec![2],
            target: Some(perm(card)),
            additional_targets: vec![],
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, card), back);
        assert_eq!(in_graveyard(&g, 0, card), !back);
    }
}

/// A negative greatest power counts as 0 for Pathbreaker Ibex (ruling).
#[test]
fn pathbreaker_ibex_never_shrinks_the_team() {
    let mut g = pod(2);
    let mut weak = catalog::pathbreaker_ibex();
    weak.power = -1;
    let ibex = ready(&mut g, 0, weak);
    assert!(attack(&mut g, ibex, 1));
    assert_eq!(pt(&g, ibex), (-1, 3));
}

/// Anthropological Mission gone in response still counts the quest counters it had (ruling).
#[test]
fn anthropological_mission_reads_its_last_counters() {
    let mut g = pod(2);
    let mission = ready(&mut g, 0, catalog::anthropological_mission());
    g.battlefield_find_mut(mission).unwrap().add_counters(CounterType::Quest, 3);
    hand(&mut g, 0, catalog::island());
    let opt = hand(&mut g, 0, catalog::opt());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: opt, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    g.destroy_permanent(mission, false, &mut vec![]);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 3, "the Island, Opt's card, the Mission's card");
}

/// Declares seat 0's attack on seat 1 and leaves the triggers on the stack.
fn swing_and_hold(g: &mut GameState, attacker: crabomination::card::CardId) {
    use crabomination::game::types::{Attack, AttackTarget};
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).unwrap();
}

/// "That creature" is the one that attacked, not whatever the attachment is on by the time its
/// trigger resolves (Mirror Mockery, Grappling Hook).
#[test]
fn a_moved_attachment_still_answers_for_the_attacker() {
    let mut g = pod(2);
    let attacker = ready(&mut g, 0, bear());
    let other = ready(&mut g, 0, catalog::hill_giant());
    let mockery = ready(&mut g, 0, catalog::mirror_mockery());
    g.battlefield_find_mut(mockery).unwrap().attached_to = Some(attacker);
    script(&mut g, [yes()]);
    swing_and_hold(&mut g, attacker);
    g.battlefield_find_mut(mockery).unwrap().attached_to = Some(other);
    drain_stack(&mut g);
    assert_eq!((named(&g, "Grizzly Bears"), named(&g, "Hill Giant")), (2, 1));

    let mut g = pod(2);
    let attacker = ready(&mut g, 0, bear());
    let other = ready(&mut g, 0, catalog::hill_giant());
    let hook = ready(&mut g, 0, catalog::grappling_hook());
    let foe = ready(&mut g, 1, catalog::serra_angel());
    g.battlefield_find_mut(hook).unwrap().attached_to = Some(attacker);
    script(&mut g, [yes()]);
    swing_and_hold(&mut g, attacker);
    g.battlefield_find_mut(hook).unwrap().attached_to = Some(other);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(foe).unwrap().must_block, Some(attacker));
}

/// Anchor to Reality's "if it has lesser mana value" is about a card found: none, no scry.
#[test]
fn anchor_to_reality_scries_only_for_a_find() {
    for found in [false, true] {
        let mut g = pod(2);
        let watcher = ready(&mut g, 0, catalog::glorfindel_dauntless_rescuer());
        // Sol Ring (mana value 1) is sacrificed; Bone Saw costs {0}.
        ready(&mut g, 0, catalog::sol_ring());
        if found {
            g.add_card_to_library(0, catalog::bone_saw());
        }
        cast(&mut g, catalog::anchor_to_reality(), &[]);
        assert_eq!(pt(&g, watcher).0, 3 + found as i32);
    }
}

/// Boreas Charger with no gap to close finds no Plains, and shuffles all the same.
#[test]
fn boreas_charger_always_shuffles() {
    let mut g = pod(2);
    let order = |g: &GameState| g.players[0].library.iter().map(|c| c.id).collect::<Vec<_>>();
    let before = order(&g);
    let charger = ready(&mut g, 0, catalog::boreas_charger());
    destroy(&mut g, charger);
    assert_eq!(order(&g).len(), before.len());
    assert_ne!(order(&g), before);
}

/// Oathkeeper asks whether the card is a Samurai, whatever the creature was.
#[test]
fn oathkeeper_reads_the_card_not_the_creature() {
    use crabomination::card::CreatureType;
    use crabomination::effect::{Duration, Selector};
    let cases = [(catalog::devoted_retainer(), CreatureType::Frog, true), (bear(), CreatureType::Samurai, false)];
    for (def, became, back) in cases {
        let mut g = pod(2);
        let name = def.name;
        let host = ready(&mut g, 0, def);
        let sword = ready(&mut g, 0, catalog::oathkeeper_takenos_daisho());
        g.battlefield_find_mut(sword).unwrap().attached_to = Some(host);
        let turn = Effect::BecomeCreatureType {
            what: Selector::This,
            creature_types: vec![became],
            duration: Duration::EndOfTurn,
        };
        resolve(&mut g, &turn, host, 0);
        destroy(&mut g, host);
        assert_eq!(named(&g, name), back as usize, "{name}");
    }
}

/// CR 603.4 — no creature has died: Muster the Departed's morbid ability doesn't trigger at all.
#[test]
fn cr_603_4_muster_the_departed_needs_a_death_to_trigger() {
    for died in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::muster_the_departed());
        if died {
            let it = ready(&mut g, 1, bear());
            destroy(&mut g, it);
        }
        g.step = TurnStep::End;
        g.fire_step_triggers(TurnStep::End);
        assert_eq!(g.stack.is_empty(), !died);
    }
}

/// The Lunar Whale's permission is its own: gone with it.
#[test]
fn the_lunar_whale_must_still_be_there() {
    let mut g = pod(2);
    let whale = ready(&mut g, 0, catalog::the_lunar_whale());
    let pilot = ready(&mut g, 0, bear());
    let top = on_top(&mut g, 0, bear());
    g.perform_action(GameAction::Crew { vehicle: whale, crew_creatures: vec![pilot] }).unwrap();
    drain_stack(&mut g);
    assert!(!g.library_top_playable(0, top));
    assert!(attack(&mut g, whale, 1));
    assert!(g.library_top_playable(0, top));
    destroy(&mut g, whale);
    assert!(!g.library_top_playable(0, top));
}

/// Syr Faren's negative power is an X of 0.
#[test]
fn syr_faren_never_shrinks_a_friend() {
    let mut g = pod(2);
    let faren = ready(&mut g, 0, catalog::syr_faren_the_hengehammer());
    let friend = ready(&mut g, 0, bear());
    g.battlefield_find_mut(faren).unwrap().power_bonus = -5;
    assert!(attack_all(&mut g, &[(faren, 1), (friend, 1)]));
    assert_eq!(pt(&g, friend), (2, 2));
}

/// Breeches aims the lost flip's damage after the flip: the first trigger has no target.
#[test]
fn breeches_targets_after_the_flip() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::breeches_the_blastmaker());
    ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [yes(), DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    let second = hand(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: second,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 20 - 3 - 3 - 1);
}

/// Immolation Shaman hears a permanent's ability, one sacrificed to pay for it included, not a
/// graveyard card's.
#[test]
fn immolation_shaman_ignores_a_graveyard_ability() {
    for (def, buried, dealt) in [(catalog::dregscape_zombie(), true, 0), (catalog::viscera_seer(), false, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::immolation_shaman());
        let name = def.name;
        let it = if buried { bury(&mut g, 1, def) } else { ready(&mut g, 1, def) };
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        flood(&mut g, 1);
        g.perform_action(GameAction::ActivateAbility {
            card_id: it,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(life(&g, 1), 20 - dealt, "{name}");
    }
}

/// Aid from the Cowl: a permanent card you'd rather not put down may go to the bottom.
#[test]
fn aid_from_the_cowl_bottoms_a_declined_permanent() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::aid_from_the_cowl());
    let gone = ready(&mut g, 0, catalog::ornithopter());
    let top = on_top(&mut g, 0, bear());
    destroy(&mut g, gone);
    script(&mut g, [DecisionAnswer::Bool(false), yes()]);
    end_step(&mut g, 0);
    assert!(!on_board(&g, top));
    assert_eq!(g.players[0].library.last().unwrap().id, top);
}

/// Long Road Home's counter is on the permanent that returns, creature or not.
#[test]
fn long_road_home_counts_a_noncreature_too() {
    use crabomination::card::Value;
    use crabomination::effect::{Duration, Selector};
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let animate = Effect::BecomeCreature {
        what: Selector::This,
        power: Value::ONE,
        toughness: Value::ONE,
        creature_types: vec![],
        keywords: vec![],
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &animate, ring, 0);
    cast(&mut g, catalog::long_road_home(), &[perm(ring)]);
    assert!(exiled(&g, ring));
    end_step(&mut g, 0);
    assert_eq!(count(&g, ring, CounterType::PlusOnePlusOne), 1);
}

/// Elspeth's Talent: "whenever you activate", not whoever controls the enchanted planeswalker.
#[test]
fn elspeths_talent_ignores_an_opponents_activation() {
    for mine in [false, true] {
        let mut g = pod(2);
        let seat = if mine { 0 } else { 1 };
        let jace = ready(&mut g, seat, catalog::jace_beleren());
        let talent = ready(&mut g, 0, catalog::elspeths_talent());
        g.battlefield_find_mut(talent).unwrap().attached_to = Some(jace);
        let friend = ready(&mut g, 0, bear());
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: jace, ability_index: 0, target: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        assert_eq!(pt(&g, friend).0, if mine { 4 } else { 2 });
    }
}

/// CR 707.10f — a resolving copy of a permanent spell is a token that enters without being created:
/// Baron Bertram Graywater sees it.
#[test]
fn baron_bertram_sees_a_token_that_was_never_created() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::baron_bertram_graywater());
    ready(&mut g, 0, catalog::silverquill_lecturer());
    script(&mut g, [yes()]);
    cast(&mut g, bear(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2, "the copy and one Vampire");
    assert_eq!(named(&g, "Vampire Rogue"), 1);
}

/// CR 613.4c — "gets +1/+1 for each …" is a bonus: a base-P/T setter leaves it, and in a
/// graveyard the card is its printed size. A `*/*` (CR 604.3) is overwritten.
#[test]
fn cr_613_4c_a_counted_bonus_outlives_a_set_base() {
    use crabomination::effect::{Duration, Selector, Value};
    let tiny = Effect::SetBasePT {
        what: Selector::This,
        power: Value::ONE,
        toughness: Value::ONE,
        duration: Duration::EndOfTurn,
    };
    for (def, before, after) in [
        (catalog::knight_of_the_reliquary(), (4, 4), (3, 3)),
        (catalog::terravore(), (2, 2), (1, 1)),
    ] {
        let name = def.name;
        let mut g = pod(2);
        for _ in 0..2 {
            bury(&mut g, 0, catalog::forest());
        }
        let it = ready(&mut g, 0, def);
        assert_eq!(pt(&g, it), before, "{name}");
        resolve(&mut g, &tiny, it, 0);
        assert_eq!(pt(&g, it), after, "{name}");
    }
}

/// Syr Konrad hears each creature card that leaves your graveyard; "one or more" hears the batch.
#[test]
fn syr_konrad_counts_every_card_that_leaves() {
    use crabomination::effect::{Selector, ZoneDest};
    let mut g = pod(2);
    ready(&mut g, 0, catalog::syr_konrad_the_grim());
    let dead: Vec<_> = (0..3).map(|_| bury(&mut g, 0, bear())).collect();
    let was = life(&g, 1);
    resolve(&mut g, &Effect::Move { what: Selector::ExactObjects(dead.clone()), to: ZoneDest::Exile }, dead[0], 0);
    assert_eq!(life(&g, 1), was - 3);
}

/// CR 702.100b / 702.123a / 702.110b — evolve asks again as it resolves; fabricate and exploit
/// on a creature that has gone make the Servo and pay nothing.
#[test]
fn enters_keywords_look_again_as_they_resolve() {
    use crabomination::game::effects::EntityRef;
    use crabomination::game::types::TriggerPush;
    let mut g = pod(2);
    let one = ready(&mut g, 0, catalog::experiment_one());
    let entrant = ready(&mut g, 0, bear());
    let evolve = catalog::experiment_one().triggered_abilities[0].effect.clone();
    for _ in 0..2 {
        g.push_stack(TriggerPush::new(one, 0, evolve.clone()).trigger_source(Some(EntityRef::Permanent(entrant))).build());
    }
    drain_stack(&mut g);
    assert_eq!(count(&g, one, CounterType::PlusOnePlusOne), 1, "a 2/2 no longer outgrows a 2/2");

    let mut g = pod(2);
    let dead = bury(&mut g, 0, catalog::marionette_apprentice());
    let fabricate = catalog::marionette_apprentice().triggered_abilities[0].effect.clone();
    resolve(&mut g, &fabricate, dead, 0);
    assert_eq!(named(&g, "Servo"), 1);

    let mut g = pod(2);
    let (dead, fodder) = (bury(&mut g, 0, catalog::sidisi_undead_vizier()), ready(&mut g, 0, bear()));
    let had = cards(&g, 0);
    script(&mut g, [yes()]);
    let exploit = catalog::sidisi_undead_vizier().triggered_abilities[0].effect.clone();
    resolve(&mut g, &exploit, dead, 0);
    assert!(!on_board(&g, fodder));
    assert_eq!(cards(&g, 0), had, "nothing exploited, nothing searched");
}

/// CR 614.12a — Diregraf Colossus counts itself in the graveyard it returns from. CR 704.8 —
/// Grakmaw dies with the counters it had before the sweep.
#[test]
fn counters_are_read_before_the_card_moves() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::diregraf_colossus());
    let it = enters(&mut g, 0, catalog::diregraf_colossus());
    assert_eq!(count(&g, it, CounterType::PlusOnePlusOne), 2);

    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::grakmaw_skyclave_ravager());
    let c = g.battlefield_find_mut(it).unwrap();
    c.counters.clear();
    c.add_counters(CounterType::PlusOnePlusOne, 3);
    c.add_counters(CounterType::MinusOneMinusOne, 3);
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    let hydra = tokens(&g, 0);
    assert_eq!(hydra.len(), 1);
    assert_eq!(pt(&g, hydra[0]), (3, 3));
}

/// CR 611.2c — Veil of Summer covers the permanents you control now, no later arrival.
#[test]
fn veil_of_summer_covers_what_is_there() {
    let mut g = pod(2);
    let veil = hand(&mut g, 0, catalog::veil_of_summer());
    let here = ready(&mut g, 0, bear());
    assert!(cast_x(&mut g, veil, &[], None, None));
    let late = ready(&mut g, 0, bear());
    assert!(has(&g, here, Keyword::HexproofFromColor(crabomination::mana::Color::Black)));
    assert!(!has(&g, late, Keyword::HexproofFromColor(crabomination::mana::Color::Black)));
}

/// "Spells that target a Merfolk you control cost {2} more" is one tax however many it targets
/// (Kopala's ruling); Callaphe's permanents each have the ability.
#[test]
fn a_targeting_tax_is_charged_once() {
    // {2} once, {1} twice.
    for (taxer, other) in [
        (catalog::kopala_warden_of_waves(), catalog::merfolk_of_the_pearl_trident()),
        (catalog::callaphe_beloved_of_the_sea(), bear()),
    ] {
        let name = taxer.name;
        let mut g = pod(2);
        let taxer = ready(&mut g, 1, taxer);
        let other = ready(&mut g, 1, other);
        let spend = |mana: u32| {
            let mut g = g.clone();
            let id = hand(&mut g, 0, catalog::arc_lightning()); // {2}{R}
            g.priority.player_with_priority = 0;
            g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
            g.players[0].mana_pool.add_colorless(mana);
            g.perform_action(GameAction::CastSpell {
                card_id: id,
                target: Some(perm(taxer)),
                additional_targets: vec![perm(other)],
                mode: None,
                x_value: None,
            })
            .is_ok()
        };
        assert!(!spend(3) && spend(4), "{name}");
    }
}

/// The Chain Veil changes the rules of the turn: a planeswalker that arrives later has its extra use.
#[test]
fn the_chain_veil_reaches_later_planeswalkers() {
    let mut g = pod(2);
    let veil = ready(&mut g, 0, catalog::the_chain_veil());
    assert!(activate(&mut g, veil, 0, &[]));
    let walker = ready(&mut g, 0, catalog::dihada_binder_of_wills());
    let plus = |g: &mut GameState| {
        let act = GameAction::ActivateLoyaltyAbility { card_id: walker, ability_index: 0, target: None, x_value: None };
        let ok = g.perform_action(act).is_ok();
        drain_stack(g);
        ok
    };
    assert!(plus(&mut g) && plus(&mut g) && !plus(&mut g));
}

/// Teferi's lock holds inside a resolution too: an opponent may cast nothing "without paying".
#[test]
fn teferis_lock_holds_mid_resolution() {
    use crabomination::card::Zone;
    use crabomination::effect::Selector;
    for locked in [false, true] {
        let mut g = pod(2);
        if locked {
            ready(&mut g, 1, catalog::teferi_mage_of_zhalfir());
        }
        let card = g.add_card_to_exile(0, catalog::divination());
        let had = cards(&g, 0);
        script(&mut g, [yes()]);
        let free = Effect::CastWithoutPayingImmediate {
            what: Selector::This,
            source_zone: Zone::Exile,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: false,
        };
        resolve(&mut g, &free, card, 0);
        assert_eq!(cards(&g, 0), if locked { had } else { had + 2 }, "{locked}");
    }
}

/// Shielding Plax and Canopy Cover keep out the opponents of the Aura's controller, not of the
/// creature's: on an opponent's creature, its own controller can't target it and you can.
#[test]
fn an_auras_shield_is_its_controllers() {
    for aura in [catalog::shielding_plax(), catalog::canopy_cover()] {
        let name = aura.name;
        let mut g = pod(2);
        let theirs = ready(&mut g, 1, bear());
        cast(&mut g, aura, &[perm(theirs)]);
        assert!(legal(&g, catalog::lightning_bolt(), &[perm(theirs)]), "{name}");
        assert!(g.check_target_legality(&perm(theirs), 1).is_err(), "{name}");
    }
}
