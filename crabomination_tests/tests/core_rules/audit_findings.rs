//! Rules the 2026-12-22 whole-codebase audit found broken (two-hundred-twenty-fourth):
//! combat damage, turn order, casts from outside the hand, life payments, and what a
//! malformed action may not do.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword, SelectionRequirement as R, TriggeredAbility};
use crabomination::catalog;
use crabomination::effect::{Duration, Effect, EventKind, EventScope, EventSpec, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::TurnStep;
use crabomination::game::*;
use crabomination::mana::{Color, cost, generic, r};

fn main_phase(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for p in 0..n {
        for _ in 0..8 {
            g.add_card_to_library(p, catalog::island());
        }
    }
    g
}

fn body(p: i32, t: i32, keywords: Vec<Keyword>) -> CardDefinition {
    CardDefinition { name: "Body", card_types: vec![CardType::Creature], power: p, toughness: t, keywords, ..Default::default() }
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn pass_to(g: &mut GameState, step: TurnStep) {
    for _ in 0..60 {
        if g.step == step {
            return;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    panic!("never reached {step:?}");
}

/// Seat 0's `attacker` swings at seat 1, blocked by `blockers`; up to the block.
fn fight(g: &mut GameState, attacker: CardId, blockers: &[CardId]) {
    pass_to(g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).expect("attack");
    pass_to(g, TurnStep::DeclareBlockers);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(blockers.iter().map(|&b| (b, attacker)).collect())).expect("block");
}

fn damage(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).map_or(0, |c| c.damage)
}

fn cast(g: &mut GameState, id: CardId, target: Option<Target>) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
}

fn run(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
    let evs = g.resolve_effect(effect, &EffectContext::for_ability(source, seat, None)).expect("resolves");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(g);
}

fn bury(g: &mut GameState, id: CardId) {
    let seat = g.battlefield_find(id).unwrap().controller;
    g.sacrifice_one(id, seat, &mut Vec::new());
}

/// CR 510.1a / 510.2 — an attacker that assigns its damage as though unblocked
/// is still dealt its blockers'.
#[test]
fn cr_510_1a_blockers_hit_an_attacker_that_assigns_as_though_unblocked() {
    let mut g = main_phase(2);
    let a = ready(&mut g, 0, body(3, 5, vec![Keyword::MustAssignDamageAsThoughUnblocked]));
    let b = ready(&mut g, 1, body(2, 2, vec![]));
    fight(&mut g, a, &[b]);
    pass_to(&mut g, TurnStep::EndCombat);
    assert_eq!(g.players[1].life, 17);
    assert_eq!((damage(&g, a), damage(&g, b)), (2, 0));
}

/// CR 510.1a — a lone blocker that "assigns no combat damage" deals none.
#[test]
fn cr_510_1a_a_blocker_that_deals_no_combat_damage_deals_none() {
    let mut g = main_phase(2);
    let a = ready(&mut g, 0, body(1, 5, vec![]));
    let b = ready(&mut g, 1, body(2, 2, vec![Keyword::DealsNoCombatDamage]));
    fight(&mut g, a, &[b]);
    pass_to(&mut g, TurnStep::EndCombat);
    assert_eq!((damage(&g, a), damage(&g, b)), (0, 1));
}

/// CR 510.4 — who strikes in the second damage step is settled as the first
/// begins: losing first strike in between is no second hit, gaining it no miss.
#[test]
fn cr_510_4_first_strike_is_read_as_the_first_step_begins() {
    let mut g = main_phase(2);
    let a = ready(&mut g, 0, body(2, 9, vec![Keyword::FirstStrike]));
    let b = ready(&mut g, 1, body(1, 9, vec![]));
    fight(&mut g, a, &[b]);
    pass_to(&mut g, TurnStep::FirstStrikeDamage);
    assert_eq!((damage(&g, a), damage(&g, b)), (0, 2));
    let swap = |g: &mut GameState, id: CardId, kws: Vec<Keyword>| {
        let mut d = (**g.battlefield_find(id).unwrap().definition).clone();
        d.keywords = kws.into();
        g.battlefield_find_mut(id).unwrap().set_definition(std::sync::Arc::new(d));
    };
    swap(&mut g, a, vec![]);
    swap(&mut g, b, vec![Keyword::FirstStrike]);
    pass_to(&mut g, TurnStep::EndCombat);
    assert_eq!((damage(&g, a), damage(&g, b)), (1, 2), "each struck once");
}

/// CR 614.9 / 702.90b — damage a Palisade Giant takes for you or for your other
/// creatures is dealt by its source: an infect attacker leaves -1/-1 counters.
#[test]
fn cr_614_9_redirected_combat_damage_keeps_its_source() {
    let mut g = main_phase(2);
    let giant = ready(&mut g, 1, catalog::palisade_giant());
    let a = ready(&mut g, 0, body(2, 9, vec![Keyword::Infect]));
    fight(&mut g, a, &[]);
    pass_to(&mut g, TurnStep::EndCombat);
    let c = g.battlefield_find(giant).unwrap();
    assert_eq!((c.damage, c.counter_count(CounterType::MinusOneMinusOne)), (0, 2));

    let mut g = main_phase(2);
    let giant = ready(&mut g, 1, catalog::palisade_giant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let a = ready(&mut g, 0, body(3, 9, vec![]));
    fight(&mut g, a, &[bear]);
    pass_to(&mut g, TurnStep::EndCombat);
    assert_eq!((damage(&g, giant), damage(&g, bear), damage(&g, a)), (3, 0, 2));
}

/// CR 120.3 — a creature that is a planeswalker too has the damage marked and
/// loses the loyalty, however it was dealt.
#[test]
fn cr_120_3_a_creature_planeswalker_takes_both_results() {
    let walker = || CardDefinition {
        card_types: vec![CardType::Creature, CardType::Planeswalker],
        base_loyalty: 5,
        ..body(0, 9, vec![])
    };
    let mut g = main_phase(2);
    let pw = ready(&mut g, 1, walker());
    g.battlefield_find_mut(pw).unwrap().counters.insert(CounterType::Loyalty, 5);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, bolt, Some(Target::Permanent(pw))).expect("bolt");
    drain_stack(&mut g);
    let read = |g: &GameState| (damage(g, pw), g.battlefield_find(pw).unwrap().counter_count(CounterType::Loyalty));
    assert_eq!(read(&g), (3, 2));
    let a = ready(&mut g, 0, body(1, 1, vec![]));
    fight(&mut g, a, &[pw]);
    pass_to(&mut g, TurnStep::EndCombat);
    assert_eq!(read(&g), (4, 1));
}

/// CR 506.4c — an attacked planeswalker that is gone is dealt nothing: no lifelink.
#[test]
fn cr_506_4c_a_departed_planeswalker_is_dealt_no_damage() {
    let mut g = main_phase(2);
    let pw = g.add_card_to_battlefield(1, CardDefinition { name: "Walker", card_types: vec![CardType::Planeswalker], base_loyalty: 4, ..Default::default() });
    g.battlefield_find_mut(pw).unwrap().counters.insert(CounterType::Loyalty, 4);
    let a = ready(&mut g, 0, body(3, 3, vec![Keyword::Lifelink]));
    pass_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Planeswalker(pw) }])).expect("attack");
    g.battlefield.retain(|c| c.id != pw);
    pass_to(&mut g, TurnStep::EndCombat);
    assert_eq!((g.players[0].life, g.players[1].life), (20, 20));
}

/// CR 702.45a — bushido pumps a blocker once, however many attackers it blocks.
#[test]
fn cr_702_45a_a_double_blocker_gets_bushido_once() {
    let mut g = main_phase(2);
    let a = ready(&mut g, 0, body(1, 1, vec![]));
    let c = ready(&mut g, 0, body(1, 1, vec![]));
    let b = ready(&mut g, 1, body(1, 9, vec![Keyword::Bushido(2), Keyword::CanBlockAdditional(1)]));
    pass_to(&mut g, TurnStep::DeclareAttackers);
    let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(a), at(c)])).expect("attack");
    pass_to(&mut g, TurnStep::DeclareBlockers);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(b, a), (b, c)])).expect("block both");
    assert_eq!(g.computed_permanent(b).unwrap().power, 3);
}

/// CR 613.4 — "other Goblin creatures" covers a land that is a creature of
/// every type for the turn.
#[test]
fn cr_613_4_a_tribal_lord_covers_an_animated_land() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::goblin_king());
    let land = ready(&mut g, 0, catalog::mutavault());
    g.players[0].mana_pool.add_colorless(1);
    let index = catalog::mutavault().activated_abilities.iter().position(|a| !a.tap_cost).expect("animates");
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("animate");
    drain_stack(&mut g);
    let c = g.computed_permanent(land).unwrap();
    assert_eq!((c.power, c.toughness), (3, 3));
}

/// CR 500.7 — an extra turn comes after the turn it was given in, whoever's it
/// is; then the turn order goes on from where it was interrupted.
#[test]
fn cr_500_7_an_extra_turn_for_another_player_is_next() {
    let mut g = main_phase(4);
    let src = ready(&mut g, 0, catalog::grizzly_bears());
    run(&mut g, &Effect::TakeExtraTurn { who: PlayerRef::Seat(2), count: Value::ONE }, src, 0);
    let mut seats = Vec::new();
    for _ in 0..4 {
        let turn = g.turn_number;
        for _ in 0..200 {
            if g.turn_number != turn {
                break;
            }
            if g.step == TurnStep::DeclareAttackers && g.attacking.is_empty() {
                let _ = g.perform_action(GameAction::DeclareAttackers(vec![]));
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        seats.push((g.active_player_idx, g.current_turn_is_extra));
    }
    assert_eq!(seats, [(2, true), (1, false), (2, false), (3, false)]);
}

/// CR 117.4 — a player who passed and then left doesn't pass for anyone else.
#[test]
fn cr_117_4_a_conceded_pass_is_nobodys() {
    let mut g = main_phase(4);
    for _ in 0..2 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.concede(1);
    assert_eq!((g.priority.player_with_priority, g.priority.consecutive_passes), (2, 1));
    g.perform_action(GameAction::PassPriority).expect("pass");
    assert_eq!((g.step, g.priority.player_with_priority), (TurnStep::PreCombatMain, 3), "seat 3 still gets priority");
}

/// CR 700.4 / 704.5j — a legend the legend rule puts into the graveyard dies.
#[test]
fn cr_704_5j_the_legend_rules_victim_dies() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::kokusho_the_evening_star());
    g.add_card_to_battlefield(0, catalog::kokusho_the_evening_star());
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life), (25, 15));
}

/// CR 704.5b — a draw from an empty library survived under "can't lose" is not
/// held against the player once that ends.
#[test]
fn cr_704_5b_an_empty_draw_survived_is_spent() {
    let mut g = main_phase(2);
    let angel = ready(&mut g, 0, catalog::platinum_angel());
    g.players[0].library.clear();
    run(&mut g, &Effect::Draw { who: Selector::You, amount: Value::ONE }, angel, 0);
    g.check_state_based_actions();
    g.battlefield.retain(|c| c.id != angel);
    g.check_state_based_actions();
    assert!(g.players[0].is_alive());
}

/// CR 514.3a — a creature that dies as "until end of turn" wears off is mourned
/// in that cleanup step, before the next turn begins.
#[test]
fn cr_514_3a_a_death_in_the_cleanup_step_triggers_there() {
    let mut g = main_phase(2);
    let drain = TriggeredAbility {
        event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer),
        effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
    };
    let watcher = ready(&mut g, 0, CardDefinition { triggered_abilities: vec![drain], ..body(1, 1, vec![]) });
    let doomed = ready(&mut g, 0, body(1, 2, vec![]));
    let pump = Effect::PumpPT {
        what: Selector::ExactObjects(vec![doomed]),
        power: Value::ZERO,
        toughness: Value::Const(1),
        duration: Duration::EndOfTurn,
    };
    run(&mut g, &pump, watcher, 0);
    g.battlefield_find_mut(doomed).unwrap().counters.insert(CounterType::MinusOneMinusOne, 2);
    assert_eq!(g.computed_permanent(doomed).unwrap().toughness, 1);
    let turn = g.turn_number;
    pass_to(&mut g, TurnStep::Cleanup);
    assert!(g.battlefield_find(doomed).is_none());
    assert_eq!((g.turn_number, g.stack.len()), (turn, 1), "the trigger waits in the cleanup step");
}

/// CR 118.9d / 601.2f — a spell's own additional cost is owed on an escape cast
/// (Village Rites under Underworld Breach).
#[test]
fn cr_118_9d_an_escaped_spell_owes_its_additional_cost() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::underworld_breach());
    let rites = g.add_card_to_graveyard(0, catalog::village_rites());
    let fuel: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    let escape = |g: &mut GameState| {
        g.players[0].mana_pool.add(Color::Black, 1);
        g.perform_action(GameAction::CastEscape {
            card_id: rites, exile_cards: fuel.clone(), target: None, additional_targets: vec![], mode: None, x_value: None,
        })
    };
    assert!(escape(&mut g).is_err(), "no creature to sacrifice");
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    escape(&mut g).expect("with one");
    assert!(g.battlefield_find(bear).is_none(), "sacrificed for it");
}

/// CR 101.2 / 601.3 — a lock on casting from graveyards binds an escape cast.
#[test]
fn cr_601_3_grafdiggers_cage_stops_an_escape() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::underworld_breach());
    g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let fuel: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    g.players[0].mana_pool.add(Color::Red, 1);
    let act = GameAction::CastEscape {
        card_id: bolt, exile_cards: fuel, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(g.perform_action(act).is_err());
}

/// CR 118.9d — a plotted card is cast without its mana cost, not without a tax.
#[test]
fn cr_118_9d_a_plotted_spell_pays_a_tax() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
    let plot = CardDefinition {
        name: "Plotted",
        cost: cost(&[generic(4)]),
        plot_cost: Some(cost(&[generic(1)])),
        card_types: vec![CardType::Sorcery],
        effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
        ..Default::default()
    };
    let id = g.add_card_to_hand(0, plot);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::Plot { card_id: id }).expect("plot");
    g.turn_number += 2;
    g.plotted_this_turn.clear();
    let act = GameAction::CastPlotted { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(act.clone()).is_err(), "Thalia asks {{1}}");
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(act).expect("paid");
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// CR 702.66b — delve pays for generic mana in the total cost, Trinisphere's
/// floor included.
#[test]
fn cr_702_66b_delve_pays_a_cost_trinisphere_raised() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(1, catalog::trinisphere());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let cut = g.add_card_to_hand(0, catalog::murderous_cut());
    let delve_cards: Vec<CardId> = (0..4).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpellDelve {
        card_id: cut, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None, delve_cards,
    })
    .expect("{4}{B} less four, not a floor of three after them");
}

/// CR 107.3a — "Kicker {X}" is paid: X is no gift.
#[test]
fn cr_107_3a_a_kicker_with_x_costs_x() {
    let mut g = main_phase(2);
    let v = g.add_card_to_hand(0, catalog::verdeloth_the_ancient());
    let kick = |x| GameAction::CastSpellKicked { card_id: v, target: None, additional_targets: vec![], mode: None, x_value: Some(x) };
    g.players[0].mana_pool.add(Color::Green, 8);
    assert!(g.perform_action(kick(3)).is_err(), "{{4}}{{G}}{{G}} and three");
    g.perform_action(kick(2)).expect("and two");
    assert_eq!(g.players[0].mana_pool.total(), 0);
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Saproling").count(), 2);
}

/// CR 606.6 — an X past the loyalty there is can't be paid.
#[test]
fn cr_606_6_a_loyalty_x_past_its_loyalty_is_refused() {
    use crabomination::card::LoyaltyAbility;
    let mut g = main_phase(2);
    let ability = LoyaltyAbility { x_cost: true, effect: Effect::GainLife { who: Selector::You, amount: Value::XFromCost }, ..Default::default() };
    let pw = g.add_card_to_battlefield(0, CardDefinition { name: "Walker", card_types: vec![CardType::Planeswalker], base_loyalty: 3, loyalty_abilities: vec![ability], ..Default::default() });
    g.battlefield_find_mut(pw).unwrap().counters.insert(CounterType::Loyalty, 3);
    let act = |x| GameAction::ActivateLoyaltyAbility { card_id: pw, ability_index: 0, target: None, x_value: Some(x) };
    assert!(g.perform_action(act(4)).is_err());
    g.perform_action(act(2)).expect("two of three");
}

/// CR 118.8 / 119.8 — life an effect asks for is paid ("whenever you pay life"
/// hears it), and not payable by a player who can't lose life.
#[test]
fn cr_119_8_life_paid_as_an_effect_resolves_is_life_paid() {
    let pay = Effect::MayPayLife {
        description: "Pay 3 life?".into(),
        amount: Value::Const(3),
        body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
        else_: None,
    };
    for locked in [false, true] {
        let mut g = main_phase(2);
        let font = g.add_card_to_battlefield(0, catalog::font_of_agonies());
        g.players[0].cant_lose_life_this_turn = locked;
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
        let hand = g.players[0].hand.len();
        run(&mut g, &pay, font, 0);
        let blood = g.battlefield_find(font).unwrap().counter_count(CounterType::Blood);
        assert_eq!((g.players[0].life, g.players[0].hand.len() - hand, blood), if locked { (20, 0, 0) } else { (17, 1, 3) });
    }
}

/// CR 608.2m — a Beacon that a flashback exile took first leaves the next spell alone.
#[test]
fn cr_608_2m_a_shuffle_rider_ends_with_its_spell() {
    let mut g = main_phase(2);
    let beacon = CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[r()]))],
        ..catalog::beacon_of_destruction()
    };
    let id = g.add_card_to_graveyard(0, beacon);
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastFlashback { card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("flashback");
    drain_stack(&mut g);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast(&mut g, bolt, Some(Target::Player(1))).expect("bolt");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "in the graveyard, not the library");
}

/// CR 614.5 — two Plagiarizes that point at each other hand the draw back.
#[test]
fn cr_614_5_draws_redirected_at_each_other_end() {
    let mut g = main_phase(2);
    let src = ready(&mut g, 0, catalog::grizzly_bears());
    let redirect = |from| Effect::RedirectDrawsThisTurn { from: PlayerRef::Seat(from) };
    run(&mut g, &redirect(1), src, 0);
    run(&mut g, &redirect(0), src, 1);
    let hands = |g: &GameState| [g.players[0].hand.len(), g.players[1].hand.len()];
    let before = hands(&g);
    run(&mut g, &Effect::Draw { who: Selector::You, amount: Value::ONE }, src, 0);
    assert_eq!(hands(&g), [before[0] + 1, before[1]]);
}

/// CR 611.2a — a copy that ends under a later one leaves nothing behind when
/// that one ends too.
#[test]
fn cr_611_2a_copies_unwind_in_any_order() {
    let mut g = main_phase(2);
    let me = ready(&mut g, 0, catalog::grizzly_bears());
    let first = ready(&mut g, 0, catalog::hill_giant());
    let second = ready(&mut g, 0, catalog::serra_angel());
    let become_copy = |of, duration| Effect::BecomeCopyOfFor {
        what: Selector::ExactObjects(vec![me]),
        source: Selector::ExactObjects(vec![of]),
        duration,
        non_legendary: false,
    };
    run(&mut g, &become_copy(first, Duration::EndOfTurn), me, 0);
    run(&mut g, &become_copy(second, Duration::UntilNextTurn), me, 0);
    let turn = g.turn_number;
    for _ in 0..400 {
        if g.turn_number >= turn + 2 && g.step == TurnStep::PreCombatMain {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.battlefield_find(me).unwrap().definition.name, "Grizzly Bears");
}

/// CR 103.5 — bottoming cards for a mulligan taken is no second mulligan.
/// CR 601.2c — nor may an action name a seat that isn't there, tap one helper
/// twice, or repeat a kick a billion times: refused, the game untouched.
#[test]
fn malformed_actions_are_refused() {
    let mut g = main_phase(2);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 4);
    assert!(cast(&mut g, bolt, Some(Target::Player(9))).is_err());
    let t = Some(Target::Player(1));
    assert!(
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: t.clone(), additional_targets: vec![Target::Player(7)], mode: None, x_value: None })
            .is_err()
    );
    assert!(
        g.perform_action(GameAction::CastSpellReplicate { card_id: bolt, times: u32::MAX, target: t.clone(), additional_targets: vec![], mode: None, x_value: None })
            .is_err()
    );
    assert!(
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: t, additional_targets: vec![], mode: None, x_value: Some(u32::MAX) })
            .is_err()
    );
    let elf = ready(&mut g, 0, body(1, 1, vec![]));
    let spell = CardDefinition {
        name: "Convoked",
        cost: cost(&[generic(2)]),
        card_types: vec![CardType::Sorcery],
        keywords: vec![Keyword::Convoke],
        effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
        ..Default::default()
    };
    let id = g.add_card_to_hand(0, spell);
    g.players[0].mana_pool = Default::default();
    let act = GameAction::CastSpellConvoke {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None, convoke_creatures: vec![elf, elf],
    };
    assert!(g.perform_action(act).is_err());
    assert_eq!((g.stack.len(), g.players[0].hand.len()), (0, 2));
}

/// CR 205.1b / 606.3 — "he's a 3/4 Ninja creature" drops planeswalker: on your
/// turn damage takes no loyalty off Kaito, and his abilities still work.
#[test]
fn cr_205_1b_kaito_is_no_planeswalker_while_a_creature() {
    let mut g = main_phase(2);
    let kaito = ready(&mut g, 0, catalog::kaito_bane_of_nightmares());
    g.battlefield_find_mut(kaito).unwrap().counters.insert(CounterType::Loyalty, 4);
    assert_eq!(g.computed_permanent(kaito).unwrap().card_types()[..], [CardType::Creature]);
    run(&mut g, &Effect::DealDamage { to: Selector::ExactObjects(vec![kaito]), amount: Value::ONE }, kaito, 0);
    let c = g.battlefield_find(kaito).unwrap();
    assert_eq!((c.damage, c.counter_count(CounterType::Loyalty)), (1, 4));
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: kaito, ability_index: 0, target: None, x_value: None }).expect("+1");
}

/// CR 615.12 — damage that can't be prevented is dealt, and what else the
/// prevention does still happens: Angel of Suffering mills twice as many.
#[test]
fn cr_615_12_a_moot_prevention_still_does_the_rest() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::angel_of_suffering());
    g.add_card_to_battlefield(1, catalog::leyline_of_punishment());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, bolt, Some(Target::Player(0))).expect("bolt");
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[0].library.len()), (17, 2));
}

/// CR 122.1 — "prepared" is a designation the counter map stores: a prepared
/// creature is not modified (CR 700.9), Solemnity doesn't stop it, Doubling
/// Season doesn't double it, and it isn't a counter a cost can remove.
#[test]
fn cr_122_1_prepared_is_not_a_counter() {
    let mut g = main_phase(2);
    let bear = ready(&mut g, 0, body(2, 2, vec![]));
    g.add_card_to_battlefield(1, catalog::solemnity());
    let prepare = Effect::AddCounterCapped {
        what: Selector::ExactObjects(vec![bear]),
        kind: CounterType::Prepared,
        amount: Value::ONE,
        cap: Value::ONE,
    };
    run(&mut g, &prepare, bear, 0);
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!((c.counter_count(CounterType::Prepared), c.counter_kinds().count()), (1, 0));
    assert!(!g.evaluate_requirement_static(&R::IsModified, &Target::Permanent(bear), 0, None));
    let gone = g.battlefield.iter().find(|c| c.definition.name == "Solemnity").unwrap().id;
    bury(&mut g, gone);
    run(&mut g, &Effect::DoubleAllCountersOn { what: Selector::ExactObjects(vec![bear]) }, bear, 0);
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::Prepared), 1);
}

/// CR 603.10a — The Ozolith's catch is a triggered ability, and it takes
/// keyword counters (CR 122.1b) with the rest.
#[test]
fn cr_603_10a_the_ozolith_triggers_and_takes_keyword_counters() {
    let mut g = main_phase(2);
    let oz = g.add_card_to_battlefield(0, catalog::the_ozolith());
    let bear = ready(&mut g, 0, body(2, 2, vec![]));
    let c = g.battlefield_find_mut(bear).unwrap();
    c.add_counters(CounterType::PlusOnePlusOne, 2);
    c.keyword_counters.add(Keyword::Flying, 1);
    let mut ev = Vec::new();
    g.sacrifice_one(bear, 0, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 1, "it uses the stack");
    drain_stack(&mut g);
    let c = g.battlefield_find(oz).unwrap();
    assert_eq!((c.counter_count(CounterType::PlusOnePlusOne), c.total_counters()), (2, 3));
}

/// CR 122.5 — counters that can't be put on the second object aren't taken
/// off the first.
#[test]
fn cr_122_5_a_locked_destination_moves_nothing() {
    let mut g = main_phase(2);
    let oz = g.add_card_to_battlefield(0, catalog::the_ozolith());
    let bear = ready(&mut g, 0, body(2, 2, vec![]));
    g.battlefield_find_mut(oz).unwrap().add_counters(CounterType::PlusOnePlusOne, 3);
    g.add_card_to_battlefield(1, catalog::solemnity());
    let mv = Effect::MoveAllCounters { from: Selector::This, to: Selector::ExactObjects(vec![bear]) };
    run(&mut g, &mv, oz, 0);
    assert_eq!(g.battlefield_find(oz).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
}

/// CR 611.2b — "until your next turn" ends as that turn begins: Song of
/// Freyalise's mana ability is gone in its controller's next untap step, and
/// lasts through the opponent's turn.
#[test]
fn cr_611_2b_an_activated_grant_ends_as_your_turn_begins() {
    let mut g = main_phase(2);
    let bear = ready(&mut g, 0, body(2, 2, vec![]));
    let song = catalog::song_of_freyalise();
    run(&mut g, &song.saga_chapters[0].1, bear, 0);
    let has = |g: &GameState| g.battlefield_find(bear).unwrap().granted_activated_abilities.len();
    assert_eq!(has(&g), 1);
    for _ in 0..200 {
        if g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!((g.active_player_idx, has(&g)), (1, 1));
    for _ in 0..200 {
        if g.active_player_idx == 0 {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!((g.active_player_idx, has(&g)), (0, 0));
}

/// CR 402.2 — "no maximum hand size until your next turn" is laid over the
/// limit the player had, and leaves it as it was.
#[test]
fn cr_402_2_no_maximum_until_your_next_turn_restores_nothing() {
    let mut g = main_phase(2);
    g.players[0].max_hand_size = Some(5);
    run(&mut g, &Effect::NoMaxHandSizeUntilNextTurn { who: Selector::You }, CardId(0), 0);
    assert_eq!(g.effective_max_hand_size(0), None);
    for _ in 0..400 {
        if g.active_player_idx == 1 {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    for _ in 0..400 {
        if g.active_player_idx == 0 {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!(g.effective_max_hand_size(0), Some(5));
}

/// CR 119.7-8 — an exchange that would raise the total of a player who can't
/// gain life doesn't happen at all, for either side.
#[test]
fn cr_119_7_an_exchange_a_player_cannot_make_does_not_happen() {
    let mut g = main_phase(2);
    g.players[0].life = 5;
    let swap = Effect::ExchangeLifeTotals { a: Selector::You, b: Selector::Player(PlayerRef::Seat(1)) };
    g.players[0].cannot_gain_life_this_turn = true;
    run(&mut g, &swap, CardId(0), 0);
    assert_eq!((g.players[0].life, g.players[1].life), (5, 20));
    let tree = ready(&mut g, 0, catalog::tree_of_redemption());
    run(&mut g, &Effect::ExchangeLifeWithSourceToughness, tree, 0);
    assert_eq!((g.players[0].life, g.computed_permanent(tree).unwrap().toughness), (5, 13));
    g.players[0].cannot_gain_life_this_turn = false;
    run(&mut g, &swap, CardId(0), 0);
    assert_eq!((g.players[0].life, g.players[1].life), (20, 5));
}

/// CR 701.12g — the exchange sets the toughness alone: a base power set
/// earlier stays.
#[test]
fn cr_701_12g_a_life_exchange_leaves_the_other_half_alone() {
    let mut g = main_phase(2);
    let tree = ready(&mut g, 0, catalog::tree_of_redemption());
    let grow = Effect::SetBasePower { what: Selector::This, power: Value::Const(4), duration: Duration::Permanent };
    run(&mut g, &grow, tree, 0);
    run(&mut g, &Effect::ExchangeLifeWithSourceToughness, tree, 0);
    let cp = g.computed_permanent(tree).unwrap();
    assert_eq!((g.players[0].life, cp.power, cp.toughness), (13, 4, 20));
}

/// CR 122.1d — an untap that is a cost or part of another instruction still
/// takes a stun counter off instead of untapping (CR 118.11: the cost is paid).
#[test]
fn cr_122_1d_a_stun_counter_replaces_every_untap() {
    let mut g = main_phase(2);
    let mine = ready(&mut g, 0, body(2, 2, vec![]));
    let theirs = ready(&mut g, 1, body(2, 2, vec![]));
    for id in [mine, theirs] {
        let c = g.battlefield_find_mut(id).unwrap();
        c.tapped = true;
        c.add_counters(CounterType::Stun, 1);
    }
    run(&mut g, &Effect::Provoke { what: Selector::ExactObjects(vec![theirs]) }, mine, 0);
    let c = g.battlefield_find(theirs).unwrap();
    assert_eq!((c.tapped, c.counter_count(CounterType::Stun), c.must_block), (true, 0, Some(mine)));
    let swap = Effect::ExchangeCreatureControlWith { who: Selector::Player(PlayerRef::Seat(1)), duration: Duration::EndOfTurn };
    run(&mut g, &swap, mine, 0);
    let c = g.battlefield_find(mine).unwrap();
    assert_eq!((c.controller, c.tapped, c.counter_count(CounterType::Stun)), (1, true, 0));
    assert!(!g.battlefield_find(theirs).unwrap().tapped);
}

/// CR 614.6 — Harness Infinity's hand goes to the graveyard through Rest in
/// Peace, so it is exiled.
#[test]
fn cr_614_6_a_hand_and_graveyard_exchange_meets_rest_in_peace() {
    let mut g = main_phase(2);
    let held = g.add_card_to_hand(0, catalog::lightning_bolt());
    let buried = g.add_card_to_graveyard(0, catalog::island());
    g.add_card_to_battlefield(1, catalog::rest_in_peace());
    run(&mut g, &Effect::ExchangeHandAndGraveyard { who: PlayerRef::You }, CardId(0), 0);
    assert!(g.exile.iter().any(|c| c.id == held) && g.players[0].graveyard.is_empty());
    assert!(g.players[0].hand.iter().any(|c| c.id == buried));
}

/// CR 119.8 — a player who can't lose life can't pay any, so "unless they pay
/// 2 life" is never paid (Platinum Emperion).
#[test]
fn cr_119_8_an_unpayable_life_offer_is_not_taken() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(1, catalog::platinum_emperion());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    let offer = Effect::PlayerMayPayLifeElse {
        who: PlayerRef::Seat(1),
        life: Value::Const(2),
        else_: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
    };
    run(&mut g, &offer, CardId(0), 0);
    assert_eq!((g.players[1].life, g.players[0].hand.len()), (20, 1));
}

/// CR 118.8 — the life an "unless they pay life" offer takes is announced:
/// "whenever a player loses life" sees it.
#[test]
fn cr_118_8_life_paid_on_an_offer_is_announced() {
    let mut g = main_phase(2);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    let offer = Effect::PlayerMayPayLifeElse {
        who: PlayerRef::Seat(1),
        life: Value::Const(2),
        else_: Box::new(Effect::Noop),
    };
    let evs = g.resolve_effect(&offer, &EffectContext::for_ability(CardId(0), 0, None)).unwrap();
    assert_eq!(g.players[1].life, 18);
    assert!(evs.iter().any(|e| matches!(e, GameEvent::PaidLife { player: 1, amount: 2 })));
    assert!(evs.iter().any(|e| matches!(e, GameEvent::LifeLost { player: 1, amount: 2 })));
}

/// CR 613.4 — base power is what the layer-7b set left, not the printed box.
#[test]
fn cr_613_4_a_set_base_power_is_not_above_base() {
    let mut g = main_phase(2);
    let bear = ready(&mut g, 0, body(2, 2, vec![]));
    let grow = Effect::SetBasePower { what: Selector::This, power: Value::Const(5), duration: Duration::Permanent };
    run(&mut g, &grow, bear, 0);
    let above = |g: &GameState| g.evaluate_requirement_static(&R::PowerGreaterThanBasePower, &Target::Permanent(bear), 0, None);
    assert!(!above(&g));
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert!(above(&g));
}

/// CR 604.3 — a characteristic-defining ability works in every zone: a
/// graveyard Tarmogoyf's power isn't the printed box's 0, and on the
/// battlefield its base power is the CDA's.
#[test]
fn cr_604_3_a_star_power_is_read_where_the_card_sits() {
    let mut g = main_phase(2);
    let goyf = g.add_card_to_graveyard(0, catalog::tarmogoyf());
    g.add_card_to_graveyard(1, catalog::lightning_bolt());
    let small = |g: &GameState, n: u32| {
        let c = g.players[0].graveyard.iter().find(|c| c.id == goyf).unwrap();
        g.evaluate_requirement_on_card(&R::SlotsTotalPowerAtMost(n), c, 0)
    };
    assert!(small(&g, 2) && !small(&g, 1));
    let live = ready(&mut g, 0, catalog::tarmogoyf());
    let base = Value::BasePowerOf(std::sync::Arc::new(Selector::This));
    run(&mut g, &Effect::GainLife { who: Selector::You, amount: base }, live, 0);
    assert_eq!(g.players[0].life, 22);
}

/// CR 614.6 — "if a creature an opponent controls would die this turn, exile it
/// instead" covers one that arrives after Malicious Eclipse resolves.
#[test]
fn cr_614_6_malicious_eclipse_reaches_a_later_creature() {
    let mut g = main_phase(2);
    run(&mut g, &catalog::malicious_eclipse().effect, CardId(0), 0);
    let late = ready(&mut g, 1, body(2, 2, vec![]));
    let mine = ready(&mut g, 0, body(2, 2, vec![]));
    bury(&mut g, late);
    bury(&mut g, mine);
    assert!(g.exile.iter().any(|c| c.id == late) && g.players[0].graveyard.iter().any(|c| c.id == mine));
}

/// CR 508.1c — Champions of Minas Tirith's ban lasts one combat, not the turn.
#[test]
fn cr_508_1c_a_one_combat_ban_ends_with_the_combat() {
    let mut g = main_phase(2);
    let ban = Effect::CantAttackPlayerThisCombat { who: PlayerRef::You, defender: PlayerRef::Seat(1) };
    run(&mut g, &ban, CardId(0), 0);
    let a = ready(&mut g, 0, body(2, 2, vec![]));
    let swing = GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Player(1) }]);
    pass_to(&mut g, TurnStep::DeclareAttackers);
    assert!(g.perform_action(swing).is_err());
    pass_to(&mut g, TurnStep::PostCombatMain);
    assert!(g.cant_attack_player_this_combat.is_empty());
}

/// CR 700.4 / 603.4 — Codespell Cleric asks whether it was the second spell,
/// not whether two spells have been cast.
#[test]
fn cr_603_4_codespell_cleric_was_the_second_spell() {
    use crabomination::effect::Predicate;
    let mut g = main_phase(2);
    let [first, cleric] = [catalog::lightning_bolt(), catalog::codespell_cleric()].map(|d| g.add_card_to_hand(0, d));
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    cast(&mut g, cleric, None).expect("cleric");
    drain_stack(&mut g);
    cast(&mut g, first, Some(Target::Player(1))).expect("bolt");
    drain_stack(&mut g);
    let nth = |g: &GameState, id, n| {
        g.evaluate_predicate(&Predicate::SourceWasNthSpellThisTurn(n), &EffectContext::for_ability(id, 0, None))
    };
    assert!(nth(&g, cleric, 1) && !nth(&g, cleric, 2) && nth(&g, first, 2));
}

/// CR 700.2 — a "hasn't been chosen" trigger says how many modes are left
/// where prompts carry no texts too (a bot's game). It said none there, so its
/// answer was refused and six of 900 random pods stopped (seed 34016). With
/// every mode spent nothing is asked.
#[test]
fn cr_700_2_an_unchosen_mode_menu_counts_its_modes_without_texts() {
    use crabomination::decision::{Decision, DecisionAnswer};
    crabomination::game::set_prompt_text(false);
    let combat = |spent: Vec<u8>| {
        let mut g = main_phase(2);
        g.players[0].wants_ui = true;
        let henrika = ready(&mut g, 0, catalog::henrika_domnathi());
        g.battlefield_find_mut(henrika).unwrap().modes_chosen = spent.into();
        g.step = TurnStep::BeginCombat;
        g.fire_step_triggers(TurnStep::BeginCombat);
        g
    };
    let mut g = combat(vec![0]);
    let asked = g.pending_decision.as_ref().map(|p| &p.decision);
    assert!(matches!(asked, Some(Decision::ChooseMode { num_modes: 2, .. })), "{asked:?}");
    assert!(g.submit_decision(DecisionAnswer::Mode(2)).is_err());
    let hand = g.players[0].hand.len();
    g.submit_decision(DecisionAnswer::Mode(0)).expect("the draw");
    drain_stack(&mut g);
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (hand + 1, 19));
    let mut g = combat(vec![0, 1, 2]);
    assert!(g.pending_decision.is_none(), "nothing to ask");
    drain_stack(&mut g);
    assert!(g.pending_decision.is_none() && g.stack.is_empty());
    crabomination::game::set_prompt_text(true);
}

/// A main phase of a Commander game: divisions are announced there.
fn commander_phase(n: usize) -> GameState {
    let mut g = main_phase(n);
    for p in 0..n {
        let id = g.add_card_to_library(p, catalog::isamaru_hound_of_konda());
        g.players[p].commanders.push(id);
    }
    g.players[0].mana_pool.add(Color::Red, 5);
    g.players[0].mana_pool.add_colorless(5);
    g
}

fn divide(shares: &[u32]) -> crabomination::decision::DecisionAnswer {
    crabomination::decision::DecisionAnswer::DamageDivision(shares.to_vec())
}

/// CR 601.2d — the division is chosen as the spell is cast: a target gone by
/// resolution takes its share with it, and a copy keeps the split (CR 707.10).
#[test]
fn cr_601_2d_a_lost_target_takes_its_share_with_it() {
    for (copied, person) in [(false, false), (false, true), (true, false)] {
        let mut g = commander_phase(2);
        g.players[0].wants_ui = person;
        let [a, b] = [0, 1].map(|_| ready(&mut g, 1, body(4, 4, vec![])));
        if !person {
            g.decider = Box::new(crabomination::decision::ScriptedDecider::new([divide(&[2, 1])]));
        }
        let arc = g.add_card_to_hand(0, catalog::arc_lightning());
        g.cast_spell(arc, Some(Target::Permanent(a)), vec![Target::Permanent(b)], None, None).unwrap();
        if person {
            g.submit_decision(crabomination::decision::DecisionAnswer::DeclineTarget).unwrap(); // a third target
            assert_eq!(g.pending_decision.as_ref().unwrap().acting_player(), 0, "asked before anyone gets priority");
            g.submit_decision(divide(&[2, 1])).unwrap();
            assert!(g.pending_decision.is_none());
        }
        if copied {
            let copy = EffectContext::for_ability(a, 0, Some(Target::Permanent(arc)));
            let effect = Effect::CopySpell { what: Selector::Target(0), count: Value::Const(1) };
            g.resolve_effect(&effect, &copy).unwrap();
            assert_eq!(g.stack.len(), 2);
        }
        g.remove_from_battlefield_to_graveyard_raw(a);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(b).unwrap().damage, if copied { 2 } else { 1 }, "copied {copied}, person {person}");
    }
}

/// CR 603.3d — a triggered ability divides as it is put on the stack.
#[test]
fn cr_603_3d_a_trigger_divides_as_it_goes_on_the_stack() {
    let mut g = commander_phase(2);
    let [a, b] = [0, 1].map(|_| ready(&mut g, 1, body(4, 4, vec![])));
    let titan = ready(&mut g, 0, catalog::inferno_titan());
    let effect = catalog::inferno_titan().triggered_abilities[0].effect.clone();
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([divide(&[1, 2])]));
    g.push_stack(
        TriggerPush::new(titan, 0, effect).target(Some(Target::Permanent(a))).additional_targets(vec![Target::Permanent(b)]).build(),
    );
    g.remove_from_battlefield_to_graveyard_raw(b);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(a).unwrap().damage, 1);
}
