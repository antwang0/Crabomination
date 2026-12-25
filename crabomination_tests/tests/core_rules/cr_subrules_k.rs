//! The two-hundred-twenty-sixth run, eleventh part: multiplayer staples —
//! taxes per attacker, simultaneous deaths, wheels, wipes and copies.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn lives(g: &GameState) -> Vec<i32> {
    g.players.iter().map(|p| p.life).collect()
}

fn tokens(g: &GameState, p: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == p).count()
}

fn empty(g: &mut GameState, p: usize) {
    g.players[p].mana_pool.empty();
}

/// CR 508.1h — Propaganda taxes attacks on its controller only: not on another
/// player, nor on its controller's planeswalker.
#[test]
fn cr_508_1h_propaganda_taxes_attacks_on_the_player() {
    for (target, tax) in [(0, true), (2, false), (9, false)] {
        let mut g = game(3);
        g.add_card_to_battlefield(0, catalog::propaganda());
        let walker = play(&mut g, 0, catalog::liliana_of_the_veil(), None);
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.clear_sickness(bear);
        while !(g.active_player_idx == 1 && g.step == TurnStep::DeclareAttackers) {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        empty(&mut g, 1);
        let target = if target == 9 { AttackTarget::Planeswalker(walker) } else { AttackTarget::Player(target) };
        let swing = g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target }]));
        assert_eq!(swing.is_err(), tax, "{target:?}");
    }
}

/// CR 603.3b / 701.21 — Grave Pact at a wipe: one trigger per creature of its
/// controller's, and each opponent with nothing left sacrifices nothing.
#[test]
fn cr_701_21_grave_pact_asks_each_opponent() {
    let mut g = game(3);
    g.add_card_to_battlefield(0, catalog::grave_pact());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs: Vec<_> = (1..3).map(|p| g.add_card_to_battlefield(p, catalog::serra_angel())).collect();
    play(&mut g, 0, catalog::murder(), perm(mine));
    assert!(theirs.iter().all(|&id| !on_board(&g, id)));
}

/// CR 119.3 / 107.3 — Gray Merchant drains each opponent and gains the total.
#[test]
fn cr_119_3_gray_merchant_gains_what_was_lost() {
    let mut g = game(4);
    let before = lives(&g);
    play(&mut g, 0, catalog::gray_merchant_of_asphodel(), None);
    let after = lives(&g);
    assert_eq!((after[0] - before[0], before[1] - after[1], before[3] - after[3]), (6, 2, 2));
}

/// CR 704.5j / 707.10 — Rite of Replication kicked on a legendary creature:
/// one of its controller's five stays, and the original is another player's.
#[test]
fn cr_704_5j_kicked_rite_on_a_legend() {
    let mut g = game(2);
    let kokusho = g.add_card_to_battlefield(1, catalog::kokusho_the_evening_star());
    let rite = g.add_card_to_hand(0, catalog::rite_of_replication());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    let life = g.players[1].life;
    g.players[1].life = 40;
    let _ = life;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: rite, target: perm(kokusho), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("kicked");
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0), 1);
    assert!(on_board(&g, kokusho));
    assert_eq!(g.players[1].life, 20, "four drains of five");
}

/// CR 601.2f — Blasphemous Act costs less for every creature on the table and
/// never less than its red mana.
#[test]
fn cr_601_2f_blasphemous_act_keeps_its_red() {
    let mut g = game(4);
    let ids: Vec<_> = (0..12).map(|i| g.add_card_to_battlefield(i % 4, catalog::grizzly_bears())).collect();
    let act = g.add_card_to_hand(0, catalog::blasphemous_act());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    empty(&mut g, 0);
    let cast = GameAction::CastSpell { card_id: act, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast.clone()).is_err());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(cast).expect("one red");
    drain_stack(&mut g);
    assert!(ids.iter().all(|&id| !on_board(&g, id)));
}

/// CR 119.4 / 107.3 — Toxic Deluge's X is life paid, no more than its caster has.
#[test]
fn cr_119_4_toxic_deluge_pays_life() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let deluge = g.add_card_to_hand(0, catalog::toxic_deluge());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: deluge, target: None, additional_targets: vec![], mode: None, x_value: Some(4),
    })
    .expect("X = 4");
    drain_stack(&mut g);
    assert_eq!(life - g.players[0].life, 4);
    assert!(!on_board(&g, angel));
}

/// CR 702.96a — Vandalblast overloaded spares its caster's artifacts.
#[test]
fn cr_702_96a_vandalblast_overloaded() {
    let mut g = game(3);
    let mine = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let theirs: Vec<_> = (1..3).map(|p| g.add_card_to_battlefield(p, catalog::bonesplitter())).collect();
    let blast = g.add_card_to_hand(0, catalog::vandalblast());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: blast, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("overloaded");
    drain_stack(&mut g);
    assert!(on_board(&g, mine) && theirs.iter().all(|&id| !on_board(&g, id)));
}

/// CR 701.21 / 400.7 — Living Death: every graveyard and board trade places at
/// once, tokens gone.
#[test]
fn cr_400_7_living_death_swaps_boards_and_graveyards() {
    let mut g = game(3);
    let dead: Vec<_> = (0..3).map(|p| g.add_card_to_graveyard(p, catalog::serra_angel())).collect();
    let live: Vec<_> = (0..3).map(|p| g.add_card_to_battlefield(p, catalog::grizzly_bears())).collect();
    play(&mut g, 0, catalog::living_death(), None);
    assert!(dead.iter().all(|&id| on_board(&g, id)));
    assert!(live.iter().enumerate().all(|(p, &id)| g.players[p].graveyard.iter().any(|c| c.id == id)));
}

/// CR 611.2c — Craterhoof Behemoth counts itself and pumps what it saw; a
/// creature entering later gets nothing.
#[test]
fn cr_611_2c_craterhoof_counts_itself() {
    let mut g = game(2);
    let bears: Vec<_> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    let hoof = play(&mut g, 0, catalog::craterhoof_behemoth(), None);
    assert_eq!((pt(&g, bears[0]), pt(&g, hoof)), ((5, 5), (8, 8)));
    let late = play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(pt(&g, late), (2, 2));
}

/// CR 603.2c — Purphoros sees each token of a batch enter.
#[test]
fn cr_603_2c_purphoros_sees_every_token() {
    let mut g = game(4);
    g.add_card_to_battlefield(0, catalog::purphoros_god_of_the_forge());
    let before = lives(&g);
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    let after = lives(&g);
    assert_eq!((before[0] - after[0], before[1] - after[1], before[3] - after[3]), (0, 4, 4));
}

/// CR 603.2 / 121.2 — Smothering Tithe triggers for each card an opponent
/// draws; its controller's own draws make nothing.
#[test]
fn cr_121_2_smothering_tithe_under_a_wheel() {
    let mut g = game(3);
    g.add_card_to_battlefield(0, catalog::smothering_tithe());
    let wheel = g.add_card_to_hand(0, catalog::wheel_of_fortune());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    for p in 1..3 {
        empty(&mut g, p);
    }
    g.perform_action(GameAction::CastSpell { card_id: wheel, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("wheel");
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0), 14);
}

/// CR 608.2f — Insurrection takes and untaps everything, for one turn.
#[test]
fn cr_613_1b_insurrection_gives_it_back() {
    let mut g = game(3);
    let theirs: Vec<_> = (1..3).map(|p| g.add_card_to_battlefield(p, catalog::serra_angel())).collect();
    for &id in &theirs {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    play(&mut g, 0, catalog::insurrection(), None);
    for &id in &theirs {
        let c = g.battlefield_find(id).unwrap();
        assert!(c.controller == 0 && !c.tapped && has(&g, id, &Keyword::Haste));
    }
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(theirs.iter().map(|&id| g.battlefield_find(id).unwrap().controller).collect::<Vec<_>>(), [1, 2]);
}

/// CR 701.15b — goaded creatures attack someone other than the goader if able.
#[test]
fn cr_701_15b_disrupt_decorum() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    play(&mut g, 0, catalog::disrupt_decorum(), None);
    while !(g.active_player_idx == 1 && g.step == TurnStep::DeclareAttackers) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    let swing = |p| GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(p) }]);
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    assert!(g.perform_action(swing(0)).is_err());
    g.perform_action(swing(2)).expect("the other opponent");
}

/// CR 702.116a / 702.116b — Blade of Selves: a token for each other opponent,
/// tapped and attacking, exiled at end of combat.
#[test]
fn cr_702_116a_myriad_from_an_equipment() {
    let mut g = game(4);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blade = g.add_card_to_battlefield(0, catalog::blade_of_selves());
    g.battlefield_find_mut(blade).unwrap().attached_to = Some(bear);
    let before = lives(&g);
    attack(&mut g, &[bear], 1);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0), 2);
    step_to(&mut g, TurnStep::PostCombatMain);
    let after = lives(&g);
    assert_eq!((1..4).map(|p| before[p] - after[p]).collect::<Vec<_>>(), [2, 2, 2]);
    assert_eq!(tokens(&g, 0), 0);
}

/// CR 724.3 — Palace Jailer's exile ends when an opponent becomes the monarch,
/// not when the Jailer leaves.
#[test]
fn cr_724_3_palace_jailer_waits_for_the_crown() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let jailer = play(&mut g, 0, catalog::palace_jailer(), None);
    assert!(!on_board(&g, bear));
    play(&mut g, 0, catalog::murder(), perm(jailer));
    assert!(!on_board(&g, bear), "the Jailer's death frees nobody");
    let raider = g.add_card_to_battlefield(1, body("Raider", 1, 1, vec![]));
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    attack(&mut g, &[raider], 0);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert!(on_board(&g, bear));
}

/// CR 702.79a — Mikaeus, the Unhallowed: a non-Human of yours comes back once
/// with a +1/+1 counter; a Human does not.
#[test]
fn cr_702_93a_mikaeus_grants_undying() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::mikaeus_the_unhallowed());
    let mut human = body("Peasant", 1, 1, vec![]);
    human.subtypes.creature_types = vec![CreatureType::Human];
    let human = g.add_card_to_battlefield(0, human);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [human, bear] {
        play(&mut g, 0, catalog::murder(), perm(id));
    }
    assert!(!on_board(&g, human));
    assert_eq!(g.battlefield_find(bear).map(|c| c.counter_count(CounterType::PlusOnePlusOne)), Some(1));
    assert_eq!(pt(&g, bear), (4, 4));
}

/// CR 502.3 / 614.10 — Yosei's controller skips an untap step, not the turn,
/// and what it tapped stays tapped.
#[test]
fn cr_502_3_yosei_locks_an_untap() {
    let mut g = game(2);
    let yosei = g.add_card_to_battlefield(0, catalog::yosei_the_morning_star());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    play(&mut g, 0, catalog::murder(), perm(yosei));
    while !(g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.battlefield_find(bear).unwrap().tapped);
}

/// CR 613.1d / 205.3d — Imprisoned in the Moon: a colorless land with only its
/// mana ability; the creature's own type and size are gone.
#[test]
fn cr_205_1a_imprisoned_in_the_moon() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    play(&mut g, 0, catalog::imprisoned_in_the_moon(), perm(angel));
    let c = g.computed_permanent(angel).unwrap();
    assert_eq!(c.card_types().to_vec(), vec![CardType::Land]);
    assert!(c.colors.is_empty() && c.keywords().is_empty() && c.subtypes().creature_types.is_empty());
    empty(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.clear_sickness(angel);
    g.perform_action(GameAction::ActivateAbility {
        card_id: angel, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("{T}: Add {C}");
    assert_eq!(g.players[1].mana_pool.total(), 1);
}

/// CR 701.24 / 400.7 — Chaos Warp on a token: it is shuffled away and its
/// owner still reveals.
#[test]
fn cr_111_7_chaos_warp_on_a_token() {
    let mut g = game(2);
    play(&mut g, 1, catalog::raise_the_alarm(), None);
    let token = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    let top = g.add_card_to_library(1, catalog::serra_angel());
    g.players[1].library.retain(|c| c.id == top);
    play(&mut g, 0, catalog::chaos_warp(), perm(token));
    assert!(!on_board(&g, token) && on_board(&g, top));
    assert!(g.players[1].library.is_empty());
}

/// CR 702.40a — storm counts every player's spells this turn; its copies aren't
/// cast, so Aetherflux Reservoir gains for the one spell.
#[test]
fn cr_702_40a_storm_copies_arent_cast() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::aetherflux_reservoir());
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    put_on_stack(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    drain_stack(&mut g);
    let life = g.players[0].life;
    play(&mut g, 0, catalog::empty_the_warrens(), None);
    assert_eq!(tokens(&g, 0), 6);
    assert_eq!(g.players[0].life - life, 3, "the third spell");
}
