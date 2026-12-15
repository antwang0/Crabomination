//! The hundred-twenty-first Commander run: CR 602.5 — the activation locks
//! hold for every non-mana activation, not only `ActivateAbility`: loyalty
//! abilities, equip and cycling (Pithing Needle's rulings: any zone).

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;

/// Seat 0 casts Pithing Needle naming `name`.
fn needle(g: &mut GameState, name: &str) {
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::NamedCard(name.into())]));
    let n = g.add_card_to_hand(0, catalog::pithing_needle());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: n, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Needle");
    drain_stack(g);
}

fn main_phase(g: &mut GameState, seat: usize) {
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
}

fn loyalty(g: &mut GameState, pw: CardId) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: pw, ability_index: 0, target: None, x_value: None })
}

/// CR 602.5 / CR 606 — Pithing Needle naming a planeswalker stops its
/// loyalty abilities (they are activated abilities).
#[test]
fn cr_602_5_pithing_needle_stops_a_named_planeswalkers_loyalty_abilities() {
    for named in [false, true] {
        let mut g = two_player_game();
        let jace = g.add_card_to_battlefield(1, catalog::jace_beleren());
        if named {
            needle(&mut g, "Jace Beleren");
        }
        main_phase(&mut g, 1);
        assert_eq!(loyalty(&mut g, jace).is_err(), named, "named {named}");
    }
}

/// CR 602.5 — equip is an activated ability: Pithing Needle naming the
/// Equipment, and Karn, the Great Creator for an opponent's artifact, stop it.
#[test]
fn cr_602_5_equip_obeys_needle_and_karn() {
    for lock in 0..3 {
        let mut g = two_player_game();
        let sword = g.add_card_to_battlefield(1, catalog::bonesplitter());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        match lock {
            1 => needle(&mut g, "Bonesplitter"),
            2 => {
                g.add_card_to_battlefield(0, catalog::karn_the_great_creator());
            }
            _ => {}
        }
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::Equip { equipment: sword, target: bear });
        drain_stack(&mut g);
        assert_eq!(r.is_err(), lock != 0, "lock {lock}: {r:?}");
    }
}

/// CR 702.29a — cycling is an activated ability of the card in hand: Pithing
/// Needle naming it (its rulings: any zone) and Abeyance's "can't activate
/// abilities that aren't mana abilities" stop it.
#[test]
fn cr_702_29a_cycling_obeys_needle_and_abeyance() {
    for lock in 0..3 {
        let mut g = two_player_game();
        let wraith = g.add_card_to_hand(1, catalog::street_wraith());
        match lock {
            1 => needle(&mut g, "Street Wraith"),
            2 => g.players[1].cant_activate_nonmana_abilities_this_turn = true,
            _ => {}
        }
        main_phase(&mut g, 1);
        let r = g.perform_action(GameAction::Cycle { card_id: wraith, x_value: None });
        drain_stack(&mut g);
        assert_eq!(r.is_err(), lock != 0, "lock {lock}: {r:?}");
    }
}

/// CR 602.5 — Pithing Needle reaches abilities in any zone: naming Otawara,
/// Soaring City stops its channel ability, activated from hand.
#[test]
fn cr_602_5_pithing_needle_stops_a_named_channel_ability_in_hand() {
    for named in [false, true] {
        let mut g = two_player_game();
        let otawara = g.add_card_to_hand(1, catalog::otawara_soaring_city());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        if named {
            needle(&mut g, "Otawara, Soaring City");
        }
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
        g.players[1].mana_pool.add_colorless(3);
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: otawara,
            ability_index: 1,
            target: Some(crabomination::game::types::Target::Permanent(bear)),
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        });
        assert_eq!(r.is_err(), named, "named {named}: {r:?}");
    }
}

/// City of Solitude — "players can … activate abilities only during their own
/// turns": cycling is an activation (CR 702.29a), so it's barred off-turn too.
#[test]
fn city_of_solitude_bars_off_turn_cycling() {
    for city in [false, true] {
        let mut g = two_player_game();
        let wraith = g.add_card_to_hand(1, catalog::street_wraith());
        if city {
            g.add_card_to_battlefield(0, catalog::city_of_solitude());
        }
        main_phase(&mut g, 0);
        g.priority.player_with_priority = 1;
        let r = g.perform_action(GameAction::Cycle { card_id: wraith, x_value: None });
        drain_stack(&mut g);
        assert_eq!(r.is_err(), city, "city {city}: {r:?}");
    }
}

/// CR 602.2b — Suppression Field's "activated abilities cost {2} more" taxes
/// the keyword activations too: cycling ({R} → {2}{R}) and equip ({1} → {3}).
#[test]
fn cr_602_2b_suppression_field_taxes_cycling_and_equip() {
    for (field, extra) in [(false, 0), (true, 0), (true, 2)] {
        let mut g = two_player_game();
        if field {
            g.add_card_to_battlefield(0, catalog::suppression_field());
        }
        let cave = g.add_card_to_hand(1, catalog::forgotten_cave());
        g.add_card_to_library(1, catalog::island());
        let sword = g.add_card_to_battlefield(1, catalog::bonesplitter());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.players[1].mana_pool.add_colorless(extra);
        let ok = !field || extra == 2;
        let r = g.perform_action(GameAction::Cycle { card_id: cave, x_value: None });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), ok, "cycle field {field} extra {extra}: {r:?}");
        g.players[1].mana_pool.add_colorless(1 + extra);
        let r = g.perform_action(GameAction::Equip { equipment: sword, target: bear });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), ok, "equip field {field} extra {extra}: {r:?}");
    }
}
