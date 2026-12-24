//! `decks::alchemy_b` — conjure, spellbooks, double team, boons and intensity.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::catalog::sets::all_factories::{is_digital_only, per_set_card_factories};
use crabomination::decision::DecisionAnswer;
use crabomination::format::{DeckError, Format, validate_deck};
use crabomination::game::types::TurnStep;
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn held(g: &GameState, s: usize) -> Vec<&'static str> {
    g.players[s].hand.iter().map(|c| c.definition.name).collect()
}

fn library_has(g: &GameState, s: usize, name: &str) -> usize {
    g.players[s].library.iter().filter(|c| c.definition.name == name).count()
}

/// Every card a conjure or a spellbook names is in the catalog.
#[test]
fn every_conjured_name_is_a_card() {
    fn names(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, v) in m {
                    if matches!(k.as_str(), "Named" | "Draft" | "ChosenFrom" | "RandomFrom") {
                        out.extend(v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)));
                    }
                    names(v, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| names(v, out)),
            _ => {}
        }
    }
    let (_, set) = per_set_card_factories().iter().find(|(n, _)| *n == "alchemy").unwrap();
    let mut seen = Vec::new();
    for f in *set {
        names(&serde_json::to_value(f()).unwrap(), &mut seen);
    }
    assert!(seen.len() > 300);
    let missing: Vec<_> = seen.iter().filter(|n| catalog::lookup_by_name(n).is_none()).collect();
    // Nothing exchanges base power for good yet.
    assert_eq!(missing, ["High Fae Prankster"]);
}

/// Arena's own cards are legal in no paper format.
#[test]
fn digital_cards_are_no_papers() {
    assert!(is_digital_only("Oracle of the Alpha") && !is_digital_only("Grizzly Bears"));
    let mut deck = vec![catalog::island(); 59];
    deck.push(catalog::zephyr_gull());
    assert_eq!(validate_deck(&deck, Format::Vintage), Err(vec![DeckError::DigitalOnlyCard { card_name: "Zephyr Gull" }]));
    assert!(validate_deck(&deck, Format::Freeform).is_ok());
}

/// What is conjured is a card its conjurer owns, not a token, and goes where told.
#[test]
fn a_conjured_card_is_a_real_card() {
    let mut g = pod(3);
    enters(&mut g, 0, catalog::emporium_thopterist());
    upkeep(&mut g, 0);
    assert_eq!(held(&g, 0), ["Ornithopter"]);

    let before = g.players[0].library.len();
    enters(&mut g, 0, catalog::oracle_of_the_alpha());
    assert_eq!((g.players[0].library.len() - before, library_has(&g, 0, "Black Lotus")), (9, 1));

    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::call_the_crash(), &[]);
    let rhino = g.battlefield.iter().find(|c| c.definition.name == "Siege Rhino").unwrap();
    assert!(!rhino.is_token && rhino.owner == 0);
    assert_eq!(life(&g, 0), 20 + 6, "each entered");
    let id = rhino.id;
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 0, id));

    enters(&mut g, 0, catalog::sandcloud_harbinger());
    for s in 0..3 {
        let deep = g.players[s].library.iter().position(|c| c.definition.name == "Sunscorched Desert");
        assert_eq!(library_has(&g, s, "Sunscorched Desert"), 3);
        assert!(deep.unwrap() < 12);
    }
}

/// A spellbook draft shows three of its cards and keeps the one picked.
#[test]
fn a_draft_offers_three() {
    let mut g = pod(2);
    let witch = ready(&mut g, 0, catalog::cursebound_witch());
    script(&mut g, [DecisionAnswer::Amount(2)]);
    destroy(&mut g, witch);
    assert_eq!(cards(&g, 0), 1);
    let mut g = pod(2);
    cast(&mut g, catalog::relics_of_the_rubblebelt(), &[]);
    let new = g.battlefield.iter().filter(|c| c.owner == 0).count();
    assert_eq!(new + cards(&g, 0), 2, "two drafted, one put in");
    assert_eq!(new, 1);
}

/// "A random creature card with mana value N", out of the whole catalog.
#[test]
fn random_cards_match_their_filter() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::ornate_imitations());
    assert!(cast_x(&mut g, spell, &[], Some(3), None));
    let mut mvs: Vec<u32> = g
        .battlefield
        .iter()
        .filter(|c| c.owner == 0 && c.definition.is_creature() && !c.is_token)
        .map(|c| c.definition.cost.cmc())
        .collect();
    mvs.sort_unstable();
    for mv in 1..=3 {
        assert!(mvs.contains(&mv), "{mvs:?}");
    }
}

/// "This ability triggers only once."
#[test]
fn the_collectors_collect_one_mox() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sapphire_collector());
    for want in [0, 1, 1] {
        cast(&mut g, catalog::ornithopter(), &[]);
        cast(&mut g, catalog::opt(), &[]);
        assert_eq!(held(&g, 0).iter().filter(|n| **n == "Mox Sapphire").count(), want);
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::pearl_collector());
    for _ in 0..2 {
        g.players[0].life_gained_this_turn = 4;
        until(&mut g, 0, TurnStep::PostCombatMain);
        drain_stack(&mut g);
        until(&mut g, 1, TurnStep::PreCombatMain);
        until(&mut g, 0, TurnStep::PreCombatMain);
    }
    assert_eq!(held(&g, 0).iter().filter(|n| **n == "Mox Pearl").count(), 1);
}

/// Double team: a nontoken attacker conjures a duplicate, and neither has it after.
#[test]
fn double_team_teams_up_once() {
    let mut g = pod(2);
    let watch = ready(&mut g, 0, catalog::soldiers_of_the_watch());
    assert!(attack(&mut g, watch, 1));
    drain_stack(&mut g);
    assert_eq!(held(&g, 0), ["Soldiers of the Watch"]);
    let twin = &g.players[0].hand[0];
    assert!(twin.definition.triggered_abilities.is_empty());
    assert!(g.battlefield_find(watch).unwrap().definition.triggered_abilities.is_empty());
}

/// A boon waits for its event, triggers the times it says, and is gone.
#[test]
fn a_boon_is_spent_by_its_trigger() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::tenacious_pup());
    assert_eq!(g.players[0].emblems.len(), 1);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(g.players[0].emblems.len(), 1, "not a creature spell");
    let first = cast(&mut g, catalog::grizzly_bears(), &[]);
    let second = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!((pt(&g, first), pt(&g, second)), ((3, 3), (2, 2)));
    assert!(has(&g, first, Keyword::Trample) && has(&g, first, Keyword::Vigilance));
    assert!(g.players[0].emblems.is_empty());

    cast(&mut g, catalog::tasteful_offering(), &[]);
    for left in [1, 0] {
        let fodder = ready(&mut g, 0, catalog::ornithopter());
        resolve(&mut g, &crabomination::effect::Effect::SacrificeSource, fodder, 0);
        assert_eq!(g.players[0].emblems.len(), left);
    }
}

/// Intensity is the card's own number: it follows the card, and "all Chorus cards you own" includes the one resolving.
#[test]
fn intensity_grows_across_zones() {
    let mut g = pod(2);
    let shelved = g.add_card_to_library(0, catalog::hymn_to_the_ages());
    let theirs = hand(&mut g, 1, catalog::ribald_shanty());
    let spell = cast(&mut g, catalog::hymn_to_the_ages(), &[]);
    assert_eq!(cards(&g, 0), 1);
    let of = |g: &GameState, id| {
        g.players
            .iter()
            .flat_map(|p| p.hand.iter().chain(p.library.iter()).chain(p.graveyard.iter()))
            .find(|c| c.id == id)
            .unwrap()
            .definition
            .intensity
    };
    assert_eq!((of(&g, spell), of(&g, shelved), of(&g, theirs)), (2, 2, 2));

    let amulet = ready(&mut g, 0, catalog::quickbeast_amulet());
    let wurm = enters(&mut g, 0, catalog::craw_wurm());
    g.battlefield_find_mut(amulet).unwrap().attached_to = Some(wurm);
    assert_eq!(pt(&g, wurm), (12, 10));
}

#[test]
fn boards_that_conjure() {
    let mut g = pod(2);
    let clock = {
        enters(&mut g, 0, catalog::rusko_clockmaker());
        g.battlefield.iter().find(|c| c.definition.name == "Midnight Clock").unwrap().id
    };
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!((count(&g, clock, CounterType::Hour), life(&g, 1)), (1, 19));

    let kari = ready(&mut g, 0, catalog::kari_zev_crew_of_two());
    assert!(attack(&mut g, kari, 1));
    drain_stack(&mut g);
    let monkey = g.battlefield.iter().find(|c| c.definition.name == "Ragavan, Nimble Pilferer").unwrap().id;
    assert!(g.attacking().iter().any(|a| a.attacker == monkey));
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, monkey));

    g.step = TurnStep::PreCombatMain;
    let poq = ready(&mut g, 0, catalog::mythweaver_poq());
    enters(&mut g, 0, catalog::forest());
    assert_eq!(named(&g, "Forest"), 2);
    assert_eq!(pt(&g, poq), (2, 2));

    let hydra = hand(&mut g, 0, catalog::darksteel_hydra());
    assert!(cast_x(&mut g, hydra, &[], Some(2), None));
    assert_eq!(pt(&g, hydra), (4, 4));
}

#[test]
fn a_duplicate_is_of_the_card() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    cast(&mut g, catalog::sinister_reflections(), &[perm(bear), perm(giant)]);
    assert_eq!(held(&g, 0), ["Grizzly Bears", "Hill Giant"]);
}

/// "Whenever you conjure one or more *other* cards", from the battlefield and the graveyard, not off its own arrival.
#[test]
fn third_little_pig_hears_the_others() {
    let mut g = pod(2);
    let pig = ready(&mut g, 0, catalog::third_little_pig());
    enters(&mut g, 0, catalog::quicksilver_lapidary());
    assert_eq!(pt(&g, pig), (3, 3));
    destroy(&mut g, pig);
    enters(&mut g, 0, catalog::quicksilver_lapidary());
    assert_eq!(g.find_card_anywhere(pig).unwrap().definition.power, 4);
}

/// CR 601.3 — the Nettling Host asks for a corrupted opponent, the Propagator for three spores.
#[test]
fn graveyard_and_counter_costs() {
    let mut g = pod(2);
    let host = bury(&mut g, 0, catalog::nettling_host());
    assert!(!activate(&mut g, host, 0, &[]));
    g.players[1].poison_counters = 3;
    assert!(activate(&mut g, host, 0, &[]));
    assert_eq!((held(&g, 0), exiled(&g, host)), (vec!["Nettlecyst"], true));

    let one = enters(&mut g, 0, catalog::propagator_primordium());
    for _ in 0..3 {
        upkeep(&mut g, 0);
    }
    let twin = g.players[0].graveyard.iter().find(|c| c.definition.name == "Propagator Primordium").unwrap().id;
    assert!(activate(&mut g, one, 0, &[perm(twin)]));
    assert!(on_board(&g, twin));
}
