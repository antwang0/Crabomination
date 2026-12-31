//! The two-hundred-twenty-sixth run, thirteenth part: keyword instances that
//! trigger separately, manifest and transform edges, and tripling.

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

fn plus(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).map_or(0, |c| c.counter_count(CounterType::PlusOnePlusOne))
}

fn to_top(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_library(p, def);
    let i = g.players[p].library.iter().position(|c| c.id == id).unwrap();
    let c = g.players[p].library.remove(i);
    g.players[p].library.insert(0, c);
    id
}

/// A creature spell with `kw` twice, castable for nothing.
fn twice(kw: Keyword) -> CardDefinition {
    body("Twice", 1, 1, vec![kw.clone(), kw])
}

/// CR 702.54c — two bloodthirsts add up, and neither counts without damage.
#[test]
fn cr_702_54c_two_bloodthirsts() {
    let mut g = game(2);
    let dry = play(&mut g, 0, twice(Keyword::Bloodthirst(2)), None);
    assert_eq!(plus(&g, dry), 0);
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    let wet = play(&mut g, 0, twice(Keyword::Bloodthirst(2)), None);
    assert_eq!(plus(&g, wet), 4);
}

/// CR 702.85c — two cascades each exile down to a cheaper spell.
#[test]
fn cr_702_85c_two_cascades() {
    let mut g = game(2);
    g.players[0].library.clear();
    let bears: Vec<_> = (0..2).map(|_| g.add_card_to_library(0, catalog::grizzly_bears())).collect();
    let mut d = body("Deep", 1, 1, vec![]);
    d.triggered_abilities = vec![crabomination::effect::shortcut::cascade(4), crabomination::effect::shortcut::cascade(4)];
    d.cost = crabomination::mana::cost(&[crabomination::mana::generic(5)]);
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
    play(&mut g, 0, d, None);
    assert!(bears.iter().all(|&id| on_board(&g, id)));
}

/// CR 702.40b — two storms each copy for every spell before.
#[test]
fn cr_702_40b_two_storms() {
    let mut g = game(2);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    let mut d = catalog::empty_the_warrens();
    d.keywords.push(Keyword::Storm);
    play(&mut g, 0, d, None);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 6, "the spell and two copies");
}

/// CR 702.136b — two riots are two choices.
#[test]
fn cr_702_136b_two_riots() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::Mode(0), DecisionAnswer::Mode(1)]);
    let id = play(&mut g, 0, twice(Keyword::Riot), None);
    assert!(plus(&g, id) == 1 && has(&g, id, &Keyword::Haste));
}

/// CR 702.100c-d — evolve twice, and only a creature evolves it.
#[test]
fn cr_702_100d_evolve_per_instance() {
    let mut g = game(2);
    let mut d = catalog::cloudfin_raptor();
    let again = d.triggered_abilities.clone();
    d.triggered_abilities.extend(again);
    let raptor = g.add_card_to_battlefield(0, d);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(plus(&g, raptor), 2);
    play(&mut g, 0, catalog::bonesplitter(), None);
    assert_eq!(plus(&g, raptor), 2);
}

/// CR 701.40f — what can't enter is the face-down object, a creature: under
/// Grafdigger's Cage no card of a library is manifested, a land neither (its
/// ruling, 2019-07-12), and it stays there.
#[test]
fn cr_701_40f_manifest_under_the_cage() {
    for (def, manifested) in [(catalog::serra_angel as fn() -> CardDefinition, false), (catalog::forest, false)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
        let top = to_top(&mut g, 0, def());
        play(&mut g, 0, catalog::soul_summons(), None);
        assert_eq!(on_board(&g, top), manifested);
        assert_eq!(g.players[0].library.first().map(|c| c.id) == Some(top), !manifested);
    }
}

/// CR 701.27e — an ability that transforms its own permanent does nothing if it
/// already transformed since going on the stack.
#[test]
fn cr_701_27e_two_transforms_on_the_stack() {
    let mut g = game(2);
    let captive = g.add_card_to_battlefield(0, catalog::ulvenwald_captive());
    g.clear_sickness(captive);
    let front = pt(&g, captive);
    let i = (0..catalog::ulvenwald_captive().activated_abilities.len())
        .find(|&i| matches!(catalog::ulvenwald_captive().activated_abilities[i].effect, crabomination::effect::Effect::Transform { .. }))
        .expect("{5}{G}{G}: Transform");
    for _ in 0..2 {
        seat(&mut g, 0);
        g.perform_action(ability(captive, i, None)).expect("activate");
    }
    drain_stack(&mut g);
    assert_ne!(pt(&g, captive), front, "transformed once, not back");
}

/// CR 508.4c — tokens entering attacking ignore Propaganda and Silent Arbiter.
#[test]
fn cr_508_4c_tokens_entering_attacking_pay_nothing() {
    let mut g = game(2);
    let hero = g.add_card_to_battlefield(0, catalog::hero_of_bladehold());
    g.add_card_to_battlefield(1, catalog::silent_arbiter());
    let life = g.players[1].life;
    attack(&mut g, &[hero], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 3 + 2 * 2, "the Hero and two battle-cried Soldiers");
}

/// CR 509.3c / 702.19d — a trampler whose blocker died before damage hits for
/// everything; without trample nothing gets through.
#[test]
fn cr_510_1c_a_blocker_gone_before_damage() {
    for kws in [vec![], vec![Keyword::Trample]] {
        let mut g = game(2);
        let through = !kws.is_empty();
        let a = g.add_card_to_battlefield(0, body("Runner", 4, 4, kws));
        let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let life = g.players[1].life;
        attack(&mut g, &[a], 1);
        block(&mut g, &[(b, a)]);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        seat(&mut g, 0);
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: perm(b), additional_targets: vec![], mode: None, x_value: None })
            .expect("bolt");
        drain_stack(&mut g);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(life - g.players[1].life, if through { 4 } else { 0 });
    }
}

/// CR 702.90f / 702.80d — infect twice is infect once.
#[test]
fn cr_702_90f_infect_twice_is_once() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Sick", 2, 2, vec![Keyword::Infect, Keyword::Infect, Keyword::Wither]));
    let b = g.add_card_to_battlefield(1, body("Wall", 0, 5, vec![]));
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(pt(&g, b), (-2, 3));
}

/// CR 707.8 — a Clone of a permanent showing its back face is the back face,
/// and can't transform.
#[test]
fn cr_707_8_a_clone_copies_the_face_up() {
    let mut g = game(2);
    let keeper = g.add_card_to_battlefield(1, catalog::bloodline_keeper());
    for _ in 0..5 {
        g.add_card_to_battlefield(1, catalog::vampire_interloper());
    }
    g.active_player_idx = 1;
    seat(&mut g, 1);
    let i = (0..3)
        .find(|&i| {
            catalog::bloodline_keeper()
                .activated_abilities
                .get(i)
                .is_some_and(|a| matches!(a.effect, crabomination::effect::Effect::Transform { .. }))
        })
        .expect("{B}: Transform");
    g.perform_action(ability(keeper, i, None)).expect("five Vampires");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(keeper).unwrap().definition.name, "Lord of Lineage");
    script(&mut g, vec![DecisionAnswer::Cards(vec![keeper])]);
    let clone = play(&mut g, 0, catalog::clone_card(), None);
    let c = g.battlefield_find(clone).unwrap();
    assert_eq!(c.definition.name, "Lord of Lineage");
    assert_eq!(mv(&g, clone), 0, "a copy of a back face has no front to read");
}

/// CR 702.16m / 702.18b — redundant instances: one removal of shroud leaves
/// none, however many there were.
#[test]
fn cr_702_18b_shroud_twice() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(1, body("Doubly", 2, 2, vec![Keyword::Shroud, Keyword::Shroud]));
    let arcane = g.add_card_to_hand(0, catalog::murder());
    seat(&mut g, 0);
    let kill = GameAction::CastSpell { card_id: arcane, target: perm(id), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(kill.clone()).is_err());
    let land = g.add_card_to_battlefield(0, catalog::arcane_lighthouse());
    let n = catalog::arcane_lighthouse().activated_abilities.len();
    g.clear_sickness(land);
    seat(&mut g, 0);
    g.perform_action(ability(land, n - 1, None)).expect("{1}, {T}");
    drain_stack(&mut g);
    seat(&mut g, 0);
    g.perform_action(kill).expect("no shroud left");
}

/// CR 702.26m — a skipped untap step is a skipped phasing.
#[test]
fn cr_702_26m_stasis_stops_phasing() {
    let mut g = game(2);
    // Seat 0's own: its upkeep payment comes after the step it skips.
    g.add_card_to_battlefield(0, catalog::stasis());
    let imp = g.add_card_to_battlefield(0, body("Flicker", 2, 2, vec![Keyword::Phasing]));
    for _ in 0..120 {
        if g.active_player_idx == 0 && g.turn_number > 1 && g.step == TurnStep::Upkeep {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(on_board(&g, imp));
}

/// CR 614.10 / 702.26m — a step Yosei skips untaps nothing for Seedborn Muse
/// either, and phases nothing.
#[test]
fn cr_614_10_a_skipped_untap_step_untaps_nobody() {
    let mut g = game(2);
    let yosei = g.add_card_to_battlefield(0, catalog::yosei_the_morning_star());
    g.add_card_to_battlefield(0, catalog::seedborn_muse());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let phaser = g.add_card_to_battlefield(1, body("Flicker", 2, 2, vec![Keyword::Phasing]));
    play(&mut g, 0, catalog::murder(), perm(yosei));
    g.battlefield_find_mut(mine).unwrap().tapped = true;
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.battlefield_find(mine).unwrap().tapped && on_board(&g, phaser));
}
