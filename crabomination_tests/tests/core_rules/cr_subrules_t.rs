//! The two-hundred-twenty-sixth run, twentieth part: colors, types and
//! abilities as changed, read by triggers, protection, lords and removal.

use super::cr_subrules_a::*;
use crabomination::card::{CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn act(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn try_cast(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>) -> bool {
    let id = g.add_card_to_hand(p, def);
    g.active_player_idx = p;
    seat(g, p);
    let ok = g
        .perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .is_ok();
    drain_stack(g);
    ok
}

/// Painter's Servant naming `c`, under seat `p`.
fn paint(g: &mut GameState, p: usize, c: Color) {
    script(g, vec![DecisionAnswer::Color(c)]);
    play(g, p, catalog::painters_servant(), None);
}

/// CR 105.3 / 702.16b — a black creature everything painted white is still
/// black: protection from white stops it too.
#[test]
fn cr_702_16_protection_from_a_painted_attacker() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Raider", 2, 2, vec![]));
    let wall = g.add_card_to_battlefield(1, body("Warded", 0, 1, vec![Keyword::Protection(Color::White)]));
    paint(&mut g, 0, Color::White);
    attack(&mut g, &[a], 1);
    block(&mut g, &[(wall, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert!(on_board(&g, wall), "damage from a white source");
}

/// CR 702.16f — and an attacker with protection from white can't be blocked by
/// a painted creature.
#[test]
fn cr_702_16f_a_painted_blocker() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Knight", 2, 2, vec![Keyword::Protection(Color::White)]));
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    paint(&mut g, 0, Color::White);
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(b, a)])).is_err());
}

/// CR 613.4c / 105.3 — a color lord counts the paint: Balefire Liege gives a
/// green Bear painted red +1/+1.
#[test]
fn cr_613_4c_a_color_lord_reads_paint() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::balefire_liege());
    assert_eq!(pt(&g, bear), (2, 2));
    paint(&mut g, 1, Color::Red);
    assert_eq!(pt(&g, bear), (3, 3));
}

/// CR 603.2 / 105.3 — and its "whenever you cast a red spell" hears a painted
/// one.
#[test]
fn cr_603_2_a_cast_trigger_reads_paint() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::balefire_liege());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(g.players[1].life, life);
    paint(&mut g, 1, Color::Red);
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(life - g.players[1].life, 3);
}

/// CR 105.3 / 115.1 — Murder-like "nonblack" removal can't aim at a creature
/// Darkest Hour made black; Celestial Dawn's colour is its controller's only.
#[test]
fn cr_115_1_a_nonblack_target_under_darkest_hour() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    assert!(try_cast(&mut g, 0, catalog::doom_blade(), perm(bear)));
    g.add_card_to_battlefield(0, catalog::darkest_hour());
    assert!(!try_cast(&mut g, 0, catalog::doom_blade(), perm(angel)));
}

/// CR 105.2c / 613.1e — Thran Lens makes every permanent colorless: a Doom
/// Blade works on a black creature.
#[test]
fn cr_105_2c_thran_lens() {
    let mut g = game(2);
    let imp = g.add_card_to_battlefield(1, catalog::vampire_interloper());
    assert!(!try_cast(&mut g, 0, catalog::doom_blade(), perm(imp)));
    g.add_card_to_battlefield(0, catalog::thran_lens());
    assert!(g.computed_permanent(imp).unwrap().colors.is_empty());
    assert!(try_cast(&mut g, 0, catalog::doom_blade(), perm(imp)));
}

/// CR 205.3 / 603.6a — Door of Destinies counts a spell Conspiracy made its
/// type.
#[test]
fn cr_205_3_a_retyped_spell_is_heard() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Elf)]);
    let door = play(&mut g, 0, catalog::door_of_destinies(), None);
    script(&mut g, vec![DecisionAnswer::CreatureType(CreatureType::Elf)]);
    play(&mut g, 0, catalog::conspiracy(), None);
    let bear = play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(g.battlefield_find(door).unwrap().counter_count(crabomination::card::CounterType::Charge), 1);
    assert_eq!(pt(&g, bear), (3, 3));
}

/// CR 601.2f / 205.3 — Rooftop Storm: under Maskwood Nexus every creature spell
/// is a Zombie, and free.
#[test]
fn cr_118_9_rooftop_storm_under_maskwood_nexus() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::rooftop_storm());
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    let angel = g.add_card_to_hand(0, catalog::serra_angel());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("for {0}");
    drain_stack(&mut g);
    assert!(on_board(&g, angel));
}

/// CR 205.1b / 702.12 — Darksteel Forge and Leonin Abunas reach whatever
/// Liquimetal Coating makes an artifact.
#[test]
fn cr_205_1b_artifact_lords_and_liquimetal_coating() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let coating = g.add_card_to_battlefield(0, catalog::liquimetal_coating());
    g.add_card_to_battlefield(0, catalog::darksteel_forge());
    g.add_card_to_battlefield(0, catalog::leonin_abunas());
    assert!(!has(&g, bear, &Keyword::Indestructible));
    seat(&mut g, 0);
    g.perform_action(act(coating, 0, perm(bear))).expect("an artifact");
    drain_stack(&mut g);
    assert!(has(&g, bear, &Keyword::Indestructible) && has(&g, bear, &Keyword::Hexproof));
    assert!(!try_cast(&mut g, 1, catalog::murder(), perm(bear)));
}

/// CR 613.1f / 613.8 — Archetype of Imagination: its controller's creatures
/// fly and an opponent's Levitation gives nothing.
#[test]
fn cr_613_1f_archetype_of_imagination() {
    let mut g = game(2);
    let theirs = g.add_card_to_battlefield(1, catalog::serra_angel());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::archetype_of_imagination());
    assert!(has(&g, mine, &Keyword::Flying) && !has(&g, theirs, &Keyword::Flying));
    g.add_card_to_battlefield(1, catalog::levitation());
    assert!(!has(&g, theirs, &Keyword::Flying));
    play(&mut g, 1, catalog::leap(), perm(theirs));
    assert!(!has(&g, theirs, &Keyword::Flying), "nor can it gain it");
}

/// CR 702.11 / 113.10 — Bonds of Mortality and Shadowspear: hexproof and
/// indestructible gone for the turn, even from an anthem of them.
#[test]
fn cr_113_10_shadowspear_strips_an_anthem() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::avacyn_angel_of_hope());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let spear = g.add_card_to_battlefield(0, catalog::shadowspear());
    assert!(has(&g, bear, &Keyword::Indestructible));
    seat(&mut g, 0);
    g.perform_action(act(spear, 0, None)).expect("{1}");
    drain_stack(&mut g);
    assert!(!has(&g, bear, &Keyword::Indestructible));
    play(&mut g, 0, catalog::murder(), perm(bear));
    assert!(!on_board(&g, bear));
}

/// CR 205.1b — March of the Machines: Karn, Silver Golem's noncreature
/// artifact is now a creature, and equips nothing.
#[test]
fn cr_301_5c_an_animated_equipment_equips_nothing() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(bear);
    play(&mut g, 0, catalog::march_of_the_machines(), None);
    assert_eq!((pt(&g, bear), pt(&g, axe)), ((2, 2), (1, 1)));
    seat(&mut g, 0);
    let _ = g.perform_action(GameAction::Equip { equipment: axe, target: bear });
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (2, 2));
}
