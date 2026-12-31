//! `decks::playtest_i` — more Unknown Event and convention cards.

use crabomination::card::{CounterType, EnchantmentSubtype, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::format::commanders_may_pair;
use crabomination::game::{GameAction, GameState, Target, drain_stack};

use super::cmdr_kit::*;

#[test]
fn ormacar_and_its_precious() {
    assert!(commanders_may_pair(&catalog::ormacar_relic_wraith(), &catalog::the_mightstone_and_weakstone()));
    assert!(!commanders_may_pair(&catalog::ormacar_relic_wraith(), &catalog::sol_ring()));
    let mut g = pod(2);
    let wraith = ready(&mut g, 0, catalog::ormacar_relic_wraith());
    let stone = ready(&mut g, 0, catalog::the_mightstone_and_weakstone());
    assert_eq!(pt(&g, wraith), (1, 1));
    g.players[0].commanders = vec![wraith, stone];
    assert_eq!(pt(&g, wraith), (6, 6));
}

#[test]
fn critter_films_and_screens() {
    let mut g = pod(2);
    let critter = enters(&mut g, 0, catalog::critter_behind_the_camera());
    drain_stack(&mut g);
    let camera = tokens(&g, 0)[0];
    assert_eq!(g.battlefield_find(camera).unwrap().attached_to, Some(critter));
    let bolt = bury(&mut g, 1, catalog::lightning_bolt());
    g.clear_sickness(critter);
    attack(&mut g, critter, 1);
    combat(&mut g);
    drain_stack(&mut g);
    assert!(exiled(&g, bolt));
    g.battlefield_find_mut(critter).unwrap().tapped = false;
    let was = life(&g, 1);
    assert!(activate(&mut g, critter, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((was - life(&g, 1), on_board(&g, camera)), (3, false));
}

#[test]
fn the_majestic_duo_comes_in_twos() {
    let mut g = pod(2);
    let duo = enters(&mut g, 0, catalog::the_majestic_duo());
    drain_stack(&mut g);
    assert_eq!(named(&g, "The Majestic Duo"), 2);
    let twin = tokens(&g, 0)[0];
    for id in [duo, twin] {
        g.clear_sickness(id);
    }
    let mine = hand(&mut g, 0, catalog::craw_wurm());
    let theirs = hand(&mut g, 1, catalog::serra_angel());
    let held = cards(&g, 0);
    script(&mut g, [mine, theirs].map(|c| DecisionAnswer::Cards(vec![c])));
    assert!(attack_all(&mut g, &[(duo, 1), (twin, 1)]));
    combat(&mut g);
    drain_stack(&mut g);
    assert!(on_board(&g, mine) && on_board(&g, theirs));
    // One out of hand, one drawn off the twin.
    assert_eq!(cards(&g, 0), held);
}

/// One service, or all of them for a player five life behind.
#[test]
fn catch_up_mechanic_catches_up() {
    for behind in [false, true] {
        let mut g = pod(2);
        g.players[0].life = if behind { 15 } else { 16 };
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let ring = bury(&mut g, 0, catalog::sol_ring());
        on_top(&mut g, 0, catalog::ornithopter());
        enters(&mut g, 0, catalog::catch_up_mechanic());
        drain_stack(&mut g);
        let done = [
            count(&g, bear, CounterType::PlusOnePlusOne) == 2,
            in_hand(&g, 0, ring),
            g.players[0].hand.iter().any(|c| c.definition.name == "Ornithopter"),
        ];
        let services = done.iter().filter(|d| **d).count();
        assert_eq!(services, if behind { 3 } else { 1 }, "{done:?}");
    }
}

#[test]
fn the_zassacre_zirl_ends_a_reign() {
    let mut g = pod(2);
    let marks = [catalog::isamaru_hound_of_konda(), catalog::talrand_sky_summoner()].map(|d| ready(&mut g, 1, d));
    g.players[1].commanders = marks.to_vec();
    let held = cards(&g, 0);
    cast(&mut g, catalog::the_zassacre_zirl(), &[perm(marks[0])]);
    let struck = marks.into_iter().find(|&m| !on_board(&g, m)).expect("one commander died");
    assert!(!g.players[1].commanders.contains(&struck) && g.players[1].commanders.len() == 1);
    assert!(in_graveyard(&g, 1, struck) && cards(&g, 0) > held);
}

#[test]
fn grek_collects_what_he_lacks() {
    let mut g = pod(2);
    let grek = ready(&mut g, 0, catalog::grek_the_ogre());
    for n in 1..=7 {
        g.battlefield_find_mut(grek).unwrap().tapped = false;
        resolve(&mut g, &catalog::grek_the_ogre().triggered_abilities[0].effect.clone(), grek, 0);
        // Six kinds, each once.
        assert_eq!(tokens(&g, 0).len(), n.min(6));
    }
    assert_eq!(pt(&g, grek), (10, 10));
}

/// CR 702.179 — the cap is lifted for Gomif's controller alone.
#[test]
fn gomif_goes_past_max_speed() {
    let mut g = pod(2);
    let gomif = ready(&mut g, 0, catalog::gomif_fast_racer());
    for p in &mut g.players {
        p.speed = 4;
    }
    g.active_player_idx = 0;
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!((g.players[0].speed, pt(&g, gomif)), (5, (5, 2)));
    g.active_player_idx = 1;
    let hurt = crabomination::effect::Effect::LoseLife { who: crabomination::effect::Selector::You, amount: crabomination::effect::Value::ONE };
    resolve(&mut g, &hurt, gomif, 0);
    assert_eq!(g.players[1].speed, 4);
}

/// CR 704.5z — Roles pile up on Maeve, and nowhere else.
#[test]
fn maeve_wears_every_hat() {
    let mut g = pod(2);
    let maeve = ready(&mut g, 0, catalog::maeve_wearer_of_many_hats());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let held = cards(&g, 0);
    for host in [maeve, maeve, bear, bear] {
        cast(&mut g, catalog::royal_treatment(), &[perm(host)]);
    }
    let roles = |g: &crabomination::game::GameState, host| {
        g.battlefield
            .iter()
            .filter(|c| c.attached_to == Some(host) && c.definition.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Role))
            .count()
    };
    assert_eq!((roles(&g, maeve), roles(&g, bear)), (2, 1));
    assert_eq!(cards(&g, 0) - held, 2);
    assert!(pt(&g, maeve).0 >= 3);
}

/// CR 702.61a / 707.9b — a copy keeps the name and both riders; under it nobody answers a spell.
#[test]
fn the_misty_stepper_leaves_no_answer() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let answer = |mut g: GameState| {
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("a Bolt");
        legal(&g, catalog::counterspell(), &[perm(bolt)])
    };
    assert!(answer(g.clone()));
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![wurm])]);
    let mist = enters(&mut g, 1, catalog::the_misty_stepper());
    assert_eq!((g.battlefield_find(mist).unwrap().definition.name, pt(&g, mist)), ("The Misty Stepper", (6, 4)));
    assert!(has(&g, mist, Keyword::Unblockable) && !answer(g));
}

#[test]
fn the_lorwyn_lizard_welcomes_each_people() {
    let mut g = pod(2);
    let lizard = ready(&mut g, 0, catalog::the_lorwyn_lizard());
    let held = cards(&g, 0);
    // An Elf is new, the second isn't; a Kithkin (the Lizard's own) never was.
    for (card, drawn) in [(catalog::llanowar_elves(), 1), (catalog::elvish_mystic(), 1), (catalog::goldmeadow_harrier(), 1)] {
        cast(&mut g, card, &[]);
        assert_eq!(cards(&g, 0) - held, drawn);
    }
    // Elf and Kithkin, over the 35 `activate` floats.
    g.players[0].mana_pool.empty();
    assert!(activate(&mut g, lizard, 0, &[]));
    assert_eq!(g.players[0].mana_pool.total(), 35 + 2);
}

/// CR 701.3b — a Role token is an Aura that became attached (Siona hears it).
#[test]
fn a_role_made_attached_became_attached() {
    let mut g = pod(2);
    let _siona = ready(&mut g, 0, catalog::siona_captain_of_the_pyleas());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::royal_treatment(), &[perm(bear)]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Human Soldier"), 1);
}
