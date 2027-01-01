//! `decks::playtest_za`: Heroes of the Realm, holiday and oversized cards.

use super::judge_kit::*;
use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::drain_stack;

/// Garruk the Slayer: a Wolf for nothing, +1/+0 and deathtouch for it, a creature for ten and back its toughness.
#[test]
fn garruk_slays() {
    let mut g = pod(2);
    let garruk = cast(&mut g, catalog::garruk_the_slayer(), &[]);
    let loyal = |g: &crabomination::game::GameState| count(g, garruk, CounterType::Loyalty);
    assert_eq!(loyal(&g), 20);
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    let other = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(loyalty(&mut g, garruk, 0, None));
    let wolf = tokens(&g, 0)[0];
    for (index, target, left) in [(1, perm(wolf), 24), (2, perm(foe), 18)] {
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert!(loyalty(&mut g, garruk, index, Some(target)));
        assert_eq!(loyal(&g), left);
        if index == 1 {
            assert!(pt(&g, wolf) == (3, 2) && has(&g, wolf, Keyword::Deathtouch));
        }
    }
    assert!(in_graveyard(&g, 1, foe) && on_board(&g, other));
    put(&mut g, garruk, CounterType::Loyalty, 20);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(loyalty(&mut g, garruk, 3, None));
    assert!(on_board(&g, wolf) && !on_board(&g, other) && loyal(&g) == 13);
}

/// Cheer evoked costs no mana, copies a token twice and goes.
#[test]
fn cheer_for_nothing() {
    let mut g = pod(2);
    let card_id = hand(&mut g, 0, catalog::cheer());
    cast(&mut g, catalog::lingering_souls(), &[]);
    let spirit = tokens(&g, 0)[0];
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    script(&mut g, [DecisionAnswer::Target(perm(spirit))]);
    g.perform_action(GameAction::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, card_id) && tokens(&g, 0).len() == 4, "{}", asked(&g));
}

/// Wizard from Beyond: a commander is a whole party's worth of types, and with four creatures its triggers go twice.
#[test]
fn a_party_of_types() {
    for friends in [0, 3] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::wizard_from_beyond());
        let lead = g.players[0].command[0].id;
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastFromCommandZone {
            card_id: lead,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: false,
            pitch_card: None,
        })
        .unwrap();
        drain_stack(&mut g);
        for t in [CreatureType::Cleric, CreatureType::Rogue, CreatureType::Warrior, CreatureType::Wizard, CreatureType::Dog] {
            assert!(g.computed_permanent(lead).unwrap().subtypes().creature_types.contains(&t), "{t:?}");
        }
        for def in [catalog::elvish_warrior(), catalog::fugitive_wizard(), catalog::walking_corpse()].into_iter().take(friends) {
            ready(&mut g, 0, def);
        }
        if friends == 3 {
            ready(&mut g, 0, catalog::mirror_entity());
        }
        let was = cards(&g, 0);
        enters(&mut g, 0, catalog::elvish_visionary());
        assert_eq!(cards(&g, 0) - was, if friends == 3 { 2 } else { 1 });
    }
}

/// In Residence: the legend comes each first main phase, with haste, and goes at the end step.
#[test]
fn a_guest_every_turn() {
    let mut g = pod(2);
    let (big, small) = (on_top(&mut g, 0, catalog::griselbrand()), on_top(&mut g, 0, catalog::isamaru_hound_of_konda()));
    script(&mut g, [DecisionAnswer::Search(Some(small))]);
    announce_x(&mut g, 0, catalog::in_residence(), &[], Some(3));
    drain_stack(&mut g);
    settle(&mut g);
    assert!(exiled(&g, small) && !exiled(&g, big), "{}", asked(&g));
    for _ in 0..2 {
        script(&mut g, [yes()]);
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::PreCombatMain);
        drain_stack(&mut g);
        assert!(on_board(&g, small) && has(&g, small, Keyword::Haste), "{}", asked(&g));
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(exiled(&g, small));
    }
}
