//! The two-hundred-twenty-sixth run: Comprehensive Rules subrules no test
//! named — keyword instances, layers, replacements, shuffles and copies.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

pub(super) fn game(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    stock_libraries(&mut g, 10);
    for p in 0..n {
        fund(&mut g, p);
        // "Target player" slots aim as a bot's do: a drain at an opponent.
        g.players[p].hostile_player_targets = true;
    }
    g
}

pub(super) fn fund(g: &mut GameState, p: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[p].mana_pool.add(c, 12);
    }
    g.players[p].mana_pool.add_colorless(12);
}

/// Cast `def` from `p`'s hand on their own turn and let it resolve.
pub(super) fn play(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let id = put_on_stack(g, p, def, target);
    drain_stack(g);
    id
}

pub(super) fn put_on_stack(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let id = g.add_card_to_hand(p, def);
    fund(g, p);
    if g.stack.is_empty() {
        g.active_player_idx = p;
    }
    g.priority.player_with_priority = p;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    id
}

pub(super) fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

pub(super) fn has(g: &GameState, id: CardId, k: &Keyword) -> bool {
    g.computed_permanent(id).expect("on the battlefield").keywords().contains(k)
}

pub(super) fn step_to(g: &mut GameState, step: TurnStep) {
    for _ in 0..400 {
        if g.step == step && g.stack.is_empty() {
            return;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    panic!("never reached {step:?}");
}

pub(super) fn attack(g: &mut GameState, attackers: &[CardId], defender: usize) {
    for &a in attackers {
        g.clear_sickness(a);
    }
    step_to(g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(
        attackers.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(defender) }).collect(),
    ))
    .expect("attack");
}

pub(super) fn block(g: &mut GameState, blocks: &[(CardId, CardId)]) {
    drain_stack(g);
    step_to(g, TurnStep::DeclareBlockers);
    g.perform_action(GameAction::DeclareBlockers(blocks.to_vec())).expect("block");
}

pub(super) fn body(name: &'static str, p: i32, t: i32, keywords: Vec<Keyword>) -> CardDefinition {
    CardDefinition { name, card_types: vec![CardType::Creature], power: p, toughness: t, keywords, ..Default::default() }
}

/// The mana value the engine's filters read.
pub(super) fn mv(g: &GameState, id: CardId) -> u32 {
    (0..30)
        .find(|&n| g.evaluate_requirement_static(&SelectionRequirement::ManaValueAtMost(n), &Target::Permanent(id), 0, None))
        .expect("a mana value under 30")
}

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

/// CR 702.45b — two bushido instances each trigger.
#[test]
fn cr_702_45b_two_bushidos_each_trigger() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Twice", 2, 2, vec![Keyword::Bushido(1), Keyword::Bushido(2)]));
    let b = g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![Keyword::Bushido(1), Keyword::Bushido(1)]));
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    drain_stack(&mut g);
    assert_eq!(pt(&g, a), (5, 5));
    assert_eq!(pt(&g, b), (2, 11));
}

/// CR 702.23b / 702.23c — each rampage counts the blockers beyond the first as
/// it resolves: rampage 2 twice against three blockers is +8/+8.
#[test]
fn cr_702_23c_two_rampages_against_three_blockers() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Twice", 2, 2, vec![Keyword::Rampage(2), Keyword::Rampage(2)]));
    let bs: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![]))).collect();
    attack(&mut g, &[a], 1);
    block(&mut g, &bs.iter().map(|&b| (b, a)).collect::<Vec<_>>());
    drain_stack(&mut g);
    assert_eq!(pt(&g, a), (10, 10));
}

/// CR 702.25a-b — flanking twice shrinks a blocker twice, and a blocker with
/// flanking not at all.
#[test]
fn cr_702_25a_flanking_twice_and_against_flanking() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Knight", 2, 2, vec![Keyword::Flanking, Keyword::Flanking]));
    let plain = g.add_card_to_battlefield(1, body("Wall", 3, 9, vec![]));
    let flanker = g.add_card_to_battlefield(1, body("Rider", 3, 9, vec![Keyword::Flanking]));
    attack(&mut g, &[a], 1);
    block(&mut g, &[(plain, a), (flanker, a)]);
    drain_stack(&mut g);
    assert_eq!(pt(&g, plain), (1, 7));
    assert_eq!(pt(&g, flanker), (3, 9));
}

/// CR 702.68b / 702.121b / 702.108b — frenzy, melee and prowess held twice.
#[test]
fn cr_702_121b_two_melees_frenzies_and_prowesses() {
    for (kw, want) in [(Keyword::Frenzy(1), (4, 2)), (Keyword::Melee, (4, 4))] {
        let mut g = game(2);
        let a = g.add_card_to_battlefield(0, body("Twice", 2, 2, vec![kw.clone(), kw.clone()]));
        attack(&mut g, &[a], 1);
        block(&mut g, &[]);
        drain_stack(&mut g);
        assert_eq!(pt(&g, a), want, "{kw:?}");
    }
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Monk", 2, 2, vec![Keyword::Prowess, Keyword::Prowess]));
    play(&mut g, 0, catalog::opt(), None);
    assert_eq!(pt(&g, a), (4, 4));
}

/// CR 702.86b — two annihilators each trigger.
#[test]
fn cr_702_86b_two_annihilators_each_trigger() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Titan", 2, 2, vec![Keyword::Annihilator(1), Keyword::Annihilator(2)]));
    for _ in 0..5 {
        g.add_card_to_battlefield(1, catalog::forest());
    }
    attack(&mut g, &[a], 1);
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1).count(), 2);
}

/// CR 702.164b / 702.70b — toxic adds up, poisonous triggers twice.
#[test]
fn cr_702_164b_toxic_adds_up_and_poisonous_triggers_twice() {
    for kw in [Keyword::Toxic(2), Keyword::Poisonous(2)] {
        let mut g = game(2);
        let a = g.add_card_to_battlefield(0, body("Viper", 1, 1, vec![kw.clone(), kw.clone()]));
        attack(&mut g, &[a], 1);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(g.players[1].poison_counters, 4, "{kw:?}");
    }
}

/// CR 702.44d / 702.54c — enters-with keywords held twice.
#[test]
fn cr_702_44d_two_enters_with_keywords_add_up() {
    for (kw, want) in [(Keyword::Bloodthirst(1), 2), (Keyword::Bloodthirst(2), 4)] {
        let mut g = game(2);
        play(&mut g, 0, catalog::shock(), Some(Target::Player(1)));
        let id = play(&mut g, 0, body("Twice", 1, 1, vec![kw.clone(), kw.clone()]), None);
        assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), want, "{kw:?}");
    }
    let mut g = game(2);
    let def = CardDefinition {
        cost: crabomination::mana::cost(&[crabomination::mana::u(), crabomination::mana::g()]),
        ..body("Etched", 1, 1, vec![Keyword::Sunburst, Keyword::Sunburst])
    };
    let id = play(&mut g, 0, def, None);
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne), 4, "sunburst");
}

/// CR 702.63c / 702.32b — vanishing twice removes two time counters a turn.
#[test]
fn cr_702_63c_two_vanishings_each_tick() {
    let mut g = game(2);
    let id = play(&mut g, 0, body("Wisp", 1, 1, vec![Keyword::Vanishing(2), Keyword::Vanishing(2)]), None);
    assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Time), 4);
    while !(g.active_player_idx == 0 && g.step == TurnStep::Draw) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.battlefield_find(id).map(|c| c.counter_count(CounterType::Time)), Some(2));
}

/// CR 702.64c / 615.10 — absorb 1 twice prevents 2 from each source.
#[test]
fn cr_702_64c_absorb_instances_add_up() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Sliver", 1, 5, vec![Keyword::Absorb(1), Keyword::Absorb(1)]));
    let b = g.add_card_to_battlefield(1, body("X", 3, 9, vec![]));
    let c = g.add_card_to_battlefield(1, body("Y", 3, 9, vec![]));
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a), (c, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(a).unwrap().damage, 2, "one from each");
}

/// CR 615.10 — Urza's Armor prevents 1 from each source of a simultaneous
/// strike.
#[test]
fn cr_615_10_a_static_prevents_from_each_source() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::urzas_armor());
    let a = g.add_card_to_battlefield(0, body("X", 3, 3, vec![]));
    let b = g.add_card_to_battlefield(0, body("Y", 2, 2, vec![]));
    let life = g.players[1].life;
    attack(&mut g, &[a, b], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 3);
}

/// CR 611.3c — a lord's bonus is there as the creature enters, so "with power
/// 4 or greater enters" hears a 3/3 under Glorious Anthem.
#[test]
fn cr_611_3c_statics_apply_before_enters_triggers_are_matched() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    g.add_card_to_battlefield(0, catalog::garruks_packleader());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let deck = g.players[0].library.len();
    play(&mut g, 0, body("Giant", 3, 3, vec![]), None);
    assert_eq!(deck - g.players[0].library.len(), 1);
}

/// CR 611.2e — "It's a black Zombie in addition" applies as the creature
/// enters: a Zombie-enters trigger hears it.
#[test]
fn cr_611_2e_a_type_given_by_the_put_applies_as_it_enters() {
    let mut g = game(2);
    let champ = g.add_card_to_battlefield(0, catalog::champion_of_the_perished());
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::rise_from_the_grave(), perm(bear));
    let c = g.computed_permanent(bear).expect("returned");
    assert!(c.subtypes().creature_types.contains(&CreatureType::Zombie));
    assert!(c.colors.contains(&Color::Black));
    assert_eq!(g.battlefield_find(champ).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// CR 700.5 / 613 — a God under Humility loses the ability that stops it being
/// a creature only in layer 6, after layer 4 applied it: still no creature.
#[test]
fn cr_613_6_a_god_under_humility_is_still_no_creature() {
    let mut g = game(2);
    let god = g.add_card_to_battlefield(0, catalog::purphoros_god_of_the_forge());
    g.add_card_to_battlefield(1, catalog::humility());
    assert!(!g.computed_permanent(god).unwrap().card_types().contains(&CardType::Creature));
}

/// CR 701.10c — doubling a negative power makes it more negative.
#[test]
fn cr_701_10c_doubling_a_negative_power() {
    let mut g = game(2);
    let c = g.add_card_to_battlefield(0, body("Weakling", -1, 3, vec![]));
    play(&mut g, 0, catalog::unleash_fury(), perm(c));
    assert_eq!(pt(&g, c), (-2, 3));
}

/// CR 613.6 — "can't have or gain": Jump under an opposing Archetype of
/// Imagination gives nothing.
#[test]
fn cr_113_11_cant_have_or_gain_beats_a_later_grant() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::archetype_of_imagination());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::jump(), perm(bear));
    assert!(!has(&g, bear, &Keyword::Flying));
}

/// CR 614.10a — two "skip your next turn"s skip two turns.
#[test]
fn cr_614_10a_two_skips_of_the_next_turn_skip_two() {
    let mut g = game(2);
    stock_libraries(&mut g, 20);
    play(&mut g, 0, catalog::meditate(), None);
    play(&mut g, 0, catalog::meditate(), None);
    let mut order = vec![];
    let mut last = g.turn_number;
    while order.len() < 4 {
        g.perform_action(GameAction::PassPriority).expect("pass");
        if g.turn_number != last {
            last = g.turn_number;
            order.push(g.active_player_idx);
        }
        for p in 0..2 {
            let n = g.players[p].hand.len();
            if n > 4 {
                g.players[p].hand.truncate(2);
            }
        }
    }
    assert_eq!(order, vec![1, 1, 1, 0]);
}

/// CR 614.11 — a draw is replaced even with nothing to draw: Words of Worship
/// over an empty library gains 5 and loses nobody.
#[test]
fn cr_614_11_an_empty_librarys_draw_is_still_replaced() {
    let mut g = game(2);
    let words = g.add_card_to_battlefield(0, catalog::words_of_worship());
    g.players[0].library.clear();
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: words, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    let mut ev = vec![];
    g.draw_one(0, &mut ev);
    g.check_state_based_actions();
    assert_eq!(g.players[0].life, life + 5);
    assert!(!g.players[0].eliminated);
}

/// CR 702.15c / 113.7a — a Collared Mogg Fanatic sacrificed for its own
/// ability still deals its damage with lifelink and deathtouch.
#[test]
fn cr_702_15c_a_departed_sources_damage_keeps_lifelink_and_deathtouch() {
    let mut g = game(2);
    let fan = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    let collar = g.add_card_to_battlefield(0, catalog::basilisk_collar());
    g.battlefield_find_mut(collar).unwrap().attached_to = Some(fan);
    let wall = g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![]));
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fan, ability_index: 0, target: perm(wall), additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 1);
    assert!(g.battlefield_find(wall).is_none(), "deathtouch");
}

/// CR 702.90d / 702.80b — the same with infect (Tainted Strike).
#[test]
fn cr_702_90d_a_departed_sources_damage_keeps_infect() {
    let mut g = game(2);
    let fan = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    play(&mut g, 0, catalog::tainted_strike(), perm(fan));
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fan, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[1].poison_counters), (life, 1));
}

/// CR 603.10c — "becomes unattached" looks back: a Grafted Exoskeleton that is
/// destroyed takes its creature with it.
#[test]
fn cr_603_10c_a_destroyed_equipment_became_unattached() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let exo = g.add_card_to_battlefield(0, catalog::grafted_exoskeleton());
    g.perform_action(GameAction::Equip { equipment: exo, target: bear }).expect("equip");
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (4, 4));
    play(&mut g, 1, catalog::naturalize(), perm(exo));
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 702.16n — Spectra Ward's protection from all colors doesn't remove
/// Auras: neither itself nor a green one already there.
#[test]
fn cr_702_16n_spectra_ward_removes_no_aura() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rancor = play(&mut g, 0, catalog::rancor(), perm(bear));
    let ward = play(&mut g, 0, catalog::spectra_ward(), perm(bear));
    assert!(g.battlefield_find(ward).is_some() && g.battlefield_find(rancor).is_some());
    assert_eq!(pt(&g, bear), (6, 4));
}

/// CR 701.24d — shuffling an empty graveyard into a library still shuffles it.
#[test]
fn cr_701_24d_shuffling_nothing_in_still_shuffles() {
    let mut g = game(2);
    let trick = g.add_card_to_battlefield(0, catalog::cosis_trickster());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let time = g.add_card_to_battlefield(1, catalog::elixir_of_immortality());
    g.clear_sickness(time);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    // The Elixir is gone by the time its ability resolves, and nothing else
    // was in the graveyard.
    g.perform_action(GameAction::ActivateAbility {
        card_id: time, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    let _ = g.remove_from_battlefield_to_exile(time);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(trick).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// CR 701.23d — a search for "a card" must find one; CR 701.23b — one for a
/// stated quality needn't.
#[test]
fn cr_701_23d_a_search_for_any_card_must_find() {
    let mut g = game(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(None)]));
    let hand = g.players[0].hand.len();
    play(&mut g, 0, catalog::demonic_tutor(), None);
    assert_eq!(g.players[0].hand.len(), hand + 1, "a card is found");
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(None)]));
    play(&mut g, 0, catalog::sylvan_scrying(), None);
    assert_eq!(g.players[0].hand.len(), hand + 1, "a land card may be missed");
}

/// CR 119.7 / 701.12g — exchanging life totals is gaining and losing life: it
/// triggers lifegain, and a player who can't gain life can't make it.
#[test]
fn cr_701_12g_exchanging_life_totals_gains_and_loses() {
    let conduit = |g: &mut GameState| {
        let c = g.add_card_to_battlefield(0, catalog::soul_conduit());
        g.clear_sickness(c);
        g.perform_action(GameAction::ActivateAbility {
            card_id: c, ability_index: 0, target: Some(Target::Player(0)),
            additional_targets: vec![Target::Player(1)], x_value: None, mode: None,
        })
        .expect("activate");
        drain_stack(g);
    };
    let mut g = game(2);
    let mate = g.add_card_to_battlefield(0, catalog::ajanis_pridemate());
    g.players[0].life = 5;
    conduit(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (20, 5));
    assert_eq!(g.battlefield_find(mate).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::erebos_god_of_the_dead());
    g.players[0].life = 5;
    conduit(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (5, 20), "no exchange");
}

/// CR 704.5p — an Equipment that becomes a creature falls off its host.
#[test]
fn cr_704_5p_an_animated_equipment_becomes_unattached() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.perform_action(GameAction::Equip { equipment: axe, target: bear }).expect("equip");
    drain_stack(&mut g);
    play(&mut g, 0, catalog::march_of_the_machines(), None);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, None);
    assert_eq!(pt(&g, bear), (2, 2));
}

/// CR 704.5s — a Saga with no chapter abilities isn't sacrificed: Urza's Saga
/// under Blood Moon stays.
#[test]
fn cr_704_5s_a_saga_without_chapters_stays() {
    let mut g = game(2);
    let saga = g.add_card_to_battlefield(0, catalog::urzas_saga());
    g.battlefield_find_mut(saga).unwrap().add_counters(CounterType::Lore, 1);
    g.add_card_to_battlefield(1, catalog::blood_moon());
    g.check_state_based_actions();
    assert!(g.battlefield_find(saga).is_some());
}

/// CR 707.9d — a copy with its own power and toughness doesn't copy the
/// ability that defines them.
#[test]
fn cr_707_9d_quicksilver_gargantuan_over_a_tarmogoyf_is_7_7() {
    let mut g = game(2);
    let goyf = g.add_card_to_battlefield(1, catalog::tarmogoyf());
    g.add_card_to_graveyard(1, catalog::lightning_bolt());
    g.add_card_to_graveyard(1, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![goyf])]));
    let garg = play(&mut g, 0, catalog::quicksilver_gargantuan(), None);
    assert_eq!(g.battlefield_find(garg).unwrap().definition.name, "Tarmogoyf");
    assert_eq!(pt(&g, garg), (7, 7));
}

/// CR 707.8a — a token copy of a double-faced permanent has both faces.
#[test]
fn cr_707_8a_a_token_copy_of_a_double_faced_creature_transforms() {
    let mut g = game(2);
    let delver = g.add_card_to_battlefield(0, catalog::delver_of_secrets());
    play(&mut g, 0, catalog::rite_of_replication(), perm(delver));
    let token = g.battlefield.iter().find(|c| c.is_token).expect("token").id;
    let mut ev = vec![];
    g.transform_permanent(token, &mut ev);
    assert_eq!(pt(&g, token), (3, 2));
}

/// CR 712.6d — a copy of a back face has mana value 0; the card itself keeps
/// its front's.
#[test]
fn cr_712_6d_a_copy_of_a_back_face_has_mana_value_0() {
    let mut g = game(2);
    let delver = g.add_card_to_battlefield(0, catalog::delver_of_secrets());
    let mut ev = vec![];
    g.transform_permanent(delver, &mut ev);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![delver])]));
    let copy = play(&mut g, 1, catalog::clone_card(), None);
    assert_eq!(pt(&g, copy), (3, 2));
    assert_eq!(mv(&g, delver), 1);
    assert_eq!(mv(&g, copy), 0);
}
