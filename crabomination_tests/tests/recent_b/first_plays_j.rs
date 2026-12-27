//! Cards no test had played whose effect, filter or helper no played card shares.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{drain_stack, GameState};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::judge_kit::*;

fn is(g: &GameState, id: CardId, t: CreatureType) -> bool {
    g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&t)
}

#[test]
fn gossamer_chains() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    let chains = ready(&mut g, 1, catalog::gossamer_chains());
    assert!(!activate_by(&mut g.clone(), 1, chains, 0, &[perm(bear)]), "no blockers yet");
    assert!(attack_all(&mut g, &[(bear, 1), (wurm, 1)]));
    assert!(block(&mut g, &[(wall, bear)]));
    assert!(!activate_by(&mut g.clone(), 1, chains, 0, &[perm(bear)]), "blocked");
    assert!(activate_by(&mut g, 1, chains, 0, &[perm(wurm)]));
    drain_stack(&mut g);
    combat(&mut g);
    assert_eq!(g.players[1].life, 20);
    assert!(g.players[1].hand.iter().any(|c| c.id == chains));
}

/// "In addition to its other types", for any Sliver, whoever's.
#[test]
fn mistform_sliver() {
    let mut g = pod(2);
    let sliver = ready(&mut g, 0, catalog::mistform_sliver());
    let muscle = ready(&mut g, 0, catalog::muscle_sliver());
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    assert!(activate(&mut g, muscle, 0, &[]));
    assert!(is(&g, muscle, CreatureType::Goblin) && is(&g, muscle, CreatureType::Sliver));
    assert!(!is(&g, sliver, CreatureType::Goblin));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!is(&g, muscle, CreatureType::Goblin));
}

/// Only a player it hit this turn, and once for each {B}.
#[test]
fn wicked_akuba() {
    let mut g = pod(3);
    let akuba = ready(&mut g, 0, catalog::wicked_akuba());
    assert!(!activate(&mut g, akuba, 0, &[Target::Player(1)]));
    fight_out(&mut g, &[(akuba, 1)], &[]);
    assert!(!activate(&mut g, akuba, 0, &[Target::Player(2)]));
    for _ in 0..3 {
        assert!(activate(&mut g, akuba, 0, &[Target::Player(1)]));
    }
    assert_eq!(g.players[1].life, 20 - 2 - 3);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!activate(&mut g, akuba, 0, &[Target::Player(1)]), "last turn's damage");
}

/// Both sizes are a characteristic, in every zone (CR 604.3).
#[test]
fn masumaro_and_adamaro() {
    let mut g = pod(4);
    let first = ready(&mut g, 0, catalog::masumaro_first_to_live());
    hand(&mut g, 0, catalog::island());
    hand(&mut g, 0, catalog::island());
    assert_eq!(pt(&g, first), (4, 4));
    for seat in [1, 2, 2, 2, 3] {
        hand(&mut g, seat, catalog::island());
    }
    for _ in 0..5 {
        hand(&mut g, 0, catalog::island());
    }
    let desire = ready(&mut g, 0, catalog::adamaro_first_to_desire());
    assert_eq!(pt(&g, desire), (3, 3), "the fullest of the other hands");
    let theirs = ready(&mut g, 3, catalog::adamaro_first_to_desire());
    assert_eq!(pt(&g, theirs), (7, 7), "seat 0 is an opponent of seat 3");
}

/// The number and the colour are named before the hand is seen, and must be exact.
#[test]
fn scrying_glass() {
    for (named, drawn) in [(2, 1), (1, 0)] {
        let mut g = pod(2);
        let glass = ready(&mut g, 0, catalog::scrying_glass());
        for def in [catalog::lightning_bolt(), catalog::shock(), catalog::island()] {
            hand(&mut g, 1, def);
        }
        script(&mut g, [DecisionAnswer::Amount(named), DecisionAnswer::Amount(3)]);
        assert!(activate(&mut g, glass, 0, &[Target::Player(1)]));
        assert_eq!(g.players[0].hand.len(), drawn, "{}", asked(&g));
    }
}

/// It comes back under the Ninja that entered, not one that was there.
#[test]
fn smoke_shroud() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ninja_of_the_deep_hours());
    let shroud = bury(&mut g, 0, catalog::smoke_shroud());
    script(&mut g, [yes()]);
    enters(&mut g, 1, catalog::ninja_of_the_deep_hours());
    assert!(in_graveyard(&g, 0, shroud), "another player's Ninja");
    let ninja = enters(&mut g, 0, catalog::ninja_of_the_deep_hours());
    assert_eq!(g.battlefield_find(shroud).and_then(|c| c.attached_to), Some(ninja));
    assert!(flying(&g, ninja) && pt(&g, ninja) == (3, 3));
}

/// "Each upkeep", and nothing for a bare Druid.
#[test]
fn dreampod_druid() {
    let mut g = pod(2);
    let druid = ready(&mut g, 0, catalog::dreampod_druid());
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(of_name(&g, "Saproling").len(), 0);
    cast_holy_strength(&mut g, druid);
    for seat in [0, 1] {
        until(&mut g, seat, TurnStep::Draw);
    }
    assert_eq!(of_name(&g, "Saproling").len(), 2);
}

fn cast_holy_strength(g: &mut GameState, host: CardId) {
    let aura = ready(g, 0, catalog::holy_strength());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
}

/// Seek, and the end step takes back what is still in hand.
#[test]
fn thoughtwefts_call() {
    let mut g = pod(2);
    let kin = g.add_card_to_library(0, catalog::goldmeadow_stalwart());
    let call = hand(&mut g, 0, catalog::thoughtwefts_call());
    assert!(cast_x(&mut g, call, &[], None, Some(0)));
    assert!(g.players[0].hand.iter().any(|c| c.id == kin));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(g.exile.iter().any(|c| c.id == kin));
}

/// "That were milled this turn", on your turn, once.
#[test]
fn raul_trouble_shooter() {
    let mut g = pod(2);
    let raul = ready(&mut g, 0, catalog::raul_trouble_shooter());
    let old = bury(&mut g, 0, catalog::shock());
    let two: Vec<_> = (0..2).map(|_| on_top(&mut g, 0, catalog::shock())).collect();
    assert!(activate(&mut g, raul, 0, &[]));
    g.clear_sickness(raul);
    g.battlefield_find_mut(raul).unwrap().tapped = false;
    assert!(activate(&mut g, raul, 0, &[]));
    flood(&mut g, 0);
    let from_yard = |g: &mut GameState, id| {
        let cast = GameAction::CastSpell { card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).is_ok()
    };
    assert!(!from_yard(&mut g.clone(), old), "it was there before");
    assert!(from_yard(&mut g, two[0]));
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
    assert!(!from_yard(&mut g, two[1]), "once a turn");
}

/// It looks at the hand the turn began with: a card drawn in the upkeep doesn't help.
#[test]
fn mindstorm_crown() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mindstorm_crown());
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (2, 20));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (3, 19));
}

/// One trigger for each creature that blocks it.
#[test]
fn kessig_forgemaster() {
    let mut g = pod(2);
    let smith = ready(&mut g, 0, catalog::kessig_forgemaster());
    let elves: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::llanowar_elves())).collect();
    assert!(attack(&mut g, smith, 1));
    assert!(block(&mut g, &[(elves[0], smith), (elves[1], smith)]));
    assert!(elves.iter().all(|&e| !on_board(&g, e)) && on_board(&g, smith));
}

/// Both spells are yours, and neither can turn on you or yours.
#[test]
fn chefs_kiss() {
    for seed in 0..8 {
        let mut g = pod(3);
        g.rng.reseed(seed);
        let mine = ready(&mut g, 0, catalog::grizzly_bears());
        let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
        assert!(!may_cast(&g, 0, catalog::chefs_kiss(), &[perm(mine)]));
        cast_by(&mut g, 0, catalog::chefs_kiss(), &[perm(bolt)]);
        assert_eq!(g.players[0].life, 20);
        assert!(on_board(&g, mine));
        assert_eq!(g.players[1].life + g.players[2].life, 40 - 6);
    }
}

/// Five or less, for nothing; and the lands stay down for one untap step.
#[test]
fn hazorets_undying_fury() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let small = g.add_card_to_library(0, catalog::grizzly_bears());
    let big = g.add_card_to_library(0, catalog::craw_wurm());
    let land = ready(&mut g, 0, catalog::mountain());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::hazorets_undying_fury(), &[]);
    assert!(on_board(&g, small), "{}", asked(&g));
    assert!(g.exile.iter().any(|c| c.id == big));
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::island());
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, land));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!tapped(&g, land));
}

/// Each names the other's kind; a tapped Zombie Cat is counted once.
#[test]
fn olag_and_miau_new_friends() {
    let mut g = pod(3);
    let pals = ready(&mut g, 0, catalog::olag_and_miau_new_friends());
    enters(&mut g, 0, catalog::walking_corpse());
    assert_eq!(count(&g, pals, CounterType::PlusOnePlusOne), 1);
    g.battlefield_find_mut(pals).unwrap().tapped = true;
    end_step(&mut g, 0);
    assert_eq!((g.players[1].life, g.players[2].life), (19, 19));
}

/// The size is read as the ability resolves; without a creature to put in, only the card is drawn.
#[test]
fn paladin_elizabeth_taggerdy() {
    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::paladin_elizabeth_taggerdy());
    let pals: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let giant = hand(&mut g, 0, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![giant]), yes()]);
    let line: Vec<_> = [boss, pals[0], pals[1]].map(|c| (c, 1)).to_vec();
    assert!(attack_all(&mut g, &line));
    assert!(!on_board(&g, giant), "mana value 4, power 3");
    assert_eq!(g.players[0].hand.len(), 2);

    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::paladin_elizabeth_taggerdy());
    plus(&mut g, boss, 1);
    let pals: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let giant = hand(&mut g, 0, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![giant]), yes()]);
    let line: Vec<_> = [boss, pals[0], pals[1]].map(|c| (c, 1)).to_vec();
    assert!(attack_all(&mut g, &line));
    assert!(on_board(&g, giant) && tapped(&g, giant), "{}", asked(&g));
    combat(&mut g);
    assert_eq!(g.players[1].life, 20 - 4 - 2 - 2 - 3);
}

/// The first spell pays in full, the second two less, the third in full.
#[test]
fn alisaie_leveilleur() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::alisaie_leveilleur());
    for (n, needs) in [4, 2, 4].into_iter().enumerate() {
        let id = hand(&mut g, 0, catalog::hill_giant());
        let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.players[0].mana_pool = Default::default();
        g.players[0].mana_pool.add(Color::Red, needs - 1);
        assert!(g.clone().perform_action(cast.clone()).is_err(), "spell {n} for one less");
        g.players[0].mana_pool.add(Color::Red, 1);
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
    }
}

/// Twice each turn, the same ability or another; a third time is refused.
#[test]
fn urza_planeswalker() {
    let mut g = pod(2);
    let urza = walker(&mut g, 0, catalog::urza_planeswalker(), 7);
    let theirs = ready(&mut g, 1, catalog::sol_ring());
    assert!(loyalty(&mut g, urza, 2, None));
    assert!(loyalty(&mut g, urza, 3, Some(perm(theirs))));
    assert!(!loyalty(&mut g, urza, 0, None));
    assert_eq!(of_name(&g, "Soldier").len(), 2);
    assert_eq!(count(&g, urza, CounterType::Loyalty), 4);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    walker(&mut g, 0, catalog::jace_beleren(), 3);
    put(&mut g, urza, CounterType::Loyalty, 8);
    assert!(loyalty(&mut g, urza, 4, None));
    let left: Vec<_> = g.battlefield.iter().map(|c| c.definition.name).collect();
    assert_eq!(left.len(), 4, "Urza, Jace and two Soldiers: {left:?}");
}

/// X counts the card that asks as it resolves: Festive Funeral isn't in the graveyard yet.
#[test]
fn festive_funeral() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    for _ in 0..3 {
        bury(&mut g, 0, catalog::island());
    }
    cast(&mut g, catalog::festive_funeral(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (3, 1));
}

/// {1}{G}, {T}: untaps itself for a Wolf, not for a Bear; the back looks at six.
#[test]
fn howlpack_piper() {
    let mut g = pod(2);
    let piper = ready(&mut g, 0, catalog::howlpack_piper());
    let wolf = hand(&mut g, 0, catalog::young_wolf());
    script(&mut g, [DecisionAnswer::Cards(vec![wolf])]);
    assert!(activate(&mut g, piper, 0, &[]));
    assert!(on_board(&g, wolf) && !tapped(&g, piper), "{}", asked(&g));
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    assert!(activate(&mut g, piper, 0, &[]));
    assert!(on_board(&g, bear) && tapped(&g, piper), "{}", asked(&g));
}

/// Each opponent chooses for themselves: a free spell for the caster, or four cards and their worth in damage.
#[test]
fn ensnared_by_the_mara() {
    let mut g = pod(2);
    for _ in 0..4 {
        on_top(&mut g, 1, catalog::grizzly_bears());
    }
    let mut spell = g.clone();
    script(&mut g, [DecisionAnswer::Amount(1)]);
    cast(&mut g, catalog::ensnared_by_the_mara(), &[]);
    assert_eq!(g.players[1].life, 20 - 8, "{}", asked(&g));
    script(&mut spell, [DecisionAnswer::Amount(0), yes()]);
    cast(&mut spell, catalog::ensnared_by_the_mara(), &[]);
    let bears = of_name(&spell, "Grizzly Bears");
    assert_eq!((spell.players[1].life, bears.len()), (20, 1), "{}", asked(&spell));
    assert_eq!(spell.battlefield_find(bears[0]).unwrap().controller, 0);
}

/// A card with freerunning or an Assassin, exiled and copied; the copy is paid for.
#[test]
fn jacob_frye() {
    let mut g = pod(2);
    let jacob = ready(&mut g, 0, catalog::jacob_frye());
    let dead = bury(&mut g, 0, catalog::royal_assassin());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    script(&mut g, [yes(), yes()]);
    assert!(attack(&mut g, jacob, 1));
    while g.step != TurnStep::PostCombatMain {
        flood(&mut g, 0);
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.exile.iter().any(|c| c.id == dead) && in_graveyard(&g, 0, bear));
    assert_eq!(of_name(&g, "Royal Assassin").len(), 1, "{}", asked(&g));
    assert!(has(&g, jacob, Keyword::PartnerWith("Evie Frye".into())));
}

/// Myriad, on another of your Elementals, for the turn.
#[test]
fn mass_of_mysteries() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::mass_of_mysteries());
    let air = ready(&mut g, 0, catalog::air_elemental());
    begin(&mut g, 0, TurnStep::BeginCombat);
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(air, 1)], &[]);
    assert_eq!((g.players[1].life, g.players[2].life), (16, 16));
    assert_eq!(of_name(&g, "Air Elemental").len(), 1);
}
