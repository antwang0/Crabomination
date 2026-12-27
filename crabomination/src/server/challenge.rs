//! The Theros challenge decks under bots (`game/challenge.rs`): the seat that plays itself, and how its opponents attack it.

use crate::card::CardId;
use crate::game::challenge::ChallengeKind;
use crate::game::types::{Attack, AttackTarget, GameAction, TurnStep};
use crate::game::GameState;

/// What `seat` does by the challenge's own rules; `None` leaves it to the ordinary bot. `declared`: this step's attack is.
pub(super) fn next_action(state: &GameState, seat: usize, declared: &mut bool) -> Option<GameAction> {
    let ch = state.challenge?;
    let attacks_now = state.step == TurnStep::DeclareAttackers && state.stack.is_empty() && state.attack_declarer() == seat && !*declared;
    if ch.seat == seat {
        // "You make any choices for the Hydra": it blocks nothing, and attacks only as it must.
        if attacks_now && state.active_player_idx == seat {
            *declared = true;
            return Some(GameAction::DeclareAttackers(super::bot::forced_attacks(state)));
        }
        return Some(GameAction::PassPriority);
    }
    if attacks_now && state.active_player_idx == seat {
        let attacks = pick_attacks(state, seat, ch.seat, ch.kind);
        if state.would_accept(GameAction::DeclareAttackers(attacks.clone())) {
            *declared = true;
            return Some(GameAction::DeclareAttackers(attacks));
        }
    }
    None
}

/// Everything that needn't stay home. Nothing over there blocks, so only the attack that comes back matters.
fn pick_attacks(state: &GameState, seat: usize, foe: usize, kind: ChallengeKind) -> Vec<Attack> {
    let statics = crate::game::combat::attack_static_scan(state);
    let caps = state.attack_power_caps(statics);
    let power = |id: CardId| state.computed_permanent(id).map_or(0, |cp| cp.power.max(0));
    let mut mine: Vec<CardId> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && state.attacker_is_able(seat, c, None, &caps, statics) && power(c.id) > 0)
        .map(|c| c.id)
        .collect();
    mine.sort_by_key(|&id| (std::cmp::Reverse(power(id)), id));
    let incoming: Vec<i32> = match kind {
        ChallengeKind::Hydra => vec![],
        // Two cards a turn more than what is there.
        ChallengeKind::Horde | ChallengeKind::God => {
            let mut there: Vec<i32> =
                state.battlefield.iter().filter(|c| c.controller == foe && c.definition.is_creature()).map(|c| power(c.id)).collect();
            there.sort_unstable_by_key(|p| std::cmp::Reverse(*p));
            there
        }
    };
    let mut hurt: i32 = incoming.iter().sum();
    for blow in &incoming {
        // The smallest stays home while a turn of theirs would take half of what life is left.
        if hurt * 2 < state.effective_life(seat) || mine.is_empty() {
            break;
        }
        mine.pop();
        hurt -= blow;
    }
    if kind == ChallengeKind::Horde {
        return mine.into_iter().map(|attacker| Attack { attacker, target: AttackTarget::Player(foe) }).collect();
    }
    // The weakest first: one that falls is worth more than two that are hurt.
    let mut prey: Vec<(i32, CardId)> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == foe && state.attacked_directly(c) && !state.held_by_the_revel(c.id))
        .map(|c| (state.computed_permanent(c.id).map_or(0, |cp| cp.toughness) - c.damage as i32, c.id))
        .collect();
    prey.sort_unstable();
    let mut out = Vec::new();
    let mut at = 0;
    for attacker in mine {
        let Some((left, id)) = prey.get_mut(at) else { break };
        out.push(Attack { attacker, target: AttackTarget::Battle(*id) });
        *left -= power(attacker);
        if *left <= 0 && at + 1 < prey.len() {
            at += 1;
        }
    }
    out
}
