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
            && (self.turn.granted_cast_mv_caps.is_empty() || self.granted_cast_under_cap(id, self.zone_mana_value(c)))
            && !self.cast_from_zone_blocked(p, &c.definition, crate::card::Zone::Exile))
        .then_some(m)
    }

    /// `card` is being cast by a permission, or an effect, for a cost with no {X} in it.
    pub(crate) fn exile_cast_without_x(&self, card: &CardInstance) -> bool {
        (self.casting_hop == Some((card.id, crate::game::HopFrom::Exile)) || self.lent_for_another_cost(card))
            && card.granted_alt_cast_cost_eot.as_ref().is_none_or(|c| !c.has_x())
    }

    /// The commander a cast may take out of the command zone on a hop (CR 903.8); an alternative cost there is
    /// `CastFromCommandZone`'s, and a mutate looks for itself.
    pub(crate) fn commander_hop_card(action: &GameAction) -> Option<CardId> {
        use super::lent_cast::{LentKind, lent_kind};
        if let GameAction::CastSpell { card_id, .. } = action {
            return Some(*card_id);
        }
        let (id, kind) = lent_kind(action)?;
        let own_door = matches!(action, GameAction::CastSpellAlternative { .. } | GameAction::CastSpellGrantedAlternative { .. } | GameAction::CastMutate { .. });
        (kind != LentKind::Alternative || !own_door).then_some(id)
    }

    /// The card a hand-pipeline cast names, wherever it is.
    pub(crate) fn hand_cast_card(action: &GameAction) -> Option<CardId> {
        match action {
            GameAction::CastSpell { card_id, .. }
            | GameAction::CastSpellBuyback { card_id, .. }
            | GameAction::CastSpellEntwine { card_id, .. } => Some(*card_id),
            a => super::lent_cast::lent_kind(a).map(|(id, _)| id),
        }
    }

    /// The exiled card a hand-pipeline cast names: a kicker paid from exile, or
    /// the replay of a cast that stopped to ask.
    pub(crate) fn exile_hop_card(&self, p: usize, action: &GameAction) -> Option<CardId> {
        use super::lent_cast::{LentKind, lent_kind};
        let id = Self::hand_cast_card(action)?;
        if self.exile.is_empty() || self.players[p].has_in_hand(id) {
            return None;
        }
        self.exile_hop_permission(p, id)?;
        // CR 118.9a — one alternative cost: none beside a permission that has one of its own.
        let c = self.exile.iter().find(|c| c.id == id)?;
        let own_cost = c.granted_alt_cast_cost_eot.as_ref() == Some(&c.definition.cost);
        let another = matches!(lent_kind(action), Some((_, LentKind::Alternative | LentKind::Shape)));
        (own_cost || !another).then_some(id)
    }

    /// What `p` pays for the foretold or plotted `c` now, if it can be cast (CR 702.143c, 702.170d).
    fn kept_cast_cost(&self, p: usize, c: &CardInstance) -> Option<crate::mana::ManaCost> {
        if c.owner != p || c.definition.is_land() || self.cast_from_zone_blocked(p, &c.definition, crate::card::Zone::Exile) {
            return None;
        }
        if self.is_foretold(c) {
            return if self.foretold_this_turn.contains(&c.id) { None } else { self.foretold_cast_cost(c) };
        }
        let ripe = self.plotted_cards.contains(&c.id) && !self.plotted_this_turn.contains(&c.id);
        (ripe && self.can_cast_sorcery_speed(p)).then(Default::default)
    }

    /// The foretold or plotted card `action` casts with an additional cost beside its own: kicked, a Spree's modes.
    pub(crate) fn kept_hop_card(&self, p: usize, action: &GameAction) -> Option<(CardId, crate::mana::ManaCost)> {
        use super::lent_cast::{LentKind, lent_kind};
        let Some((id, LentKind::Added)) = lent_kind(action) else { return None };
        let c = self.exile.iter().find(|c| c.id == id)?;
        Some((id, self.kept_cast_cost(p, c)?))
    }

    /// Cast foretold or plotted `id` for `cost`, through the hand pipeline.
    pub(crate) fn cast_kept(
        &mut self,
        p: usize,
        (id, cost): (CardId, crate::mana::ManaCost),
        cast: impl FnOnce(&mut Self) -> Result<Vec<GameEvent>, GameError>,
    ) -> Result<Vec<GameEvent>, GameError> {
        let at = self.exile.iter().position(|c| c.id == id).ok_or(GameError::CardNotInHand(id))?;
        let original = self.exile[at].clone();
        let foretold = self.is_foretold(&original);
        let mut card = self.exile_remove_at(at);
        card.face_down = false;
        card.granted_alt_cast_cost_eot = Some(cost);
        self.players[p].hand.push(card.clone());
        let r = self.on_a_hop(&card, crate::game::HopFrom::Exile, true, cast);
        if Self::take_card(&mut self.players[p].hand, id).is_some() {
            let at = at.min(self.exile.len());
            self.exile.insert(at, original);
            return r;
        }
        if r.is_ok() {
            if foretold {
                self.foretold_casts_this_turn.insert(id);
                self.granted_foretell_costs.retain(|(c, _)| *c != id);
            } else {
                self.plotted_cards.remove(&id);
            }
        }
        r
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
        let r = self.on_a_hop(&original, crate::game::HopFrom::Exile, true, cast);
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
