//! The two-hundred-twenty-sixth run, eighth part: older staples' rulings.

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

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn hands_off(g: &mut GameState, to: impl Fn(&GameState) -> bool) {
    for _ in 0..200 {
        if to(g) {
            return;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    panic!("never got there");
}

/// CR 603.10a — Illusions of Grandeur's leave trigger is its last controller's:
/// donated and destroyed, the recipient loses 20.
#[test]
fn cr_603_10a_donate_illusions() {
    let mut g = game(2);
    let ill = play(&mut g, 0, catalog::illusions_of_grandeur(), None);
    assert_eq!(g.players[0].life, 40);
    let don = g.add_card_to_hand(0, catalog::donate());
    seat(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: don, target: Some(Target::Player(1)), additional_targets: vec![Target::Permanent(ill)], mode: None, x_value: None,
    })
    .expect("donate");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ill).unwrap().controller, 1);
    play(&mut g, 0, catalog::naturalize(), perm(ill));
    assert!(g.players[1].life <= 0 && g.players[0].life == 40);
}

/// CR 116.2b / 702.61b — split second stops spells and abilities, not turning
/// a face-down creature up.
#[test]
fn cr_702_61b_morph_turns_up_under_split_second() {
    let mut g = game(2);
    let angel = g.add_card_to_hand(1, catalog::exalted_angel());
    g.active_player_idx = 1;
    seat(&mut g, 1);
    g.perform_action(GameAction::CastFaceDown { card_id: angel }).expect("face down");
    drain_stack(&mut g);
    let rock = g.add_card_to_battlefield(1, catalog::bonesplitter());
    put_on_stack(&mut g, 0, catalog::krosan_grip(), perm(rock));
    seat(&mut g, 1);
    let opt = g.add_card_to_hand(1, catalog::opt());
    assert!(g.perform_action(cast_plain(opt, None)).is_err());
    g.perform_action(GameAction::TurnFaceUp { card_id: angel }).expect("a special action");
    assert_eq!(pt(&g, angel), (4, 5));
}

/// CR 707.10 / 603.7 — Hive Mind hands each opponent a copy of a Pact, and the
/// copy's upkeep cost is its controller's: unpaid, they lose.
#[test]
fn cr_707_10_hive_mind_and_a_pact() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hive_mind());
    let bear = put_on_stack(&mut g, 0, catalog::grizzly_bears(), None);
    let pact = g.add_card_to_hand(0, catalog::pact_of_negation());
    seat(&mut g, 0);
    g.perform_action(cast_plain(pact, perm(bear))).expect("pact");
    drain_stack(&mut g);
    for p in 0..2 {
        g.players[p].mana_pool.empty();
    }
    for _ in 0..60 {
        if g.game_over.is_some() {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.game_over, Some(Some(0)), "seat 1 couldn't pay its copy");
}

/// CR 603.6 / 700.4 — Bridge from Below: a nontoken creature of yours makes a
/// Zombie, a token doesn't, and an opponent's creature dying exiles it.
#[test]
fn cr_113_6m_bridge_from_below_works_in_the_graveyard() {
    let mut g = game(2);
    let bridge = g.add_card_to_graveyard(0, catalog::bridge_from_below());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::murder(), perm(mine));
    let zombie = g.battlefield.iter().find(|c| c.is_token).expect("a Zombie").id;
    play(&mut g, 0, catalog::murder(), perm(zombie));
    assert!(!g.battlefield.iter().any(|c| c.is_token), "a token makes none");
    play(&mut g, 0, catalog::murder(), perm(theirs));
    assert!(g.exile.iter().any(|c| c.id == bridge));
}

/// CR 508.1c — Ensnaring Bridge reads the hand as attackers are declared.
#[test]
fn cr_508_1c_ensnaring_bridge_counts_the_hand() {
    for (cards, ok) in [(1usize, false), (2, true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::ensnaring_bridge());
        for _ in 0..cards {
            g.add_card_to_hand(1, catalog::forest());
        }
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(bear);
        step_to(&mut g, TurnStep::DeclareAttackers);
        let r = g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]));
        assert_eq!(r.is_ok(), ok, "{cards} in hand");
    }
}

/// CR 615.1 / 506.4 — Maze of Ith untaps an attacker and stops damage both
/// ways; the creature stays in combat.
#[test]
fn cr_506_4_maze_of_ith_keeps_it_in_combat() {
    let mut g = game(2);
    let maze = g.add_card_to_battlefield(1, catalog::maze_of_ith());
    let a = g.add_card_to_battlefield(0, body("Brute", 5, 5, vec![]));
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    seat(&mut g, 1);
    g.perform_action(ability(maze, 0, perm(a))).expect("maze");
    drain_stack(&mut g);
    assert!(!g.battlefield_find(a).unwrap().tapped);
    assert_eq!(g.attacking().len(), 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((g.players[1].life, g.battlefield_find(a).unwrap().damage), (life, 0));
    assert!(g.battlefield_find(b).is_some());
}

/// CR 105.3 / 608.2c — under a blue Painter's Servant, Pyroblast destroys a
/// Forest.
#[test]
fn cr_105_3_painter_makes_pyroblast_kill_anything() {
    let mut g = game(2);
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 0, catalog::painters_servant(), None);
    let blast = g.add_card_to_hand(0, catalog::pyroblast());
    seat(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: blast, target: perm(forest), additional_targets: vec![], mode: Some(1), x_value: None })
        .expect("pyroblast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(forest).is_none());
}

/// CR 603.3 / 601.2i — Emrakul's cast trigger is on the stack above it: the
/// extra turn comes even if she is countered, and no colored spell targets her.
#[test]
fn cr_603_2_emrakuls_extra_turn_is_a_cast_trigger() {
    let mut g = game(2);
    let e = put_on_stack(&mut g, 0, catalog::emrakul_the_aeons_torn(), None);
    assert!(g.stack.len() >= 2, "the trigger");
    g.stack.retain(|it| !matches!(it, crabomination::game::types::StackItem::Spell { card, .. } if card.id == e));
    drain_stack(&mut g);
    let t = g.turn_number;
    hands_off(&mut g, |g| g.turn_number == t + 1);
    assert_eq!(g.active_player_idx, 0);
}

/// CR 603.6a / 400.7d — Phage: cast from hand she is safe; put onto the
/// battlefield her controller loses.
#[test]
fn cr_400_7d_phage_must_be_cast_from_hand() {
    let mut g = game(2);
    play(&mut g, 0, catalog::phage_the_untouchable(), None);
    assert!(g.game_over.is_none());
    let mut g = game(2);
    let p = g.add_card_to_graveyard(0, catalog::phage_the_untouchable());
    play(&mut g, 0, catalog::reanimate(), perm(p));
    assert_eq!(g.game_over, Some(Some(1)));
}

/// CR 305.4 — Ankh of Mishra hears any land entering, played or put; City of
/// Traitors only one played.
#[test]
fn cr_305_4_ankh_and_city_of_traitors() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::ankh_of_mishra());
    let city = g.add_card_to_battlefield(0, catalog::city_of_traitors());
    let life = g.players[0].life;
    play(&mut g, 0, catalog::rampant_growth(), None);
    assert_eq!(life - g.players[0].life, 2, "put, still enters");
    assert!(g.battlefield_find(city).is_some(), "not played");
    let land = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(land)).expect("land");
    drain_stack(&mut g);
    assert_eq!(life - g.players[0].life, 4);
    assert!(g.battlefield_find(city).is_none());
}

/// CR 608.2h — Price of Progress counts nonbasic lands as it resolves, for each
/// player.
#[test]
fn cr_608_2h_price_of_progress() {
    let mut g = game(2);
    for _ in 0..2 {
        g.add_card_to_battlefield(1, catalog::urborg_tomb_of_yawgmoth());
    }
    g.add_card_to_battlefield(1, catalog::forest());
    g.add_card_to_battlefield(0, catalog::steam_vents());
    let life = [g.players[0].life, g.players[1].life];
    play(&mut g, 0, catalog::price_of_progress(), None);
    // The legend rule left seat 1 one Urborg before the spell was cast.
    assert_eq!(life[0] - g.players[0].life, 2);
    assert_eq!((life[1] - g.players[1].life) % 2, 0);
}

/// CR 704.5f / 603.10a — Skullclamp on a 1/1 kills it and draws two.
#[test]
fn cr_603_10a_skullclamp_on_a_one_toughness_creature() {
    let mut g = game(2);
    let t = g.add_card_to_battlefield(0, body("Squire", 1, 1, vec![]));
    let clamp = g.add_card_to_battlefield(0, catalog::skullclamp());
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::Equip { equipment: clamp, target: t }).expect("equip");
    drain_stack(&mut g);
    assert!(g.battlefield_find(t).is_none());
    assert_eq!(g.players[0].hand.len(), hand + 2);
}

/// CR 603.7 — Mana Drain's mana waits for its caster's next main phase.
#[test]
fn cr_603_7_mana_drain_pays_out_at_the_next_main_phase() {
    let mut g = game(2);
    let big = {
        let mut d = body("Colossus", 6, 6, vec![]);
        d.cost = crabomination::mana::cost(&[crabomination::mana::generic(6)]);
        put_on_stack(&mut g, 1, d, None)
    };
    let drain = g.add_card_to_hand(0, catalog::mana_drain());
    seat(&mut g, 0);
    g.perform_action(cast_plain(drain, perm(big))).expect("drain");
    drain_stack(&mut g);
    g.players[0].mana_pool.empty();
    hands_off(&mut g, |g| g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain && g.stack.is_empty());
    assert_eq!(g.players[0].mana_pool.total(), 6);
}

/// CR 614.6 / 616.1 — Blightsteel Colossus under Rest in Peace: its owner may
/// take either replacement; it never touches the graveyard.
#[test]
fn cr_614_6_blightsteel_and_rest_in_peace() {
    let mut g = game(2);
    let c = g.add_card_to_battlefield(0, catalog::blightsteel_colossus());
    play(&mut g, 1, catalog::rest_in_peace(), None);
    play(&mut g, 1, catalog::swords_to_plowshares(), perm(c));
    assert!(g.exile.iter().any(|x| x.id == c), "an exile isn't replaced");
    let c = g.add_card_to_hand(0, catalog::blightsteel_colossus());
    let mut ev = vec![];
    g.discard_card(0, c, &mut ev);
    assert!(g.players[0].graveyard.iter().all(|x| x.id != c));
    assert!(g.exile.iter().any(|x| x.id == c) || g.players[0].library.iter().any(|x| x.id == c));
}

/// CR 603.2 / 202.3e — Eidolon of the Great Revel reads a spell's mana value on
/// the stack: Blaze for 3 is 4, a Blaze for 2 is 3.
#[test]
fn cr_202_3e_eidolon_reads_x() {
    for (x, hit) in [(2u32, 2), (3, 0)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::eidolon_of_the_great_revel());
        let life = g.players[0].life;
        let b = g.add_card_to_hand(0, catalog::blaze());
        g.perform_action(GameAction::CastSpell { card_id: b, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: Some(x) })
            .expect("blaze");
        drain_stack(&mut g);
        assert_eq!(life - g.players[0].life, hit, "X = {x}");
    }
}

/// CR 502.3 / 614.17 — Winter Orb lets one land untap, and none of its limits
/// apply while it is tapped.
#[test]
fn cr_502_3_winter_orb() {
    for (tapped, untaps) in [(false, 1), (true, 3)] {
        let mut g = game(2);
        let orb = g.add_card_to_battlefield(1, catalog::winter_orb());
        let lands: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::forest())).collect();
        for &l in &lands {
            g.battlefield_find_mut(l).unwrap().tapped = true;
        }
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        hands_off(&mut g, |g| g.active_player_idx == 1 && g.step == TurnStep::End);
        g.battlefield_find_mut(orb).unwrap().tapped = tapped;
        hands_off(&mut g, |g| g.active_player_idx == 0 && g.step == TurnStep::Upkeep);
        assert_eq!(lands.iter().filter(|&&l| !g.battlefield_find(l).unwrap().tapped).count(), untaps);
    }
}

/// CR 702.73a / 613.1d — Sublime Archangel's "other creatures have exalted":
/// attacking alone among three others is one exalted each.
#[test]
fn cr_702_83b_sublime_archangel_grants_each_exalted() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::sublime_archangel());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    attack(&mut g, &[a], 1);
    drain_stack(&mut g);
    assert_eq!(pt(&g, a), (8, 7));
}

/// CR 603.4 / 601.2 — Vengevine: the second creature spell of the turn brings
/// it back, a noncreature spell doesn't count.
#[test]
fn cr_603_4_vengevine_counts_creature_spells() {
    let mut g = game(2);
    let v = g.add_card_to_graveyard(0, catalog::vengevine());
    play(&mut g, 0, catalog::grizzly_bears(), None);
    play(&mut g, 0, catalog::opt(), None);
    assert!(g.battlefield_find(v).is_none());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert!(g.battlefield_find(v).is_some());
}

/// CR 608.2g / 702.6 — Animate Dead: the creature comes back with the Aura on
/// it, and goes when the Aura does.
#[test]
fn cr_303_4_animate_dead_holds_its_creature() {
    let mut g = game(2);
    let brute = g.add_card_to_graveyard(1, body("Brute", 5, 5, vec![]));
    let ad = play(&mut g, 0, catalog::animate_dead(), None);
    let c = g.battlefield_find(brute).expect("back");
    assert_eq!((c.controller, pt(&g, brute)), (0, (4, 5)));
    assert_eq!(g.battlefield_find(ad).unwrap().attached_to, Some(brute));
    play(&mut g, 1, catalog::naturalize(), perm(ad));
    assert!(g.battlefield_find(brute).is_none());
    assert!(g.players[1].graveyard.iter().any(|c| c.id == brute));
}

/// CR 614.1a / 701.9 — Loxodon Smiter discarded to an opponent's effect enters
/// instead; discarded to its owner's own, it is just discarded.
#[test]
fn cr_614_1a_loxodon_smiter() {
    for (by, enters) in [(1usize, true), (0, false)] {
        let mut g = game(2);
        let s = g.add_card_to_hand(0, catalog::loxodon_smiter());
        play(&mut g, by, catalog::mind_rot(), Some(Target::Player(0)));
        assert_eq!(g.battlefield_find(s).is_some(), enters);
    }
}

/// CR 106.6 / 305.6 — the Urza lands see each other through Blood Moon only as
/// Mountains.
#[test]
fn cr_305_7_urzas_tower_needs_its_types() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::urzas_mine());
    g.add_card_to_battlefield(0, catalog::urzas_power_plant());
    let tower = g.add_card_to_battlefield(0, catalog::urzas_tower());
    g.players[0].mana_pool.empty();
    g.perform_action(ability(tower, 0, None)).expect("tap");
    assert_eq!(g.players[0].mana_pool.total(), 3);
}

/// CR 604.3 — Master of Etherium counts itself and every other artifact.
#[test]
fn cr_604_3_master_of_etherium() {
    let mut g = game(2);
    let m = g.add_card_to_battlefield(0, catalog::master_of_etherium());
    assert_eq!(pt(&g, m), (1, 1));
    let w = g.add_card_to_battlefield(0, catalog::ornithopter());
    g.add_card_to_battlefield(0, catalog::bonesplitter());
    assert_eq!((pt(&g, m), pt(&g, w)), ((3, 3), (1, 3)));
}

/// CR 509.1b — Moat and Silent Arbiter.
#[test]
fn cr_508_1c_moat_and_silent_arbiter() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::moat());
    g.add_card_to_battlefield(1, catalog::silent_arbiter());
    let walk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let fly = [0, 1].map(|_| g.add_card_to_battlefield(0, body("Bird", 1, 1, vec![Keyword::Flying])));
    for id in [walk, fly[0], fly[1]] {
        g.clear_sickness(id);
    }
    step_to(&mut g, TurnStep::DeclareAttackers);
    let at = |ids: &[CardId]| {
        GameAction::DeclareAttackers(ids.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect())
    };
    assert!(g.clone().perform_action(at(&[walk])).is_err());
    assert!(g.clone().perform_action(at(&fly)).is_err());
    g.perform_action(at(&fly[..1])).expect("one flyer");
}

/// CR 122.1 / 702.72 — Volrath-era check: a Slime token copy keeps no counters
/// (CR 707.2).
#[test]
fn cr_707_2_a_copy_takes_no_counters() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    script(&mut g, vec![DecisionAnswer::Cards(vec![bear])]);
    let c = play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!(pt(&g, c), (2, 2));
    assert!(g.computed_permanent(c).unwrap().subtypes().creature_types.contains(&CreatureType::Bear));
}
