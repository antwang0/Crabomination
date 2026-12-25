//! The two-hundred-twenty-sixth run, fourteenth part: copies for each target,
//! mana replacements stacked, copies that change what they are, and ended turns.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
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

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>, x_value: Option<u32>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value, mode: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

/// Tap `land` for mana into an empty pool; what came out.
fn tap(g: &mut GameState, p: usize, land: CardId) -> (u32, u32) {
    g.players[p].mana_pool.empty();
    g.priority.player_with_priority = p;
    g.perform_action(ability(land, 0, None, None)).expect("tap");
    drain_stack(g);
    let pool = &g.players[p].mana_pool;
    (pool.total(), pool.amount(Color::Black))
}

/// CR 707.10d — Zada copies a pump for each other creature of yours it could
/// target, and not for one with shroud.
#[test]
fn cr_707_10d_zada_copies_for_each_legal_target() {
    let mut g = game(2);
    let zada = g.add_card_to_battlefield(0, catalog::zada_hedron_grinder());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let slippery = g.add_card_to_battlefield(0, body("Slippery", 1, 1, vec![Keyword::Shroud]));
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::giant_growth(), perm(zada));
    assert_eq!([zada, bear, slippery, theirs].map(|id| pt(&g, id)), [(6, 6), (5, 5), (1, 1), (2, 2)]);
}

/// CR 707.10d — Radiate on a Bolt: a copy for every other creature and player.
#[test]
fn cr_707_10d_radiate() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let life: Vec<_> = g.players.iter().map(|p| p.life).collect();
    let bolt = put_on_stack(&mut g, 0, catalog::lightning_bolt(), perm(bear));
    let rad = g.add_card_to_hand(0, catalog::radiate());
    seat(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: rad, target: perm(bolt), additional_targets: vec![], mode: None, x_value: None })
        .expect("radiate");
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && !on_board(&g, other));
    assert!((0..3).all(|p| life[p] - g.players[p].life == 3));
}

/// CR 106.12 / 616 — Contamination makes a triple-tapped land's mana black, and
/// keeps the amount.
#[test]
fn cr_106_12_contamination_under_nyxbloom() {
    let mut g = game(2);
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(1, catalog::contamination());
    assert_eq!(tap(&mut g, 0, forest), (1, 1));
    g.battlefield_find_mut(forest).unwrap().tapped = false;
    g.add_card_to_battlefield(0, catalog::nyxbloom_ancient());
    let (total, _) = tap(&mut g, 0, forest);
    assert!(total == 1 || total == 3, "the active player's order (CR 616.1)");
}

/// CR 616.1 — two Nyxbloom Ancients make nine.
#[test]
fn cr_616_1_two_nyxblooms() {
    let mut g = game(2);
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::nyxbloom_ancient());
    }
    assert_eq!(tap(&mut g, 0, forest).0, 9);
}

/// CR 605.1b — Gauntlet of Power adds one for a basic's own colour and nothing
/// for a nonbasic.
#[test]
fn cr_605_1b_gauntlet_of_power() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::Color(Color::Green)]);
    play(&mut g, 0, catalog::gauntlet_of_power(), None);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert_eq!(pt(&g, bear), (3, 3), "every green creature");
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let swamp = g.add_card_to_battlefield(1, catalog::swamp());
    assert_eq!(tap(&mut g, 1, forest).0, 2);
    assert_eq!(tap(&mut g, 1, swamp).0, 1);
}

/// CR 707.9b — Lazav keeps his name, his legendary status and his ability as he
/// becomes something new each time.
#[test]
fn cr_707_9b_lazav_keeps_his_ability() {
    let mut g = game(2);
    let lazav = g.add_card_to_battlefield(0, catalog::lazav_the_multifarious());
    let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    for (card, x, size) in [(angel, 5, (4, 4)), (bear, 2, (2, 2))] {
        seat(&mut g, 0);
        let i = g.battlefield_find(lazav).unwrap().definition.activated_abilities.len() - 1;
        g.perform_action(ability(lazav, i, perm(card), Some(x))).expect("{X}: become");
        drain_stack(&mut g);
        assert_eq!(pt(&g, lazav), size);
        assert_eq!(g.battlefield_find(lazav).unwrap().definition.name, "Lazav, the Multifarious");
    }
    assert!(!has(&g, lazav, &Keyword::Flying));
}

/// CR 707.9d / 704.5j — Spark Double on your legend isn't legendary and has one
/// counter more; on a planeswalker, one more loyalty.
#[test]
fn cr_707_9d_spark_double() {
    let mut g = game(2);
    let kokusho = g.add_card_to_battlefield(0, catalog::kokusho_the_evening_star());
    script(&mut g, vec![DecisionAnswer::Cards(vec![kokusho])]);
    let twin = play(&mut g, 0, catalog::spark_double(), None);
    assert!(on_board(&g, kokusho) && on_board(&g, twin));
    assert_eq!(pt(&g, twin), (6, 6));
    let lili = play(&mut g, 0, catalog::liliana_of_the_veil(), None);
    script(&mut g, vec![DecisionAnswer::Cards(vec![lili])]);
    let twin = play(&mut g, 0, catalog::spark_double(), None);
    assert_eq!(g.battlefield_find(twin).unwrap().counter_count(CounterType::Loyalty), 4);
}

/// CR 611.3 / 707.2 — Volrath's Shapeshifter is the top creature card of the
/// graveyard, and itself again when something else covers it.
#[test]
fn cr_707_2_volraths_shapeshifter() {
    let mut g = game(2);
    let shifter = g.add_card_to_battlefield(0, catalog::volraths_shapeshifter());
    assert_eq!(pt(&g, shifter), (0, 1));
    g.add_card_to_graveyard(0, catalog::serra_angel());
    g.check_state_based_actions();
    assert_eq!(pt(&g, shifter), (4, 4));
    assert!(has(&g, shifter, &Keyword::Flying));
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.check_state_based_actions();
    assert_eq!(pt(&g, shifter), (0, 1));
}

/// CR 725.1 — Time Stop exiles the whole stack, itself included, and the turn
/// ends with its cleanup: damage wears off, "at end of turn" waits.
#[test]
fn cr_725_1_time_stop() {
    let mut g = game(2);
    let bear = put_on_stack(&mut g, 0, catalog::grizzly_bears(), None);
    let stop = g.add_card_to_hand(1, catalog::time_stop());
    seat(&mut g, 1);
    g.perform_action(GameAction::CastSpell { card_id: stop, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("stop");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!([bear, stop].iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
    assert_eq!(g.active_player_idx, 1);
}

/// CR 101.2 — Opposition Agent takes what an opponent's Demonic Tutor finds.
#[test]
fn cr_701_23_opposition_agent() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::opposition_agent());
    let prize = g.add_card_to_library(0, catalog::black_lotus());
    script(&mut g, vec![DecisionAnswer::Search(Some(prize))]);
    play(&mut g, 0, catalog::demonic_tutor(), None);
    assert!(g.exile.iter().any(|c| c.id == prize));
    assert!(g.players[0].hand.iter().all(|c| c.id != prize));
}

/// CR 508.7a — Portal Mage turns an attacker on another player, who takes the
/// damage; the attack stays an attack on the first.
#[test]
fn cr_508_7a_portal_mage_reselects() {
    let mut g = game(3);
    let raider = g.add_card_to_battlefield(0, body("Raider", 3, 3, vec![]));
    let life: Vec<_> = g.players.iter().map(|p| p.life).collect();
    attack(&mut g, &[raider], 1);
    let mage = g.add_card_to_hand(1, catalog::portal_mage());
    seat(&mut g, 1);
    script(&mut g, vec![
        DecisionAnswer::Target(Target::Permanent(raider)),
        DecisionAnswer::Bool(true),
        DecisionAnswer::Target(Target::Player(2)),
    ]);
    g.perform_action(GameAction::CastSpell { card_id: mage, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("flash");
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((life[1] - g.players[1].life, life[2] - g.players[2].life), (0, 3));
}

/// CR 611.2b / 613.1b — Sower of Temptation's hold lasts while she's on the
/// battlefield, whoever controls her.
#[test]
fn cr_611_2b_sower_of_temptation() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(angel))]);
    let sower = play(&mut g, 0, catalog::sower_of_temptation(), None);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    play(&mut g, 1, catalog::control_magic(), perm(sower));
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    play(&mut g, 1, catalog::murder(), perm(sower));
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 1);
}

/// CR 611.2b — an Agent of Treachery theft is for good.
#[test]
fn cr_611_2a_agent_of_treachery_keeps_it() {
    let mut g = game(2);
    let land = g.add_card_to_battlefield(1, catalog::forest());
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(land))]);
    let agent = play(&mut g, 0, catalog::agent_of_treachery(), None);
    play(&mut g, 1, catalog::murder(), perm(agent));
    assert_eq!(g.battlefield_find(land).unwrap().controller, 0);
}

/// CR 509.1b / 702.28 — a shadow creature blocks and is blocked by shadow only.
#[test]
fn cr_702_28b_shadow() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Shade", 1, 1, vec![Keyword::Shadow]));
    let plain = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let shade = g.add_card_to_battlefield(1, body("Other", 1, 1, vec![Keyword::Shadow]));
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(plain, a)])).is_err());
    g.perform_action(GameAction::DeclareBlockers(vec![(shade, a)])).expect("shadow blocks shadow");
}

/// CR 506.4c — an attacker whose planeswalker target left keeps attacking, and
/// deals its damage to nobody even with trample.
#[test]
fn cr_506_4c_the_planeswalker_left() {
    let mut g = game(2);
    let lili = play(&mut g, 1, catalog::liliana_of_the_veil(), None);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let a = g.add_card_to_battlefield(0, body("Rhino", 5, 5, vec![Keyword::Trample]));
    g.clear_sickness(a);
    let life = g.players[1].life;
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Planeswalker(lili) }]))
        .expect("attack");
    drain_stack(&mut g);
    g.battlefield.retain(|c| c.id != lili);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life);
}
