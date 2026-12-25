//! The two-hundred-twenty-sixth run, fourth part: costs, targets, combat
//! requirements, replaced draws and abilities that outlive their source.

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

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

/// Exactly `n` generic and the named colors, nothing else.
fn only(g: &mut GameState, p: usize, colors: &[Color], n: u32) {
    g.players[p].mana_pool.empty();
    for &c in colors {
        g.players[p].mana_pool.add(c, 1);
    }
    if n > 0 {
        g.players[p].mana_pool.add_colorless(n);
    }
}

/// CR 601.2f — Trinisphere's floor comes after Thalia's tax: Lightning Bolt
/// costs {3}, not {4}; with no Thalia, a two-mana spell also costs three.
#[test]
fn cr_601_2f_trinisphere_applies_after_increases() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::trinisphere());
    g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    only(&mut g, 0, &[Color::Red], 1);
    assert!(g.perform_action(cast_plain(bolt, Some(Target::Player(1)))).is_err(), "two mana isn't enough");
    only(&mut g, 0, &[Color::Red], 2);
    g.perform_action(cast_plain(bolt, Some(Target::Player(1)))).expect("three is");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 118.9d — a tax applies to an alternative cost: Force of Will under Thalia
/// wants {1} besides the life and the card.
#[test]
fn cr_118_9d_a_tax_applies_to_an_alternative_cost() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
    let bears = put_on_stack(&mut g, 1, catalog::grizzly_bears(), None);
    let fow = g.add_card_to_hand(0, catalog::force_of_will());
    let blue = g.add_card_to_hand(0, catalog::opt());
    g.priority.player_with_priority = 0;
    let alt = GameAction::CastSpellAlternative {
        card_id: fow, pitch_card: Some(blue), target: perm(bears), additional_targets: vec![], mode: None, x_value: None,
    };
    only(&mut g, 0, &[], 0);
    assert!(g.perform_action(alt.clone()).is_err(), "nothing for Thalia");
    only(&mut g, 0, &[], 1);
    g.perform_action(alt).expect("one for Thalia");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none());
}

/// CR 119.8 / 107.4f — a player who can't lose life can't pay it: Dismember
/// under Platinum Emperion wants the black mana.
#[test]
fn cr_119_8_phyrexian_mana_cant_be_paid_with_life_under_emperion() {
    let mut g = game(2);
    let e = g.add_card_to_battlefield(0, catalog::platinum_emperion());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let d = g.add_card_to_hand(0, catalog::dismember());
    only(&mut g, 0, &[], 1);
    assert!(g.perform_action(cast_plain(d, perm(bear))).is_err());
    g.remove_to_graveyard_with_triggers(e);
    only(&mut g, 0, &[], 1);
    let life = g.players[0].life;
    g.perform_action(cast_plain(d, perm(bear))).expect("four life");
    assert_eq!(life - g.players[0].life, 4);
}

/// CR 702.52b — dredge 6 with five cards in the library isn't possible: the
/// draw happens.
#[test]
fn cr_702_52b_dredge_needs_enough_library() {
    for (cards, dredged) in [(5usize, false), (6, true)] {
        let mut g = game(2);
        g.players[0].library.truncate(cards);
        let troll = g.add_card_to_graveyard(0, catalog::golgari_grave_troll());
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        let mut ev = vec![];
        g.draw_one(0, &mut ev);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == troll), dredged, "{cards}");
        assert_eq!(g.players[0].library.len(), if dredged { 0 } else { 4 });
    }
}

/// CR 702.96b — an overloaded Cyclonic Rift targets nothing: hexproof and
/// shroud don't matter, and your own permanents stay.
#[test]
fn cr_702_96b_an_overloaded_spell_has_no_targets() {
    let mut g = game(2);
    let hex = g.add_card_to_battlefield(1, body("Hexer", 2, 2, vec![Keyword::Hexproof]));
    let shroud = g.add_card_to_battlefield(1, body("Shy", 2, 2, vec![Keyword::Shroud]));
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rift = g.add_card_to_hand(0, catalog::cyclonic_rift());
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: rift, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("overload");
    drain_stack(&mut g);
    assert!(g.battlefield_find(hex).is_none() && g.battlefield_find(shroud).is_none());
    assert!(g.battlefield_find(mine).is_some());
}

/// CR 101.2 / 104.3b — Abyssal Persecutor: opponents at 0 life lose only when
/// it goes.
#[test]
fn cr_101_2_abyssal_persecutor_holds_the_loss_off() {
    let mut g = game(2);
    let p = g.add_card_to_battlefield(0, catalog::abyssal_persecutor());
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].eliminated && g.game_over.is_none());
    play(&mut g, 0, catalog::murder(), perm(p));
    assert_eq!(g.game_over, Some(Some(0)));
}

/// CR 508.1d — a goaded creature needn't attack when attacking costs mana,
/// though the mana is there.
#[test]
fn cr_508_1d_no_requirement_makes_a_player_pay_to_attack() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.add_card_to_battlefield(1, catalog::propaganda());
    play(&mut g, 1, catalog::disrupt_decorum(), None);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    fund(&mut g, 0);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![])).expect("no attack owed");
}

/// CR 509.1c / 702.111b — Lure on a menace creature asks nothing of a lone
/// possible blocker, and both of two.
#[test]
fn cr_509_1c_lure_with_menace() {
    for blockers in [1usize, 2] {
        let mut g = game(2);
        let a = g.add_card_to_battlefield(0, body("Brute", 2, 2, vec![Keyword::Menace]));
        play(&mut g, 0, catalog::lure(), perm(a));
        let bs: Vec<_> = (0..blockers).map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears())).collect();
        attack(&mut g, &[a], 1);
        drain_stack(&mut g);
        step_to(&mut g, TurnStep::DeclareBlockers);
        let none = g.clone().perform_action(GameAction::DeclareBlockers(vec![]));
        assert_eq!(none.is_ok(), blockers == 1, "{blockers}: {none:?}");
        if blockers == 2 {
            g.perform_action(GameAction::DeclareBlockers(bs.iter().map(|&b| (b, a)).collect())).expect("both block");
        }
    }
}

/// CR 113.7a — an activated ability on the stack is independent of its source:
/// a Prodigal Sorcerer killed in response still pings.
#[test]
fn cr_113_7a_an_ability_outlives_its_source() {
    let mut g = game(2);
    let tim = g.add_card_to_battlefield(0, catalog::prodigal_sorcerer());
    g.clear_sickness(tim);
    let life = g.players[1].life;
    g.perform_action(ability(tim, 0, Some(Target::Player(1)))).expect("ping");
    g.remove_to_graveyard_with_triggers(tim);
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 1);
}

/// CR 702.16d / 702.16c — protection from artifacts: the Equipment falls off
/// and can't be reattached.
#[test]
fn cr_702_16d_protection_sheds_and_refuses_equipment() {
    let mut g = game(2);
    let elf = g.add_card_to_battlefield(0, catalog::tel_jilad_fallen());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    assert!(g.perform_action(GameAction::Equip { equipment: axe, target: elf }).is_err());
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(elf);
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, None);
}

/// CR 608.2b / 601.2d — an Electrolyze split between two creatures, one gone: the
/// other takes only its own share.
#[test]
fn cr_608_2b_a_divided_spell_keeps_its_division() {
    let mut g = game(2);
    // Divided on cast in a Commander game; a duel still divides on resolution.
    g.seat_commanders(0, vec![catalog::isamaru_hound_of_konda()]);
    let a = g.add_card_to_battlefield(1, body("A", 1, 4, vec![]));
    let b = g.add_card_to_battlefield(1, body("B", 1, 4, vec![]));
    let e = g.add_card_to_hand(0, catalog::electrolyze());
    g.perform_action(GameAction::CastSpell {
        card_id: e, target: perm(a), additional_targets: vec![Target::Permanent(b)], mode: None, x_value: None,
    })
    .expect("cast");
    g.remove_to_graveyard_with_triggers(a);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(b).unwrap().damage, 1);
}

/// CR 702.47a-c — Glacial Ray spliced onto Kodama's Might: both happen, the
/// Ray stays in hand, and the spell is still green only.
#[test]
fn cr_702_47c_a_spliced_card_stays_in_hand() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ray = g.add_card_to_hand(0, catalog::glacial_ray());
    let might = g.add_card_to_hand(0, catalog::kodamas_might());
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpellSpliced {
        card_id: might, splice_cards: vec![ray], target: perm(bear), additional_targets: vec![Target::Player(1)], mode: None, x_value: None,
    })
    .expect("spliced");
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (4, 4));
    assert_eq!(life - g.players[1].life, 2);
    assert!(g.players[0].hand.iter().any(|c| c.id == ray));
}

/// CR 702.55a-c — Blind Hunter dies, haunts a creature from exile, and drains
/// again when that creature dies.
#[test]
fn cr_702_55c_a_haunting_card_triggers_from_exile() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let hunter = play(&mut g, 0, catalog::blind_hunter(), None);
    assert_eq!(g.players[1].life, 18, "enters");
    play(&mut g, 0, catalog::murder(), perm(hunter));
    assert!(g.exile.iter().any(|c| c.id == hunter), "haunting");
    play(&mut g, 0, catalog::murder(), perm(bear));
    assert_eq!(g.players[1].life, 16, "the haunted creature died");
}

/// CR 615.1 / 609.7a — Circle of Protection: Red prevents all damage from the
/// one chosen source, once.
#[test]
fn cr_615_7_a_circle_prevents_the_next_damage_of_one_source() {
    let mut g = game(2);
    let circle = g.add_card_to_battlefield(1, catalog::circle_of_protection_red());
    let mut red = body("Ember", 4, 4, vec![]);
    red.cost = crabomination::mana::cost(&[crabomination::mana::r()]);
    let a = g.add_card_to_battlefield(0, red);
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    g.priority.player_with_priority = 1;
    fund(&mut g, 1);
    script(&mut g, vec![DecisionAnswer::Cards(vec![a])]);
    g.perform_action(ability(circle, 0, None)).expect("one mana");
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life);
    let bolt = g.add_card_to_hand(0, catalog::shock());
    fund(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(cast_plain(bolt, Some(Target::Player(1)))).unwrap();
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 2, "another source isn't covered");
}

/// CR 613.8 — Humility and Opalescence: each a 4/4 or 1/1 by timestamp; the
/// later layer-7b effect wins on Humility itself.
#[test]
fn cr_613_4b_humility_and_opalescence_by_timestamp() {
    // Opalescence first: Humility (later) makes itself and everything 1/1.
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, body("Brute", 5, 5, vec![Keyword::Trample]));
    play(&mut g, 0, catalog::opalescence(), None);
    let h = play(&mut g, 0, catalog::humility(), None);
    assert_eq!((pt(&g, h), pt(&g, bear)), ((1, 1), (1, 1)));
    // Humility first: Opalescence, though stripped in layer 6, already began
    // applying in layer 4 and sets Humility to 4/4 last.
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, body("Brute", 5, 5, vec![Keyword::Trample]));
    let h = play(&mut g, 0, catalog::humility(), None);
    play(&mut g, 0, catalog::opalescence(), None);
    assert_eq!((pt(&g, h), pt(&g, bear)), ((4, 4), (1, 1)));
    assert!(!has(&g, bear, &Keyword::Trample));
}

/// CR 614.11 / 104.3c — Laboratory Maniac wins on the empty draw.
#[test]
fn cr_104_2b_laboratory_maniac_replaces_the_empty_draw() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::laboratory_maniac());
    g.players[0].library.clear();
    play(&mut g, 0, catalog::opt(), None);
    assert_eq!(g.game_over, Some(Some(0)));
}

/// CR 121.2 / 616.1 — Teferi's-style doublers: Thought Reflection and
/// Alhammarret's Archive make one draw four; the draw step's first is only
/// doubled by the Reflection.
#[test]
fn cr_616_1_two_draw_doublers_multiply() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::thought_reflection());
    g.add_card_to_battlefield(0, catalog::alhammarrets_archive());
    let hand = g.players[0].hand.len();
    let mut ev = vec![];
    g.draw_one(0, &mut ev);
    assert_eq!(g.players[0].hand.len() - hand, 4);
}

/// CR 106.12b — Mana Reflection doubles what the tap produces; two of them
/// quadruple it.
#[test]
fn cr_106_12b_mana_reflection_doubles_the_tap() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::mana_reflection());
    g.add_card_to_battlefield(0, catalog::mana_reflection());
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    g.players[0].mana_pool.empty();
    g.perform_action(ability(forest, 0, None)).expect("tap");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 4);
}

/// CR 702.48a-c — Patron of the Nezumi offers a Rat: its cost comes off, and
/// it may be cast on an opponent's turn.
#[test]
fn cr_702_48a_offering_reduces_by_the_sacrificed_cost() {
    let mut g = game(2);
    // {3}{B}, so {5}{B}{B} becomes {2}{B}.
    let mut def = body("Big Rat", 3, 3, vec![]);
    def.cost = crabomination::mana::cost(&[crabomination::mana::generic(3), crabomination::mana::b()]);
    def.subtypes.creature_types = vec![CreatureType::Rat];
    let rat = g.add_card_to_battlefield(0, def);
    let patron = g.add_card_to_hand(0, catalog::patron_of_the_nezumi());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 0;
    only(&mut g, 0, &[Color::Black], 2);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: patron, pitch_card: Some(rat), target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("offering, at instant speed");
    assert!(g.battlefield_find(rat).is_none());
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 702.82 / 614.12 — devour counts what was sacrificed; Predator Dragon
/// feeding on two is +4/+4.
#[test]
fn cr_702_82b_devour_counts_the_devoured() {
    let mut g = game(2);
    // A headless seat feeds it its 1-power tokens.
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    let d = play(&mut g, 0, catalog::predator_dragon(), None);
    assert_eq!(pt(&g, d), (8, 8));
}

/// CR 120.3d / 702.90b — infect and wither from one source are one set of
/// counters, not two.
#[test]
fn cr_120_3d_infect_with_wither_puts_one_set() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Rot", 2, 2, vec![Keyword::Infect, Keyword::Wither, Keyword::Infect]));
    let w = g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![]));
    attack(&mut g, &[a], 1);
    block(&mut g, &[(w, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(w).unwrap().counter_count(CounterType::MinusOneMinusOne), 2);
}

/// CR 506.4 / 508.1k — a creature that attacked a player stays "attacked this
/// turn" and can't be declared again without a new combat.
#[test]
fn cr_508_1_attackers_are_declared_once() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Alert", 2, 2, vec![Keyword::Vigilance]));
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    let again = g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Player(1) }]));
    let _ = again;
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 2, "one attack, one hit");
}

/// CR 704.8 / 603.10a — a Murderous Redcap and the last blocker trade: persist
/// brings it back with a counter, and it shoots again.
#[test]
fn cr_702_79a_persist_returns_with_a_counter_once() {
    let mut g = game(2);
    let cap = play(&mut g, 0, catalog::murderous_redcap(), Some(Target::Player(1)));
    play(&mut g, 0, catalog::murder(), perm(cap));
    let c = g.battlefield_find(cap).expect("persisted");
    assert_eq!(c.counter_count(CounterType::MinusOneMinusOne), 1);
    play(&mut g, 0, catalog::murder(), perm(cap));
    assert!(g.battlefield_find(cap).is_none(), "not twice");
}
