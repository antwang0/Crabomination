//! The hundred-sixth Commander run: CR 702.16b — the target walker
//! (`legal_targets_for_filter`) asks a *spell* source its colour and types.
//! It asked only an ability source's protection, so the lists a prompting
//! seat answers from, Grip of Chaos's reroll and Mirrorwing Dragon's copies
//! offered creatures the spell can't target; and a player's own protection
//! (Seht's Tiger) was never asked of an ability's source.

use crabomination::card::{CardId, Keyword, SelectionRequirement};
use crabomination::catalog;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Seat 0's main phase; seat 1 controls a Grizzly Bears with protection from
/// `c` and a plain one.
fn bears(c: Color) -> (GameState, CardId, CardId) {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let mut def = catalog::grizzly_bears();
    def.keywords.push(Keyword::Protection(c));
    let warded = g.add_card_to_battlefield(1, def);
    let plain = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    (g, warded, plain)
}

/// CR 702.16b — the list offered for Lightning Bolt in hand leaves out a
/// pro-red creature (it was listed; casting at it was then refused).
#[test]
fn the_target_list_for_a_spell_in_hand_skips_a_creature_protected_from_its_colour() {
    let (mut g, warded, plain) = bears(Color::Red);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let def = catalog::lightning_bolt();
    let filter = def.effect.target_filter_for_slot(0).expect("Bolt targets");
    let list = g.legal_targets_for_filter(filter, true, 0, Some(bolt));
    assert!(list.contains(&Target::Permanent(plain)));
    assert!(!list.contains(&Target::Permanent(warded)), "a pro-red bear was offered to Bolt");
    assert!(list.contains(&Target::Player(1)));
}

/// CR 702.16b — Grip of Chaos rerolls "a new target chosen at random" among
/// *legal* targets: a red spell's never lands on a pro-red creature.
#[test]
fn grip_of_chaos_never_rerolls_a_red_spell_onto_a_pro_red_creature() {
    for seed in 0..24u64 {
        let (mut g, warded, plain) = bears(Color::Red);
        g.add_card_to_battlefield(0, catalog::grip_of_chaos());
        g.rng.reseed(seed);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(Color::Red, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: bolt, target: Some(Target::Permanent(plain)), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("Bolt at the plain bear");
        let picked = g.stack.iter().find_map(|si| match si {
            StackItem::Spell { card, target, .. } if card.id == bolt => Some(target.clone()),
            _ => None,
        });
        assert_ne!(picked, Some(Some(Target::Permanent(warded))), "seed {seed}: rerolled onto a pro-red bear");
    }
}

/// CR 702.16b — a player with protection from red (Seht's Tiger) isn't a
/// legal target for a red permanent's ability: the walker listed them, so an
/// "any target" trigger or a prompting seat aimed at them and fizzled.
#[test]
fn a_player_protected_from_red_isnt_listed_for_a_red_sources_ability() {
    let mut g = two_player_game();
    let pyro = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.players[1].protection_colors_eot.insert(Color::Red);
    let list = g.legal_targets_for_filter(&SelectionRequirement::Any, true, 0, Some(pyro));
    assert!(!list.contains(&Target::Player(1)), "a pro-red player was offered to a red ability");
    assert!(list.contains(&Target::Player(0)));
}

/// CR 702.16b — activating a red pinger at a player protected from red is
/// refused (the activation gate asked the sourceless legality check only).
#[test]
fn a_red_pinger_cant_be_activated_at_a_player_protected_from_red() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let pyro = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.battlefield.iter_mut().find(|c| c.id == pyro).unwrap().summoning_sick = false;
    g.players[1].protection_colors_eot.insert(Color::Red);
    let r = g.perform_action(GameAction::ActivateAbility {
        card_id: pyro, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(),
        x_value: None, mode: None,
    });
    assert!(r.is_err(), "a pro-red player was pinged by a red source");
    assert_eq!(g.players[1].life, 20);
}

/// CR 702.16b — a non-prompting seat's self-ETB pick on a reanimated (not
/// cast) creature passes over a permanent protected from it: Flametongue
/// Kavu reanimated kills the Bears, not the pro-red Craw Wurm it fizzled on.
#[test]
fn a_reanimated_etb_pick_passes_over_a_creature_protected_from_its_source() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].wants_ui = false;
    let mut wurm = catalog::craw_wurm();
    wurm.keywords.push(Keyword::Protection(Color::Red));
    let wurm = g.add_card_to_battlefield(1, wurm);
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ftk = g.add_card_to_graveyard(0, catalog::flametongue_kavu());
    let rean = g.add_card_to_hand(0, catalog::reanimate());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: rean, target: Some(Target::Permanent(ftk)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Reanimate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ftk).is_some());
    assert!(g.battlefield_find(wurm).is_some());
    assert!(g.battlefield_find(bears).is_none(), "the ETB aimed at the pro-red Wurm");
}

/// CR 702.40a + 702.16b — a storm copy's default new target (once the first
/// target is covered) is never one protected from the spell: Grapeshot's copy
/// didn't re-aim at a pro-red Llanowar Elves.
#[test]
fn a_storm_copys_new_target_skips_a_creature_protected_from_the_spell() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.spells_cast_this_turn = 1;
    let first = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let mut def = catalog::llanowar_elves();
    def.keywords.push(Keyword::Protection(Color::Red));
    let warded = g.add_card_to_battlefield(1, def);
    // Seat 1's face is hexproof, so the re-aim looks at creatures.
    g.add_card_to_battlefield(1, catalog::leyline_of_sanctity());
    let shot = g.add_card_to_hand(0, catalog::grapeshot());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: shot, target: Some(Target::Permanent(first)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Grapeshot");
    let aimed_at_warded = g.stack.iter().any(|si| matches!(si,
        StackItem::Spell { target: Some(Target::Permanent(t)), .. } if *t == warded));
    assert!(!aimed_at_warded, "a storm copy re-aimed at the pro-red elf");
}
