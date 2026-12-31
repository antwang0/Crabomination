//! Judge questions, twenty-sixth part: tokens that copy, triggers that double, and who has lost.

use crabomination::card::{CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{Target, TurnStep};

use super::judge_kit::*;

#[test]
fn cr_614_1c_a_reflection_catches_the_next_ones() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::mystic_reflection(), &[perm(angel)]);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(named(&g, "Serra Angel"), 3, "both that enter together");
    cast(&mut g, catalog::memnite(), &[]);
    assert_eq!(named(&g, "Memnite"), 1, "only the next time");
    // The chosen creature gone, nothing becomes a copy (it uses what it last was? no: the 2021 ruling says as it exists).
    let legend = ready(&mut g, 0, catalog::thalia_guardian_of_thraben());
    assert!(!legal(&g, catalog::mystic_reflection(), &[perm(legend)]));
}

#[test]
fn cr_707_a_double_of_a_legend_and_a_walker() {
    let mut g = pod(2);
    let thalia = ready(&mut g, 0, catalog::thalia_guardian_of_thraben());
    let twin = cast_copy(&mut g, catalog::spark_double(), thalia);
    assert!(on_board(&g, thalia) && on_board(&g, twin));
    assert_eq!(pt(&g, twin), (3, 2));
    let chandra = walker(&mut g, 0, catalog::chandra_torch_of_defiance(), 2);
    let twin = cast_copy(&mut g, catalog::spark_double(), chandra);
    assert_eq!(count(&g, twin, CounterType::Loyalty), 5, "four printed and one more");
    assert!(on_board(&g, chandra));
}

#[test]
fn cr_707_a_gift_makes_a_zombie_of_it() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::god_pharaohs_gift());
    let titan = bury(&mut g, 0, catalog::elvish_visionary());
    let held = cards(&g, 0);
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![titan])]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(exiled(&g, titan), "{}", asked(&g));
    let token = tokens(&g, 0)[0];
    let c = g.computed_permanent(token).unwrap();
    assert_eq!((c.power, c.toughness, c.subtypes().creature_types.to_vec()), (4, 4, vec![CreatureType::Zombie]));
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_701_36_a_harvest_of_every_token() {
    let mut g = pod(2);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    plus(&mut g, soldier, 3);
    cast(&mut g, catalog::second_harvest(), &[]);
    assert_eq!(tokens(&g, 0).len(), 4);
    let sizes: i32 = tokens(&g, 0).iter().map(|&t| pt(&g, t).0).sum();
    assert_eq!(sizes, 4 + 3, "counters aren't copied");
}

#[test]
fn cr_603_2d_a_throne_and_a_dean() {
    // Roaming Throne doubles another Elf's trigger, not a Goblin's; the Dean only what a Wizard's entry starts.
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Elf)]);
    enters(&mut g, 0, catalog::roaming_throne());
    let held = cards(&g, 0);
    cast(&mut g, catalog::elvish_visionary(), &[]);
    assert_eq!(cards(&g, 0), held + 2);
    let mut g = pod(2);
    ready(&mut g, 0, catalog::naban_dean_of_iteration());
    let held = cards(&g, 0);
    cast(&mut g, catalog::elvish_visionary(), &[]);
    assert_eq!(cards(&g, 0), held + 1);
    ready(&mut g, 0, catalog::soul_warden());
    cast(&mut g, catalog::snapcaster_mage(), &[]);
    assert_eq!(life(&g, 0), 22);
}

#[test]
fn cr_603_a_marriage_of_draws() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    cast(&mut g, catalog::wedding_ring(), &[]);
    assert_eq!(named(&g, "Wedding Ring"), 2);
    // Seat 0's turn: seat 1's copy watches seat 0 draw.
    let held = [cards(&g, 0), cards(&g, 1)];
    draws(&mut g, 0, 2);
    assert_eq!([cards(&g, 0), cards(&g, 1)], [held[0] + 2, held[1] + 2]);
    gains(&mut g, 0, 3);
    assert_eq!([life(&g, 0), life(&g, 1)], [23, 23]);
    // Off its own turn nobody gains by it.
    draws(&mut g, 1, 1);
    assert_eq!(cards(&g, 0), held[0] + 2);
}

#[test]
fn cr_707_feldon_borrows_the_dead() {
    let mut g = pod(2);
    let feldon = ready(&mut g, 0, catalog::feldon_of_the_third_path());
    let wurm = bury(&mut g, 0, catalog::wurmcoil_engine());
    assert!(activate(&mut g, feldon, 0, &[perm(wurm)]));
    assert_eq!(named(&g, "Wurmcoil Engine"), 1);
    // Sacrificed at the end step: it dies and leaves its two Wurms.
    end_step(&mut g, 0);
    assert_eq!((named(&g, "Wurmcoil Engine"), tokens(&g, 0).len()), (0, 2));
}

#[test]
fn cr_702_79_a_cauldron_and_a_moth() {
    let mut g = pod(2);
    let cauldron = ready(&mut g, 0, catalog::cauldron_of_souls());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, cauldron, 0, &[perm(bear)]));
    destroy(&mut g, bear);
    assert_eq!(pt(&g, bear), (1, 1));
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear));
    // Broodmoth: back with a flying counter, and then for good.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::luminous_broodmoth());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(on_board(&g, bear) && flying(&g, bear));
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear));
}

#[test]
fn cr_104_3_a_mastery_that_leaves() {
    let mut g = pod(2);
    let lich = ready(&mut g, 0, catalog::lichs_mastery());
    let held = cards(&g, 0);
    gains(&mut g, 0, 3);
    assert_eq!(cards(&g, 0), held + 3);
    g.players[0].life = 1;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(!g.is_game_over());
    assert_eq!(cards(&g, 0) + usize::from(on_board(&g, lich)), held + 1, "three exiled, whatever they were");
    if on_board(&g, lich) {
        let ev = g.resolve_effect(&crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::This }, &crabomination::game::EffectContext::for_ability(lich, 0, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
        assert_eq!(g.game_over, Some(Some(1)));
    }
}

#[test]
fn cr_104_3_nine_lives_and_the_ninth() {
    let mut g = pod(2);
    let cat = ready(&mut g, 0, catalog::nine_lives());
    put(&mut g, cat, CounterType::Incarnation, 7);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((life(&g, 0), count(&g, cat, CounterType::Incarnation)), (20, 8));
    announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    while !g.is_game_over() && !g.stack.is_empty() {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(1)));
}

#[test]
fn cr_104_2_nobody_loses_to_a_persecutor() {
    let mut g = pod(2);
    let demon = ready(&mut g, 0, catalog::abyssal_persecutor());
    g.players[1].life = 1;
    cast(&mut g, catalog::lava_spike(), &[Target::Player(1)]);
    assert!(!g.is_game_over() && life(&g, 1) == -2);
    announce(&mut g, 0, catalog::fling(), &[Target::Player(1)]);
    settle_unless_over(&mut g);
    assert_eq!(g.game_over, Some(Some(0)), "sacrificed as a cost: the check before anyone acts");
    let _ = demon;
}

#[test]
fn cr_614_an_archangel_takes_the_loss() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::exquisite_archangel());
    g.players[0].life = 2;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(!g.is_game_over());
    assert!(exiled(&g, angel));
    assert_eq!(life(&g, 0), g.players[0].starting_life);
}

#[test]
fn cr_119_a_wurm_at_seven() {
    let mut g = pod(2);
    g.players[0].life = 3;
    cast(&mut g, catalog::elderscale_wurm(), &[]);
    assert_eq!(life(&g, 0), 7);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 7);
    // Losing life is not damage; and under seven it no longer helps.
    g.players[0].life = 6;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 3);
}

#[test]
fn cr_104_a_transcendent_twenty() {
    let mut g = pod(2);
    g.players[0].life = 10;
    ready(&mut g, 0, catalog::transcendence());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 13);
    announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    drain_stack(&mut g);
    announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 19);
    announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    while !g.is_game_over() && !g.stack.is_empty() {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
    settle_unless_over(&mut g);
    assert_eq!(g.game_over, Some(Some(1)), "22 is twenty or more");
}

fn settle_unless_over(g: &mut crabomination::game::GameState) {
    if g.is_game_over() {
        return;
    }
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    while !g.is_game_over() && !g.stack.is_empty() {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
}

#[test]
fn cr_603_a_phobia_of_thirteen() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::triskaidekaphobia());
    g.players[1].life = 13;
    g.players[2].life = 14;
    script(&mut g, [DecisionAnswer::Mode(1)]);
    upkeep(&mut g, 0);
    assert!(g.players[1].eliminated && !g.players[2].eliminated);
    assert!(life(&g, 2) == 13 || life(&g, 2) == 15);
}

#[test]
fn cr_104_2_four_visions() {
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::biovisionary());
    }
    let one = g.battlefield.iter().find(|c| c.definition.name == "Biovisionary").unwrap().id;
    cast_copy(&mut g, catalog::clone_card(), one);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    while !g.is_game_over() && !g.stack.is_empty() {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn cr_110_a_tyrant_takes_the_artifacts() {
    let mut g = pod(3);
    let tyrant = ready(&mut g, 0, catalog::hellkite_tyrant());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let other = ready(&mut g, 2, catalog::sol_ring());
    fight_out(&mut g, &[(tyrant, 1)], &[]);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
    assert_eq!(g.battlefield_find(other).unwrap().controller, 2);
    // For good, whatever becomes of the Tyrant.
    destroy(&mut g, tyrant);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
}

#[test]
fn cr_614_a_shield_and_a_bubble() {
    let mut g = pod(2);
    let shield = ready(&mut g, 0, catalog::force_bubble());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((life(&g, 0), count(&g, shield, CounterType::Depletion)), (20, 3));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(!on_board(&g, shield));
    assert_eq!(life(&g, 0), 20, "the excess is lost with it");
    let _ = (CardType::Creature, Keyword::Haste);
}

#[test]
fn cr_614_1a_an_emblem_of_the_trials() {
    let mut g = pod(2);
    let gideon = walker(&mut g, 0, catalog::gideon_of_the_trials(), 3);
    assert!(loyalty(&mut g, gideon, 2, None));
    g.players[0].life = 1;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(!g.is_game_over());
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(gideon)]);
    while !g.is_game_over() && !g.stack.is_empty() {
        g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(1)));
}
