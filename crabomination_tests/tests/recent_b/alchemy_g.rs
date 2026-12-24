//! `decks::alchemy_g` — heist, prismatic, incorporate, actualize, the most
//! prevalent creature type and the top ten.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Conjure, Conjured, Effect, PlayerRef, Value, ZoneDest};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

/// Cast `id` from hand off exactly `mana`.
fn cast_off(g: &mut GameState, id: CardId, mana: &[(Color, u32)], target: Option<Target>) -> bool {
    g.players[0].mana_pool.empty();
    for &(c, k) in mana {
        g.players[0].mana_pool.add(c, k);
    }
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastSpell {
            card_id: id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

/// Heist: one of three nonland cards goes to exile face down, castable with any mana, and is no card of yours.
#[test]
fn heist_takes_a_nonland_card() {
    let mut g = pod(2);
    let bears: Vec<CardId> = (0..2).map(|_| on_top(&mut g, 1, catalog::grizzly_bears())).collect();
    let library = g.players[1].library.len();
    let aven = ready(&mut g, 0, catalog::thieving_aven());
    ready(&mut g, 0, catalog::triumphant_getaway());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, aven, 1));
    combat(&mut g);
    assert_eq!(g.players[1].library.len(), library - 1);
    let loot = g.exile.iter().find(|c| bears.contains(&c.id)).expect("a Bears, never an Island");
    assert!(loot.face_down);
    let loot = loot.id;
    begin(&mut g, 0, TurnStep::PostCombatMain);
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: loot,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, loot));
    assert_eq!(pt(&g, aven), (2, 5), "a spell you don't own");
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 20 - 1 - 2));
}

/// A library with nothing but lands gives a heist nothing.
#[test]
fn heist_of_lands_takes_nothing() {
    let mut g = pod(2);
    cast(&mut g, catalog::grave_expectations(), &[Target::Player(1)]);
    assert!(g.exile.is_empty());
}

/// Prismatic: a duplicate casts off mana of any color; the original's color still binds.
#[test]
fn a_prismatic_duplicate_casts_off_any_color() {
    let mut g = pod(2);
    on_top(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::clone_crafter());
    let dup = g.players[0].hand[0].id;
    assert_eq!(g.players[0].hand[0].definition.name, "Grizzly Bears");
    let own = hand(&mut g, 0, catalog::grizzly_bears());
    assert!(!cast_off(&mut g, own, &[(Color::Black, 2)], None));
    assert!(cast_off(&mut g, dup, &[(Color::Black, 2)], None));
    assert!(on_board(&g, dup));
}

/// The removal spells that hand you the victim.
#[test]
fn a_victim_comes_back_as_a_duplicate() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::grave_choice(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, bear) && held(&g, 0) == ["Grizzly Bears"]);

    let mut g = pod(2);
    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::grave_choice(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, ox) && held(&g, 0).is_empty(), "mana value 6");

    let ox = ready(&mut g, 1, catalog::colossal_dreadmaw());
    let fodder = hand(&mut g, 0, catalog::opt());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::vona_de_iedo_the_antifex());
    assert!(in_graveyard(&g, 1, ox) && in_graveyard(&g, 0, fodder));
    assert_eq!(held(&g, 0), ["Colossal Dreadmaw"]);

    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::warzone_duplicator());
    assert!(in_hand(&g, 1, bear) && held(&g, 0) == ["Grizzly Bears"]);
}

/// Undercity Plunder: a second discard buys the duplicate off, and an empty hand can't.
#[test]
fn undercity_plunder_asks_for_a_second_card() {
    let mut g = pod(2);
    hand(&mut g, 1, catalog::opt());
    cast(&mut g, catalog::undercity_plunder(), &[Target::Player(1)]);
    assert_eq!((cards(&g, 1), held(&g, 0)), (0, vec!["Island"]));
}

/// Juggle the Performance deals each player seven from the library to their right.
#[test]
fn juggle_deals_the_neighbor_s_cards() {
    let mut g = pod(3);
    for _ in 0..10 {
        g.add_card_to_library(2, catalog::plains());
        g.add_card_to_library(1, catalog::plains());
    }
    g.players[0].library.clear();
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::swamp());
    }
    hand(&mut g, 0, catalog::opt());
    cast(&mut g, catalog::juggle_the_performance(), &[]);
    assert_eq!([0, 1, 2].map(|s| cards(&g, s)), [7, 7, 7]);
    let swamps = |s: usize| held(&g, s).iter().filter(|n| **n == "Swamp").count();
    let from = |s: usize| (s + 2) % 3;
    for s in 0..3 {
        assert_eq!(swamps(s) == 7, from(s) == 0 || swamps(s) == 7);
    }
    assert_eq!([0, 1, 2].iter().filter(|&&s| swamps(s) == 7).count(), 1);
}

/// Incorporate adds to the cost, and so to the colors, for good.
#[test]
fn incorporate_changes_cost_and_color() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    let scrutiny = enters(&mut g, 0, catalog::scrutiny_of_the_guildpact());
    let d = g.players[0].hand[0].definition.arc();
    assert_eq!(d.cost, crabomination::mana::cost(&[
        crabomination::mana::generic(1),
        crabomination::mana::g(),
        crabomination::mana::w(),
    ]));
    assert!(!cast_off(&mut g, bear, &[(Color::Green, 3)], None));
    assert!(cast_off(&mut g, bear, &[(Color::Green, 2), (Color::White, 1)], None));
    assert_eq!(pt(&g, bear), (3, 3), "green and white now");
    assert_eq!(tokens(&g, 0).len(), 1, "a Detective when cast");
    assert!(on_board(&g, scrutiny));
}

/// Inspiring Easel's spell copies itself; Lurking Spinecrawler reads its colors.
#[test]
fn an_easel_paints_a_copying_bolt() {
    let mut g = pod(2);
    let easel = ready(&mut g, 0, catalog::inspiring_easel());
    ready(&mut g, 0, catalog::lurking_spinecrawler());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    assert!(activate(&mut g, easel, 1, &[]));
    assert!(cast_off(&mut g, bolt, &[(Color::Red, 2), (Color::Blue, 1)], Some(Target::Player(1))));
    // Two Bolts, and a drain of 1 for each of blue and red.
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 20 - 6 - 2));
}

/// Actualize counts and copies spells from outside the starting deck: conjured, not merely drawn.
#[test]
fn actualize_hears_a_conjured_spell() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::willbound_quill());
    let goyf = ready(&mut g, 0, catalog::echogoyfs());
    let own = hand(&mut g, 0, catalog::lightning_bolt());
    assert!(cast_off(&mut g, own, &[(Color::Red, 1)], Some(Target::Player(1))));
    assert_eq!((life(&g, 1), pt(&g, goyf)), (17, (0, 1)));
    let conjure = Effect::Conjure(Box::new(Conjure {
        who: PlayerRef::You,
        what: Conjured::Named(vec!["Lightning Bolt".into()]),
        count: Value::ONE,
        to: ZoneDest::Hand(PlayerRef::You),
    }));
    resolve(&mut g, &conjure, goyf, 0);
    let bolt = g.players[0].hand[0].id;
    assert!(cast_off(&mut g, bolt, &[(Color::Red, 1)], Some(Target::Player(1))));
    assert_eq!((life(&g, 1), pt(&g, goyf)), (11, (1, 2)));
    // Etali is a mana cheaper for it.
    let etali = hand(&mut g, 0, catalog::etali_primal_garden());
    assert!(cast_off(&mut g, etali, &[(Color::Green, 6)], None));
    assert!(g.exile.last().is_some_and(|c| c.may_play_until.is_some()), "a Dinosaur, or a changeling");
}

/// The most prevalent creature type is counted over the library.
#[test]
fn prevalent_types_are_counted() {
    let mut g = pod(2);
    for _ in 0..2 {
        on_top(&mut g, 0, catalog::llanowar_elves());
        on_top(&mut g, 1, catalog::goblin_guide());
    }
    on_top(&mut g, 0, catalog::serra_angel());
    enters(&mut g, 0, catalog::faceless_agent());
    assert_eq!(held(&g, 0), ["Llanowar Elves"]);

    let serpent = enters(&mut g, 0, catalog::banescale_serpent());
    assert!(has(&g, serpent, Keyword::ProtectionFromCreatureType(CreatureType::Goblin)));

    enters(&mut g, 0, catalog::favored_enemy());
    let goblin = ready(&mut g, 1, catalog::goblin_guide());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let grown = |g: &GameState| {
        g.battlefield.iter().map(|c| c.counter_count(CounterType::PlusOnePlusOne)).sum::<u32>()
    };
    destroy(&mut g, elf);
    assert_eq!(grown(&g), 0);
    destroy(&mut g, goblin);
    assert_eq!(grown(&g), 1);
}

/// Seeking among the top ten never reaches the eleventh card.
#[test]
fn the_top_ten_is_ten_deep() {
    let mut g = pod(2);
    g.add_card_to_library(0, catalog::sol_ring());
    enters(&mut g, 0, catalog::trove_mage());
    assert!(held(&g, 0).is_empty());
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::sol_ring());
    enters(&mut g, 0, catalog::trove_mage());
    assert_eq!(held(&g, 0), ["Sol Ring"]);
    assert!(g.players[0].library.iter().all(|c| !matches!(&c.definition.name, &"Sol Ring")));
}

/// Weave the Nightmare does two things over a stolen permanent.
#[test]
fn weave_widens_over_a_stolen_permanent() {
    let mut g = pod(2);
    on_top(&mut g, 1, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::serra_angel());
    let rock = ready(&mut g, 1, catalog::sol_ring());
    g.battlefield_find_mut(rock).unwrap().controller = 0;
    let weave = hand(&mut g, 0, catalog::weave_the_nightmare());
    flood(&mut g, 0);
    let ok = g.perform_action(GameAction::CastSpellSpree {
        card_id: weave,
        spree_modes: vec![0, 1],
        target: Some(Target::Player(1)),
        additional_targets: vec![perm(foe)],
        x_value: None,
    });
    assert!(ok.is_ok(), "{ok:?}");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, foe) && g.exile.len() == 1);
}
