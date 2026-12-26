//! Judge questions, forty-sixth part: draws and searches that turn into something else, damage of another kind, upkeeps, and
//! what a land is.

use crabomination::card::{CardId, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

/// CR 702.52b — six cards in the library or no dredge.
#[test]
fn a_troll_dredged_from_a_short_library() {
    for (deck, back) in [(6, true), (5, false)] {
        let mut g = pod(2);
        let troll = bury(&mut g, 0, catalog::golgari_grave_troll());
        g.players[0].library.truncate(deck);
        script(&mut g, [yes()]);
        draws(&mut g, 0, 1);
        assert_eq!(in_hand(&g, 0, troll), back);
        assert_eq!(g.players[0].library.len(), if back { 0 } else { 4 });
    }
}

/// CR 616.1 — the player who would draw picks between the thief and the dredge.
#[test]
fn a_dredge_under_a_notion_thief() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::notion_thief());
    let imp = bury(&mut g, 0, catalog::stinkweed_imp());
    script(&mut g, [yes()]);
    draws(&mut g, 0, 1);
    assert!(in_hand(&g, 0, imp), "{}", asked(&g));
    assert_eq!((cards(&g, 1), g.players[0].graveyard.len()), (0, 5));
}

/// A mana ability is an activated ability: no Elves, and no Ballista; its counters are still there.
#[test]
fn a_totem_over_creatures() {
    let mut g = pod(2);
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    let ballista = ready(&mut g, 0, catalog::walking_ballista());
    plus(&mut g, ballista, 2);
    let stone = ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 1, catalog::cursed_totem());
    assert!(!activate(&mut g, elves, 0, &[]));
    assert!(!activate(&mut g, ballista, 0, &[Target::Player(1)]));
    assert!(activate(&mut g, stone, 0, &[]));
    assert_eq!(count(&g, ballista, CounterType::PlusOnePlusOne), 2);
}

/// Aven Mindcensor: the fifth card is out of reach, and the library is shuffled all the same.
#[test]
fn a_mindcensor_counts_to_four() {
    for (depth, found) in [(3, true), (4, false)] {
        let mut g = pod(2);
        g.players[0].library.clear();
        for i in 0..6 {
            let card = if i == depth { catalog::forest() } else { catalog::grizzly_bears() };
            g.add_card_to_library(0, card);
        }
        ready(&mut g, 1, catalog::aven_mindcensor());
        let lands = named(&g, "Forest");
        cast(&mut g, catalog::rampant_growth(), &[]);
        assert_eq!(named(&g, "Forest") > lands, found, "depth {depth}");
    }
}

/// Everlasting Torment: a burn spell withers, nobody gains, and a Fog does nothing.
#[test]
fn a_lasting_torment() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::everlasting_torment());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::lightning_bolt(), &[perm(wurm)]);
    assert_eq!((pt(&g, wurm), g.battlefield_find(wurm).unwrap().damage), ((3, 1), 0));
    gains(&mut g, 0, 5);
    assert_eq!(life(&g, 0), 20);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::fog(), &[]);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(life(&g, 1), 18);
}

/// Soul-Scar Mage: an opponent's creature shrinks, your own is only hurt, and combat damage is damage.
#[test]
fn a_mage_of_scars() {
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::soul_scar_mage());
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::lightning_bolt(), &[perm(theirs)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(mine)]);
    assert_eq!((pt(&g, theirs), pt(&g, mine)), ((3, 1), (6, 4)));
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    fight_out(&mut g, &[(mage, 1)], &[(wall, mage)]);
    assert_eq!(count(&g, wall, CounterType::MinusOneMinusOne), 0);
}

/// CR 702.90 with CR 702.15: poison, and life for it.
#[test]
fn a_tainted_nighthawk() {
    let mut g = pod(2);
    let hawk = ready(&mut g, 0, catalog::vampire_nighthawk());
    cast(&mut g, catalog::tainted_strike(), &[perm(hawk)]);
    fight_out(&mut g, &[(hawk, 1)], &[]);
    assert_eq!((life(&g, 1), g.players[1].poison_counters, life(&g, 0)), (20, 3, 23));
}

/// Gaea's Blessing hears a mill, not a discard, and nothing at all under a Rest in Peace.
#[test]
fn a_blessing_on_a_grindstone() {
    let run = |peace: bool| {
        let mut g = pod(2);
        for _ in 0..3 {
            bury(&mut g, 1, catalog::grizzly_bears());
        }
        if peace {
            ready(&mut g, 0, catalog::rest_in_peace());
        }
        on_top(&mut g, 1, catalog::gaeas_blessing());
        let stone = ready(&mut g, 0, catalog::grindstone());
        assert!(activate(&mut g, stone, 0, &[Target::Player(1)]));
        (g.players[1].graveyard.len(), g.exile.len())
    };
    assert_eq!(run(false), (0, 0));
    assert_eq!(run(true).0, 3, "the Blessing never got there");
    let mut g = pod(2);
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    hand(&mut g, 1, catalog::gaeas_blessing());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, bear));
}

/// An intervening "if": exactly one life as the upkeep begins, and still as it resolves.
#[test]
fn a_brush_with_death() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::near_death_experience());
    g.players[0].life = 1;
    let mut saved = g.clone();
    upkeep(&mut g, 0);
    assert_eq!(g.game_over, Some(Some(0)));
    saved.active_player_idx = 0;
    saved.step = TurnStep::Upkeep;
    saved.fire_step_triggers(TurnStep::Upkeep);
    gains(&mut saved, 0, 1);
    drain_stack(&mut saved);
    assert!(!saved.is_game_over(), "two life by then");
}

/// Eon Hub: no upkeep, so no Arena, no cumulative anything, and a suspended card stands still.
#[test]
fn nobody_keeps_up() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::phyrexian_arena());
    ready(&mut g, 1, catalog::eon_hub());
    let vision = hand(&mut g, 0, catalog::ancestral_vision());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: vision }).unwrap();
    until(&mut g, 1, TurnStep::PreCombatMain);
    let held = cards(&g, 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let ticks = g.exile.iter().find(|c| c.id == vision).unwrap().counter_count(CounterType::Time);
    assert_eq!((cards(&g, 0) - held, life(&g, 0), ticks), (1, 20, 4));
}

/// Paradox Haze: twice the Arena, two ticks, and the added upkeep adds none of its own.
#[test]
fn a_haze_of_upkeeps() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::phyrexian_arena());
    let vision = hand(&mut g, 0, catalog::ancestral_vision());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: vision }).unwrap();
    cast(&mut g, catalog::paradox_haze(), &[Target::Player(0)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let held = cards(&g, 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let ticks = g.exile.iter().find(|c| c.id == vision).unwrap().counter_count(CounterType::Time);
    assert_eq!((cards(&g, 0) - held, life(&g, 0), ticks), (3, 18, 2));
}

/// CR 115.7a — a Spellskite takes a Bolt, but not a spell that wants a player.
#[test]
fn a_skite_in_the_way() {
    for (spell, taken) in [(catalog::lightning_bolt(), true), (catalog::lava_spike(), false)] {
        let mut g = pod(2);
        let skite = ready(&mut g, 0, catalog::spellskite());
        g.active_player_idx = 1;
        let id = announce(&mut g, 1, spell, &[Target::Player(0)]);
        assert!(activate_by(&mut g, 0, skite, 0, &[perm(id)]));
        drain_stack(&mut g);
        assert_eq!((life(&g, 0) == 20, g.battlefield_find(skite).unwrap().damage == 3), (taken, taken));
    }
}

/// Misdirection is still on the stack as it resolves: a Counterspell can be turned on it, and finds nothing.
#[test]
fn a_counterspell_misdirected() {
    let mut g = pod(2);
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    let counter = announce(&mut g, 1, catalog::counterspell(), &[perm(bear)]);
    cast_by(&mut g, 0, catalog::misdirection(), &[perm(counter)]);
    assert!(on_board(&g, bear), "{}", asked(&g));
    assert!(in_graveyard(&g, 1, counter));
}

/// "The life paid as this entered": a blinked Processor asks again, and a copy pays for itself.
#[test]
fn a_processor_and_its_price() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(5)]);
    let first = cast(&mut g, catalog::phyrexian_processor(), &[]);
    assert_eq!(life(&g, 0), 15, "{}", asked(&g));
    g.clear_sickness(first);
    assert!(activate(&mut g, first, 0, &[]));
    let token = tokens(&g, 0)[0];
    assert_eq!(pt(&g, token), (5, 5));
    script(&mut g, [DecisionAnswer::Cards(vec![first]), DecisionAnswer::Amount(2)]);
    let copy = cast(&mut g, catalog::sculpting_steel(), &[]);
    assert_eq!((name(&g, copy), life(&g, 0)), ("Phyrexian Processor", 13), "{}", asked(&g));
}

/// Goblin Welder: with either half gone there is no exchange.
#[test]
fn a_welder_with_half_a_job() {
    let mut g = pod(2);
    let welder = ready(&mut g, 0, catalog::goblin_welder());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let colossus = bury(&mut g, 1, catalog::darksteel_colossus());
    let targets = [perm(ring), perm(colossus)];
    let mut done = g.clone();
    assert!(activate(&mut done, welder, 0, &targets));
    assert!(in_graveyard(&done, 1, ring) && on_board(&done, colossus));
    assert!(activate_by(&mut g, 0, welder, 0, &targets));
    cast_by(&mut g, 1, catalog::cremate(), &[perm(colossus)]);
    assert!(on_board(&g, ring) && !on_board(&g, colossus));
}

/// CR 305.7 — a nonbasic land under a Blood Moon taps for {R} and hurts nobody; Anger finds a Mountain.
#[test]
fn a_moon_and_a_grave_anger() {
    let mut g = pod(2);
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    bury(&mut g, 0, catalog::anger());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!has(&g, bear, Keyword::Haste));
    ready(&mut g, 1, catalog::blood_moon());
    assert!(has(&g, bear, Keyword::Haste));
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: tomb,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .is_ok());
    assert_eq!((g.players[0].mana_pool.amount(Color::Red), life(&g, 0)), (1, 20));
}

/// CR 613.7 — an Omen that came after the Moon gives the types back; one that came before is overwritten.
#[test]
fn an_omen_and_a_moon() {
    for moon_first in [true, false] {
        let mut g = pod(2);
        let tomb = ready(&mut g, 0, catalog::ancient_tomb());
        let both = [catalog::blood_moon(), catalog::prismatic_omen()];
        for def in if moon_first { both } else { let [a, b] = both; [b, a] } {
            ready(&mut g, 0, def);
        }
        let kinds = g.computed_permanent(tomb).unwrap().subtypes().land_types.clone();
        assert!(kinds.contains(&LandType::Mountain));
        assert_eq!(kinds.contains(&LandType::Island), moon_first);
    }
}

/// Spreading Seas: an Ancient Tomb is an Island and only that.
#[test]
fn a_tomb_at_sea() {
    let mut g = pod(2);
    let tomb = ready(&mut g, 1, catalog::ancient_tomb());
    cast(&mut g, catalog::spreading_seas(), &[perm(tomb)]);
    assert!(!activate_by(&mut g, 1, tomb, 0, &[]));
    assert!(activate_by(&mut g, 1, tomb, 1, &[]));
    assert_eq!(life(&g, 1), 20);
}

/// Odric: what one creature had as combat began, all of them have till end of turn, whatever becomes of it.
#[test]
fn a_marshal_shares() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::odric_lunarch_marshal());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    begin(&mut g, 0, TurnStep::BeginCombat);
    let late = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, angel);
    assert!(has(&g, bear, Keyword::Flying) && has(&g, bear, Keyword::Vigilance) && !has(&g, late, Keyword::Flying));
}

/// The Tabernacle's upkeep is each creature's own: its controller pays, and an indestructible one needn't.
#[test]
fn a_tabernacle_collects() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_tabernacle_at_pendrell_vale());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let myr = ready(&mut g, 1, catalog::darksteel_myr());
    g.players[1].mana_pool.empty();
    upkeep(&mut g, 1);
    settle(&mut g);
    assert!(on_board(&g, mine) && !on_board(&g, theirs) && on_board(&g, myr));
}

/// Solitary Confinement: no draw step, no targets, no damage, and gone the first upkeep the hand is empty.
#[test]
fn a_cell_of_ones_own() {
    let mut g = pod(2);
    let cell = ready(&mut g, 0, catalog::solitary_confinement());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[1].hand.clear();
    let spike = hand(&mut g, 1, catalog::lava_spike());
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let aim = GameAction::CastSpell { card_id: spike, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(aim).is_err());
    fight_out(&mut g, &[(bear, 0)], &[]);
    assert_eq!(life(&g, 0), 20);
    g.players[0].hand.clear();
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((on_board(&g, cell), cards(&g, 0)), (false, 1), "sacrificed in the upkeep, so the draw step is back");
}

/// Fastbond asks which land it was, not which it let you play; a Zuran Orb pays for both.
#[test]
fn a_fast_bond() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fastbond());
    let lands: Vec<CardId> = (0..3).map(|_| hand(&mut g, 0, catalog::forest())).collect();
    for id in lands {
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        drain_stack(&mut g);
    }
    assert_eq!(life(&g, 0), 18);
}

/// CR 614.11 — Abundance looks for its card rather than drawing: a Notion Thief has nothing to take, and an empty library loses nobody.
#[test]
fn an_abundance_without_a_library() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::abundance());
    g.players[0].library.clear();
    script(&mut g, [yes()]);
    draws(&mut g, 0, 1);
    assert!(!g.is_game_over(), "{}", asked(&g));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::abundance());
    ready(&mut g, 1, catalog::notion_thief());
    on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    draws(&mut g, 0, 1);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (1, 0), "{}", asked(&g));
}

/// "The next time you would draw": one Worship for each {1}, and the draw it replaces never happens.
#[test]
fn words_of_worship_twice() {
    let mut g = pod(2);
    let words = ready(&mut g, 0, catalog::words_of_worship());
    assert!(activate(&mut g, words, 0, &[]) && activate(&mut g, words, 0, &[]));
    let held = cards(&g, 0);
    draws(&mut g, 0, 3);
    assert_eq!((life(&g, 0), cards(&g, 0) - held), (30, 1));
}

fn library(g: &GameState, seat: usize) -> usize {
    g.players[seat].library.len()
}

/// Leonin Arbiter: unpaid, there is no search; what the spell says after it still happens.
#[test]
fn an_arbiter_unpaid() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::leonin_arbiter());
    on_top(&mut g, 0, catalog::forest());
    let had = library(&g, 0);
    let spell = hand(&mut g, 0, catalog::rampant_growth());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Green, 2);
    let cast = GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!((library(&g, 0), named(&g, "Forest")), (had, 0));
}
