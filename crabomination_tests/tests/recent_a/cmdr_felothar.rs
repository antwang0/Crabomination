//! Commander: the Abzan Armor precon (TDC, Felothar the Steadfast,
//! `decks::cmdr_felothar`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 20);
    }
    g.players[seat].mana_pool.add_colorless(20);
}

fn cast(g: &mut GameState, seat: usize, id: CardId, target: Option<Target>) -> Result<(), String> {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn activate(g: &mut GameState, seat: usize, id: CardId, index: usize, target: Option<Target>) -> Result<(), String> {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .map(|_| ())
    .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn named(g: &GameState, seat: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).map(|c| c.id).collect()
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

fn step(g: &mut GameState, s: TurnStep) {
    g.step = s;
    g.fire_step_triggers(s);
    drain_stack(g);
}

fn attack(g: &mut GameState, attackers: &[CardId]) {
    for &a in attackers {
        g.clear_sickness(a);
    }
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(
        attackers.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(1) }).collect(),
    ))
    .expect("attack");
    drain_stack(g);
}

fn combat_damage(g: &mut GameState) {
    g.step = TurnStep::CombatDamage;
    let ev = g.resolve_combat().expect("damage");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn run(g: &mut GameState, effect: Effect, source: CardId) {
    let mut ctx = EffectContext::for_spell(0, None, 0, 0);
    ctx.source = Some(source);
    let events = g.resolve_effect(&effect, &ctx).expect("effect");
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

/// Felothar — a defender attacks and hits for its toughness; the sacrifice
/// draws toughness and discards power.
#[test]
fn felothar_turns_walls_into_attackers() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::felothar_the_steadfast());
    let tree = g.add_card_to_battlefield(0, catalog::tree_of_redemption());
    attack(&mut g, &[tree]);
    combat_damage(&mut g);
    assert_eq!(g.players[1].life, 7, "13 toughness in damage");
    // The sacrifice: Indomitable Ancients (2/10) draws ten, discards two.
    let mut g = pod(2);
    let f = g.add_card_to_battlefield(0, catalog::felothar_the_steadfast());
    g.add_card_to_battlefield(0, catalog::indomitable_ancients());
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    g.clear_sickness(f);
    let hand = g.players[0].hand.len();
    activate(&mut g, 0, f, 0, None).expect("felothar");
    assert_eq!(g.players[0].hand.len(), hand + 8, "drew ten, discarded two");
}

/// Assault Formation — damage by toughness, and +0/+1 for {2}{G}.
#[test]
fn assault_formation_toughness_damage() {
    let mut g = pod(2);
    let af = g.add_card_to_battlefield(0, catalog::assault_formation());
    let ancients = g.add_card_to_battlefield(0, catalog::indomitable_ancients());
    activate(&mut g, 0, af, 1, None).expect("pump");
    assert_eq!(pt(&g, ancients), (2, 11));
    attack(&mut g, &[ancients]);
    combat_damage(&mut g);
    assert_eq!(g.players[1].life, 9);
}

/// Baldin — on your turn everything hits by toughness; attacking adds your
/// hand size to toughness.
#[test]
fn baldin_hits_by_toughness() {
    let mut g = pod(2);
    let b = g.add_card_to_battlefield(0, catalog::baldin_century_herdmaster());
    g.add_card_to_hand(0, catalog::island());
    g.add_card_to_hand(0, catalog::island());
    attack(&mut g, &[b]);
    assert_eq!(pt(&g, b), (0, 9));
    combat_damage(&mut g);
    assert_eq!(g.players[1].life, 11);
}

/// Baldin — CR 115.1: "up to one hundred target creatures" lets its
/// controller pick Baldin itself beside the rest of its board; the bot
/// takes every creature of its own and none of the opponent's.
#[test]
fn baldin_targets_its_own_board_itself_included() {
    let mut g = pod(2);
    let b = g.add_card_to_battlefield(0, catalog::baldin_century_herdmaster());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::island());
    attack(&mut g, &[b]);
    assert_eq!(pt(&g, b), (0, 8), "Baldin is a legal target of its own trigger");
    assert_eq!(pt(&g, bears), (2, 3));
    assert_eq!(pt(&g, giant), (3, 4));
    assert_eq!(pt(&g, theirs), (2, 2), "the opponent's creature is left out");
}

/// Behind the Scenes — skulk for your team.
#[test]
fn behind_the_scenes_grants_skulk() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::behind_the_scenes());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bears).unwrap().keywords().contains(&Keyword::Skulk));
}

/// Betor — the end step turns life gained into counters and reanimates by
/// life lost.
#[test]
fn betor_grows_and_reanimates() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::betor_ancestors_voice());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_graveyard(0, catalog::hill_giant());
    g.players[0].life_gained_this_turn = 3;
    g.players[0].life_lost_this_turn = 4;
    step(&mut g, TurnStep::End);
    assert_eq!(g.battlefield_find(bears).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
    assert!(g.battlefield_find(giant).is_some(), "mana value 4 ≤ 4 life lost");
}

/// Betor's two picks are targets chosen as it triggers (CR 603.3d): a
/// creature card too big for the life lost then is never chosen.
#[test]
fn betor_targets_by_life_lost_at_trigger() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::betor_ancestors_voice());
    let giant = g.add_card_to_graveyard(0, catalog::hill_giant());
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.players[0].life_lost_this_turn = 2;
    step(&mut g, TurnStep::End);
    assert!(g.battlefield_find(bears).is_some());
    assert!(g.battlefield_find(giant).is_none());
}

/// Betor — CR 115.1 / 601.2c: with no other creature of yours, slot 0
/// ("up to one other target creature you control") stays empty and holds
/// its place, so the returned card is slot 1's pick and gets no counters.
#[test]
fn betor_empty_counter_slot_keeps_the_reanimation_slot() {
    let mut g = pod(2);
    let b = g.add_card_to_battlefield(0, catalog::betor_ancestors_voice());
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.players[0].life_gained_this_turn = 3;
    g.players[0].life_lost_this_turn = 2;
    step(&mut g, TurnStep::End);
    let back = g.battlefield_find(bears).expect("mana value 2 ≤ 2 life lost");
    assert_eq!(back.counter_count(CounterType::PlusOnePlusOne), 0, "slot 0's counters had no target");
    assert_eq!(g.battlefield_find(b).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Blight Pile — drains per defender.
#[test]
fn blight_pile_drains_per_defender() {
    let mut g = pod(2);
    let bp = g.add_card_to_battlefield(0, catalog::blight_pile());
    g.add_card_to_battlefield(0, catalog::tree_of_redemption());
    g.clear_sickness(bp);
    activate(&mut g, 0, bp, 0, None).expect("drain");
    assert_eq!(g.players[1].life, 18);
}

/// Canopy Gargantuan — each other creature gets counters equal to its
/// toughness at your upkeep.
#[test]
fn canopy_gargantuan_doubles_toughness_as_counters() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::canopy_gargantuan());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    step(&mut g, TurnStep::Upkeep);
    assert_eq!(pt(&g, bears), (4, 4));
}

/// Colfenor's Urn — three big deaths come back at the end step.
#[test]
fn colfenors_urn_returns_three() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::colfenors_urn());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
        crabomination::decision::DecisionAnswer::Bool(true),
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    let mut ids = vec![];
    for _ in 0..3 {
        let a = g.add_card_to_battlefield(0, catalog::indomitable_ancients());
        run(&mut g, Effect::Destroy { what: Selector::ExactObjects(vec![a]) }, a);
        ids.push(a);
    }
    assert!(ids.iter().all(|id| g.exile.iter().any(|c| c.id == *id)));
    step(&mut g, TurnStep::End);
    assert_eq!(named(&g, 0, "Indomitable Ancients").len(), 3);
}

/// Dragonlord Dromoka — opponents can't cast on your turn.
#[test]
fn dromoka_silences_your_turn() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::dragonlord_dromoka());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    assert!(cast(&mut g, 1, bolt, Some(Target::Player(0))).is_err());
}

/// Indulging Patrician — 3 life gained drains each opponent 3.
#[test]
fn indulging_patrician_drains() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::indulging_patrician());
    g.players[0].life_gained_this_turn = 3;
    step(&mut g, TurnStep::End);
    assert_eq!(g.players[1].life, 17);
}

/// Jaws of Defeat — the gap between power and toughness drains.
#[test]
fn jaws_of_defeat_drains_the_gap() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::jaws_of_defeat());
    let a = g.add_card_to_hand(0, catalog::indomitable_ancients());
    cast(&mut g, 0, a, None).expect("ancients");
    assert_eq!(g.players[1].life, 12);
}

/// Protector of the Wastes — exiles an opposing artifact on entering.
#[test]
fn protector_of_the_wastes_exiles() {
    let mut g = pod(2);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let p = g.add_card_to_hand(0, catalog::protector_of_the_wastes());
    cast(&mut g, 0, p, None).expect("protector");
    assert!(g.battlefield_find(ring).is_none());
}

/// CR 601.2c — "controlled by different players" is any players, you included
/// (`ForEachPlayerTarget`, was opponents only); the bot's fill still takes one
/// artifact per opponent and spares its own.
#[test]
fn protector_of_the_wastes_targets_different_players() {
    let mut g = pod(3);
    let mine = g.add_card_to_battlefield(0, catalog::sol_ring());
    let a = g.add_card_to_battlefield(1, catalog::sol_ring());
    let a2 = g.add_card_to_battlefield(1, catalog::mind_stone());
    let b = g.add_card_to_battlefield(2, catalog::sol_ring());
    let p = g.add_card_to_hand(0, catalog::protector_of_the_wastes());
    cast(&mut g, 0, p, None).expect("protector");
    assert!(g.battlefield_find(b).is_none());
    assert_eq!([a, a2].iter().filter(|&&id| g.battlefield_find(id).is_none()).count(), 1, "one per controller");
    assert!(g.battlefield_find(mine).is_some(), "the bot's fill spares its own");
}

/// Rampart Architect — Walls on entering and attacking; a dead Wall ramps.
#[test]
fn rampart_architect_builds_walls() {
    let mut g = pod(2);
    let ra = g.add_card_to_hand(0, catalog::rampart_architect());
    cast(&mut g, 0, ra, None).expect("architect");
    let walls = named(&g, 0, "Wall");
    assert_eq!(walls.len(), 1);
    g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    run(&mut g, Effect::Destroy { what: Selector::ExactObjects(vec![walls[0]]) }, walls[0]);
    assert_eq!(named(&g, 0, "Forest").len(), 1);
}

/// CR 601.2c — Reunion of the House: any number of target creature cards with
/// total power 10 or less. Four Hill Giants (12) is no legal target set; the
/// bot's fill names three (9), and the spell exiles itself.
#[test]
fn reunion_of_the_house_returns_ten_power() {
    let mut g = pod(2);
    let giants: Vec<CardId> = (0..4).map(|_| g.add_card_to_graveyard(0, catalog::hill_giant())).collect();
    let r = g.add_card_to_hand(0, catalog::reunion_of_the_house());
    flood(&mut g, 0);
    let over = g.clone().perform_action(GameAction::CastSpell {
        card_id: r,
        target: Some(Target::Permanent(giants[0])),
        additional_targets: giants[1..].iter().map(|&c| Target::Permanent(c)).collect(),
        mode: None,
        x_value: None,
    });
    assert!(over.is_err(), "12 total power is over the budget");
    let (first, rest) = g.auto_targets_for_effect_all_slots(&catalog::reunion_of_the_house().effect, 0, None);
    assert_eq!(rest.len(), 2, "the fill stops at 9 power");
    g.perform_action(GameAction::CastSpell { card_id: r, target: first, additional_targets: rest, mode: None, x_value: None })
        .expect("reunion");
    drain_stack(&mut g);
    assert_eq!(named(&g, 0, "Hill Giant").len(), 3, "9 power fits, 12 doesn't");
    assert!(g.exile.iter().any(|c| c.id == r));
}

/// Slaughter the Strong — each player keeps 4 power's worth.
#[test]
fn slaughter_the_strong_keeps_four_power() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    let wall = g.add_card_to_battlefield(1, catalog::tree_of_redemption());
    let s = g.add_card_to_hand(0, catalog::slaughter_the_strong());
    cast(&mut g, 0, s, None).expect("slaughter");
    assert_eq!(named(&g, 1, "Grizzly Bears").len(), 2);
    assert!(g.battlefield_find(wall).is_some(), "0 power always fits");
}

/// Slaughter the Strong — each player *chooses* the kept set: the opponent
/// keeps its 3-power Centaur over two Bears (4 power), and an over-budget
/// answer falls back to the greedy set.
#[test]
fn slaughter_the_strong_each_player_picks_the_kept_set() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(2);
    let mine = g.add_card_to_battlefield(0, catalog::hill_giant());
    let big = g.add_card_to_battlefield(0, catalog::serra_angel());
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let centaur = g.add_card_to_battlefield(1, catalog::centaur_courser());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Cards(vec![mine, big]),
        DecisionAnswer::Cards(vec![centaur]),
    ]));
    let s = g.add_card_to_hand(0, catalog::slaughter_the_strong());
    cast(&mut g, 0, s, None).expect("slaughter");
    assert!(g.battlefield_find(centaur).is_some() && g.battlefield_find(a).is_none() && g.battlefield_find(b).is_none());
    assert!(g.battlefield_find(big).is_some() && g.battlefield_find(mine).is_none(), "7 power over budget: greedy keeps the Angel");
}

/// Tip the Scales — a big sacrifice shrinks everything.
#[test]
fn tip_the_scales_shrinks_everything() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::hill_giant());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let t = g.add_card_to_hand(0, catalog::tip_the_scales());
    cast(&mut g, 0, t, None).expect("tip");
    assert!(g.battlefield_find(bears).is_none());
}

/// Tip the Scales — "sacrifice a creature" is the caster's pick (CR 608.2d):
/// the Giant, not the first creature on the battlefield, so X is 3.
#[test]
fn tip_the_scales_sacrifices_the_chosen_creature() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(2);
    let first = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    let ancients = g.add_card_to_battlefield(1, catalog::indomitable_ancients());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![giant])]));
    let t = g.add_card_to_hand(0, catalog::tip_the_scales());
    cast(&mut g, 0, t, None).expect("tip");
    assert!(g.battlefield_find(giant).is_none(), "the chosen Giant was sacrificed");
    assert!(g.battlefield_find(first).is_none(), "-3/-3 kills the Bears");
    assert_eq!(pt(&g, ancients), (-1, 7), "X is the Giant's toughness");
}

/// CR 603.12 — Tip the Scales' -X/-X is a reflexive trigger: the spell
/// resolves (the Giant is gone) and the shrink waits on the stack.
#[test]
fn tip_the_scales_shrink_is_a_reflexive_trigger() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::hill_giant());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let t = g.add_card_to_hand(0, catalog::tip_the_scales());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: t, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("tip");
    g.resolve_top_of_stack().expect("resolve the spell");
    assert_eq!(g.stack.len(), 1, "the reflexive trigger");
    assert!(g.battlefield_find(bears).is_some());
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none());
}

/// Towering Titan — enters with your creatures' total toughness as counters.
#[test]
fn towering_titan_sizes_by_toughness() {
    let mut g = pod(2);
    g.add_card_to_battlefield(0, catalog::indomitable_ancients());
    let tt = g.add_card_to_hand(0, catalog::towering_titan());
    cast(&mut g, 0, tt, None).expect("titan");
    assert_eq!(pt(&g, tt), (10, 10));
}

/// Tree of Redemption — swaps your life with its toughness.
#[test]
fn tree_of_redemption_swaps() {
    let mut g = pod(2);
    let t = g.add_card_to_battlefield(0, catalog::tree_of_redemption());
    g.clear_sickness(t);
    g.players[0].life = 5;
    activate(&mut g, 0, t, 0, None).expect("swap");
    assert_eq!(g.players[0].life, 13);
    assert_eq!(pt(&g, t), (0, 5));
}

/// Walking Bulwark — a defender attacks for its toughness. Regression (CR
/// 508.1a): a granted `AttacksAsThoughNoDefender` was ignored by the
/// declare-attackers check.
#[test]
fn walking_bulwark_unleashes_a_wall() {
    let mut g = pod(2);
    let wb = g.add_card_to_battlefield(0, catalog::walking_bulwark());
    let tree = g.add_card_to_battlefield(0, catalog::tree_of_redemption());
    activate(&mut g, 0, wb, 0, Some(Target::Permanent(tree))).expect("bulwark");
    attack(&mut g, &[tree]);
    combat_damage(&mut g);
    assert_eq!(g.players[1].life, 7);
}

/// Will of the Abzan — "any number of target opponents": only the named
/// opponents sacrifice their biggest and lose 3 (CR 115.1, 601.2c).
#[test]
fn will_of_the_abzan_punishes_only_the_named_opponents() {
    let mut g = pod(4);
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spared = g.add_card_to_battlefield(2, catalog::hill_giant());
    let third = g.add_card_to_battlefield(3, catalog::hill_giant());
    let w = g.add_card_to_hand(0, catalog::will_of_the_abzan());
    flood(&mut g, 0);
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.perform_action(GameAction::CastSpell {
        card_id: w, target: Some(Target::Player(1)), additional_targets: vec![Target::Player(3)], mode: Some(0), x_value: None,
    })
    .expect("will");
    drain_stack(&mut g);
    assert!(g.battlefield_find(giant).is_none() && g.battlefield_find(bears).is_some(), "seat 1 lost its biggest");
    assert!(g.battlefield_find(third).is_none(), "seat 3 too");
    assert!(g.battlefield_find(spared).is_some(), "seat 2 wasn't targeted");
    assert_eq!(
        (g.players[1].life, g.players[2].life, g.players[3].life),
        (life[1] - 3, life[2], life[3] - 3),
    );
}

/// With a commander both modes: the punish mode's unnamed slots are holes, so
/// the reanimate mode's target sits after all seven (CR 700.2, 601.2c).
#[test]
fn will_of_the_abzan_chooses_both_with_a_commander() {
    use crabomination::game::target_hole::TARGET_HOLE;
    let mut g = pod(3);
    let cmd = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].commanders.push(cmd);
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    let dead = g.add_card_to_graveyard(0, catalog::serra_angel());
    let w = g.add_card_to_hand(0, catalog::will_of_the_abzan());
    flood(&mut g, 0);
    let life2 = g.players[2].life;
    let mut extra = vec![TARGET_HOLE; 6];
    extra.push(Target::Permanent(dead));
    g.perform_action(GameAction::CastSpellSpree {
        card_id: w, spree_modes: vec![0, 1], target: Some(Target::Player(1)), additional_targets: extra, x_value: None,
    })
    .expect("both modes");
    drain_stack(&mut g);
    assert!(g.battlefield_find(giant).is_none(), "the named opponent sacrificed");
    assert!(g.battlefield_find(dead).is_some(), "and the Angel came back");
    assert_eq!(g.players[2].life, life2, "the unnamed opponent was untouched");
}

/// Arbor Adherent — X mana from the greatest toughness.
#[test]
fn arbor_adherent_taps_for_toughness() {
    let mut g = pod(2);
    let a = g.add_card_to_battlefield(0, catalog::arbor_adherent());
    g.add_card_to_battlefield(0, catalog::indomitable_ancients());
    g.clear_sickness(a);
    g.players[0].mana_pool = Default::default();
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: a,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("mana");
    assert_eq!(g.players[0].mana_pool.total(), 10);
}

/// Arbor Adherent's X is "the greatest toughness among OTHER creatures you
/// control": beside a Grizzly Bears (2/2) it makes 2, not its own 4.
#[test]
fn arbor_adherent_reads_other_creatures_only() {
    let mut g = two_player_game();
    let adherent = g.add_card_to_battlefield(0, catalog::arbor_adherent());
    g.clear_sickness(adherent);
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: adherent,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap for X");
    assert_eq!(g.players[0].mana_pool.total(), 2);
}
