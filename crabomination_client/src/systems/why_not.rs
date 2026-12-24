//! "Why can't I play this?", over the text of the hand card under the pointer.
//!
//! The engine gives its reason for each card it refuses while we have
//! priority (`ClientView::why_not`). The rest of the time there is one thing
//! to wait for, which the view tells: our turn, or somebody's move.

use crabomination::card::{CardId, CardType, Keyword};
use crabomination::net::{ClientView, HandCardView, KnownCard};

use crate::systems::game_ui::table_awareness::short_name;
use crate::systems::inspector::{NowLine, Tone};

/// The line for `id`, if it is in the viewer's hand and can't be played now in
/// any way.
pub fn line(cv: &ClientView, id: CardId) -> Option<NowLine> {
    Some(NowLine { text: format!("{}.", why_not(cv, id)?), tone: Tone::Blocked })
}

fn why_not(cv: &ClientView, id: CardId) -> Option<String> {
    if cv.read_only || cv.game_over.is_some() {
        return None;
    }
    let me = cv.players.iter().find(|p| p.seat == cv.your_seat)?;
    let card = me.hand.iter().find_map(|c| match c {
        HandCardView::Known(k) if k.id == id => Some(k),
        _ => None,
    })?;
    if cv.castable_hand.contains(&id) || crate::systems::ui::playable_otherwise(cv).any(|c| c == id) {
        return None;
    }
    if let Some(waiting) = crate::systems::thinking::waiting_on(cv) {
        return Some(if !any_time(card) && !cv.has_turn(cv.your_seat) {
            "You can play it on your own turn".into()
        } else {
            let name = cv.players.iter().find(|p| p.seat == waiting).map(|p| short_name(&p.name));
            format!("Waiting for {}", name.unwrap_or_else(|| "the others".into()))
        });
    }
    let (_, why) = cv.why_not.iter().find(|(c, _)| *c == id)?;
    Some(crate::net_plugin::name_cards(why, cv).trim_end_matches('.').to_string())
}

fn any_time(card: &KnownCard) -> bool {
    card.card_types.contains(&CardType::Instant)
        || crate::systems::inspector::printed_face(&card.name).is_some_and(|def| def.keywords.contains(&Keyword::Flash))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;
    use crabomination::game::TurnStep;

    /// The engine's word while it is our move, and what we are waiting for
    /// while it is not; nothing on a card that can be played, or that is not
    /// in our hand.
    #[test]
    fn a_hand_card_says_what_it_waits_for() {
        let mut state = crabomination::demo::build_demo_state_seeded(7);
        state.step = TurnStep::PreCombatMain;
        for player in &mut state.players {
            player.hand.clear();
            player.wants_ui = true;
        }
        state.battlefield.clear();
        let forest = state.add_card_to_hand(0, catalog::forest());
        let bears = state.add_card_to_hand(0, catalog::grizzly_bears());
        let growth = state.add_card_to_hand(0, catalog::giant_growth());
        let theirs = state.add_card_to_hand(1, catalog::forest());
        let text = |state: &crabomination::game::GameState, id| {
            line(&crabomination::server::view::project(state, 0), id).map(|l| l.text)
        };
        assert_eq!(text(&state, forest), None);
        assert_eq!(text(&state, bears).as_deref(), Some("Not enough mana: it costs {1}{G}."));
        assert_eq!(text(&state, theirs), None);

        state.active_player_idx = 1;
        state.priority.player_with_priority = 1;
        let ben = short_name(&state.players[1].name);
        assert_eq!(text(&state, bears).as_deref(), Some("You can play it on your own turn."));
        assert_eq!(text(&state, growth), Some(format!("Waiting for {ben}.")));
    }
}
