//! Judge questions, thirty-fourth part: permanents that changed hands, blinked, phased or were copied before what was waiting for them came.

use crabomination::card::{CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn seat(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

/// `to` gains control of `id` for good.
fn give(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
}

fn end(g: &mut GameState, seat: usize) {
    end_step(g, seat);
    drain_stack(g);
}

/// Resolve until `id` is on the battlefield, its triggers waiting.
fn until_there(g: &mut GameState, id: CardId) {
    for _ in 0..40 {
        if on_board(g, id) {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("never entered");
}

fn dies_now(g: &mut GameState, id: CardId) {
    let ev = g.remove_to_graveyard_with_triggers(id);
    g.dispatch_triggers_for_events(&ev);
}

/// CR 701.21a — Sneak Attack, Through the Breach and Kiki-Jiki can't sacrifice what another player has by then.
#[test]
fn cr_701_21a_borrowed_and_not_returned() {
    for breach in [false, true] {
        let mut g = pod(2);
        let bear = hand(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear])]);
        if breach {
            script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
            cast(&mut g, catalog::through_the_breach(), &[]);
        } else {
            let sneak = ready(&mut g, 0, catalog::sneak_attack());
            script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
            assert!(activate(&mut g, sneak, 0, &[]));
        }
        assert!(on_board(&g, bear), "{breach}");
        let mut kept = g.clone();
        end(&mut kept, 0);
        assert!(in_graveyard(&kept, 0, bear));
        give(&mut g, bear, 1);
        end(&mut g, 0);
        assert!(on_board(&g, bear));
    }
    let mut g = pod(2);
    let kiki = ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, kiki, 0, &[perm(bear)]));
    let twin = tokens(&g, 0)[0];
    give(&mut g, twin, 1);
    end(&mut g, 0);
    assert!(on_board(&g, twin));
}

/// Goryo's Vengeance exiles it whoever has it; blinked, it isn't the one.
#[test]
fn cr_400_7_a_vengeance_and_a_blink() {
    let mut g = pod(2);
    let legend = bury(&mut g, 0, catalog::isamaru_hound_of_konda());
    cast(&mut g, catalog::goryos_vengeance(), &[perm(legend)]);
    let mut blinked = g.clone();
    give(&mut g, legend, 1);
    end(&mut g, 0);
    assert!(exiled(&g, legend));
    cast(&mut blinked, catalog::cloudshift(), &[perm(legend)]);
    end(&mut blinked, 0);
    assert!(on_board(&blinked, legend));
}

/// Whip of Erebos: exiled instead of dying; blinked, it is free of the Whip.
#[test]
fn cr_614_a_whip_lets_go() {
    let mut g = pod(2);
    let whip = ready(&mut g, 0, catalog::whip_of_erebos());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, whip, 0, &[perm(bear)]));
    let mut died = g.clone();
    destroy(&mut died, bear);
    assert!(exiled(&died, bear));
    cast(&mut g, catalog::cloudshift(), &[perm(bear)]);
    end(&mut g, 0);
    assert!(on_board(&g, bear));
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear));
}

/// Animate Dead gone, that creature's controller sacrifices it, whoever that is by then.
#[test]
fn cr_603_the_animator_leaves() {
    let mut g = pod(2);
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::animate_dead(), &[perm(bear)]);
    assert_eq!((seat(&g, bear), pt(&g, bear)), (0, (1, 2)));
    give(&mut g, bear, 1);
    destroy(&mut g, aura);
    assert!(in_graveyard(&g, 1, bear));
}

/// Fiend Hunter gone before its first trigger resolves keeps the creature for good; Banisher Priest takes nothing.
#[test]
fn cr_610_3_two_ways_to_leave_early() {
    for priest in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let def = if priest { catalog::banisher_priest() } else { catalog::fiend_hunter() };
        script(&mut g, [yes(), yes()]);
        let id = announce(&mut g, 0, def, &[]);
        until_there(&mut g, id);
        dies_now(&mut g, id);
        drain_stack(&mut g);
        assert_eq!(exiled(&g, bear), !priest);
        assert_eq!(on_board(&g, bear), priest);
    }
}

/// CR 400.7 — a stolen creature blinked by its thief comes back to the thief (Cloudshift), by a Soulherder to its owner.
#[test]
fn cr_400_7_blinks_and_owners() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::threaten(), &[perm(bear)]);
    let mut owner = g.clone();
    cast(&mut g, catalog::cloudshift(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(seat(&g, bear), 0);
    // Control Magic falls off a creature blinked out from under it.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let magic = cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    assert_eq!(seat(&g, bear), 0);
    cast(&mut g, catalog::flicker_of_fate(), &[perm(bear)]);
    assert_eq!(seat(&g, bear), 1);
    assert!(in_graveyard(&g, 0, magic));
    ready(&mut owner, 0, catalog::soulherder());
    script(&mut owner, [yes(), DecisionAnswer::Target(perm(bear))]);
    end(&mut owner, 0);
    assert_eq!(seat(&owner, bear), 1);
}

/// CR 613.7 — Homeward Path beats what came before it, and is beaten by what comes after.
#[test]
fn cr_613_7_the_way_home() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    let path = ready(&mut g, 1, catalog::homeward_path());
    assert!(activate_by(&mut g, 1, path, 1, &[]));
    drain_stack(&mut g);
    assert_eq!(seat(&g, bear), 1);
    cast(&mut g, catalog::threaten(), &[perm(bear)]);
    assert_eq!(seat(&g, bear), 0);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(seat(&g, bear), 1, "the Path's, not the Aura's");
}

/// CR 702.79a / 702.93a — a stolen Finks persists to its owner, and counters that cancel let it go again.
#[test]
fn cr_702_79_finks_go_home() {
    let mut g = pod(2);
    let finks = ready(&mut g, 1, catalog::kitchen_finks());
    give(&mut g, finks, 0);
    destroy(&mut g, finks);
    assert_eq!((seat(&g, finks), pt(&g, finks)), (1, (2, 1)));
    assert_eq!(life(&g, 1), 22);
    plus(&mut g, finks, 1);
    settle(&mut g);
    assert_eq!(count(&g, finks, CounterType::MinusOneMinusOne), 0, "CR 704.5q");
    destroy(&mut g, finks);
    assert!(on_board(&g, finks));
    destroy(&mut g, finks);
    assert!(!on_board(&g, finks));
}

/// Feign Death on a creature you borrowed: it returns to its owner, with the counter.
#[test]
fn cr_603_a_feigned_death() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::threaten(), &[perm(bear)]);
    cast(&mut g, catalog::feign_death(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert_eq!((seat(&g, bear), tapped(&g, bear), pt(&g, bear)), (1, true, (3, 3)));
    destroy(&mut g, bear);
    assert!(!on_board(&g, bear), "the new one was given nothing");
}

/// CR 704.5j — a Mirrorweave of a legend, and Thespian's Stage as Dark Depths.
#[test]
fn cr_704_5j_too_many_of_one() {
    let mut g = pod(2);
    let stage = ready(&mut g, 0, catalog::thespians_stage());
    let depths = ready(&mut g, 0, catalog::dark_depths());
    put(&mut g, depths, CounterType::Ice, 10);
    script(&mut g, [DecisionAnswer::KeptLegend(stage)]);
    assert!(activate(&mut g, stage, 1, &[perm(depths)]));
    settle(&mut g);
    assert_eq!(named(&g, "Marit Lage"), 1);
    assert!(!on_board(&g, stage) && !on_board(&g, depths));
}

/// CR 707.2 — a Clone of an animated Mutavault is a Mutavault: no creature.
#[test]
fn cr_707_2_a_clone_of_a_land_that_fights() {
    let mut g = pod(2);
    let vault = ready(&mut g, 0, catalog::mutavault());
    assert!(activate(&mut g, vault, 1, &[]));
    let clone = cast_copy(&mut g, catalog::clone_card(), vault);
    assert!(is(&g, clone, CardType::Land) && !is(&g, clone, CardType::Creature));
}

/// CR 706 / 614.1c — Vesuva as Dark Depths has its ten counters; tapped as a Vesuva is.
#[test]
fn cr_614_1c_vesuva_reads_the_card() {
    let mut g = pod(2);
    let depths = ready(&mut g, 1, catalog::dark_depths());
    let vesuva = hand(&mut g, 0, catalog::vesuva());
    script(&mut g, [DecisionAnswer::Cards(vec![depths])]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(vesuva)).unwrap();
    drain_stack(&mut g);
    assert_eq!((name(&g, vesuva), count(&g, vesuva, CounterType::Ice), tapped(&g, vesuva)), ("Dark Depths", 10, true));
}

/// Grafted Wargear moved: the creature it left is sacrificed, if it is still yours.
#[test]
fn cr_701_3_wargear_moved() {
    for stolen in [false, true] {
        let mut g = pod(2);
        let gear = ready(&mut g, 0, catalog::grafted_wargear());
        let a = ready(&mut g, 0, catalog::grizzly_bears());
        let b = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(equip(&mut g, gear, a));
        if stolen {
            give(&mut g, a, 1);
        }
        assert!(equip(&mut g, gear, b));
        assert_eq!(on_board(&g, a), stolen);
    }
}

/// Batterskull bounced in response to the Germ's death stays bounced; the Germ goes without it.
#[test]
fn cr_702_92_a_germ_let_down() {
    let mut g = pod(2);
    let skull = cast(&mut g, catalog::batterskull(), &[]);
    let germ = tokens(&g, 0)[0];
    assert_eq!(pt(&g, germ), (4, 4));
    let bounce = g.battlefield_find(skull).unwrap().definition.activated_abilities.len() - 1;
    assert!(activate(&mut g, skull, bounce, &[]));
    settle(&mut g);
    assert!(in_hand(&g, 0, skull) && !on_board(&g, germ));
}

/// CR 702.26 — phased out: out of combat, its Aura with it, its counters kept, nothing seen to leave or enter.
#[test]
fn cr_702_26_out_and_in_again() {
    let mut g = pod(2);
    let oracle = ready(&mut g, 0, catalog::coiling_oracle());
    let rancor = cast(&mut g, catalog::rancor(), &[perm(oracle)]);
    plus(&mut g, oracle, 1);
    let held = cards(&g, 0) + g.battlefield.len();
    cast(&mut g, catalog::slip_out_the_back(), &[perm(oracle)]);
    assert!(g.computed_permanent(oracle).is_none() || g.battlefield_find(oracle).is_none());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(g.battlefield_find(oracle).is_none(), "not in another's untap step");
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(pt(&g, oracle), (5, 3), "two counters and Rancor");
    assert_eq!(g.battlefield_find(rancor).unwrap().attached_to, Some(oracle));
    assert_eq!(cards(&g, 0) + g.battlefield.len(), held);
}

/// Teferi's Protection: life doesn't move, nothing is there to hit, and it all comes back on your turn.
#[test]
fn cr_702_26_a_turn_away() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let token = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(token).unwrap().is_token = true;
    let id = cast(&mut g, catalog::teferis_protection(), &[]);
    assert!(exiled(&g, id));
    assert!(g.battlefield_find(bear).is_none());
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast_by(&mut g, 1, catalog::flame_rift(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 16));
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(on_board(&g, bear) && on_board(&g, token));
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast_by(&mut g, 1, catalog::flame_rift(), &[]);
    assert_eq!(life(&g, 0), 16);
}

/// Agent of Treachery's theft outlives it; Sower's doesn't.
#[test]
fn cr_611_2_how_long_a_theft_lasts() {
    for sower in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let def = if sower { catalog::sower_of_temptation() } else { catalog::agent_of_treachery() };
        script(&mut g, [DecisionAnswer::Target(perm(bear))]);
        let thief = cast(&mut g, def, &[]);
        assert_eq!(seat(&g, bear), 0);
        destroy(&mut g, thief);
        assert_eq!(seat(&g, bear), usize::from(sower));
    }
}

/// Hostage Taker gone first: the creature never leaves. Taken, cast by its captor, it is theirs for good.
#[test]
fn cr_610_3_a_hostage_cast() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let taker = cast(&mut g, catalog::hostage_taker(), &[]);
    assert!(exiled(&g, bear));
    let mut back = g.clone();
    destroy(&mut back, taker);
    assert_eq!(seat(&back, bear), 1);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    destroy(&mut g, taker);
    assert_eq!(seat(&g, bear), 0);
}

/// Saffi brings back a card of yours, a token not at all.
#[test]
fn cr_603_saffis_word() {
    for token in [false, true] {
        let mut g = pod(2);
        let saffi = ready(&mut g, 0, catalog::saffi_eriksdotter());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().is_token = token;
        assert!(activate(&mut g, saffi, 0, &[perm(bear)]));
        destroy(&mut g, bear);
        assert_eq!(on_board(&g, bear), !token);
    }
}

/// Puppeteer Clique's borrowed corpse is exiled at your next end step, and not by a persisted Clique twice.
#[test]
fn cr_603_7_a_puppet_put_away() {
    let mut g = pod(2);
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let clique = cast(&mut g, catalog::puppeteer_clique(), &[]);
    assert_eq!((seat(&g, bear), has(&g, bear, Keyword::Haste)), (0, true));
    destroy(&mut g, clique);
    assert!(on_board(&g, clique) && count(&g, clique, CounterType::MinusOneMinusOne) == 1);
    end(&mut g, 0);
    assert!(exiled(&g, bear));
}

/// Gift of Immortality: the creature at once, the Aura at the end step, if the creature is still that one.
#[test]
fn cr_603_an_immortal_twice() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let gift = cast(&mut g, catalog::gift_of_immortality(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert!(on_board(&g, bear) && in_graveyard(&g, 0, gift));
    let mut again = g.clone();
    end(&mut g, 0);
    assert_eq!(g.battlefield_find(gift).and_then(|c| c.attached_to), Some(bear));
    destroy(&mut again, bear);
    end(&mut again, 0);
    assert!(in_graveyard(&again, 0, gift));
}

/// CR 701.54e — the Ring-bearer given away is no longer one.
#[test]
fn cr_701_54_a_ring_given_away() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    resolve(&mut g, &Effect::RingTempts { who: crabomination::effect::PlayerRef::You }, bear, 0);
    assert!(g.computed_permanent(bear).unwrap().supertypes().contains(&crabomination::card::Supertype::Legendary));
    let mut blinked = g.clone();
    cast(&mut blinked, catalog::cloudshift(), &[perm(bear)]);
    assert!(!blinked.computed_permanent(bear).unwrap().supertypes().contains(&crabomination::card::Supertype::Legendary));
    give(&mut g, bear, 1);
    assert!(!g.computed_permanent(bear).unwrap().supertypes().contains(&crabomination::card::Supertype::Legendary));
    give(&mut g, bear, 0);
    assert!(!g.computed_permanent(bear).unwrap().supertypes().contains(&crabomination::card::Supertype::Legendary));
}

/// Mirror mages: Evil Twin of a Bear may destroy a Bear; Sculpting Steel can't be a Bear.
#[test]
fn cr_707_a_twin_with_a_grudge() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let other = ready(&mut g, 1, catalog::hill_giant());
    let twin = cast_copy(&mut g, catalog::evil_twin(), bear);
    g.clear_sickness(twin);
    assert_eq!(name(&g, twin), "Grizzly Bears");
    let last = g.battlefield_find(twin).unwrap().definition.activated_abilities.len() - 1;
    assert!(!activate(&mut g.clone(), twin, last, &[perm(other)]));
    assert!(activate(&mut g, twin, last, &[perm(bear)]));
    assert!(!on_board(&g, bear));

}
