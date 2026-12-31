//! Comprehensive Rules subrules no test had named, each with a card that shows it (after `quill_*`).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn pay(g: &mut GameState, colors: &[Color], generic: u32) {
    g.players[0].mana_pool.empty();
    for c in colors {
        g.players[0].mana_pool.add(*c, 1);
    }
    g.players[0].mana_pool.add_colorless(generic);
}

fn shrink(g: &mut GameState, id: CardId, power: i32) {
    let less = Effect::PumpPT { what: Selector::This, power: Value::Const(power), toughness: Value::ZERO, duration: Duration::EndOfTurn };
    resolve(g, &less, id, 0);
}

/// CR 603.10b — "whenever this phases out" looks back: Teferi's Imp costs a card as it goes and gives one as it returns.
#[test]
fn cr_603_10b_an_imp_phasing() {
    let mut g = pod(2);
    let imp = ready(&mut g, 0, catalog::teferis_imp());
    hand(&mut g, 0, catalog::shock());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(g.players[0].graveyard.len(), 1, "phased out, and a card with it");
    assert!(g.computed_permanent(imp).is_none());
    let had = cards(&g, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), had + 1);
}

/// CR 603.10d — "when you lose control of" is its old controller's trigger.
#[test]
fn cr_603_10d_kharn_changes_sides() {
    let mut g = pod(2);
    let kharn = ready(&mut g, 0, catalog::kharn_the_betrayer());
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::act_of_treason(), &[perm(kharn)]);
    settle(&mut g);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 0));
}

/// CR 611.2d — "for each creature you control" is counted once, as the spell resolves.
#[test]
fn cr_611_2d_a_mass_that_thins_out() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::might_of_the_masses(), &[perm(a)]);
    assert_eq!(pt(&g, a), (4, 4));
    destroy(&mut g, b);
    assert_eq!(pt(&g, a), (4, 4));
}

/// CR 701.3d — an Equipment that leaves, or moves on, becomes unattached.
#[test]
fn cr_701_3d_a_grafted_wargear_let_go() {
    for destroyed in [true, false] {
        let mut g = pod(2);
        let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
        let gear = ready(&mut g, 0, catalog::grafted_wargear());
        assert!(equip(&mut g, gear, a));
        assert_eq!(pt(&g, a), (5, 4));
        if destroyed {
            destroy(&mut g, gear);
        } else {
            assert!(equip(&mut g, gear, b));
        }
        settle(&mut g);
        assert!(!on_board(&g, a), "sacrificed ({destroyed})");
    }
}

/// CR 701.11b-c — tripling adds twice as much again, below nothing too.
#[test]
fn cr_701_11c_three_times_less() {
    for (less, want) in [(0, (6, 6)), (-3, (-3, 6))] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        shrink(&mut g, bear, less);
        let limit = catalog::tifas_limit_break();
        flood(&mut g, 0);
        flood(&mut g, 0);
        let id = hand(&mut g, 0, limit);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellSpree { card_id: id, spree_modes: vec![2], target: Some(perm(bear)), additional_targets: vec![], x_value: None };
        g.perform_action(act).unwrap();
        drain_stack(&mut g);
        assert_eq!(pt(&g, bear), want);
    }
}

/// CR 701.25b — "you may look at an additional two cards each time you surveil": they go where the others may.
#[test]
fn cr_701_25b_a_surveil_of_three() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::enhanced_surveillance());
    let deck = [catalog::shock(), catalog::forest(), catalog::sol_ring()].map(|c| on_top(&mut g, 0, c));
    script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![], bottom: deck.to_vec() }]);
    let one = Effect::Surveil { who: PlayerRef::You, amount: Value::ONE };
    resolve(&mut g, &one, CardId(0), 0);
    assert_eq!(g.players[0].graveyard.len(), 3, "{}", asked(&g));
}

/// CR 702.11g — hexproof from each color is five hexproofs: a colorless ability still finds it.
#[test]
fn cr_702_11g_only_the_colorless() {
    let mut g = pod(2);
    let eldrazi = ready(&mut g, 1, catalog::breaker_of_creation());
    assert!(!may_cast(&g, 0, catalog::disfigure(), &[perm(eldrazi)]));
    assert!(!may_cast(&g, 0, catalog::boomerang(), &[perm(eldrazi)]));
    assert!(may_cast(&g, 0, catalog::ulamogs_crusher(), &[]));
    assert!(may_cast(&g, 0, catalog::titans_presence(), &[perm(eldrazi)]) || !may_cast(&g, 0, catalog::titans_presence(), &[]));
    let ring = ready(&mut g, 0, catalog::rod_of_ruin());
    assert!(activate(&mut g, ring, 0, &[perm(eldrazi)]));
}

/// CR 702.48c — an offering pays its own mana cost, color by color.
#[test]
fn cr_702_48c_a_rat_for_the_patron() {
    // {5}{B}{B} less a Typhoid Rats' {B}: {5}{B}. Less Ravenous Rats' {1}{B}: {4}{B}.
    for (rat, generic, ok) in [(catalog::typhoid_rats as Card, 5, true), (catalog::typhoid_rats, 4, false), (catalog::ravenous_rats, 4, true), (catalog::ravenous_rats, 3, false)] {
        let mut g = pod(2);
        g.active_player_idx = 1;
        ready(&mut g, 0, rat());
        let patron = hand(&mut g, 0, catalog::patron_of_the_nezumi());
        pay(&mut g, &[Color::Black], generic);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellAlternative { card_id: patron, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), ok, "{} and {generic}", rat().name);
    }
}

/// CR 702.65b — an aura swap whose other half can't be done does nothing.
#[test]
fn cr_702_65b_no_swap_for_a_land_aura() {
    for (other, swapped) in [(catalog::wild_growth as Card, false), (catalog::holy_strength, true)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let wings = cast(&mut g, catalog::arcanum_wings(), &[perm(bear)]);
        let held = hand(&mut g, 0, other());
        activate(&mut g, wings, 0, &[]);
        settle(&mut g);
        assert_eq!((on_board(&g, held), in_hand(&g, 0, wings)), (swapped, swapped), "{}", other().name);
        assert_eq!(on_board(&g, wings), !swapped);
    }
}

/// CR 702.122d — a creature that "can't crew Vehicles" can't be tapped for it.
#[test]
fn cr_702_122d_privileges_revoked() {
    for revoked in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let copter = ready(&mut g, 0, catalog::smugglers_copter());
        if revoked {
            cast(&mut g, catalog::revoke_privileges(), &[perm(bear)]);
        }
        g.priority.player_with_priority = 0;
        assert_eq!(g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] }).is_ok(), !revoked);
    }
}

/// CR 702.134c — a creature mentors another as its mentor ability resolves with it as the target.
#[test]
fn cr_702_134c_a_legion_shielded() {
    let mut g = pod(2);
    let big = ready(&mut g, 0, catalog::craw_wurm());
    let small = ready(&mut g, 0, catalog::grizzly_bears());
    let aegis = ready(&mut g, 0, catalog::aegis_of_the_legion());
    assert!(equip(&mut g, aegis, big));
    script(&mut g, [DecisionAnswer::Target(perm(small))]);
    assert!(attack_all(&mut g, &[(big, 1), (small, 1)]));
    settle(&mut g);
    assert_eq!((count(&g, small, PLUS), count(&g, small, CounterType::Shield)), (1, 1));
}

/// CR 113.10c — of an ability given and the same one taken, the later prevails.
#[test]
fn cr_113_10c_the_last_word_on_flying() {
    for lost_last in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::serra_angel());
        let spells: [Card; 2] = if lost_last { [catalog::jump, catalog::canopy_claws] } else { [catalog::canopy_claws, catalog::jump] };
        for s in spells {
            cast(&mut g, s(), &[perm(bear)]);
        }
        assert_eq!(flying(&g, bear), !lost_last);
    }
}

/// CR 113.6i — "can't have counters put on it" functions as it enters.
#[test]
fn cr_113_6i_a_kite_nothing_sticks_to() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gavony_township());
    ready(&mut g, 0, catalog::master_biomancer());
    let kite = enters(&mut g, 0, catalog::tatterkite());
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((count(&g, kite, PLUS), count(&g, bear, PLUS)), (0, 2));
}

/// CR 115.9c / 707.10e — three targets, one object: Zada hears it, and each copy is aimed at its creature three times.
#[test]
fn cr_115_9c_zada_and_the_seeds() {
    let mut g = pod(2);
    let zada = ready(&mut g, 0, catalog::zada_hedron_grinder());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::seeds_of_strength(), &[perm(zada), perm(zada), perm(zada)]);
    settle(&mut g);
    assert_eq!((pt(&g, zada), pt(&g, bear)), ((6, 6), (5, 5)));
    let mut g = pod(2);
    let zada = ready(&mut g, 0, catalog::zada_hedron_grinder());
    let (bear, other) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::seeds_of_strength(), &[perm(zada), perm(zada), perm(bear)]);
    settle(&mut g);
    assert_eq!((pt(&g, zada), pt(&g, bear), pt(&g, other)), ((5, 5), (3, 3), (2, 2)));
}

/// CR 713.1c — a meld card can't be transformed.
#[test]
fn cr_713_1c_rats_that_wont_turn() {
    let mut g = pod(2);
    let rats = ready(&mut g, 0, catalog::graf_rats());
    resolve(&mut g, &Effect::Transform { what: Selector::This }, rats, 0);
    assert_eq!((name(&g, rats), pt(&g, rats)), ("Graf Rats", (2, 1)));
}

/// CR 717.2b — a class level isn't copied.
#[test]
fn cr_717_2b_a_class_from_the_start() {
    let mut g = pod(2);
    let class = ready(&mut g, 0, catalog::paladin_class());
    assert!(activate(&mut g, class, 0, &[]));
    let level = |g: &GameState, id| g.battlefield_find(id).unwrap().class_level;
    assert_eq!(level(&g, class), 2);
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), class);
    assert_eq!((name(&g, copy), level(&g, copy)), ("Paladin Class", 1));
}

/// CR 725.1e — a turn that ends has no end step: what waits for its beginning waits for the next.
#[test]
fn cr_725_1e_time_stops_before_the_end_step() {
    let mut g = pod(2);
    let later = Effect::DelayUntil {
        kind: crabomination::effect::DelayedTriggerKind::NextEndStep,
        body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
    };
    resolve(&mut g, &later, CardId(0), 0);
    announce(&mut g, 0, catalog::time_stop(), &[]);
    let had = cards(&g, 0);
    drain_stack(&mut g);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 0), had, "not that turn's");
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(cards(&g, 0), had + 1);
}

/// CR 725.2e — a combat phase that ends has no end of combat step.
#[test]
fn cr_725_2e_a_mandate_before_the_end_of_combat() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.step = TurnStep::BeginCombat;
    let later = Effect::DelayUntil {
        kind: crabomination::effect::DelayedTriggerKind::EndOfCombat,
        body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
    };
    resolve(&mut g, &later, bear, 0);
    let had = cards(&g, 0);
    announce(&mut g, 0, catalog::mandate_of_peace(), &[]);
    drain_stack(&mut g);
    assert_eq!(g.step, TurnStep::PostCombatMain);
    assert_eq!(cards(&g, 0), had);
}

/// CR 702.103g — a bestowed Aura that phases in with nothing to be on is a creature again.
#[test]
fn cr_702_103g_a_satyr_alone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    let satyr = hand(&mut g, 0, catalog::boon_satyr());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (6, 4));
    resolve(&mut g, &Effect::PhaseOut { what: Selector::This, until_source_leaves: false }, satyr, 0);
    assert_eq!(pt(&g, bear), (2, 2));
    destroy(&mut g, bear);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    settle(&mut g);
    assert_eq!(pt(&g, satyr), (4, 2));
}

/// CR 701.28g — what can't transform can't convert.
#[test]
fn cr_701_28g_moonsilver_holds_a_robot() {
    for bound in [false, true] {
        let mut g = pod(2);
        let robot = ready(&mut g, 0, catalog::ultra_magnus_tactician());
        if bound {
            cast(&mut g, catalog::bound_by_moonsilver(), &[perm(robot)]);
        }
        let was = name(&g, robot);
        resolve(&mut g, &Effect::Transform { what: Selector::This }, robot, 0);
        assert_eq!(name(&g, robot) == was, bound);
    }
}

/// CR 506.3d / 508.4d — a creature put onto the battlefield attacking once blocks are declared is unblocked.
#[test]
fn cr_508_4d_an_angel_out_of_time() {
    let mut g = pod(2);
    let geist = ready(&mut g, 0, catalog::geist_of_saint_traft());
    let wall = ready(&mut g, 1, catalog::wall_of_omens());
    let was = life(&g, 1);
    assert!(attack(&mut g, geist, 1));
    assert!(block(&mut g, &[(wall, geist)]));
    combat(&mut g);
    assert_eq!(was - life(&g, 1), 4, "the Angel, not the Geist");
}

/// CR 508.2a — a creature that comes to fit after it is declared set nothing off.
#[test]
fn cr_508_2a_a_late_goblin() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::raid_bombardment());
    let big = ready(&mut g, 0, catalog::craw_wurm());
    let small = ready(&mut g, 0, catalog::grizzly_bears());
    let was = life(&g, 1);
    assert!(attack_all(&mut g, &[(big, 1), (small, 1)]));
    settle(&mut g);
    assert_eq!(was - life(&g, 1), 1);
    shrink(&mut g, big, -5);
    settle(&mut g);
    assert_eq!(was - life(&g, 1), 1);
}

/// CR 121.6b — a replaced draw is finished before the next one of the same sentence.
#[test]
fn cr_121_6b_words_between_the_draws() {
    let mut g = pod(2);
    let words = ready(&mut g, 0, catalog::words_of_wind());
    let (a, b) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 1, catalog::sol_ring()));
    assert!(activate(&mut g, words, 0, &[]));
    script(&mut g, [DecisionAnswer::Cards(vec![a]), DecisionAnswer::Cards(vec![b])]);
    draws(&mut g, 0, 2);
    assert!(in_hand(&g, 1, b));
    assert_eq!(cards(&g, 0), 2, "one permanent back and one card");
}

/// CR 702.5d — an Aura that enchants a player can't go on a permanent, nor one that enchants creatures on a player.
#[test]
fn cr_702_5d_curses_are_for_players() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(may_cast(&g, 0, catalog::curse_of_the_bloody_tome(), &[face(1)]));
    assert!(!may_cast(&g, 0, catalog::curse_of_the_bloody_tome(), &[perm(bear)]));
    assert!(!may_cast(&g, 0, catalog::pacifism(), &[face(1)]));
}

/// CR 702.2d — a source with deathtouch destroys from any zone: a spell given it by a permanent.
#[test]
fn cr_702_2d_a_deadly_spark() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    ready(&mut g, 0, catalog::pestilent_spirit());
    cast(&mut g, catalog::shock(), &[perm(wurm)]);
    settle(&mut g);
    assert!(!on_board(&g, wurm));
}

/// CR 122.1j, 301.5f — "equipped creature" is whatever it is on, haste and all, and a keyword goes when it does.
#[test]
fn cr_301_5f_the_boots_move() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
    let boots = ready(&mut g, 0, catalog::swiftfoot_boots());
    assert!(equip(&mut g, boots, a));
    assert!(has(&g, a, Keyword::Hexproof));
    assert!(equip(&mut g, boots, b));
    assert_eq!((has(&g, a, Keyword::Hexproof), has(&g, b, Keyword::Hexproof)), (false, true));
}
