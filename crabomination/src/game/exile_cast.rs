//! CR 601.2 / 118.8 — "you may cast that card" from exile is a cast like any
//! other: {X} is announced and paid, additional costs are paid (a cast
//! "without paying its mana cost" owes them too, CR 118.9d), colors spent are
//! counted, a kicker may be paid. The card hops through the hand for the
//! ordinary pipeline (`HopFrom::Exile`), as a commander does from the command
//! zone; the permission says only what stands in for its mana cost.

use super::{GameError, GameEvent, GameState};
use crate::card::{CardId, CardInstance, MayPlayDuration, MayPlayPermission};
use crate::game::types::GameAction;

impl GameState {
    /// `p`'s usable permission to cast exiled `id`, unless it changes more than
    /// the mana cost: a life toll, a miracle's or Azula's timing, a surcharge,
    /// snow or colorless mana (Draugr Necromancer, Abstruse Appropriation) or Warped Space's {0} have their own path.
    pub(crate) fn exile_hop_permission(&self, p: usize, id: CardId) -> Option<MayPlayPermission> {
        let c = self.exile.iter().find(|c| c.id == id)?;
        let m = c.may_play_until.filter(|m| m.player == p && !m.pay_life && !m.miracle)?;
        let plain = !matches!(
            m.duration,
            MayPlayDuration::HolderTurnsWhileSource { flash: true, .. }
                | MayPlayDuration::WhileExiledIfHolderControlsCounterCaster { .. }
                | MayPlayDuration::WhileExiledColorlessAsAny
        );
        (plain
            && c.granted_cast_surcharge_eot.is_none()
            && !c.definition.is_land()
            && self.may_play_usable(&m)
            && (self.turn.granted_cast_mv_caps.is_empty() || self.granted_cast_under_cap(id, c.definition.cost.cmc()))
            && !self.cast_from_zone_blocked(p, &c.definition, crate::card::Zone::Exile))
        .then_some(m)
    }

    /// `card` is being cast from exile for a cost with no {X} in it.
    pub(crate) fn exile_cast_without_x(&self, card: &CardInstance) -> bool {
        self.casting_hop == Some((card.id, crate::game::HopFrom::Exile))
            && card.granted_alt_cast_cost_eot.as_ref().is_none_or(|c| !c.has_x())
    }

    /// The card a hand-pipeline cast names, wherever it is.
    pub(crate) fn hand_cast_card(action: &GameAction) -> Option<CardId> {
        match action {
            GameAction::CastSpell { card_id, .. }
            | GameAction::CastSpellBuyback { card_id, .. }
            | GameAction::CastSpellEntwine { card_id, .. } => Some(*card_id),
            a => a.command_zone_hop_card(),
        }
    }

    /// The exiled card a hand-pipeline cast names: a kicker paid from exile, or
    /// the replay of a cast that stopped to ask.
    pub(crate) fn exile_hop_card(&self, p: usize, action: &GameAction) -> Option<CardId> {
        let id = Self::hand_cast_card(action)?;
        (!self.exile.is_empty()
            && !self.players[p].has_in_hand(id) && self.exile_hop_permission(p, id).is_some())
            .then_some(id)
    }

    /// Cast exiled `id` by its permission, through the hand pipeline. A cast
    /// that fails, or stops to ask, leaves the card in exile as it was.
    pub(crate) fn cast_hopped_from_exile(
        &mut self,
        p: usize,
        id: CardId,
        cast: impl FnOnce(&mut Self) -> Result<Vec<GameEvent>, GameError>,
    ) -> Result<Vec<GameEvent>, GameError> {
        let Some(m) = self.exile_hop_permission(p, id) else { return Err(GameError::CardNotInHand(id)) };
        let at = self.exile.iter().position(|c| c.id == id).ok_or(GameError::CardNotInHand(id))?;
        let original = self.exile[at].clone();
        let mut card = self.exile_remove_at(at);
        card.cast_via_flashback |= m.exile_after;
        card.bottom_on_leave_stack = m.bottom_after;
        self.players[p].hand.push(card);
        self.casting_hop = Some((id, crate::game::HopFrom::Exile));
        let r = cast(self);
        self.casting_hop = None;
        if Self::take_card(&mut self.players[p].hand, id).is_some() {
            let at = at.min(self.exile.len());
            self.exile.insert(at, original);
            self.offboard_keyword_grants = true;
            return r;
        }
        if r.is_ok() {
            self.spend_cast_permission(p, &original, &m);
        }
        r
    }

    /// A spell was cast through `m`: what the permission was limited to is used.
    fn spend_cast_permission(&mut self, p: usize, card: &CardInstance, m: &MayPlayPermission) {
        if m.enters_tapped {
            self.graveyard_cast_enters_tapped.insert(card.id);
        }
        if let Some(group) = m.one_cast_group {
            self.spend_one_cast_group(group);
        }
        // Hedonist's Trove — one spell a turn through its grants.
        if let MayPlayDuration::WhileSourceOnBattlefield { source, one_spell_a_turn: true, .. } = m.duration {
            self.park_source_bound_spell_grants(source);
        }
        // Aminatou's Augury — the cast spends one of the group's card types.
        if !self.players[p].free_type_cast_budgets.is_empty() {
            self.spend_free_type_cast(p, card);
        }
        if m.locks_further_casts {
            self.players[p].cant_cast_matching_this_turn.push(crate::card::SelectionRequirement::Any);
        }
        // Above the spell it was cast for (CR 603.3).
        self.fire_played_this_way(card.id);
    }
}
