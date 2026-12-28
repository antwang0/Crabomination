//! "Until end of turn, you may cast [filter] spells from your / any graveyard"
//! as a rules permission for the turn (Gaea's Will, The Great Work III): each
//! grant in `TurnRegistries::graveyard_cast_eot` is stamped as a pay-own-cost
//! `may_play_until` onto every covered card, at resolution and again at each
//! SBA check, so a card put there later in the turn is castable too.

use super::GameState;
use crate::card::{CardId, SelectionRequirement};

/// One grant for the turn: `seat` may cast `filter` spells from `whose`
/// graveyard (`None`: any). With a `group` it is one spell, for mana of any
/// color (Whispersteel Dagger).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GraveyardCastGrant {
    pub seat: usize,
    pub whose: Option<usize>,
    pub filter: SelectionRequirement,
    pub exile_after: bool,
    pub group: Option<CardId>,
}

impl GameState {
    /// Stamp every live grant onto the covered graveyard cards that carry no
    /// permission yet. A card's one `may_play_until` slot keeps an earlier
    /// grant (another seat's, or a narrower one).
    pub(crate) fn stamp_graveyard_cast_grants(&mut self) {
        use crate::card::{MayPlayDuration, MayPlayPermission};
        let turn = self.turn_number;
        let grants = self.turn.graveyard_cast_eot.clone();
        for GraveyardCastGrant { seat, whose, filter, exile_after, group } in grants {
            if group.is_some_and(|g| self.turn.one_cast_groups_spent_this_turn.contains(&g)) {
                continue;
            }
            for owner in 0..self.players.len() {
                if whose.is_some_and(|w| w != owner) {
                    continue;
                }
                let ids: Vec<crate::card::CardId> = self.players[owner]
                    .graveyard
                    .iter()
                    .filter(|c| c.may_play_until.is_none() && self.evaluate_requirement_on_card(&filter, c, seat))
                    .map(|c| c.id)
                    .collect();
                for id in ids {
                    let Some(card) = self.players[owner].graveyard.iter_mut().find(|c| c.id == id) else { continue };
                    card.may_play_until = Some(MayPlayPermission {
                        cast_only: false,
                        locks_further_casts: false,
                        one_cast_group: group,
                        player: seat,
                        granted_turn: turn,
                        duration: MayPlayDuration::EndOfThisTurn,
                        exile_after,
                        miracle: false,
                        pay_life: false,
                        bottom_after: false,
                        undaunted: false,
                        affinity_for_artifacts: false,
                        enters_tapped: false,
                    });
                    card.granted_alt_cast_cost_eot = Some(match group {
                        Some(_) => card.definition.cost.payable_with_any_type(),
                        None => card.definition.cost.clone(),
                    });
                }
            }
        }
    }
}
