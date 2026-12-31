//! Pods: tap abilities whose gain is spread over the table or put off a turn, which no score sees (`bot_ladder --probe`):
//! - "each player draws a card" (Temple Bell, Kwain) in the end step before the seat's turn, for whoever holds the fewest;
//! - a fresh seven for the table (Memory Jar, Magus of the Wheel) off a hand nearly gone, with the mana to spend it;
//! - an artifact traded for one in the same graveyard (Goblin Welder): its own for a better, an opponent's for a worse;
//! - Scroll Rack, for lands and cards out of reach;
//! - The Chain Veil, once every planeswalker has had its turn.
//!
//! Commander games only, so two-player play is unchanged.

use crate::card::{CardId, CardInstance};
use crate::effect::{ActivatedAbility, Effect, PlayerRef, Selector, Value};
use crate::game::GameState;
use crate::game::types::{GameAction, Target, TurnStep};

use super::bot::{EvalWeights, mana_upper_bound};

/// Cards to keep in the library.
const LIBRARY_FLOOR: usize = 20;
/// Mana a fresh hand is worth having with.
const MANA_FOR_SEVEN: u32 = 4;
/// The mana value a weld must win or cost.
const WELD_SWING: i32 = 2;

fn each_player(who: &Selector) -> bool {
    matches!(who, Selector::Player(PlayerRef::EachPlayer))
}

/// "Each player draws N cards", the caster among them, and nothing else.
fn group_draw(e: &Effect) -> bool {
    match e {
        Effect::Draw { who, amount } => each_player(who) && !matches!(amount, Value::Const(n) if *n > 2),
        Effect::EachPlayerMayDrawThenTakersGainLife { .. } => true,
        _ => false,
    }
}

/// A new hand of seven for everyone.
fn fresh_seven(e: &Effect) -> bool {
    match e {
        Effect::EachPlayerExilesHandDrawsSeven => true,
        Effect::Seq(steps) => matches!(
            steps.as_slice(),
            [Effect::Discard { who: d, .. }, Effect::Draw { who: w, amount: Value::Const(7) }] if each_player(d) && each_player(w)
        ),
        _ => false,
    }
}

/// Cards in `seat`'s hand it won't use soon: spare lands, and what costs far more than it has.
pub(crate) fn dead_in_hand(state: &GameState, seat: usize) -> Vec<CardId> {
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count();
    let mut spare_lands = 0;
    state.players[seat]
        .hand
        .iter()
        .filter(|c| {
            if c.definition.is_land() {
                spare_lands += 1;
                return lands >= 8 || lands >= 5 && spare_lands > 1;
            }
            c.definition.cost.cmc() as usize > lands + 3
        })
        .map(|c| c.id)
        .collect()
}

fn only_a_tap(ab: &ActivatedAbility) -> bool {
    ab.tap_cost
        && !ab.sac_cost
        && ab.sac_other_filter.is_none()
        && ab.discard_cost.is_none()
        && ab.life_cost == 0
        && ab.remove_counter_cost.is_none()
}

/// What the table loses with `c`: tokens are gone for good and count for least.
fn worth(c: &CardInstance) -> i32 {
    if c.is_token { 0 } else { c.definition.cost.cmc() as i32 }
}

fn pick_weld(state: &GameState, seat: usize, welder: CardId, index: usize) -> Option<GameAction> {
    let weld = |a: CardId, b: CardId| GameAction::ActivateAbility {
        card_id: welder,
        ability_index: index,
        target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(b)],
        x_value: None,
        mode: None,
    };
    let mut trades: Vec<(i32, CardId, CardId)> = Vec::new();
    for on in state.battlefield.iter().filter(|c| c.id != welder && c.definition.is_artifact()) {
        let owner = on.controller;
        let mine = state.same_team(owner, seat);
        if mine && owner != seat {
            continue;
        }
        for back in state.players[owner].graveyard.iter().filter(|c| c.definition.is_artifact()) {
            let change = worth(back) - worth(on);
            let gain = if mine { change } else { -change };
            if gain >= WELD_SWING {
                trades.push((gain, on.id, back.id));
            }
        }
    }
    trades.sort_by_key(|&(gain, a, b)| (std::cmp::Reverse(gain), a, b));
    trades.into_iter().take(4).map(|(_, a, b)| weld(a, b)).find(|a| state.would_accept(a.clone()))
}

/// Main phases and the end step before `seat`'s turn, with nothing better to do.
pub(super) fn pick_table_rock(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    let me = &state.players[seat];
    if me.commanders.is_empty() || !state.stack.is_empty() {
        return None;
    }
    let main = matches!(state.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) && state.on_active_team(seat);
    let before_mine = state.step == TurnStep::End && !state.on_active_team(seat) && state.takes_the_next_turn(seat);
    if !main && !before_mine {
        return None;
    }
    let mut mana: Option<u32> = None;
    let deep = me.library.len() >= LIBRARY_FLOOR;
    let foes = || (0..state.players.len()).filter(|&q| state.players[q].is_alive() && !state.same_team(q, seat));
    for c in state.battlefield.iter().filter(|c| c.controller == seat && !c.tapped && !c.face_down) {
        for (i, ab) in c.definition.activated_abilities.iter().enumerate() {
            let plain = || GameAction::ActivateAbility {
                card_id: c.id,
                ability_index: i,
                target: None,
                additional_targets: vec![],
                x_value: None,
                mode: None,
            };
            let mut spare = || *mana.get_or_insert_with(|| mana_upper_bound(state, seat));
            let action = match &ab.effect {
                e if group_draw(e) && only_a_tap(ab) => {
                    let fewest = foes().map(|q| state.players[q].hand.len()).min().unwrap_or(0);
                    (before_mine && deep && me.hand.len() <= fewest.max(2)).then(plain)
                }
                e if fresh_seven(e) => {
                    let cost = ab.mana_cost.cmc();
                    (main && deep && me.hand.len() <= 2 && spare() >= cost + MANA_FOR_SEVEN).then(plain)
                }
                Effect::WeldArtifacts { .. } => pick_weld(state, seat, c.id, i),
                Effect::ScrollRack => {
                    (deep && spare() >= 1 && dead_in_hand(state, seat).len() >= 2).then(plain)
                }
                Effect::GrantExtraLoyaltyActivations if main => {
                    let spent = |w: &&CardInstance| {
                        w.controller == seat
                            && w.definition.is_planeswalker()
                            && u32::from(w.loyalty_uses_this_turn) >= state.loyalty_uses_allowed(w)
                    };
                    (spare() >= ab.mana_cost.cmc() && state.battlefield.iter().any(|w| spent(&w))).then(plain)
                }
                _ => None,
            };
            if let Some(a) = action
                && state.would_accept(a.clone())
            {
                return Some(a);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDefinition;
    use crate::catalog;
    use crate::server::bot::{Bot, HeuristicBot};

    fn pod(step: TurnStep) -> GameState {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::kozilek_the_great_distortion()]);
        g.active_player_idx = if step == TurnStep::End { 2 } else { 0 };
        g.step = step;
        g.priority.player_with_priority = 0;
        for seat in 0..3 {
            for _ in 0..30 {
                g.add_card_to_library(seat, catalog::island());
            }
        }
        g
    }

    fn put(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
        let id = g.add_card_to_battlefield(seat, def);
        g.clear_sickness(id);
        if let Some(c) = g.battlefield_find_mut(id) {
            c.tapped = false;
        }
        id
    }

    fn uses(g: &GameState) -> Option<GameAction> {
        HeuristicBot::new().next_action(g, 0).filter(|a| matches!(a, GameAction::ActivateAbility { .. }))
    }

    #[test]
    fn a_bell_rings_before_the_seats_own_turn() {
        for bell in [catalog::temple_bell as fn() -> CardDefinition, catalog::kwain_itinerant_meddler] {
            let mut g = pod(TurnStep::End);
            put(&mut g, 0, bell());
            assert!(uses(&g).is_some(), "{}", bell().name);
            for _ in 0..5 {
                g.add_card_to_hand(0, catalog::island());
            }
            assert!(uses(&g).is_none(), "{} with the fullest hand", bell().name);
        }
    }

    #[test]
    fn a_jar_is_broken_with_mana_up() {
        let mut g = pod(TurnStep::PreCombatMain);
        put(&mut g, 0, catalog::memory_jar());
        assert!(uses(&g).is_none(), "nothing to spend seven cards with");
        for _ in 0..5 {
            put(&mut g, 0, catalog::island());
        }
        assert!(uses(&g).is_some());
    }

    #[test]
    fn a_welder_trades_up_and_down() {
        let mut g = pod(TurnStep::PostCombatMain);
        put(&mut g, 0, catalog::goblin_welder());
        let ring = put(&mut g, 0, catalog::sol_ring());
        assert!(uses(&g).is_none());
        let big = g.add_card_to_graveyard(0, catalog::wurmcoil_engine());
        let took = |g: &GameState| match uses(g) {
            Some(GameAction::ActivateAbility { target, additional_targets, .. }) => (target, additional_targets),
            other => panic!("{other:?}"),
        };
        assert_eq!(took(&g), (Some(Target::Permanent(ring)), vec![Target::Permanent(big)]));
        // An opponent's Colossus for the Ring in their graveyard is worth more.
        let colossus = put(&mut g, 1, catalog::darksteel_colossus());
        let theirs = g.add_card_to_graveyard(1, catalog::sol_ring());
        assert_eq!(took(&g), (Some(Target::Permanent(colossus)), vec![Target::Permanent(theirs)]));
    }

    #[test]
    fn a_rack_takes_the_spare_lands() {
        let mut g = pod(TurnStep::PostCombatMain);
        put(&mut g, 0, catalog::scroll_rack());
        for _ in 0..8 {
            put(&mut g, 0, catalog::island());
        }
        for _ in 0..3 {
            g.add_card_to_hand(0, catalog::island());
        }
        g.players[0].lands_played_this_turn = 1;
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        let top = g.add_card_to_library(0, catalog::grizzly_bears());
        let at = g.players[0].library.iter().position(|c| c.id == top).unwrap();
        let card = g.players[0].library.remove(at);
        g.players[0].library.insert(0, card);
        let a = uses(&g).expect("the rack");
        g.perform_action(a).unwrap();
        crate::game::drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), 4);
        assert!([bolt, top].iter().all(|id| g.players[0].hand.iter().any(|c| c.id == *id)), "the spell stays, the top comes");
    }

    #[test]
    fn the_veil_wakes_a_spent_walker() {
        let mut g = pod(TurnStep::PostCombatMain);
        put(&mut g, 0, catalog::the_chain_veil());
        for _ in 0..4 {
            put(&mut g, 0, catalog::island());
        }
        assert!(uses(&g).is_none(), "nobody to wake");
        let walker = put(&mut g, 0, catalog::jace_beleren());
        g.battlefield_find_mut(walker).unwrap().loyalty_uses_this_turn = 1;
        assert!(uses(&g).is_some());
    }
}
