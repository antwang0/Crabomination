//! `decks::alchemy_c` — perpetual changes.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::types::TurnStep;
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn body(g: &GameState, id: crabomination::card::CardId) -> (i32, i32) {
    let d = g
        .find_card_anywhere(id)
        .or_else(|| g.players.iter().flat_map(|p| p.library.iter()).find(|c| c.id == id))
        .map(|c| c.definition.arc())
        .unwrap();
    (d.power, d.toughness)
}

/// A perpetual change stays with the card in every zone, and a reload.
#[test]
fn a_perpetual_change_follows_the_card() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::veteran_charger());
    assert_eq!(body(&g, bear), (4, 4));
    let to = |dest| Effect::Move { what: Selector::This, to: dest };
    let field = || ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    resolve(&mut g, &to(field()), bear, 0);
    assert_eq!(pt(&g, bear), (4, 4));
    for dest in [ZoneDest::Graveyard, field(), ZoneDest::Hand(PlayerRef::You), ZoneDest::Exile] {
        resolve(&mut g, &to(dest), bear, 0);
        assert_eq!(body(&g, bear), (4, 4));
    }
    let wire = serde_json::to_string(&g).unwrap();
    let back: GameState = serde_json::from_str(&wire).unwrap();
    assert_eq!(body(&back, bear), (4, 4));
}

/// CR 707.2 — a perpetual change isn't a copiable value; Arena's "duplicate" takes it along all the same.
#[test]
fn cr_707_2_a_copy_lacks_the_change_a_duplicate_has_it() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let scion = ready(&mut g, 0, catalog::scion_of_shiv());
    assert!(activate(&mut g, scion, 0, &[]));
    assert_eq!(pt(&g, scion), (4, 3));
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: crabomination::effect::Value::ONE,
        source: Selector::This,
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    resolve(&mut g, &copy, scion, 0);
    let token = tokens(&g, 0)[0];
    assert_eq!(pt(&g, token), (3, 3));
    cast(&mut g, catalog::sinister_reflections(), &[perm(scion), perm(bear)]);
    let twin = g.players[0].hand.iter().find(|c| c.definition.name == "Scion of Shiv").unwrap().id;
    assert_eq!(body(&g, twin), (4, 3));
}

/// "This spell costs {1} less to cast", more than once, and "{2} more".
#[test]
fn perpetual_costs_add_up() {
    use crabomination::game::types::GameAction;
    use crabomination::mana::Color;
    let try_with = |g: &GameState, card, generic| {
        let mut g = g.clone();
        g.step = TurnStep::PreCombatMain;
        g.players[0].mana_pool.add(Color::Red, 1);
        g.players[0].mana_pool.add_colorless(generic);
        let cast =
            GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).is_ok()
    };
    let mut g = pod(2);
    let giant = hand(&mut g, 0, catalog::hill_giant());
    ready(&mut g, 0, catalog::blooming_cactusfolk());
    for less in 1..=2 {
        end_step(&mut g, 0);
        assert!(try_with(&g, giant, 3 - less) && !try_with(&g, giant, 2 - less));
    }
    let prey = ready(&mut g, 0, catalog::hill_giant());
    g.players[0].hand.clear();
    g.battlefield.retain(|c| c.id == prey);
    enters(&mut g, 1, catalog::nightclub_bouncer());
    assert!(in_hand(&g, 0, prey), "the only target");
    assert!(try_with(&g, prey, 5) && !try_with(&g, prey, 4));
}

/// Hook Horror: it comes back smaller until it can't.
#[test]
fn hook_horror_molts_down_to_nothing() {
    let mut g = pod(2);
    let horror = ready(&mut g, 0, catalog::hook_horror());
    for left in [2, 1] {
        destroy(&mut g, horror);
        assert_eq!(pt(&g, horror), (left, left));
    }
    destroy(&mut g, horror);
    assert!(in_graveyard(&g, 0, horror));

    let raiser = ready(&mut g, 0, catalog::runeblade_raiser());
    destroy(&mut g, raiser);
    assert!(on_board(&g, raiser) && tapped(&g, raiser));
    destroy(&mut g, raiser);
    assert!(in_graveyard(&g, 0, raiser), "it lost the ability for good");
}

/// Library and graveyard cards change too.
#[test]
fn whole_zones_grow() {
    let mut g = pod(2);
    let zones = [
        g.add_card_to_library(0, catalog::grizzly_bears()),
        bury(&mut g, 0, catalog::grizzly_bears()),
        hand(&mut g, 0, catalog::grizzly_bears()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    ];
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::arming_gala());
    end_step(&mut g, 0);
    for id in zones {
        assert_eq!(body(&g, id), (3, 3));
    }
    assert_eq!(body(&g, theirs), (2, 2));
}

/// "perpetually loses all abilities": indestructible is gone before the damage, and for good.
#[test]
fn a_humbled_creature_stays_humble() {
    let mut g = pod(2);
    let myr = ready(&mut g, 1, catalog::darksteel_myr());
    ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::patriars_humiliation(), &[perm(myr)]);
    assert!(in_graveyard(&g, 1, myr));
    assert!(g.find_card_anywhere(myr).unwrap().definition.keywords.is_empty());
}

/// "When you cast this spell, …", written onto a card in hand.
#[test]
fn a_marked_spell_does_it_as_it_is_cast() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::consuming_oni());
    end_step(&mut g, 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let before = life(&g, 0);
    assert!(cast_x(&mut g, bear, &[], None, None));
    assert_eq!(life(&g, 0), before - 3);
}

#[test]
fn keywords_and_types_stick() {
    let mut g = pod(2);
    let pupa = ready(&mut g, 0, catalog::mutable_pupa());
    let angel = enters(&mut g, 0, catalog::serra_angel());
    assert!(has(&g, pupa, Keyword::Flying) && has(&g, pupa, Keyword::Vigilance));
    destroy(&mut g, angel);
    assert!(has(&g, pupa, Keyword::Flying), "the Angel is gone, the wings stay");

    let pig = ready(&mut g, 0, catalog::second_little_pig());
    assert!(activate(&mut g, pig, 0, &[]));
    assert_eq!(pt(&g, pig), (4, 4));
    assert!(!activate(&mut g, pig, 0, &[]), "it is a Spirit now");

    let land = {
        cast(&mut g, catalog::woodland_investigation(), &[]);
        g.players[0].hand.iter().find(|c| c.definition.is_land()).unwrap().id
    };
    resolve(
        &mut g,
        &Effect::Move {
            what: Selector::This,
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        },
        land,
        0,
    );
    let before = cards(&g, 0);
    let clue = g.battlefield_find(land).unwrap().definition.activated_abilities.len() - 1;
    assert!(activate(&mut g, land, clue, &[]));
    assert_eq!(cards(&g, 0), before + 1);
}

/// Divine Purge's cards cost more and enter tapped, for whoever owns them.
#[test]
fn divine_purge_lends_them_back() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let big = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::divine_purge(), &[]);
    assert!(exiled(&g, mine) && on_board(&g, big));
    assert!(g.find_card_anywhere(mine).unwrap().may_play_until.is_some());
}

#[test]
fn better_offer_takes_and_resizes() {
    let mut g = pod(2);
    let angel = g.add_card_to_library(1, catalog::serra_angel());
    let spell = hand(&mut g, 0, catalog::better_offer());
    assert!(cast_x(&mut g, spell, &[crabomination::game::types::Target::Player(1)], Some(7), None));
    assert_eq!(pt(&g, angel), (7, 7));
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
}

#[test]
fn indris_gives_her_bolts_storm() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::indris_the_hydrostatic_surge());
    let bolts: Vec<_> = g.players[0].library.iter().filter(|c| c.definition.name == "Lightning Bolt").collect();
    assert_eq!(bolts.len(), 4);
    assert!(bolts.iter().all(|c| c.definition.keywords.contains(&Keyword::Storm)));
    drain_stack(&mut g);
}

/// A combat trigger marks the damaged player's hand, and a blocker shrinks for good.
#[test]
fn combat_leaves_a_mark() {
    let mut g = pod(3);
    let theirs = hand(&mut g, 2, catalog::grizzly_bears());
    let other = hand(&mut g, 1, catalog::grizzly_bears());
    let ogre = ready(&mut g, 0, catalog::wagon_wrecker());
    assert!(attack(&mut g, ogre, 2));
    combat(&mut g);
    drain_stack(&mut g);
    let marks = |g: &GameState, id| g.find_card_anywhere(id).unwrap().definition.triggered_abilities.len();
    assert_eq!((marks(&g, theirs), marks(&g, other)), (1, 0));

    let mut g = pod(2);
    let gith = ready(&mut g, 0, catalog::wizened_githzerai());
    let wall = ready(&mut g, 1, catalog::serra_angel());
    assert!(attack(&mut g, gith, 1));
    assert!(block(&mut g, &[(wall, gith)]));
    drain_stack(&mut g);
    assert_eq!(pt(&g, wall), (2, 4));
}
