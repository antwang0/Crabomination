//! Cards no test had ever played, seventh part.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

/// "You may put that card onto the battlefield tapped if you control a land named Wastes. Otherwise …"
#[test]
fn ruin_in_their_wake() {
    for (wastes, answer, lands) in [(false, true, 0), (true, true, 1), (true, false, 0)] {
        let mut g = pod(2);
        if wastes {
            ready(&mut g, 0, catalog::wastes());
        }
        let forest = g.add_card_to_library(0, catalog::forest());
        let found = DecisionAnswer::Search(Some(forest));
        script(&mut g, if wastes { vec![DecisionAnswer::Bool(answer), found] } else { vec![found] });
        cast(&mut g, catalog::ruin_in_their_wake(), &[]);
        assert_eq!((on_board(&g, forest), in_hand(&g, 0, forest)), (lands == 1, lands == 0), "{}", asked(&g));
        assert!(lands == 0 || tapped(&g, forest));
    }
}

/// X is counted as the ability is activated, the enchantment gone to pay for it.
#[test]
fn rumbling_crescendo() {
    let mut g = pod(2);
    let song = ready(&mut g, 0, catalog::rumbling_crescendo());
    let lands: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::forest())).collect();
    put(&mut g, song, CounterType::Verse, 2);
    let all: Vec<_> = lands.iter().map(|&id| perm(id)).collect();
    assert!(activate(&mut g, song, 0, &all), "a third target is one too many");
    assert_eq!(lands.iter().filter(|&&id| on_board(&g, id)).count(), 1);
}

#[test]
fn ceta_sanctuary() {
    for (red, green, drawn, kept) in [(false, false, 0, 0), (true, false, 1, 0), (false, true, 1, 0), (true, true, 2, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::ceta_sanctuary());
        if red {
            ready(&mut g, 0, catalog::hill_giant());
        }
        if green {
            ready(&mut g, 0, catalog::grizzly_bears());
        }
        let (held, buried, deck) = (cards(&g, 0), g.players[0].graveyard.len(), g.players[0].library.len());
        upkeep(&mut g, 0);
        assert_eq!((deck - g.players[0].library.len(), cards(&g, 0) - held), (drawn, kept), "{red} {green}");
        assert_eq!(g.players[0].graveyard.len() - buried, usize::from(red || green));
    }
}

#[test]
fn unruly_krasis() {
    let mut g = pod(2);
    let krasis = ready(&mut g, 0, catalog::unruly_krasis());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, krasis, 2);
    plus(&mut g, bear, 1);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, krasis, 1));
    assert_eq!(pt(&g, bear), (7, 7), "base 6/6 under its counter: {}", asked(&g));
}

/// "Whenever a +1/+1 counter is put on this creature": once for each.
#[test]
fn bloodcrazed_hoplite() {
    let mut g = pod(2);
    let hoplite = ready(&mut g, 0, catalog::bloodcrazed_hoplite());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    plus(&mut g, wurm, 3);
    cast(&mut g, catalog::giant_growth(), &[perm(hoplite)]);
    let of = |g: &_, id| count(g, id, CounterType::PlusOnePlusOne);
    assert_eq!((of(&g, hoplite), of(&g, wurm)), (1, 2));
}

/// The token is among the thirteen, and the thirteen are exact.
#[test]
fn stensia_uprising() {
    for (others, burnt) in [(10, 0), (11, 7), (12, 0)] {
        let mut g = pod(2);
        let uprising = ready(&mut g, 0, catalog::stensia_uprising());
        for _ in 0..others {
            ready(&mut g, 0, catalog::forest());
        }
        script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
        until(&mut g, 0, TurnStep::End);
        drain_stack(&mut g);
        assert_eq!((20 - life(&g, 1), on_board(&g, uprising)), (burnt, burnt == 0), "{others}: {}", asked(&g));
    }
}

/// On an Equipment the Rune is worn at second hand.
#[test]
fn rune_of_sustenance() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let sword = ready(&mut g, 0, catalog::bonesplitter());
    let held = cards(&g, 0);
    cast(&mut g, catalog::rune_of_sustenance(), &[perm(sword)]);
    assert_eq!((cards(&g, 0) - held, has(&g, bear, Keyword::Lifelink)), (1, false));
    assert!(equip(&mut g, sword, bear));
    assert!(has(&g, bear, Keyword::Lifelink) && !has(&g, sword, Keyword::Lifelink));
}

#[test]
fn drakestown_forgotten() {
    let mut g = pod(2);
    for seat in [0, 1, 1] {
        bury(&mut g, seat, catalog::grizzly_bears());
    }
    let zombie = cast(&mut g, catalog::drakestown_forgotten(), &[]);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert_eq!(pt(&g, zombie), (3, 3));
    assert!(activate(&mut g, zombie, 0, &[perm(wurm)]));
    assert_eq!((pt(&g, zombie), pt(&g, wurm)), ((2, 2), (5, 3)));
}

#[test]
fn savvy_trader() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::savvy_trader());
    assert!(exiled(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let play = GameAction::CastFromZoneWithoutPaying { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(!g.would_accept(play.clone()));
    ready(&mut g, 0, catalog::forest());
    assert!(g.would_accept(play), "{{1}}{{G}} less {{1}}, turns later");
}

/// The adventurer's card comes back whether it was the creature or the tale; a bear doesn't.
#[test]
fn edgewall_inn() {
    let mut g = pod(2);
    let inn = ready(&mut g, 0, catalog::edgewall_inn());
    let knight = bury(&mut g, 0, catalog::ardenvale_tactician());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g.clone(), inn, 1, &[perm(bear)]));
    assert!(activate(&mut g, inn, 1, &[perm(knight)]));
    assert!(in_hand(&g, 0, knight) && !on_board(&g, inn));
}

#[test]
fn quillmane_baku() {
    let mut g = pod(2);
    let baku = ready(&mut g, 0, catalog::quillmane_baku());
    put(&mut g, baku, CounterType::Ki, 2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let tried = |g: &mut _, id, x| activate_x(g, baku, 0, &[perm(id)], Some(x), None);
    assert!(!tried(&mut g.clone(), wurm, 2) && !tried(&mut g.clone(), wurm, 6));
    assert!(tried(&mut g, bear, 2));
    assert_eq!((in_hand(&g, 1, bear), count(&g, baku, CounterType::Ki)), (true, 0));
}

/// Only while it fights, and once a turn.
#[test]
fn sawback_manticore() {
    let mut g = pod(2);
    let manticore = ready(&mut g, 0, catalog::sawback_manticore());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(!activate(&mut g, manticore, 1, &[perm(bear)]));
    assert!(attack(&mut g, manticore, 1));
    assert!(!activate(&mut g.clone(), manticore, 1, &[perm(giant)]), "not in combat");
    assert!(block(&mut g, &[(bear, manticore)]));
    assert!(activate(&mut g, manticore, 1, &[perm(bear)]));
    assert!(!on_board(&g, bear) && !activate(&mut g, manticore, 1, &[perm(manticore)]));
}

/// Interceptor watches from the graveyard.
#[test]
fn interceptor_shadows_hound() {
    let mut g = pod(2);
    let dog = bury(&mut g, 0, catalog::interceptor_shadows_hound());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let legend = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    let mut plain = g.clone();
    assert!(attack(&mut plain, bear, 1) && !on_board(&plain, dog));
    for _ in 0..3 {
        ready(&mut g, 0, catalog::swamp());
    }
    assert!(attack(&mut g, legend, 1));
    assert!(on_board(&g, dog) && tapped(&g, dog), "{}", asked(&g));
    assert!(g.attacking.iter().any(|a| a.attacker == dog));
}

/// The Stalker's prey comes home when it goes.
#[test]
fn slithery_stalker() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let stalker = enters(&mut g, 0, catalog::slithery_stalker());
    assert!(exiled(&g, bear));
    destroy(&mut g, stalker);
    assert!(on_board(&g, bear));
}

#[test]
fn obelisk_spider() {
    let mut g = pod(2);
    let spider = ready(&mut g, 0, catalog::obelisk_spider());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    g.active_player_idx = 1;
    fight_out(&mut g, &[(giant, 0)], &[(spider, giant)]);
    assert_eq!((count(&g, giant, CounterType::MinusOneMinusOne), life(&g, 1), life(&g, 0)), (1, 19, 21));
}

#[test]
fn hidden_blade() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::hidden_blade(), &[]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::FirstStrike), has(&g, bear, Keyword::Deathtouch)), ((3, 2), true, false));
}

#[test]
fn aurelia_exemplar_of_justice() {
    let mut g = pod(2);
    let aurelia = ready(&mut g, 0, catalog::aurelia_exemplar_of_justice());
    script(&mut g, [DecisionAnswer::Target(perm(aurelia))]);
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!(pt(&g, aurelia), (4, 5), "{}", asked(&g));
    assert!(has(&g, aurelia, Keyword::Trample) && has(&g, aurelia, Keyword::Vigilance));
}

/// It rises under the Vampire's controller, and is sacrificed when they lose the Vampire.
#[test]
fn krovikan_vampire() {
    let mut g = pod(2);
    let vampire = ready(&mut g, 0, catalog::krovikan_vampire());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let bystander = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(vampire, 1)], &[(bear, vampire)]);
    destroy(&mut g, bystander);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
    assert!(!on_board(&g, bystander));
    destroy(&mut g, vampire);
    assert!(in_graveyard(&g, 1, bear));
}

#[test]
fn tezzerets_touch() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::tezzerets_touch(), &[perm(ring)]);
    assert_eq!(pt(&g, ring), (5, 5));
    destroy(&mut g, ring);
    assert!(in_hand(&g, 0, ring));
}

#[test]
fn brutal_deceiver() {
    for (land, grown) in [(true, (3, 2)), (false, (2, 2))] {
        let mut g = pod(2);
        let spirit = ready(&mut g, 0, catalog::brutal_deceiver());
        on_top(&mut g, 0, if land { catalog::forest() } else { catalog::opt() });
        assert!(activate(&mut g, spirit, 1, &[]));
        assert_eq!((pt(&g, spirit), has(&g, spirit, Keyword::FirstStrike)), (grown, land));
        assert!(!activate(&mut g, spirit, 1, &[]), "once each turn");
    }
}

/// Eight cards come whatever was thrown away, the dead making it cheaper.
#[test]
fn blood_for_the_blood_god() {
    let mut g = pod(3);
    let held = hand(&mut g, 0, catalog::opt());
    for _ in 0..2 {
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        destroy(&mut g, bear);
    }
    let spell = cast(&mut g, catalog::blood_for_the_blood_god(), &[]);
    assert_eq!((cards(&g, 0), in_graveyard(&g, 0, held), exiled(&g, spell)), (8, true, true));
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (20, 12, 12));
}

/// Paradox: a spell from the hand is no paradox.
#[test]
fn memory_worm() {
    let mut g = pod(2);
    let worm = ready(&mut g, 0, catalog::memory_worm());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!((pt(&g, worm), life(&g, 1)), ((1, 1), 20));
    bury(&mut g, 0, catalog::think_twice());
    let card_id = g.players[0].graveyard.last().unwrap().id;
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    g.perform_action(GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, worm), life(&g, 1)), ((2, 2), 18));
}

#[test]
fn forceful_cultivator() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::forest());
    }
    g.players[0].hand.clear();
    let snake = hand(&mut g, 0, catalog::forceful_cultivator());
    let go = GameAction::CastSpell { card_id: snake, target: None, additional_targets: vec![], mode: None, x_value: None };
    let mut landed = g.clone();
    hand(&mut landed, 0, catalog::forest());
    assert!(g.would_accept(go.clone()) && !landed.would_accept(go));
}

#[test]
fn centaur_garden() {
    let mut g = pod(2);
    let garden = ready(&mut g, 0, catalog::centaur_garden());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, garden, 1, &[perm(bear)]));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    assert!(activate(&mut g.clone(), garden, 0, &[]));
    assert!(activate(&mut g, garden, 1, &[perm(bear)]));
    assert_eq!((pt(&g, bear), on_board(&g, garden), life(&g, 0)), ((5, 5), false, 20));
}

#[test]
fn matsu_tribe_decoy() {
    let mut g = pod(2);
    let snake = ready(&mut g, 0, catalog::matsu_tribe_decoy());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    assert!(activate(&mut g, snake, 0, &[perm(wall)]));
    assert!(attack(&mut g, snake, 1));
    let mut idle = g.clone();
    idle.step = TurnStep::DeclareBlockers;
    idle.priority.player_with_priority = 1;
    assert!(idle.perform_action(GameAction::DeclareBlockers(vec![])).is_err(), "it has to block");
    assert!(block(&mut g, &[(wall, snake)]));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert!(tapped(&g, wall));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, wall));
}

/// The Beast's damage is dealt by its power, and each one hit bites back.
#[test]
fn ravenous_gigantotherium() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let beast = enters(&mut g, 0, catalog::ravenous_gigantotherium());
    assert!(!on_board(&g, bear));
    assert_eq!(g.battlefield_find(beast).unwrap().damage, 2);
}

/// The turn after the attack is still the Launcher's.
#[test]
fn nuka_nuke_launcher() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let launcher = ready(&mut g, 0, catalog::nuka_nuke_launcher());
    assert!(equip(&mut g, launcher, bear));
    assert!(attack(&mut g, bear, 1));
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert_eq!(g.players[1].rad_counters, 2);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let held = g.players[1].rad_counters;
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert_eq!(g.players[1].rad_counters, held);
}

#[test]
fn sontaran_general() {
    let mut g = pod(3);
    let general = ready(&mut g, 0, catalog::sontaran_general());
    let pals: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let theirs: Vec<_> = [1, 2].map(|seat| ready(&mut g, seat, catalog::hill_giant())).to_vec();
    assert!(attack_all(&mut g, &[(general, 1), (pals[0], 1), (pals[1], 1)]));
    assert!(theirs.iter().all(|&id| has(&g, id, Keyword::CantBlock)), "one from each opponent");
}

#[test]
fn drix_interlacer() {
    let mut g = pod(2);
    let drix = ready(&mut g, 0, catalog::drix_interlacer());
    for _ in 0..5 {
        enters(&mut g, 0, catalog::sol_ring());
    }
    let held = cards(&g, 0);
    assert!(activate(&mut g, drix, 0, &[]));
    assert_eq!(cards(&g, 0) - held, 2);
}
