//! `CRAB_POD_PERSON=<n>`: the pod's first `n` seats are flagged as people
//! (`Player::manual_mana`) while their actions run, so every question only a
//! person is asked (`game/rehearsal.rs`) comes up and is answered by a bot. A
//! sweep tool; pair it with `CRAB_POD_FUZZ` for random answers.

use crate::game::types::GameEvent;
use crate::game::{GameAction, GameError, GameState};

pub(super) fn seats() -> usize {
    static SEATS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SEATS.get_or_init(|| std::env::var("CRAB_POD_PERSON").ok().and_then(|s| s.parse().ok()).unwrap_or(0))
}

/// `CRAB_POD_LISTED=1`: of one play in eight a bot makes, is it one the client would have offered a person
/// (`ClientView::offers`)? What isn't goes to stderr as `unlisted`, and a view that took over 100 ms as `slow view`.
fn check_listed(g: &GameState, action: &GameAction) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("CRAB_POD_LISTED").is_some()) || !g.battlefield.len().wrapping_add(g.stack.len()).is_multiple_of(3) {
        return;
    }
    use GameAction as A;
    let id = match action {
        A::ActivateAbility { card_id, .. } | A::ActivateLoyaltyAbility { card_id, .. } => Some(*card_id),
        A::Equip { equipment, .. } | A::Reconfigure { equipment, .. } => Some(*equipment),
        A::Crew { vehicle, .. } => Some(*vehicle),
        A::Saddle { mount, .. } => Some(*mount),
        A::TurnFaceUp { card_id } => Some(*card_id),
        A::UnlockRoomDoor { card_id, .. } => Some(*card_id),
        other => other.cast_card_id(),
    };
    let Some(id) = id else { return };
    let seat = g.priority.player_with_priority;
    // A mana ability is the client's own to offer.
    if let A::ActivateAbility { ability_index, .. } = action
        && g.find_card_anywhere(id)
            .and_then(|c| c.definition.activated_abilities.get(*ability_index))
            .is_none_or(|a| crate::game::actions::is_mana_ability_public(&a.effect))
    {
        return;
    }
    let mut g = g.clone();
    g.players[seat].wants_ui = true;
    let begun = std::time::Instant::now();
    let view = crate::server::view::project(&g, seat);
    if begun.elapsed().as_millis() > 100 {
        eprintln!("slow view: {} ms, {} permanents, {} in hand", begun.elapsed().as_millis(), g.battlefield.len(), g.players[seat].hand.len());
    }
    if !view.offers(id, matches!(action, A::CastSpell { .. } | A::ActivateAbility { .. })) {
        let name = g.find_card_anywhere(id).map_or("?", |c| c.definition.name);
        let kind = format!("{action:?}");
        let kind = kind.split([' ', '(', '{']).next().unwrap_or_default();
        eprintln!("unlisted: {kind} {name} in {:?}", g.find_card_zone(id));
    }
}

fn flag(g: &mut GameState, people: usize, on: bool) {
    for p in g.players.iter_mut().take(people) {
        p.manual_mana = on;
    }
}

/// Run `action` with the first `people` seats asked everything. A person taps
/// their own lands and a bot doesn't, so a refused one is retried as a bot's, from
/// the state before it (a refused answer spends its question). Between actions the
/// flag stays on only while a question is open: the bots probe their own plays
/// without it, and the answers to a person's question with it.
pub(super) fn perform(g: &mut GameState, action: GameAction, people: usize) -> Result<Vec<GameEvent>, GameError> {
    check_listed(g, &action);
    if people == 0 {
        return g.perform_action(action);
    }
    let before = g.clone();
    flag(g, people, true);
    let out = g.perform_action(action.clone()).or_else(|_| {
        *g = before;
        flag(g, people, false);
        g.perform_action(action)
    });
    let open = g.pending_decision.is_some();
    flag(g, people, open);
    out
}
