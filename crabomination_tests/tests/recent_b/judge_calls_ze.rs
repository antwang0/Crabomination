//! Judge questions, thirty-first part: what a pile was built on comes apart as itself.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn mutate(g: &mut GameState, target: CardId, on_top: bool) -> CardId {
    let card = hand(g, 0, catalog::sea_dasher_octopus());
    flood(g, 0);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastMutate { card_id: card, target, on_top, x_value: None }).unwrap();
    drain_stack(g);
    card
}

fn lies(g: &GameState, id: CardId) -> Option<&'static str> {
    g.players[0].graveyard.iter().find(|c| c.id == id).map(|c| c.definition.name)
}

#[test]
fn cr_730_3_a_melded_pile() {
    // Three cards, over or under (pod seed 34861 game 39 lost the third).
    for on_top in [true, false] {
        for flicker in [true, false] {
            let mut g = pod(2);
            let gisela = ready(&mut g, 0, catalog::gisela_the_broken_blade());
            let bruna = ready(&mut g, 0, catalog::bruna_the_fading_light());
            end_step(&mut g, 0);
            let angel = g.battlefield.iter().find(|c| c.definition.name.starts_with("Brisela")).unwrap().id;
            let octopus = mutate(&mut g, angel, on_top);
            assert_eq!(name(&g, angel), if on_top { "Sea-Dasher Octopus" } else { "Brisela, Voice of Nightmares" });
            for id in if flicker { cast(&mut g, catalog::cloudshift(), &[perm(angel)]); [gisela, bruna, octopus] } else { destroy(&mut g, angel); [gisela, bruna, octopus] } {
                assert!(if flicker { on_board(&g, id) } else { in_graveyard(&g, 0, id) }, "{id:?} on top {on_top}");
            }
        }
    }
}

#[test]
fn cr_730_3_a_host_that_was_not_itself() {
    type Turn = fn(&mut GameState) -> (CardId, &'static str);
    let hosts: [Turn; 5] = [
        |g| {
            let delver = ready(g, 0, catalog::docent_of_perfection());
            assert!(g.battlefield_find_mut(delver).unwrap().turn_back_face_up());
            (delver, "Docent of Perfection")
        },
        |g| {
            let rat = ready(g, 0, catalog::nezumi_graverobber());
            g.battlefield_find_mut(rat).unwrap().flip().unwrap();
            (rat, "Nezumi Graverobber")
        },
        |g| {
            let angel = ready(g, 0, catalog::exalted_angel());
            g.battlefield_find_mut(angel).unwrap().turn_face_down();
            (angel, "Exalted Angel")
        },
        |g| {
            let rust = hand(g, 0, catalog::rust_goliath());
            flood(g, 0);
            g.priority.player_with_priority = 0;
            g.perform_action(GameAction::CastPrototype { card_id: rust, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
            drain_stack(g);
            assert_eq!(pt(g, rust), (3, 5));
            (rust, "Rust Goliath")
        },
        |g| {
            let bear = ready(g, 1, catalog::grizzly_bears());
            script(g, [yes(), DecisionAnswer::Target(perm(bear))]);
            let double = cast(g, catalog::stunt_double(), &[]);
            assert_eq!(name(g, double), "Grizzly Bears");
            (double, "Stunt Double")
        },
    ];
    for host in hosts {
        for on_top in [true, false] {
            let mut g = pod(2);
            let (id, printed) = host(&mut g);
            let octopus = mutate(&mut g, id, on_top);
            assert_eq!(g.battlefield_find(id).unwrap().definition.name == "Sea-Dasher Octopus", on_top, "{printed}");
            destroy(&mut g, id);
            assert_eq!((lies(&g, id), lies(&g, octopus)), (Some(printed), Some("Sea-Dasher Octopus")), "{printed}, on top {on_top}");
        }
    }
}

#[test]
fn cr_730_2_a_pile_that_became_a_copy() {
    // For the turn it is an Angel; dead that turn, it was still a Bear and an Octopus.
    for dies in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let angel = ready(&mut g, 1, catalog::serra_angel());
        let octopus = mutate(&mut g, bear, true);
        script(&mut g, [DecisionAnswer::Cards(vec![angel])]);
        cast(&mut g, catalog::cytoshape(), &[perm(bear)]);
        assert_eq!(name(&g, bear), "Serra Angel", "{}", asked(&g));
        if !dies {
            until(&mut g, 1, TurnStep::Upkeep);
            assert_eq!(name(&g, bear), "Sea-Dasher Octopus");
        }
        destroy(&mut g, bear);
        assert_eq!((lies(&g, bear), lies(&g, octopus)), (Some("Grizzly Bears"), Some("Sea-Dasher Octopus")), "dies at once {dies}");
    }
}
