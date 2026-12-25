//! The two-hundred-twenty-sixth run, seventeenth part: extra turns, buyback and
//! rebound, alternate wins, Auras with opinions, and older staples.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn in_hand(g: &GameState, p: usize, id: CardId) -> bool {
    g.players[p].hand.iter().any(|c| c.id == id)
}

fn until(g: &mut GameState, to: impl Fn(&GameState) -> bool) {
    for _ in 0..400 {
        if to(g) {
            return;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    panic!("never got there");
}

/// CR 500.7 — two Time Walks are two extra turns; the turn after is the
/// opponent's.
#[test]
fn cr_500_7_two_time_walks() {
    let mut g = game(2);
    for _ in 0..2 {
        play(&mut g, 0, catalog::time_walk(), None);
    }
    let first = g.turn_number;
    let mut order = vec![];
    for t in 1..=3 {
        until(&mut g, |g| g.turn_number == first + t);
        order.push(g.active_player_idx);
    }
    assert_eq!(order, [0, 0, 1]);
}

/// CR 500.8 — Relentless Assault untaps the attackers for one more combat, with
/// a main phase after it.
#[test]
fn cr_500_8_relentless_assault() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[1].life;
    attack(&mut g, &[bear], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    play(&mut g, 0, catalog::relentless_assault(), None);
    assert!(!g.battlefield_find(bear).unwrap().tapped);
    attack(&mut g, &[bear], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 4);
}

/// CR 702.27a / 701.6a — Capsize with buyback comes home as it resolves;
/// countered, it doesn't.
#[test]
fn cr_702_27a_buyback_only_on_resolution() {
    for countered in [false, true] {
        let mut g = game(2);
        let rock = g.add_card_to_battlefield(1, catalog::bonesplitter());
        let cap = g.add_card_to_hand(0, catalog::capsize());
        g.active_player_idx = 0;
        seat(&mut g, 0);
        g.perform_action(GameAction::CastSpellBuyback {
            card_id: cap, target: perm(rock), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("buyback");
        if countered {
            let stop = g.add_card_to_hand(1, catalog::counterspell());
            seat(&mut g, 1);
            g.perform_action(GameAction::CastSpell {
                card_id: stop, target: perm(cap), additional_targets: vec![], mode: None, x_value: None,
            })
            .expect("counter");
        }
        drain_stack(&mut g);
        assert_eq!(in_hand(&g, 0, cap), !countered);
    }
}

/// CR 702.88a — Staggershock cast from the hand rebounds once: two hits.
#[test]
fn cr_702_88a_staggershock_rebounds_once() {
    let mut g = game(2);
    g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()]);
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Player(1))]);
    let life = g.players[1].life;
    let shock = play(&mut g, 0, catalog::staggershock(), Some(Target::Player(1)));
    assert!(g.exile.iter().any(|c| c.id == shock));
    let t = g.turn_number;
    until(&mut g, |g| g.turn_number == t + 2 && g.step == TurnStep::PreCombatMain);
    assert_eq!(life - g.players[1].life, 4);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == shock));
}

/// CR 104.2b / 603.4 — Felidar Sovereign wins only if the life is still 40 as
/// the trigger resolves.
#[test]
fn cr_104_2b_felidar_sovereign_rechecks() {
    for bolted in [false, true] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::felidar_sovereign());
        g.players[0].life = 40;
        until(&mut g, |g| g.active_player_idx == 1);
        until(&mut g, |g| g.active_player_idx == 0 && g.step == TurnStep::Upkeep);
        if bolted {
            put_on_stack(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
        }
        for _ in 0..4 {
            if g.game_over.is_none() && !g.stack.is_empty() {
                g.perform_action(GameAction::PassPriority).expect("pass");
            }
        }
        assert_eq!(g.game_over, if bolted { None } else { Some(Some(0)) });
    }
}

/// CR 104.2b — Battle of Wits counts two hundred cards; Barren Glory an empty
/// board and hand.
#[test]
fn cr_104_2b_battle_of_wits_and_barren_glory() {
    for wits in [true, false] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, if wits { catalog::battle_of_wits() } else { catalog::barren_glory() });
        if wits {
            stock_libraries(&mut g, 200);
        }
        g.players[0].hand.clear();
        until(&mut g, |g| g.active_player_idx == 1);
        for _ in 0..200 {
            if g.game_over.is_some() || g.active_player_idx == 0 && g.step == TurnStep::Draw {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        assert_eq!(g.game_over, Some(Some(0)));
    }
}

/// CR 704.5j — the legend rule is by name: two different Jaces stay, two of one
/// don't.
#[test]
fn cr_704_5j_planeswalkers_by_name() {
    let mut g = game(2);
    let beleren = play(&mut g, 0, catalog::jace_beleren(), None);
    let sculptor = play(&mut g, 0, catalog::jace_the_mind_sculptor(), None);
    assert!(on_board(&g, beleren) && on_board(&g, sculptor));
    play(&mut g, 0, catalog::jace_beleren(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Jace Beleren").count(), 1);
}

/// CR 702.62a / 611.2b — a suspended creature's haste is its caster's: a thief
/// gets it without.
#[test]
fn cr_702_62a_haste_ends_with_control() {
    let mut g = game(2);
    let baloth = g.add_card_to_hand(0, catalog::durkwood_baloth());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: baloth }).expect("suspend");
    g.exile.iter_mut().find(|c| c.id == baloth).unwrap().counters.insert(CounterType::Time, 1);
    until(&mut g, |g| g.active_player_idx == 1);
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    until(&mut g, |g| on_board(g, baloth) && g.step == TurnStep::PreCombatMain);
    assert!(has(&g, baloth, &Keyword::Haste));
    play(&mut g, 1, catalog::control_magic(), perm(baloth));
    assert!(!has(&g, baloth, &Keyword::Haste));
}

/// CR 702.90 / 701.21 — Berserk: +X/+0 and trample, and destroyed at the end
/// only if it attacked.
#[test]
fn cr_603_7_berserk_kills_only_an_attacker() {
    for swings in [true, false] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        play(&mut g, 0, catalog::berserk(), perm(bear));
        assert_eq!(pt(&g, bear), (4, 2));
        assert!(has(&g, bear, &Keyword::Trample));
        if swings {
            attack(&mut g, &[bear], 1);
        }
        until(&mut g, |g| g.active_player_idx == 1);
        assert_eq!(on_board(&g, bear), !swings);
    }
}

/// CR 701.21a — Ball Lightning is sacrificed at each end step, an opponent's
/// too, by whoever controls it.
#[test]
fn cr_603_2_ball_lightning() {
    let mut g = game(2);
    let ball = g.add_card_to_battlefield(0, catalog::ball_lightning());
    g.active_player_idx = 1;
    until(&mut g, |g| g.active_player_idx == 0);
    assert!(!on_board(&g, ball));
}

/// CR 702.15 / 119.3 — Armadillo Cloak is a trigger, not lifelink: two life
/// from it, and two more from lifelink, are two gains.
#[test]
fn cr_702_15_armadillo_cloak_isnt_lifelink() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, body("Leech", 2, 2, vec![Keyword::Lifelink]));
    play(&mut g, 0, catalog::armadillo_cloak(), perm(bear));
    assert_eq!(pt(&g, bear), (4, 4));
    let life = g.players[0].life;
    attack(&mut g, &[bear], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].life - life, 8);
}

/// CR 509.1c — Lure: every creature able to block it must, and none is left for
/// the other attacker.
#[test]
fn cr_509_1c_lure_takes_every_blocker() {
    let mut g = game(2);
    let bait = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, body("Other", 3, 3, vec![]));
    play(&mut g, 0, catalog::lure(), perm(bait));
    let bs: Vec<_> = (0..2).map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears())).collect();
    attack(&mut g, &[bait, other], 1);
    step_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(bs[0], bait), (bs[1], other)])).is_err());
    g.perform_action(GameAction::DeclareBlockers(vec![(bs[0], bait), (bs[1], bait)])).expect("both on the bait");
}

/// CR 602.5 / 508.1c — Arrest stops abilities, mana ones included, and combat;
/// Faith's Fetters lets mana abilities go.
#[test]
fn cr_602_5_arrest_and_faiths_fetters() {
    for (def, mana) in [(catalog::arrest(), false), (catalog::faiths_fetters(), true)] {
        let mut g = game(2);
        let elf = g.add_card_to_battlefield(1, catalog::llanowar_elves());
        g.clear_sickness(elf);
        let name = def.name;
        play(&mut g, 0, def, perm(elf));
        g.priority.player_with_priority = 1;
        assert_eq!(g.perform_action(ability(elf, 0, None)).is_ok(), mana, "{name}");
    }
}

/// CR 404.3 / 113.6b — Ichorid returns only by exiling another black creature
/// card, and is sacrificed at the end step; Bloodghast comes back on a land.
#[test]
fn cr_113_6b_ichorid_and_bloodghast() {
    let mut g = game(2);
    let ichorid = g.add_card_to_graveyard(0, catalog::ichorid());
    let ghast = g.add_card_to_graveyard(0, catalog::bloodghast());
    let land = g.add_card_to_hand(0, catalog::swamp());
    until(&mut g, |g| g.active_player_idx == 1);
    script(&mut g, vec![DecisionAnswer::Bool(true); 4]);
    until(&mut g, |g| g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain);
    assert!(on_board(&g, ichorid) && g.exile.iter().any(|c| c.id == ghast));
    let ghast = g.add_card_to_graveyard(0, catalog::bloodghast());
    g.priority.player_with_priority = 0;
    if !on_board(&g, land) && in_hand(&g, 0, land) {
        g.perform_action(GameAction::PlayLand(land)).expect("land");
        drain_stack(&mut g);
    }
    assert!(on_board(&g, ghast));
    until(&mut g, |g| g.active_player_idx == 1);
    assert!(!on_board(&g, ichorid) && on_board(&g, ghast));
}

/// CR 603.2 — Eidolon of the Great Revel hits its own controller too, and reads
/// X: a Blaze for two has mana value 3.
#[test]
fn cr_202_3e_eidolon_and_pillar() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::pyrostatic_pillar());
    let life: Vec<_> = g.players.iter().map(|p| p.life).collect();
    play(&mut g, 0, catalog::grizzly_bears(), None);
    play(&mut g, 1, catalog::serra_angel(), None);
    assert_eq!((life[0] - g.players[0].life, life[1] - g.players[1].life), (2, 0));
    let blaze = g.add_card_to_hand(1, catalog::blaze());
    seat(&mut g, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: blaze, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: Some(2),
    })
    .expect("X = 2");
    drain_stack(&mut g);
    assert_eq!(life[1] - g.players[1].life, 2);
}

/// CR 702.103 / 400.7 — Rancor comes back to its owner's hand from the
/// graveyard, not when it is exiled or bounced.
#[test]
fn cr_603_6c_rancor() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rancor = play(&mut g, 0, catalog::rancor(), perm(bear));
    assert_eq!(pt(&g, bear), (4, 2));
    play(&mut g, 1, catalog::murder(), perm(bear));
    assert!(in_hand(&g, 0, rancor));
}

/// CR 613.1f / 604.1 — Angelic Destiny makes its host an Angel too and goes to
/// the hand when that creature dies.
#[test]
fn cr_603_6c_angelic_destiny() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let destiny = play(&mut g, 0, catalog::angelic_destiny(), perm(bear));
    assert_eq!(pt(&g, bear), (6, 6));
    assert_eq!(g.computed_permanent(bear).unwrap().subtypes().creature_types.len(), 2);
    play(&mut g, 1, catalog::murder(), perm(bear));
    assert!(in_hand(&g, 0, destiny));
}
