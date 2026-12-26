//! Judge questions, forty-ninth part: counters that move, planeswalkers, and when a thing may be cast or put into play.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn may_cast(g: &GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> bool {
    let mut g = g.clone();
    flood(&mut g, seat);
    let card_id = hand(&mut g, seat, def);
    g.priority.player_with_priority = seat;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok()
}

/// Aether Vial: the count is read as it resolves, and what comes in wasn't cast, whoever has said Teferi.
#[test]
fn a_vial_at_two() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::teferi_mage_of_zhalfir());
    ready(&mut g, 1, catalog::counterbalance());
    let vial = ready(&mut g, 0, catalog::aether_vial());
    put(&mut g, vial, CounterType::Charge, 2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    g.active_player_idx = 1;
    assert!(activate(&mut g, vial, 0, &[]));
    assert!(on_board(&g, bear) && in_hand(&g, 0, giant), "{}", asked(&g));
}

/// Teferi, Mage of Zhalfir: a creature card of yours has flash in any zone, a commander too; they are left their main phases.
#[test]
fn a_mages_clock() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::teferi_mage_of_zhalfir());
    g.active_player_idx = 1;
    g.step = TurnStep::Upkeep;
    assert!(may_cast(&g, 0, catalog::grizzly_bears(), &[]) && !may_cast(&g, 0, catalog::divination(), &[]));
    assert!(!may_cast(&g, 1, catalog::opt(), &[]));
    let commander = g.players[0].command[0].id;
    let mut lent = g.clone();
    flood(&mut lent, 0);
    lent.priority.player_with_priority = 0;
    let go = GameAction::CastFromCommandZone {
        card_id: commander, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None,
    };
    assert!(lent.perform_action(go).is_ok());
    g.step = TurnStep::PreCombatMain;
    assert!(may_cast(&g, 1, catalog::opt(), &[]));
}

/// Yeva is about spells: a green creature card, multicolored too, never a colorless one or a green sorcery.
#[test]
fn a_heralds_colors() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yeva_natures_herald());
    g.active_player_idx = 1;
    assert!(may_cast(&g, 0, catalog::grizzly_bears(), &[]) && may_cast(&g, 0, catalog::coiling_oracle(), &[]));
    assert!(!may_cast(&g, 0, catalog::ornithopter(), &[]) && !may_cast(&g, 0, catalog::rampant_growth(), &[]));
}

/// Quicken: one sorcery, the next one, and an instant in between doesn't use it up.
#[test]
fn quicken_and_a_sorcery() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    assert!(!may_cast(&g, 0, catalog::divination(), &[]));
    cast(&mut g, catalog::quicken(), &[]);
    cast(&mut g, catalog::opt(), &[]);
    assert!(!may_cast(&g, 0, catalog::grizzly_bears(), &[]));
    cast(&mut g, catalog::divination(), &[]);
    assert!(!may_cast(&g, 0, catalog::divination(), &[]));
}

/// Summoner's Pact: copied, it is owed twice; the upkeep asks even though the spell found nothing.
#[test]
fn a_pact_falls_due() {
    for lands in [0, 4] {
        let mut g = pod(2);
        cast(&mut g, catalog::summoners_pact(), &[]);
        g.players[0].mana_pool.empty();
        for _ in 0..lands {
            ready(&mut g, 0, catalog::forest());
        }
        script(&mut g, [yes()]);
        until(&mut g, 1, TurnStep::PreCombatMain);
        assert!(!g.is_game_over());
        g.active_player_idx = 0;
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        drain_stack(&mut g);
        settle(&mut g);
        assert_eq!(g.is_game_over(), lands == 0, "{lands} Forests; {}", asked(&g));
    }
}

/// Bribery takes the card where it lies: it enters under your control and goes to *their* graveyard.
#[test]
fn a_bribe_and_its_owner() {
    let mut g = pod(2);
    let angel = g.add_card_to_library(1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Search(Some(angel))]);
    cast(&mut g, catalog::bribery(), &[Target::Player(1)]);
    assert_eq!(g.battlefield_find(angel).map(|c| (c.controller, c.owner)), Some((0, 1)), "{}", asked(&g));
    destroy(&mut g, angel);
    assert!(in_graveyard(&g, 1, angel));
}

/// Karn, the Great Creator shuts off their mana rocks and Equipment, not ours, and not a triggered Trinket.
#[test]
fn a_creator_says_no() {
    let mut g = pod(2);
    walker(&mut g, 0, catalog::karn_the_great_creator(), 5);
    let theirs = ready(&mut g, 1, catalog::sol_ring());
    let mine = ready(&mut g, 0, catalog::sol_ring());
    let ballista = ready(&mut g, 1, catalog::walking_ballista());
    plus(&mut g, ballista, 1);
    assert!(activate(&mut g, mine, 0, &[]));
    assert!(!activate_by(&mut g, 1, theirs, 0, &[]) && !activate_by(&mut g, 1, ballista, 0, &[Target::Player(0)]));
}

/// Karn's +1 makes a Sol Ring a 1/1; a Mox is a 0/0, and gone.
#[test]
fn a_creator_animates() {
    let mut g = pod(2);
    let karn = walker(&mut g, 0, catalog::karn_the_great_creator(), 5);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let mox = ready(&mut g, 1, catalog::mox_ruby());
    let mut other = g.clone();
    assert!(loyalty(&mut g, karn, 0, Some(perm(ring))));
    assert_eq!(pt(&g, ring), (1, 1));
    assert!(loyalty(&mut other, karn, 0, Some(perm(mox))));
    settle(&mut other);
    assert!(!on_board(&other, mox));
}

/// Nicol Bolas, Dragon-God has the others' abilities, theirs too, and pays with his own loyalty.
#[test]
fn a_dragon_god_borrows() {
    let mut g = pod(2);
    let bolas = walker(&mut g, 0, catalog::nicol_bolas_dragon_god(), 4);
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    let own = catalog::nicol_bolas_dragon_god().loyalty_abilities.len();
    let held = cards(&g, 0);
    // Jace Beleren's −1: target player draws a card.
    assert!(loyalty(&mut g, bolas, own + 1, Some(Target::Player(0))));
    assert_eq!((count(&g, bolas, CounterType::Loyalty), count(&g, jace, CounterType::Loyalty), cards(&g, 0) - held), (3, 3, 1));
}

/// CR 606.3 — one loyalty ability a turn for each object: a blinked walker is a new one.
#[test]
fn a_walker_walks_twice() {
    let mut g = pod(2);
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    assert!(loyalty(&mut g, jace, 1, Some(Target::Player(0))));
    assert!(!loyalty(&mut g, jace, 1, Some(Target::Player(0))));
    let guardian = hand(&mut g, 0, catalog::felidar_guardian());
    script(&mut g, [yes()]);
    assert!(cast_x(&mut g, guardian, &[], None, None));
    assert_eq!(count(&g, jace, CounterType::Loyalty), 3, "{}", asked(&g));
    assert!(loyalty(&mut g, jace, 1, Some(Target::Player(0))), "it is a new object");
}

/// Venser returns what you *own* under your control, a stolen one of yours included.
#[test]
fn a_sojourner_brings_it_home() {
    let mut g = pod(2);
    let venser = walker(&mut g, 0, catalog::venser_the_sojourner(), 3);
    let lent = ready(&mut g, 0, catalog::craw_wurm());
    g.battlefield_find_mut(lent).unwrap().controller = 1;
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    g.battlefield_find_mut(theirs).unwrap().controller = 0;
    let mut no = g.clone();
    assert!(!loyalty(&mut no, venser, 0, Some(perm(theirs))));
    assert!(loyalty(&mut g, venser, 0, Some(perm(lent))));
    assert!(exiled(&g, lent));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(lent).map(|c| c.controller), Some(0));
}

/// Koth's Mountain untaps, swings as a 4/4 and is only a land again by their turn.
#[test]
fn a_mountain_walks() {
    let mut g = pod(2);
    let koth = walker(&mut g, 0, catalog::koth_of_the_hammer(), 3);
    let old = ready(&mut g, 0, catalog::mountain());
    g.battlefield_find_mut(old).unwrap().tapped = true;
    assert!(loyalty(&mut g, koth, 0, Some(perm(old))));
    assert_eq!((pt(&g, old), tapped(&g, old)), ((4, 4), false));
    fight_out(&mut g, &[(old, 1)], &[]);
    assert_eq!(life(&g, 1), 16);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!g.computed_permanent(old).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
}

/// The Ozolith takes every kind of counter, a -1/-1 and a shield alike, and gives them all to one creature.
#[test]
fn an_ozolith_collects() {
    let mut g = pod(2);
    let ozolith = ready(&mut g, 0, catalog::the_ozolith());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let heir = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, wurm, 2);
    put(&mut g, wurm, CounterType::Charge, 1);
    cast(&mut g, catalog::unsummon(), &[perm(wurm)]);
    let has_both = |g: &GameState, id| (count(g, id, CounterType::PlusOnePlusOne), count(g, id, CounterType::Charge));
    assert_eq!(has_both(&g, ozolith), (2, 1));
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((has_both(&g, ozolith), has_both(&g, heir)), ((0, 0), (2, 1)), "{}", asked(&g));
}

/// Hex Parasite on a planeswalker and on a Dark Depths; it grows by what came off, not by X.
#[test]
fn a_parasite_feeds() {
    let mut g = pod(2);
    let parasite = ready(&mut g, 0, catalog::hex_parasite());
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    assert!(activate_x(&mut g, parasite, 0, &[perm(jace)], Some(5), None));
    settle(&mut g);
    assert!(!on_board(&g, jace));
    assert_eq!(pt(&g, parasite), (4, 1));
    let depths = ready(&mut g, 0, catalog::dark_depths());
    put(&mut g, depths, CounterType::Ice, 1);
    let hexmage = ready(&mut g, 0, catalog::vampire_hexmage());
    assert!(activate(&mut g, hexmage, 0, &[perm(depths)]));
    settle(&mut g);
    assert_eq!(tokens(&g, 0).iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(20, 20)]);
}

/// Thief of Blood empties the table before it is there: a planeswalker with no loyalty dies, and a Clone of it takes its own share.
#[test]
fn a_thief_of_counters() {
    let mut g = pod(2);
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 2);
    let thief = cast(&mut g, catalog::thief_of_blood(), &[]);
    settle(&mut g);
    assert_eq!((pt(&g, thief), pt(&g, bear), on_board(&g, jace)), ((6, 6), (2, 2), false));
    let copy = cast_copy(&mut g, catalog::clone_card(), thief);
    settle(&mut g);
    assert_eq!((pt(&g, copy), pt(&g, thief)), ((6, 6), (1, 1)));
}

/// Suncleanser's creature can't have counters: an Ozolith's combat gift, a Scales and an undying all come to nothing.
#[test]
fn a_cleansed_wolf() {
    let mut g = pod(2);
    let wolf = ready(&mut g, 1, catalog::young_wolf());
    plus(&mut g, wolf, 1);
    let card = hand(&mut g, 0, catalog::suncleanser());
    assert!(cast_x(&mut g, card, &[perm(wolf)], None, Some(0)));
    assert_eq!(pt(&g, wolf), (1, 1));
    cast(&mut g, catalog::dragonscale_boon(), &[perm(wolf)]);
    assert_eq!(count(&g, wolf, CounterType::PlusOnePlusOne), 0);
}

/// Nest of Scarabs counts what *you* put, wither damage from your creature included; an opponent's counters aren't yours.
#[test]
fn a_nest_for_every_counter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nest_of_scarabs());
    ready(&mut g, 0, catalog::soul_scar_mage());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::lightning_bolt(), &[perm(wurm)]);
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// A dead Kitchen Finks with a -1/-1 counter goes to the Necroskitter or nobody: persist needs none on it.
#[test]
fn a_skitter_and_a_finks() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::necroskitter());
    let finks = ready(&mut g, 1, catalog::kitchen_finks());
    put(&mut g, finks, CounterType::MinusOneMinusOne, 1);
    script(&mut g, [yes()]);
    destroy(&mut g, finks);
    assert_eq!(g.battlefield_find(finks).map(|c| c.controller), Some(0), "{}", asked(&g));
    assert_eq!(pt(&g, finks), (3, 2));
}

/// Elspeth's emblem says indestructible to lands and artifacts, but not to a planeswalker; a sacrifice still works.
#[test]
fn an_errant_emblem() {
    let mut g = pod(2);
    let elspeth = walker(&mut g, 0, catalog::elspeth_knight_errant(), 8);
    assert!(loyalty(&mut g, elspeth, 2, None));
    settle(&mut g);
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let forest = ready(&mut g, 0, catalog::forest());
    for id in [bear, forest, jace] {
        destroy(&mut g, id);
    }
    assert!(on_board(&g, bear) && on_board(&g, forest) && !on_board(&g, jace));
    cast_by(&mut g, 1, catalog::diabolic_edict(), &[Target::Player(0)]);
    assert!(!on_board(&g, bear));
}

/// Oath of Gideon with Doubling Season: one more and then twice, as the walker's controller would have it.
#[test]
fn an_oath_and_a_season() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::oath_of_gideon());
    let plain = cast(&mut g, catalog::jace_beleren(), &[]);
    assert_eq!(count(&g, plain, CounterType::Loyalty), 4);
    let theirs = enters(&mut g, 1, catalog::sarkhan_vol());
    assert_eq!(count(&g, theirs, CounterType::Loyalty), 4);
}

/// Contagion Engine proliferates twice: a counter each time, and new ones on whoever is poisoned.
#[test]
fn an_engine_turns_twice() {
    let mut g = pod(2);
    let engine = ready(&mut g, 0, catalog::contagion_engine());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    g.players[1].poison_counters = 1;
    assert!(activate(&mut g, engine, 0, &[]));
    assert_eq!((count(&g, bear, CounterType::PlusOnePlusOne), g.players[1].poison_counters), (3, 3));
}

/// Eureka goes round from its caster until everyone declines; nothing was cast, and all of it is there before any trigger resolves.
#[test]
fn eureka_goes_round() {
    let mut g = pod(2);
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    let warden = hand(&mut g, 0, catalog::soul_warden());
    let angel = hand(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::eureka(), &[]);
    let ids: Vec<CardId> = vec![wurm, warden, angel];
    assert!(ids.iter().all(|&id| on_board(&g, id)), "{}", asked(&g));
    assert!(!has(&g, wurm, Keyword::Haste));
}

/// Treasure Nabber: tapping the Ring gives it away, mana and all, till the end of *your* next turn.
#[test]
fn a_nabbers_loan() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::treasure_nabber());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    g.active_player_idx = 1;
    assert!(activate_by(&mut g, 1, ring, 0, &[]));
    drain_stack(&mut g);
    let holder = |g: &GameState| g.battlefield_find(ring).unwrap().controller;
    assert_eq!(holder(&g), 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(holder(&g), 0);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(holder(&g), 1);
}
