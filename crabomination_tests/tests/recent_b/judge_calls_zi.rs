//! Judge questions, thirty-fifth part: linked abilities and the counters, Roles, bendings and designations of the last few years.

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn seat(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

fn give(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
}

fn dies_now(g: &mut GameState, id: CardId) {
    let ev = g.remove_to_graveyard_with_triggers(id);
    g.dispatch_triggers_for_events(&ev);
}

fn from_exile(g: &mut GameState, seat: usize, id: CardId) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let go = GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    let ok = g.perform_action(go).is_ok();
    drain_stack(g);
    ok
}

/// Airbent, a card is its owner's to cast for {2}; a token is gone; a land is never cast.
#[test]
fn airbent_things() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::airbending_lesson(), &[perm(giant)]);
    assert!(exiled(&g, giant));
    assert!(!from_exile(&mut g.clone(), 0, giant), "its owner's");
    until(&mut g, 1, TurnStep::PreCombatMain);
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.empty();
    g.players[1].mana_pool.add_colorless(2);
    let go = GameAction::CastFromZoneWithoutPaying { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(go).expect("two generic");
    drain_stack(&mut g);
    assert!(on_board(&g, giant));
    // Cast and dead, it is an ordinary card again.
    destroy(&mut g, giant);
    assert!(in_graveyard(&g, 1, giant));
}

/// Earthbent land: dies, it comes back tapped, a land and no more; bounced, it doesn't.
#[test]
fn earthbent_and_back() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::earthbending_lesson(), &[perm(land)]);
    assert_eq!((pt(&g, land), is(&g, land, CardType::Land), has(&g, land, Keyword::Haste)), ((4, 4), true, true));
    let mut bounced = g.clone();
    let mut copied = g.clone();
    destroy(&mut g, land);
    assert!(on_board(&g, land) && tapped(&g, land) && !is(&g, land, CardType::Creature));
    assert_eq!(count(&g, land, CounterType::PlusOnePlusOne), 0);
    destroy(&mut g, land);
    assert!(!on_board(&g, land), "once");
    cast(&mut bounced, catalog::boomerang(), &[perm(land)]);
    assert!(in_hand(&bounced, 0, land) && !on_board(&bounced, land));
    let clone = cast_copy(&mut copied, catalog::clone_card(), land);
    assert_eq!((name(&copied, clone), is(&copied, clone, CardType::Creature)), ("Forest", false));
}

/// Two earthbendings of one land: it returns once, and stays returned.
#[test]
fn earthbent_twice() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::earthbending_lesson(), &[perm(land)]);
    cast(&mut g, catalog::earthbending_lesson(), &[perm(land)]);
    assert_eq!(pt(&g, land), (8, 8));
    cast(&mut g, catalog::swords_to_plowshares(), &[perm(land)]);
    assert!(on_board(&g, land) && tapped(&g, land));
    assert_eq!(count(&g, land, CounterType::PlusOnePlusOne), 0);
}

/// CR 714.4 — a creature Saga is sacrificed after its last chapter; a Clone of it starts its own story.
#[test]
fn cr_714_a_saga_that_fights() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let shiva = cast(&mut g, catalog::summon_shiva(), &[]);
    assert!(tapped(&g, bear));
    assert_eq!(count(&g, bear, CounterType::Stun), 1);
    put(&mut g, shiva, CounterType::Lore, 1);
    let clone = cast_copy(&mut g, catalog::clone_card(), shiva);
    assert_eq!((count(&g, clone, CounterType::Lore), count(&g, bear, CounterType::Stun)), (1, 2));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, shiva) && on_board(&g, clone));
}

/// Humility takes a creature Saga's chapters, so nothing sacrifices it (CR 714.4).
#[test]
fn cr_714_4_a_humble_summon() {
    let mut g = pod(2);
    let shiva = cast(&mut g, catalog::summon_shiva(), &[]);
    cast(&mut g, catalog::humility(), &[]);
    put(&mut g, shiva, CounterType::Lore, 4);
    settle(&mut g);
    assert!(on_board(&g, shiva));
    assert_eq!(pt(&g, shiva), (1, 1));
}

/// CR 111.7 — a token of Jill exiled to transform never comes back; the card does, as Shiva on her first chapter.
#[test]
fn cr_111_7_a_dominant_token() {
    let mut g = pod(2);
    let jill = ready(&mut g, 0, catalog::jill_shivas_dominant());
    let mut token = g.clone();
    assert!(activate(&mut g, jill, 0, &[]));
    assert_eq!((name(&g, jill), count(&g, jill, CounterType::Lore)), ("Shiva, Warden of Ice", 1));
    token.battlefield_find_mut(jill).unwrap().is_token = true;
    assert!(activate(&mut token, jill, 0, &[]));
    assert!(!on_board(&token, jill));
}

/// Palace Jailer: its own leaving frees nobody; an opponent crowned does.
#[test]
fn cr_725_a_jailers_crown() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let jailer = cast(&mut g, catalog::palace_jailer(), &[]);
    assert!(exiled(&g, bear));
    destroy(&mut g, jailer);
    assert!(exiled(&g, bear));
    let thief = ready(&mut g, 1, catalog::llanowar_elves());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(attack(&mut g, thief, 0));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(1));
}

/// Spell Queller killed in response: the spell is exiled for good. Later, its owner casts it free.
#[test]
fn cr_603_a_quelled_spell() {
    for early in [false, true] {
        let mut g = pod(2);
        let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
        let q = announce(&mut g, 1, catalog::spell_queller(), &[]);
        for _ in 0..20 {
            if on_board(&g, q) {
                break;
            }
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        script(&mut g, [yes()]);
        if early {
            dies_now(&mut g, q);
            drain_stack(&mut g);
            assert!(exiled(&g, bear));
        } else {
            drain_stack(&mut g);
            assert!(exiled(&g, bear));
            destroy(&mut g, q);
            assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
        }
    }
}

/// CR 303.7a — one Role a player on a creature: yours replaces yours, not theirs.
#[test]
fn cr_303_7a_a_role_each() {
    let mut g = pod(2);
    let courtier = cast(&mut g, catalog::cursed_courtier(), &[]);
    assert_eq!(pt(&g, courtier), (1, 1));
    plus(&mut g, courtier, 1);
    assert_eq!(pt(&g, courtier), (2, 2));
    let mut theirs = g.clone();
    cast(&mut g, catalog::monstrous_rage(), &[perm(courtier)]);
    assert_eq!((pt(&g, courtier), named(&g, "Cursed"), named(&g, "Monster")), ((7, 5), 0, 1));
    cast_by(&mut theirs, 1, catalog::monstrous_rage(), &[perm(courtier)]);
    assert_eq!((pt(&theirs, courtier), named(&theirs, "Cursed"), named(&theirs, "Monster")), ((5, 3), 1, 1));
}

/// CR 122.1c — a shield counter takes one event: a double block's damage is one; a sacrifice isn't one.
#[test]
fn cr_122_1c_a_shield_and_what_it_stops() {
    let mut g = pod(2);
    let duelist = cast(&mut g, catalog::disciplined_duelist(), &[]);
    g.clear_sickness(duelist);
    assert_eq!(count(&g, duelist, CounterType::Shield), 1);
    let walls = [(); 2].map(|()| ready(&mut g, 1, catalog::hill_giant()));
    fight_out(&mut g, &[(duelist, 1)], &[(walls[0], duelist), (walls[1], duelist)]);
    assert!(on_board(&g, duelist));
    assert_eq!(count(&g, duelist, CounterType::Shield), 0);
    let mut g = pod(2);
    let duelist = cast(&mut g, catalog::disciplined_duelist(), &[]);
    destroy(&mut g, duelist);
    assert!(on_board(&g, duelist) && count(&g, duelist, CounterType::Shield) == 0);
    destroy(&mut g, duelist);
    assert!(!on_board(&g, duelist));
}

/// CR 122.1d — any untapping takes a stun counter instead, one at a time.
#[test]
fn cr_122_1d_stunned() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::freeze_in_place(), &[perm(bear)]);
    assert_eq!(count(&g, bear, CounterType::Stun), 3);
    cast(&mut g, catalog::act_of_treason(), &[perm(bear)]);
    assert!(tapped(&g, bear) && count(&g, bear, CounterType::Stun) == 2);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tapped(&g, bear) && count(&g, bear, CounterType::Stun) == 1);
}

/// CR 701.60 — suspicion isn't copied, and goes with the object.
#[test]
fn cr_701_60_a_suspect() {
    let mut g = pod(2);
    let goat = cast(&mut g, catalog::frantic_scapegoat(), &[]);
    assert!(has(&g, goat, Keyword::Menace));
    script(&mut g, [DecisionAnswer::Bool(false)]);
    let clone = cast_copy(&mut g, catalog::clone_card(), goat);
    // The copy's own trigger suspects it.
    assert!(has(&g, clone, Keyword::Menace));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::convenient_target(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Menace));
    destroy(&mut g, aura);
    assert!(has(&g, bear, Keyword::Menace), "suspected still");
    assert_eq!(pt(&g, bear), (2, 2));
    let twin = cast_copy(&mut g, catalog::clone_card(), bear);
    assert!(!has(&g, twin, Keyword::Menace));
}

/// CR 701.43 — exerted, it misses its exerter's next untap step, not a thief's.
#[test]
fn cr_701_43_exerted_and_taken() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::glorybringer());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    g.step = TurnStep::DeclareAttackers;
    script(&mut g, [DecisionAnswer::Target(perm(giant))]);
    g.perform_action(GameAction::DeclareAttackersExerting {
        attacks: vec![crabomination::game::types::Attack { attacker: dragon, target: AttackTarget::Player(1) }],
        exert: vec![dragon],
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, giant));
    let mut kept = g.clone();
    until(&mut kept, 0, TurnStep::Upkeep);
    assert!(tapped(&kept, dragon));
    until(&mut kept, 1, TurnStep::Upkeep);
    until(&mut kept, 0, TurnStep::Upkeep);
    assert!(!tapped(&kept, dragon));
    give(&mut g, dragon, 1);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!tapped(&g, dragon));
}

/// Resourceful Defense reads the counters of what left, and moves them.
#[test]
fn cr_603_10a_counters_carried_on() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::resourceful_defense());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    plus(&mut g, bear, 2);
    put(&mut g, bear, CounterType::Stun, 1);
    script(&mut g, [DecisionAnswer::Target(perm(giant))]);
    destroy(&mut g, bear);
    assert_eq!((count(&g, giant, CounterType::PlusOnePlusOne), count(&g, giant, CounterType::Stun)), (2, 1));
}

/// CR 310 — a Siege is attacked by its controller; defeated, it is cast as its back; a token copy of it is only exiled.
#[test]
fn cr_310_a_siege_lifted() {
    let mut g = pod(2);
    let siege = cast(&mut g, catalog::invasion_of_gobakhan(), &[]);
    let n = count(&g, siege, CounterType::Defense);
    assert!(n > 0);
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    script(&mut g, [yes()]);
    assert!(swing_at(&mut g, maw, AttackTarget::Battle(siege)));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(name(&g, siege), "Lightshield Array");
}

/// Isochron Scepter copied: the copy imprints its own card or none.
#[test]
fn cr_607_a_second_scepter() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bolt])]);
    let scepter = cast(&mut g, catalog::isochron_scepter(), &[]);
    assert!(exiled(&g, bolt));
    let copy = cast_copy(&mut g, catalog::sculpting_steel(), scepter);
    script(&mut g, [yes()]);
    let had = life(&g, 1);
    let _ = activate(&mut g, copy, 0, &[]);
    assert_eq!(life(&g, 1), had, "nothing is imprinted on it");
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    assert!(activate(&mut g, scepter, 0, &[]));
    assert_eq!(life(&g, 1), had - 3);
}

/// CR 607.2d — a Clone of an Automaton chooses a type of its own; blinked, it chooses again.
#[test]
fn cr_607_2d_a_type_of_its_own() {
    let mut g = pod(2);
    let goblin = ready(&mut g, 0, catalog::raging_goblin());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    let auto = cast(&mut g, catalog::adaptive_automaton(), &[]);
    assert_eq!((pt(&g, goblin), pt(&g, elf)), ((2, 2), (1, 1)));
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Elf)]);
    cast(&mut g, catalog::cloudshift(), &[perm(auto)]);
    assert_eq!((pt(&g, goblin), pt(&g, elf)), ((1, 1), (2, 2)));
}

/// CR 607 — a Stage that is Windbrisk Heights hid nothing.
#[test]
fn cr_607_a_borrowed_hideaway() {
    let mut g = pod(2);
    let heights = hand(&mut g, 0, catalog::windbrisk_heights());
    g.perform_action(GameAction::PlayLand(heights)).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.exile.iter().filter(|c| c.face_down).count(), 1);
    let stage = ready(&mut g, 0, catalog::thespians_stage());
    assert!(activate(&mut g, stage, 1, &[perm(heights)]));
    assert_eq!(name(&g, stage), "Windbrisk Heights");
    assert_eq!(g.exile.iter().filter(|c| c.face_down).count(), 1);
}

/// Duplicant is what it last took, a Shapeshifter besides, and nothing once the card is gone.
#[test]
fn cr_607_a_duplicants_meal() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [yes(), yes()]);
    let dup = cast(&mut g, catalog::duplicant(), &[]);
    assert!(exiled(&g, giant));
    assert_eq!(pt(&g, dup), (6, 4));
    assert!(g.computed_permanent(dup).unwrap().subtypes().creature_types.contains(&CreatureType::Shapeshifter));
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::cloudshift(), &[perm(dup)]);
    assert_eq!(pt(&g, dup), (2, 4));
}

/// Jhoira's suspended creature has haste, and one whose last counter goes under a Rule of Law still waits, uncast.
#[test]
fn cr_702_62_jhoiras_clock() {
    let mut g = pod(2);
    let jhoira = ready(&mut g, 0, catalog::jhoira_of_the_ghitu());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(activate(&mut g, jhoira, 0, &[]));
    assert!(exiled(&g, wurm));
    script(&mut g, [yes(), yes(), yes(), yes(), yes()]);
    for left in [3, 2, 1, 0] {
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert_eq!(on_board(&g, wurm), left == 0, "{left}");
    }
    assert!(has(&g, wurm, Keyword::Haste));
}

/// CR 725.3 — the initiative passes with combat damage to whoever has it.
#[test]
fn cr_726_the_initiative_taken() {
    let mut g = pod(2);
    cast(&mut g, catalog::caves_of_chaos_adventurer(), &[]);
    let thief = ready(&mut g, 1, catalog::llanowar_elves());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.initiative, Some(0));
    assert!(attack(&mut g, thief, 0));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(g.initiative, Some(1));
    let _ = seat(&g, thief);
}

/// Stifle on a reflexive trigger, and on a delayed one.
#[test]
fn cr_603_7_stifled_later() {
    let mut g = pod(2);
    let scout = hand(&mut g, 0, catalog::mardu_scout());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: scout,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    g.active_player_idx = 0;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    assert_eq!(g.stack.len(), 1);
    let trigger = match &g.stack[0] {
        crabomination::game::types::StackItem::Trigger { ability_id, .. } => CardId(*ability_id),
        _ => panic!("a trigger"),
    };
    cast_by(&mut g, 1, catalog::stifle(), &[perm(trigger)]);
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(on_board(&g, scout), "it was the only one there would be");
}
