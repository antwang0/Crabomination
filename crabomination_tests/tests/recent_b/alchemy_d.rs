//! `decks::alchemy_d` — seek, conjure and perpetual in combination.

use crabomination::card::{CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

/// A conjured card is changed where it lies: in the library, or in hand.
#[test]
fn a_conjured_card_is_changed_in_the_library() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::mine_security());
    let kavu = g.players[0].library.iter().take(8).find(|c| c.definition.name == "Flametongue Kavu").unwrap();
    assert!(kavu.definition.alternative_cost.is_some(), "castable for {{0}}");

    enters(&mut g, 0, catalog::jessie_zane_fangbringer());
    let viper = g.players[0].library.iter().take(7).find(|c| c.definition.name == "Ambush Viper").unwrap();
    assert_eq!(viper.definition.triggered_abilities.len(), 1);

    let grave = bury(&mut g, 0, catalog::opt());
    script(&mut g, [crabomination::decision::DecisionAnswer::Target(perm(grave))]);
    enters(&mut g, 0, catalog::nashi_illusion_gadgeteer());
    let opt = g.players[0].hand.iter().find(|c| c.definition.name == "Opt").unwrap();
    assert!(opt.definition.keywords.contains(&Keyword::Flash) && in_graveyard(&g, 0, grave));
}

/// Goblin Trapfinder's find is hasty, cheaper and doomed.
#[test]
fn trapfinder_finds_a_doomed_creature() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    let goblin = ready(&mut g, 0, catalog::goblin_trapfinder());
    destroy(&mut g, goblin);
    let id = g.players[0].hand[0].id;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(crabomination::game::GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(has(&g, id, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, id));
}

/// Kardum banks one card an attack, each dearer, and hands them over when it dies.
#[test]
fn kardum_banks_cards() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::forest());
    on_top(&mut g, 0, catalog::opt());
    let kardum = ready(&mut g, 0, catalog::kardum_patron_of_flames());
    for turn in 1..=2 {
        assert!(attack(&mut g, kardum, 1));
        assert_eq!(count(&g, kardum, CounterType::Flame), turn);
        assert_eq!(g.exile.iter().filter(|c| c.face_down).count(), turn as usize);
        until(&mut g, 1, TurnStep::PreCombatMain);
        until(&mut g, 0, TurnStep::PreCombatMain);
    }
    let before = cards(&g, 0);
    destroy(&mut g, kardum);
    assert_eq!(cards(&g, 0), before + 2);
    assert!(held(&g, 0).contains(&"Opt") && held(&g, 0).contains(&"Grizzly Bears"));
}

/// Freyalise and Teyo change a permanent for good.
#[test]
fn planeswalkers_change_creatures_for_good() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let other = hand(&mut g, 0, catalog::llanowar_elves());
    let frey = ready(&mut g, 0, catalog::freyalise_skyshroud_partisan());
    assert!(loyalty(&mut g, frey, 0, Some(perm(elf))));
    assert_eq!(pt(&g, elf), (2, 2));
    let card = g.players[0].hand.iter().find(|c| c.id == other).unwrap();
    assert_eq!((card.definition.power, card.definition.toughness), (2, 2));

    let wall = ready(&mut g, 0, catalog::wall_of_omens());
    let teyo = ready(&mut g, 0, catalog::teyo_aegis_adept());
    assert!(loyalty(&mut g, teyo, 0, Some(perm(wall))));
    assert_eq!(pt(&g, wall), (4, 4));
    assert!(attack(&mut g, wall, 1), "as though it didn't have defender");
}

fn loyalty(g: &mut GameState, walker: crabomination::card::CardId, index: usize, target: Option<Target>) -> bool {
    let ok = g
        .perform_action(crabomination::game::GameAction::ActivateLoyaltyAbility {
            card_id: walker,
            ability_index: index,
            target,
            x_value: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

/// CR 205.1a — Honor the Past's creature is only an artifact.
#[test]
fn cr_205_1a_honored_creatures_are_artifacts() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::honor_the_past(), &[perm(bear)]);
    let seen = g.computed_permanent(bear).unwrap();
    assert_eq!(seen.card_types()[..], [CardType::Artifact]);
}

/// Replicating Terror's harvest, and Fear of Change's trade two mana values up.
#[test]
fn creatures_are_traded_for_conjured_ones() {
    let mut g = pod(3);
    for s in 1..3 {
        ready(&mut g, s, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::replicating_terror(), &[]);
    let copies = g.players[0].graveyard.iter().filter(|c| c.definition.name == "Grizzly Bears");
    assert_eq!(copies.count(), 2);

    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::fear_of_change());
    assert!(exiled(&g, bear));
    // A conjured Clone may copy the Fear and trade again: four either way.
    let mine = g.battlefield.iter().filter(|c| c.owner == 0 && c.definition.is_creature());
    assert!(mine.map(|c| c.definition.cost.cmc()).any(|mv| mv == 4));
}

/// The table: what one entrance leaves behind.
#[test]
fn entrances() {
    let mut g = pod(2);
    let second = hand(&mut g, 0, catalog::chittering_skullspeaker());
    enters(&mut g, 0, catalog::chittering_skullspeaker());
    assert_eq!((cards(&g, 0), life(&g, 0)), (2, 19));
    assert!(cast_x(&mut g, second, &[], None, None));
    assert_eq!((cards(&g, 0), life(&g, 0)), (3, 17), "one, then two");

    let mut g = pod(2);
    enters(&mut g, 0, catalog::hangarback_assembler());
    let walker = g.battlefield.iter().find(|c| c.definition.name == "Hangarback Walker").unwrap().id;
    assert_eq!(pt(&g, walker), (1, 1));
    end_step(&mut g, 0);
    assert_eq!(pt(&g, walker), (1, 1), "not at max speed");
    g.players[0].speed = 4;
    end_step(&mut g, 0);
    assert_eq!(pt(&g, walker), (2, 2));

    let mut g = pod(2);
    enters(&mut g, 0, catalog::norns_fetchling());
    assert_eq!(held(&g, 0), ["Plains"]);
    on_top(&mut g, 0, catalog::opt());
    g.players[1].poison_counters = 3;
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::norns_fetchling());
    assert_eq!(held(&g, 0), ["Plains", "Opt"]);

    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::swamp());
    }
    enters(&mut g, 0, catalog::soulhunter_rakshasa());
    assert_eq!(life(&g, 1), 20, "it wasn't cast");
    cast(&mut g, catalog::soulhunter_rakshasa(), &[]);
    assert_eq!(life(&g, 1), 17);
}

/// Triggers that change or duplicate cards as play goes on.
#[test]
fn ongoing_triggers() {
    let mut g = pod(2);
    let theirs = hand(&mut g, 1, catalog::opt());
    let boar = ready(&mut g, 0, catalog::putrefying_rotboar());
    assert!(attack(&mut g, boar, 1));
    let card = g.players[1].hand.iter().find(|c| c.id == theirs).unwrap();
    assert_eq!(card.definition.triggered_abilities.len(), 1);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::ace_flockbringer());
    for _ in 0..2 {
        cast(&mut g, catalog::grizzly_bears(), &[]);
        assert_eq!(held(&g, 0), ["Grizzly Bears"], "once each turn");
    }
    assert!(g.players[0].hand[0].definition.keywords.contains(&Keyword::Flying));

    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::hardened_bonds());
    let ainok = ready(&mut g, 0, catalog::amber_plate_ainok());
    assert!(attack(&mut g, ainok, 1));
    assert_eq!(held(&g, 0), ["Amber-Plate Ainok"]);
    until(&mut g, 0, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    assert_eq!(count(&g, ainok, CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.players[0].hand[1].definition.power, 3, "the sought Bear is 3/3");
}
