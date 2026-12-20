//! Diagnostic fixtures for the search menu and opponent-hand labels.
use super::*;
use crate::{catalog, effect::Effect, game::Target, mana::Color};

#[test]
#[ignore = "manual FRA instant audit"]
fn instant_coverage() {
    for f in crate::fra_mode::FraPacks::get().all() {
        let def = f();
        if !def.is_instant() {
            continue;
        }
        let name = def.name;
        let modes = match &def.effect {
            Effect::ChooseMode(v) => (0..v.len()).map(Some).collect::<Vec<_>>(),
            _ => vec![None],
        };
        for window in ["creature", "burn", "empty"] {
            let mut g = crate::game::two_player_game();
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PreCombatMain;
            let own = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
            let dead = g.add_card_to_graveyard(1, catalog::grizzly_bears());
            let mut ids = vec![own, other, dead];
            if window != "empty" {
                let burn = window == "burn";
                let id = g.add_card_to_hand(
                    0,
                    if burn {
                        catalog::lightning_bolt()
                    } else {
                        catalog::grizzly_bears()
                    },
                );
                g.players[0]
                    .mana_pool
                    .add(if burn { Color::Red } else { Color::Green }, 2);
                g.perform_action(GameAction::CastSpell {
                    card_id: id,
                    target: burn.then_some(Target::Permanent(own)),
                    mode: None,
                    x_value: None,
                    additional_targets: vec![],
                })
                .unwrap();
                ids.push(id);
            }
            g.priority.player_with_priority = 1;
            let card_id = g.add_card_to_hand(1, f());
            for c in [
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
            ] {
                g.players[1].mana_pool.add(c, 4);
            }
            let w = EvalWeights::net_on_default().with_fra_fixes().evidence();
            let menu = decision_menu::concrete(&g, 1, &w).unwrap();
            let hand = posterior::fra::labels(&g, 0).1;
            for &mode in &modes {
                let mut accepted = vec![];
                let mut missing = vec![];
                for (j, target) in ids.iter().enumerate() {
                    let a = GameAction::CastSpell {
                        card_id,
                        target: Some(Target::Permanent(*target)),
                        mode,
                        x_value: None,
                        additional_targets: vec![],
                    };
                    if g.would_accept(a.clone()) {
                        let key = ["own", "other", "grave", "stack"][j];
                        accepted.push(key);
                        if !menu.moves.contains(&a) {
                            missing.push(key);
                        }
                    }
                }
                let casts=menu.moves.iter().filter(|a|matches!(a, GameAction::CastSpell{card_id:c,mode:m,..} if *c==card_id && *m==mode)).count();
                println!(
                    "probe\t{name}\t{window}\t{mode:?}\t{casts}\t{}\t{}\t{}\t{}\t{}",
                    accepted.join(","),
                    missing.join(","),
                    hand[1],
                    hand[2],
                    hand[3]
                );
            }
        }
    }
}

/// Confirm the effect resolves on either chosen creature. Merely passing
/// would_accept is insufficient because some spells ignore extra target IDs.
#[test]
fn icy_reception_targets() {
    let mut g = crate::game::two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 1;
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let card_id = g.add_card_to_hand(1, catalog::icy_reception());
    g.players[1].mana_pool.add(Color::Blue, 2);
    let w = EvalWeights::net_on_default().with_fra_fixes().evidence();
    let menu = decision_menu::concrete(&g, 1, &w).unwrap();

    for (target, untouched) in [(a, b), (b, a)] {
        let mut h = g.clone();
        let action = GameAction::CastSpell {
            card_id,
            target: Some(Target::Permanent(target)),
            additional_targets: vec![],
            mode: Some(1),
            x_value: None,
        };
        h.perform_action(action.clone()).unwrap();
        for _ in 0..8 {
            if h.stack.is_empty() {
                break;
            }
            h.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(h.stack.is_empty());
        assert_eq!(h.computed_permanent(target).unwrap().power, -3);
        assert_eq!(h.computed_permanent(untouched).unwrap().power, 2);
        assert!(menu.moves.contains(&action), "{:?}", menu.moves);
    }
}

#[test]
fn counter_events_respect_modes_and_affordability() {
    for (factory, expected) in [
        (
            catalog::icy_reception as fn() -> crate::card::CardDefinition,
            true,
        ),
        (catalog::theorix_charm, true),
        (catalog::counterspell, true),
        (catalog::last_gasp, false),
    ] {
        let mut g = crate::game::two_player_game();
        g.add_card_to_hand(1, factory());
        assert!(!posterior::fra::labels(&g, 0).1[2]);
        g.players[1].mana_pool.add(Color::Blue, 2);
        g.players[1].mana_pool.add(Color::Black, 2);
        let events = posterior::fra::labels(&g, 0).1;
        assert!(events[1]);
        assert_eq!(events[2], expected, "{}", factory().name);
    }
}

#[test]
fn modal_counter_and_pump_use_different_targets() {
    let mut g = crate::game::two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        mode: None,
        target: None,
        additional_targets: vec![],
        x_value: None,
    })
    .unwrap();
    g.priority.player_with_priority = 1;
    let card_id = g.add_card_to_hand(1, catalog::icy_reception());
    g.players[1].mana_pool.add(Color::Blue, 2);
    let menu = decision_menu::concrete(&g, 1, &EvalWeights::default()).unwrap();
    for (mode, target) in [(0, spell), (1, creature)] {
        assert!(
            menu.moves.contains(&GameAction::CastSpell {
                card_id,
                mode: Some(mode),
                target: Some(Target::Permanent(target)),
                additional_targets: vec![],
                x_value: None
            }),
            "{:?}",
            menu.moves
        );
    }
}
