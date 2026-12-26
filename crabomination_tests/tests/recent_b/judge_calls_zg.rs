//! Judge questions, thirty-third part: what a new mechanic leaves on a permanent, blinked, copied, bounced and stolen.

use crabomination::card::{CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

/// Its alternative cost (warp, blitz, evoke), left on the stack.
fn alt(g: &mut GameState, id: CardId, target: Option<Target>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .inspect_err(|e| eprintln!("{e:?}"))
    .is_ok()
}

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn free(id: CardId) -> GameAction {
    GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }
}

#[test]
fn cr_702_185_warped_and_then() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::susurian_voidborn());
    assert!(alt(&mut g, id, None));
    drain_stack(&mut g);
    // Blinked, it is a new object nobody warped.
    let mut blinked = g.clone();
    cast(&mut blinked, catalog::cloudshift(), &[perm(id)]);
    until(&mut blinked, 1, TurnStep::Upkeep);
    assert!(on_board(&blinked, id));
    // Copied, the copy isn't warped either.
    let clone = cast_copy(&mut g, catalog::clone_card(), id);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert!(exiled(&g, id) && on_board(&g, clone));
    // On a later turn it is cast from exile for its mana cost; not this turn.
    g.step = TurnStep::PostCombatMain;
    assert!(!act(&mut g.clone(), free(id)));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(act(&mut g, free(id)));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, id), "cast the ordinary way, it stays");
}

#[test]
fn cr_702_185_a_warped_hellkite_changes_hands() {
    // The exile at the end step follows it to whoever controls it, and it is its owner's to recast.
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::nova_hellkite());
    assert!(alt(&mut g, id, None));
    drain_stack(&mut g);
    let steal = Effect::GainControl { what: Selector::This, to: None, duration: crabomination::effect::Duration::Permanent };
    resolve(&mut g, &steal, id, 1);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert!(exiled(&g, id));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(act(&mut g, free(id)));
}

#[test]
fn cr_702_184_a_station_and_its_crew() {
    let mut g = pod(2);
    let ship = ready(&mut g, 0, catalog::uthros_research_craft());
    // One that came this turn may be tapped for it (no {T} of its own).
    let sick = g.add_card_to_battlefield(0, catalog::colossal_dreadmaw());
    assert!(!is(&g, ship, CardType::Creature));
    assert!(activate(&mut g, ship, 0, &[]));
    assert!(tapped(&g, sick));
    assert_eq!(count(&g, ship, CounterType::Charge), 6);
    assert!(!is(&g, ship, CardType::Creature));
    let other = g.add_card_to_battlefield(0, catalog::colossal_dreadmaw());
    assert!(activate(&mut g, ship, 0, &[]));
    assert!(tapped(&g, other) && is(&g, ship, CardType::Creature) && flying(&g, ship));
    // A copy of it has no counters, and is a bare artifact.
    let copy = cast_copy(&mut g, catalog::copy_artifact(), ship);
    assert!(!is(&g, copy, CardType::Creature));
    assert_eq!(count(&g, copy, CounterType::Charge), 0);
}

#[test]
fn cr_702_177_an_exhausted_loot() {
    let mut g = pod(2);
    let loot = ready(&mut g, 0, catalog::loot_the_pathfinder());
    assert!(activate(&mut g, loot, 1, &[]));
    g.battlefield_find_mut(loot).unwrap().tapped = false;
    assert!(!activate(&mut g, loot, 1, &[]));
    // A new object, a new chance.
    cast(&mut g, catalog::cloudshift(), &[perm(loot)]);
    assert!(activate(&mut g, loot, 1, &[]), "haste");
}

#[test]
fn cr_702_177_exhaust_outlasts_the_turn_and_a_theft() {
    let mut g = pod(2);
    let loot = ready(&mut g, 0, catalog::loot_the_pathfinder());
    assert!(activate(&mut g, loot, 1, &[]));
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(!tapped(&g, loot));
    assert!(!activate(&mut g, loot, 1, &[]));
    assert!(activate(&mut g, loot, 2, &[Target::Player(1)]));
}

#[test]
fn cr_702_175_offspring_of_the_departed() {
    let mut g = pod(2);
    let mouse = hand(&mut g, 0, catalog::iridescent_vinelasher());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id: mouse, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while !on_board(&g, mouse) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1);
    // Gone in response: the token copies it as it last was.
    let ev = g.remove_to_graveyard_with_triggers(mouse);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    let kid = tokens(&g, 0);
    assert_eq!(kid.len(), 1);
    assert_eq!((pt(&g, kid[0]), name(&g, kid[0])), ((1, 1), "Iridescent Vinelasher"));
    // Copied again, the token is a 1/1 still (CR 707.2), and nothing is paid for it.
    cast(&mut g, catalog::cackling_counterpart(), &[perm(kid[0])]);
    assert_eq!(tokens(&g, 0).iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(1, 1), (1, 1)]);
}

#[test]
fn cr_702_174_a_gift_before_the_spell() {
    // Promised, both cards come back and the opponent draws; countered, nobody does.
    for countered in [false, true] {
        let mut g = pod(2);
        let a = bury(&mut g, 0, catalog::grizzly_bears());
        let b = bury(&mut g, 0, catalog::forest());
        let id = hand(&mut g, 0, catalog::peerless_recycling());
        flood(&mut g, 0);
        let held = cards(&g, 1);
        g.perform_action(GameAction::CastGift {
            card_id: id,
            target: Some(perm(a)),
            additional_targets: vec![perm(b)],
            mode: None,
            x_value: None,
        })
        .unwrap();
        if countered {
            cast_by(&mut g, 1, catalog::counterspell(), &[perm(id)]);
        }
        drain_stack(&mut g);
        assert_eq!(cards(&g, 1) - held, usize::from(!countered));
        assert_eq!((in_hand(&g, 0, a), in_hand(&g, 0, b)), (!countered, !countered));
    }
}

#[test]
fn cr_702_170_a_plot_ripens() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::slickshot_show_off());
    assert!(act(&mut g, GameAction::Plot { card_id: id }));
    assert!(exiled(&g, id));
    let go = GameAction::CastPlotted { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(!act(&mut g.clone(), go.clone()), "not the turn it was plotted");
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(!act(&mut g.clone(), go.clone()), "a sorcery's timing");
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(act(&mut g, go));
    assert!(attack(&mut g, id, 1), "haste");
}

#[test]
fn cr_702_171_a_saddle_is_the_mounts_alone() {
    let mut g = pod(2);
    let mount = ready(&mut g, 0, catalog::quilled_charger());
    let rider = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(act(&mut g, GameAction::Saddle { mount, creatures: vec![rider] }), "a sick rider will do");
    let clone = cast_copy(&mut g, catalog::clone_card(), mount);
    g.clear_sickness(clone);
    assert!(attack_all(&mut g, &[(mount, 1), (clone, 1)]));
    drain_stack(&mut g);
    assert_eq!((pt(&g, mount), pt(&g, clone)), ((5, 5), (4, 3)));
}

#[test]
fn cr_702_152_blitz_and_a_copy() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::mezzio_mugger());
    assert!(alt(&mut g, id, None));
    drain_stack(&mut g);
    assert!(has(&g, id, Keyword::Haste));
    let clone = cast_copy(&mut g, catalog::clone_card(), id);
    assert!(!has(&g, clone, Keyword::Haste));
    let held = cards(&g, 0);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, id) && on_board(&g, clone));
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_702_152_blitzed_and_stolen() {
    // The one who controls it as the end step comes can't be made to sacrifice it by another's trigger.
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::mezzio_mugger());
    assert!(alt(&mut g, id, None));
    drain_stack(&mut g);
    let steal = Effect::GainControl { what: Selector::This, to: None, duration: crabomination::effect::Duration::Permanent };
    resolve(&mut g, &steal, id, 1);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert!(on_board(&g, id));
    // It still draws as it dies: its controller then.
    let held = cards(&g, 1);
    destroy(&mut g, id);
    assert_eq!(cards(&g, 1), held + 1);
}

#[test]
fn cr_701_50_connives_from_beyond() {
    // CR 701.50c — gone from the battlefield it still connives: a draw and a discard, no counter.
    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::ledger_shredder());
    let land = hand(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::life_burst(), &[Target::Player(0)]);
    let shock = announce(&mut g, 0, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(g.stack.len(), 2);
    let ev = g.remove_to_graveyard_with_triggers(bird);
    g.dispatch_triggers_for_events(&ev);
    script(&mut g, [DecisionAnswer::Cards(vec![land])]);
    let held = cards(&g, 0);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held);
    assert!(in_graveyard(&g, 0, land) && in_graveyard(&g, 0, shock));
}

#[test]
fn cr_702_154_only_an_idle_hand_enlists() {
    let mut g = pod(2);
    let guard = ready(&mut g, 0, catalog::guardian_of_new_benalia());
    let sick = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![sick])]);
    assert!(attack(&mut g, guard, 1));
    assert_eq!(pt(&g, guard), (2, 2));
    assert!(!tapped(&g, sick));
}

#[test]
fn cr_702_155_read_ahead() {
    // Skipped chapters don't trigger; a proliferated one does.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(3)]);
    let saga = cast(&mut g, catalog::the_elder_dragon_war(), &[]);
    assert!(on_board(&g, bear), "chapter one was skipped");
    assert_eq!(named(&g, "Dragon"), 1);
    assert!(!on_board(&g, saga));
}

#[test]
fn cr_702_151_blades_attached_and_copied() {
    let mut g = pod(2);
    let blades = ready(&mut g, 0, catalog::lizard_blades());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(act(&mut g, GameAction::Reconfigure { equipment: blades, target: Some(bear) }));
    assert!(!is(&g, blades, CardType::Creature) && has(&g, bear, Keyword::DoubleStrike));
    let copy = cast_copy(&mut g, catalog::copy_artifact(), blades);
    assert!(is(&g, copy, CardType::Creature), "the copy is attached to nothing");
    destroy(&mut g, bear);
    assert!(is(&g, blades, CardType::Creature));
}

#[test]
fn cr_702_165_backup_and_a_bear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let val = cast(&mut g, catalog::boon_bringer_valkyrie(), &[]);
    assert_eq!((pt(&g, bear), pt(&g, val)), ((3, 3), (4, 4)));
    assert!(flying(&g, bear) && has(&g, bear, Keyword::Lifelink));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!flying(&g, bear));
    assert_eq!(pt(&g, bear), (3, 3));
}

#[test]
fn cr_701_53_an_incubator_and_its_copy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::chrome_host_seedshark());
    cast(&mut g, catalog::counsel_of_the_soratami(), &[]);
    let egg = tokens(&g, 0)[0];
    assert_eq!(count(&g, egg, CounterType::PlusOnePlusOne), 3);
    assert!(activate(&mut g, egg, 0, &[]));
    assert_eq!(pt(&g, egg), (3, 3));
    // A token copy of the hatched one is a double-faced 0/0: gone.
    cast(&mut g, catalog::cackling_counterpart(), &[perm(egg)]);
    assert_eq!(tokens(&g, 0).len(), 2, "the egg and the one Counterpart's own cast incubated");
}

#[test]
fn cr_702_179_speed_goes_up_once_a_turn() {
    let mut g = pod(2);
    cast(&mut g, catalog::risen_necroregent(), &[]);
    assert_eq!(g.players[0].speed, 1);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(g.players[0].speed, 2);
    // Not on another player's turn.
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(g.players[0].speed, 2);
}

#[test]
fn cr_702_180_a_harmonized_breath() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::channeled_dragonfire());
    let maw = g.add_card_to_battlefield(0, catalog::colossal_dreadmaw());
    for c in [crabomination::mana::Color::Red; 2] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastHarmonize {
        card_id: id,
        tap_creature: Some(maw),
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("six power covers five generic");
    drain_stack(&mut g);
    assert!(exiled(&g, id) && tapped(&g, maw));
    assert_eq!(life(&g, 1), 18);
}

#[test]
fn cr_702_181_mobilized_and_left_behind() {
    // The Warriors go at the end step though the Packbeasts have died; one stolen isn't theirs to sacrifice.
    let mut g = pod(2);
    let beasts = ready(&mut g, 0, catalog::dalkovan_packbeasts());
    assert!(attack(&mut g, beasts, 1));
    let warriors = tokens(&g, 0);
    assert_eq!(warriors.len(), 3);
    assert!(warriors.iter().all(|&w| tapped(&g, w)));
    destroy(&mut g, beasts);
    let steal = Effect::GainControl { what: Selector::This, to: None, duration: crabomination::effect::Duration::Permanent };
    resolve(&mut g, &steal, warriors[0], 1);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (0, 1));
}

#[test]
fn cr_701_63_a_nurturer_gone_endures() {
    // CR 701.63: with no permanent to put it on, the Spirit is all there is.
    let mut g = pod(2);
    let id = announce(&mut g, 0, catalog::kin_tree_nurturer(), &[]);
    while !on_board(&g, id) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let ev = g.remove_to_graveyard_with_triggers(id);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Spirit"), 1);
}

#[test]
fn cr_702_167_a_crafted_net() {
    let mut g = pod(2);
    let net = ready(&mut g, 0, catalog::braided_net());
    put(&mut g, net, CounterType::Net, 3);
    ready(&mut g, 0, catalog::ornithopter());
    assert!(activate(&mut g, net, 1, &[]));
    assert_eq!((name(&g, net), count(&g, net, CounterType::Net)), ("Braided Quipu", 0), "a new object");
    cast(&mut g, catalog::boomerang(), &[perm(net)]);
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == net).unwrap().definition.name, "Braided Net");
}

#[test]
fn cr_702_a_rescue_after_combat() {
    // Survival asks at the second main phase whether it is tapped, and again on resolution.
    let mut g = pod(2);
    let kona = ready(&mut g, 0, catalog::kona_rescue_beastie());
    let maw = hand(&mut g, 0, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Cards(vec![maw])]);
    fight_out(&mut g, &[(kona, 1)], &[]);
    drain_stack(&mut g);
    assert!(on_board(&g, maw));
}

#[test]
fn a_wrong_return() {
    // Come Back Wrong: a token leaves no card; a card is yours till your next end step.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::come_back_wrong(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 1, bear), "this turn's end step is your next one");
    until(&mut g, 0, TurnStep::PreCombatMain);
    let token = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(token).unwrap().is_token = true;
    cast(&mut g, catalog::come_back_wrong(), &[perm(token)]);
    assert!(!on_board(&g, token));
}
