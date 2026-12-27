//! What a bot's attack on a challenge deck goes for (`game/challenge.rs`): the Hydra's Heads and Xenagos's Revelers are
//! attacked one by one, and nobody blocks for them.

use crate::card::CardId;
use crate::game::GameState;
use crate::game::types::{Attack, AttackTarget};

/// Attacks on the deck's player, sent at its creatures instead: as many as die to the damage, the frailest first. Xenagos
/// Ascended waits until every Reveler is spoken for (he can't leave before them).
pub(crate) fn aim_at_challenge(state: &GameState, seat: usize, mut attacks: Vec<Attack>) -> Vec<Attack> {
    let Some(boss) = state.challenge_seat() else { return attacks };
    let mut left: Vec<(bool, i32, CardId)> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == boss && state.attackable_creature(c) && state.walker_open_to(seat, c, None))
        .filter_map(|c| {
            let toughness = state.computed_permanent(c.id)?.toughness.saturating_sub(c.damage as i32);
            Some((state.cant_leave(c.id), toughness, c.id))
        })
        .collect();
    if left.is_empty() {
        return attacks;
    }
    left.sort_by_key(|&(rooted, toughness, id)| (rooted, toughness, id.0));
    let power = |id: CardId| state.computed_permanent(id).map_or(0, |cp| cp.power.max(0));
    let mut idle: Vec<usize> = (0..attacks.len()).filter(|&i| attacks[i].target == AttackTarget::Player(boss)).collect();
    idle.sort_by_key(|&i| (std::cmp::Reverse(power(attacks[i].attacker)), attacks[i].attacker.0));
    let mut last = left[0].2;
    for (_, toughness, id) in left {
        let total = idle.iter().fold(0i32, |n, &i| n.saturating_add(power(attacks[i].attacker)));
        if total < toughness {
            break;
        }
        last = id;
        let mut due = toughness;
        while due > 0 && !idle.is_empty() {
            // The smallest that finishes it, or the biggest there is.
            let at = idle.iter().rposition(|&i| power(attacks[i].attacker) >= due).unwrap_or(0);
            let i = idle.remove(at);
            due = due.saturating_sub(power(attacks[i].attacker));
            attacks[i].target = AttackTarget::Planeswalker(id);
        }
    }
    for i in idle {
        attacks[i].target = AttackTarget::Planeswalker(last);
    }
    attacks
}

/// "Deal that much damage to a Head of your choice": the one nearest to falling. Of those that can't fall this turn, one that
/// carries nothing: Binding Agony on an indestructible Head sends the damage back round for ever.
pub(super) fn head_to_hurt(state: &GameState, source: &CardId, candidates: &[(CardId, String)]) -> Option<CardId> {
    let boss = state.challenge_seat()?;
    if !state.players[boss].command.iter().any(|c| c.id == *source) {
        return None;
    }
    let worn = |id: CardId| state.battlefield.iter().filter(|a| a.attached_to == Some(id)).count();
    let key = |id: CardId| {
        let cp = state.computed_permanent(id)?;
        let stands = cp.keywords().contains(&crate::card::Keyword::Indestructible);
        let left = cp.toughness.saturating_sub(state.battlefield_find(id)?.damage as i32);
        Some((stands, if stands { worn(id) } else { 0 }, left, id.0))
    };
    candidates.iter().map(|c| c.0).filter(|&id| state.battlefield_find(id).is_some_and(|c| c.controller == boss)).min_by_key(|&id| key(id))
}
