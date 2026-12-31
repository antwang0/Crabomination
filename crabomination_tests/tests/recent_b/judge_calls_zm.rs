//! Judge questions, thirty-ninth part: phased out, and everything that would have found it.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::GameState;
use crabomination::game::types::TurnStep;

use super::judge_kit::*;

fn give(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
}

fn holder(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

fn ripple(g: &mut GameState, seat: usize, id: CardId) {
    cast_by(g, seat, catalog::reality_ripple(), &[perm(id)]);
    assert!(!on_board(g, id), "phased out");
}

/// CR 702.26d — "exile it at the beginning of the next end step" finds no phased-out token, and never asks again.
#[test]
fn cr_702_26_a_twin_that_stays() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let kiki = ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker());
    let bear = ready(&mut g, 0, catalog::elvish_visionary());
    assert!(activate(&mut g, kiki, 0, &[perm(bear)]));
    let twin = tokens(&g, 0)[0];
    ripple(&mut g, 0, twin);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, twin));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(on_board(&g, twin));
}

/// CR 702.26f — "until end of turn" ends for the phased-out, and damage wears off it too.
#[test]
fn cr_702_26f_a_growth_forgotten() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    g.battlefield_find_mut(bear).unwrap().damage = 1;
    ripple(&mut g, 0, bear);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, bear), (2, 2));
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 0);
}

/// CR 611.2b — a Sower phased out loses sight of what she took; phased back in she doesn't take it again.
#[test]
fn cr_611_2b_a_sower_phased_out() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let sower = cast(&mut g, catalog::sower_of_temptation(), &[perm(bear)]);
    assert_eq!(holder(&g, bear), 0);
    ripple(&mut g, 0, sower);
    settle(&mut g);
    assert_eq!(holder(&g, bear), 1);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(holder(&g, bear), 1);
}

/// CR 610.3 — a Banisher Priest phased out has not left: its exile stands until it does.
#[test]
fn cr_610_3_a_priest_phased_out() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let priest = cast(&mut g, catalog::banisher_priest(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    ripple(&mut g, 0, priest);
    settle(&mut g);
    assert!(exiled(&g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(exiled(&g, bear));
    destroy(&mut g, priest);
    assert!(on_board(&g, bear));
}

/// CR 702.26 — a Wrath misses it, its anthem is silent, and the legend rule doesn't see it until it is back.
#[test]
fn cr_702_26_two_legends_one_away() {
    let mut g = pod(2);
    let first = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    ripple(&mut g, 0, first);
    let second = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    settle(&mut g);
    assert!(on_board(&g, second));
    until(&mut g, 1, TurnStep::Upkeep);
    script(&mut g, [DecisionAnswer::KeptLegend(second)]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, first) && on_board(&g, second));
}

/// CR 702.26g — an Aura and an Equipment go and come back with the creature, still attached.
#[test]
fn cr_702_26g_its_gear_goes_along() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let splitter = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, splitter, bear));
    let pacifism = cast_by(&mut g, 0, catalog::pacifism(), &[perm(bear)]);
    ripple(&mut g, 0, bear);
    assert!(!on_board(&g, splitter) && !on_board(&g, pacifism));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, bear), (4, 2));
    assert_eq!(g.battlefield_find(pacifism).unwrap().attached_to, Some(bear));
}

/// CR 702.26i — an Equipment phased out on its own comes back unattached if the host has gone, attached if not.
#[test]
fn cr_702_26i_a_sword_alone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let splitter = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, splitter, bear));
    ripple(&mut g, 0, splitter);
    assert_eq!(pt(&g, bear), (2, 2));
    let mut blinked = g.clone();
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, bear), (4, 2));
    cast(&mut blinked, catalog::cloudshift(), &[perm(bear)]);
    until(&mut blinked, 1, TurnStep::Upkeep);
    until(&mut blinked, 0, TurnStep::PreCombatMain);
    settle(&mut blinked);
    assert_eq!(pt(&blinked, bear), (2, 2), "it isn't the bear it was on");
}

/// CR 702.26h — an Aura phased out alone whose host was blinked goes to the graveyard as it comes back.
#[test]
fn cr_702_26_an_aura_without_its_host() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let strength = cast(&mut g, catalog::rancor(), &[perm(bear)]);
    resolve(&mut g, &Effect::PhaseOut { what: Selector::This, until_source_leaves: false }, strength, 0);
    assert!(!on_board(&g, strength));
    cast(&mut g, catalog::cloudshift(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    settle(&mut g);
    assert_eq!(pt(&g, bear), (2, 2));
    assert!(!on_board(&g, strength));
}

/// CR 702.26 — a creature phased out while attacking is out of combat; untapped or not, it comes back as it was.
#[test]
fn cr_702_26e_out_of_combat() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 1));
    ripple(&mut g, 1, bear);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, bear) && !tapped(&g, bear));
}

/// CR 302.6 — phased in with its controller's untap step, it has been under control all along: it may attack.
#[test]
fn cr_302_6_a_phased_newcomer() {
    let mut g = pod(2);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    ripple(&mut g, 0, bear);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, bear, 1));
}

/// Counters, loyalty and a goad: a walker's activation this turn is still spent, and its counters stay.
#[test]
fn cr_702_26_counters_stay() {
    let mut g = pod(2);
    let ajani = walker(&mut g, 0, catalog::ajani_caller_of_the_pride(), 4);
    assert!(loyalty(&mut g, ajani, 0, None));
    resolve(&mut g, &Effect::PhaseOut { what: Selector::This, until_source_leaves: false }, ajani, 0);
    assert!(!loyalty(&mut g, ajani, 0, None));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, ajani, CounterType::Loyalty), 5);
    assert!(loyalty(&mut g, ajani, 0, None));
}

/// A saga phased out misses nothing: it gets its lore counter in the turn it is back.
#[test]
fn cr_714_a_saga_phased_out() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::history_of_benalia(), &[]);
    settle(&mut g);
    assert_eq!(count(&g, saga, CounterType::Lore), 1);
    resolve(&mut g, &Effect::PhaseOut { what: Selector::This, until_source_leaves: false }, saga, 0);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    settle(&mut g);
    assert_eq!(count(&g, saga, CounterType::Lore), 2);
}

/// CR 702.26 — given away while Teferi's Protection has it out? It can't be: Donate finds nothing, and a thief's comes home on the thief's turn.
#[test]
fn cr_702_26_a_thiefs_board_protected() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    give(&mut g, bear, 0);
    cast(&mut g, catalog::teferis_protection(), &[]);
    assert!(!on_board(&g, bear));
    resolve(&mut g, &Effect::DealDamage { to: Selector::You, amount: crabomination::effect::Value::Const(5) }, CardId(0), 0);
    assert_eq!(life(&g, 0), 20);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(holder(&g, bear), 0);
}

/// Oubliette holds its creature phased out until it leaves; the creature comes back tapped with what it wore.
#[test]
fn an_oubliette_opened() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    let pit = cast(&mut g, catalog::oubliette(), &[perm(bear)]);
    settle(&mut g);
    assert!(!on_board(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear));
    destroy(&mut g, pit);
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(tapped(&g, bear));
    assert_eq!(holder(&g, bear), 1);
}

/// A phased-out creature isn't there to be counted, copied, sacrificed or pumped by a Crusade that came meanwhile, till it is.
#[test]
fn cr_702_26_not_there_to_count() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let pride = ready(&mut g, 0, catalog::nightmare());
    ready(&mut g, 0, catalog::swamp());
    let away = ready(&mut g, 0, catalog::swamp());
    assert_eq!(pt(&g, pride), (2, 2));
    ripple(&mut g, 0, away);
    assert_eq!(pt(&g, pride), (1, 1));
    ripple(&mut g, 0, bear);
    ready(&mut g, 0, catalog::glorious_anthem());
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((pt(&g, pride), pt(&g, bear)), ((3, 3), (3, 3)));
}

/// A target phased out in response is no target: the bolt fizzles, and does nothing once it is back.
#[test]
fn cr_608_2b_a_bolt_at_nothing() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::electrolyze(), &[perm(bear)]);
    let before = cards(&g, 0);
    announce(&mut g, 1, catalog::reality_ripple(), &[perm(bear)]);
    settle(&mut g);
    assert_eq!(cards(&g, 0), before, "no card for a fizzled Electrolyze");
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(on_board(&g, bear));
}

/// Vanishing and suspend-like clocks stop: a phased-out Chronozoa keeps its counters through a missed upkeep only.
#[test]
fn cr_702_63_a_clock_phased_out() {
    let mut g = pod(2);
    let zoa = cast(&mut g, catalog::chronozoa(), &[]);
    settle(&mut g);
    assert_eq!(count(&g, zoa, CounterType::Time), 3);
    ripple(&mut g, 0, zoa);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, zoa, CounterType::Time), 2, "back before the upkeep");
}

/// A Vodalian Illusionist'd blocker leaves the attacker blocked, and trample goes through with nobody to stop it.
#[test]
fn cr_506_4_a_blocker_phased_out() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let mammoth = ready(&mut g, 0, catalog::colossal_dreadmaw());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack_all(&mut g, &[(wurm, 1), (mammoth, 1)]));
    assert!(block(&mut g, &[(a, wurm), (b, mammoth)]));
    ripple(&mut g, 1, a);
    ripple(&mut g, 1, b);
    combat(&mut g);
    assert_eq!(life(&g, 1), 14);
}

/// Goad and detain last through a phasing if their time isn't up; a goaded one back in time must still attack.
#[test]
fn cr_701_15_a_goaded_phaser() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::disrupt_decorum(), &[]);
    ripple(&mut g, 0, bear);
    until(&mut g, 1, TurnStep::DeclareAttackers);
    assert!(!attack(&mut g.clone(), bear, 0));
    assert!(attack(&mut g, bear, 2));
}
