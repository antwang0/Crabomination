//! CR 101.2 / 601.2 — the "can't cast" locks a spell meets whatever zone it is
//! cast from. The hand path asks them around its timing gate; the zone paths
//! (a commander from the command zone) share these, so a lock can't be walked
//! around by casting from somewhere other than a hand.

use super::GameState;
use super::actions::cast_static;
use crate::card::{CardId, CardInstance, Predicate, Value};
use crate::effect::PlayerRef;
use crate::game::GameError;

impl GameState {
    /// CR 101.2 — Memory Vessel's "can't play cards from their hand": a land
    /// play or a cast of a card in the acting player's hand while their
    /// `hand_locked_until_turn_of` is armed.
    pub(crate) fn hand_play_lock_rejection(&self, action: &crate::game::GameAction) -> Option<GameError> {
        use crate::game::GameAction;
        let p = self.priority.player_with_priority;
        let pl = self.players.get(p)?;
        if pl.hand_locked_until_turn_of.is_none() && pl.hand_cards_locked.is_empty() {
            return None;
        }
        let card = match action {
            GameAction::PlayLand(id) | GameAction::PlayLandBack(id) => Some(*id),
            _ if action.is_cast() => action.cast_card_id(),
            _ => None,
        }?;
        self.hand_card_locked(p, card).then_some(GameError::SpellNameLocked)
    }

    /// Is `card` in `p`'s hand under a "can't play" lock (Memory Vessel's on the
    /// whole hand, Firestorm Phoenix's on itself)?
    fn hand_card_locked(&self, p: usize, card: CardId) -> bool {
        let pl = &self.players[p];
        (pl.hand_locked_until_turn_of.is_some() || pl.hand_cards_locked.contains(&card))
            && pl.hand.iter().any(|c| c.id == card)
    }

    /// The spell-name locks (Meddling Mage, Ashiok's Erasure, Circu, Academic
    /// Probation): `true` when `p` can't cast a spell named `name`.
    pub(crate) fn spell_name_locked(&self, p: usize, name: &str) -> bool {
        // Meddling Mage — spells with the chosen name can't be cast.
        if self.battlefield.iter().any(|c| {
            c.named_card
                .as_deref()
                .is_some_and(|n| crate::card::name_has(name, n))
                && self.live_statics(c).iter().any(|sa| {
                    matches!(sa.effect, crate::effect::StaticEffect::NamedSpellCantBeCast)
                })
        }) {
            return true;
        }
        // Ashiok's Erasure — an opponent of the caster controls a permanent
        // whose `OpponentsCantCastNamed` static locks this spell's name (the
        // card exiled by the Erasure). The lock lives as long as that
        // permanent stays on the battlefield.
        if self.battlefield.iter().any(|c| {
            c.named_card
                .as_deref()
                .is_some_and(|n| crate::card::name_has(name, n))
                && self.live_statics(c).iter().any(|sa| {
                    matches!(
                        sa.effect,
                        crate::effect::StaticEffect::OpponentsCantCastNamed
                    )
                })
                && !self.same_team(c.controller, p)
        }) {
            return true;
        }
        // Circu, Dimir Lobotomist — an opponent of the caster controls a
        // permanent, and a card exiled with it shares this spell's name;
        // Exclusion Ritual binds every player, its controller included.
        if self.battlefield.iter().any(|c| {
            self.live_statics(c).iter().any(|sa| match sa.effect {
                crate::effect::StaticEffect::OpponentsCantCastNamesExiledWithSource => !self.same_team(c.controller, p),
                crate::effect::StaticEffect::PlayersCantCastNamesExiledWithSource => true,
                _ => false,
            })
                && self
                    .exile
                    .iter()
                    .any(|e| {
                        // "The exiled card" of an "until this leaves" exile carries the link instead (Ixalan's Binding).
                        (e.exiled_with == Some(c.id) || e.exiled_by.as_ref().is_some_and(|l| l.source == c.id))
                            && e.definition.has_name(name)
                    })
        }) {
            return true;
        }
        // Academic Probation mode 0 — an opponent of the caster named this
        // spell ("Opponents can't cast spells with the chosen name until your
        // next turn"); the lock lives on the naming player until their turn.
        if self.players.iter().enumerate().any(|(i, pl)| {
            !self.same_team(i, p)
                && pl
                    .opponents_cant_cast_named
                    .iter()
                    .any(|n| crate::card::name_has(name, n))
        }) || self
            .players
            .iter()
            .any(|pl| pl.seats_cant_cast_named.iter().any(|(seat, n)| *seat == p && crate::card::name_has(name, n)))
        {
            return true;
        }
        false
    }

    /// The player and board locks on `card` itself (Ranger-Captain of Eos,
    /// Cease-Fire, Living Breakthrough, City in a Bottle, Llawan, Codie, Gaddock
    /// Teeg, Nikya, Hymn of the Wilds, Hand to Hand, Grid Monitor). `Some(e)`
    /// rejects. `cost_statics` is `cast_cost_scan`'s mask (`u32::MAX` asks
    /// every gated block).
    pub(crate) fn cast_lock_for(
        &self,
        p: usize,
        card: &CardInstance,
        cost_statics: u32,
    ) -> Option<GameError> {
        // CR 702.103b — a bestowed spell is an Aura spell to what bars creature spells, or any others.
        if card.bestowed && let Some(face) = card.face_view(true) {
            return self.cast_lock_for(p, &face, cost_statics);
        }
        // Ranger-Captain of Eos lock — this player can't cast noncreature
        // spells for the rest of the turn.
        if self.players[p].cant_cast_noncreature_this_turn && !self.computed_is_creature(card) {
            return Some(GameError::CantCastNoncreature);
        }

        if self.plane_locks_cast(p, card) {
            return Some(GameError::CantCastNoncreature);
        }

        // Cease-Fire — a turn-scoped, filtered cast lock.
        if !self.players[p].cant_cast_matching_this_turn.is_empty() {
            let locks = self.players[p].cant_cast_matching_this_turn.clone();
            if locks
                .iter()
                .any(|f| self.evaluate_requirement_on_card(f, card, p))
            {
                return Some(GameError::CantCastNoncreature);
            }
        }

        // Living Breakthrough — an opponent locked this spell's mana value
        // until their next turn.
        if self.players.iter().enumerate().any(|(i, pl)| {
            !pl.opponents_cant_cast_mv.is_empty()
                && !self.same_team(i, p)
                && pl
                    .opponents_cant_cast_mv
                    .contains(&card.definition.cost.cmc())
        }) {
            return Some(GameError::SpellNameLocked);
        }

        // City in a Bottle — a symmetric play-lock binds every seat.
        if self.play_locked_for_all(p, card) {
            return Some(GameError::SpellNameLocked);
        }

        // Llawan — an opponent's static locks a whole class of spells.
        if self.opponent_locks_cast_of(p, card) {
            return Some(GameError::CantCastNoncreature);
        }

        // Codie lock — this player can't cast permanent spells.
        if card.definition.is_permanent() && self.player_cant_cast_permanent_spells(p) {
            return Some(GameError::CantCastPermanentSpells);
        }

        // Gaddock Teeg lock — high-mana-value / {X} noncreature spells can't be cast.
        debug_assert!(
            cost_statics & cast_static::NONCREATURE_LOCK != 0
                || !self.noncreature_spell_cast_locked(&card.definition),
            "cast_cost_scan missed a noncreature-cast lock",
        );
        if cost_statics & cast_static::NONCREATURE_LOCK != 0
            && self.noncreature_spell_cast_locked(&card.definition)
        {
            return Some(GameError::CantCastNoncreature);
        }

        // Nikya of the Old Ways — its controller can't cast noncreature spells.
        if !self.computed_is_creature(card) && self.player_cant_cast_noncreature_spells(p) {
            return Some(GameError::CantCastNoncreature);
        }

        // Hymn of the Wilds — its controller can't cast instants or sorceries.
        if (card.definition.is_instant() || card.definition.is_sorcery())
            && self.player_cant_cast_instants_or_sorceries(p)
        {
            return Some(GameError::CantCastNoncreature);
        }

        // Hand to Hand — nobody casts instants during combat.
        if card.definition.is_instant() && self.combat_spell_lock_active() {
            return Some(GameError::CantCastNoncreature);
        }

        // Grid Monitor — its controller can't cast creature spells.
        if self.computed_is_creature(card) && self.player_cant_cast_creature_spells(p) {
            return Some(GameError::CantCastNoncreature);
        }
        None
    }

    /// CR 101.2 / 608.2 — every lock on a cast made while an effect resolves
    /// (cascade, discover, "cast it without paying"): the card and name locks
    /// plus the turn and board locks a priority cast meets in
    /// `perform_action_dispatch` (Silence, epic, Memory Vessel, Rule of Law,
    /// Iona, Void Winnower, split second, Grand Abolisher). `true` refuses the cast.
    pub(crate) fn resolution_cast_locked(&self, p: usize, card: &CardInstance) -> bool {
        let pl = &self.players[p];
        if pl.silenced_this_turn
            || !pl.epic_spells.is_empty()
            || self.hand_card_locked(p, card.id)
            // Teferi — never "any time they could cast a sorcery" mid-resolution.
            || self.player_locked_to_sorcery_timing(p)
            // "Cast this spell only if …" binds a free cast too (Invoke Calamity picked Take the Bait, pod 34751).
            || self.cast_condition_met(p, card).is_err()
            || (card.definition.cast_only_during_combat && !self.step.is_combat_phase())
        {
            return true;
        }
        if self.spell_name_locked(p, card.definition.name) || self.cast_lock_for(p, card, u32::MAX).is_some() {
            return true;
        }
        let probe = crate::game::GameAction::CastSpell {
            card_id: card.id,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        self.action_lock_rejection(p, &probe, self.cast_lock_scan()).is_some()
    }

    /// CR 118.9 — Htbr: nobody casts for an alternative cost, or for none.
    pub(crate) fn alternative_costs_barred(&self) -> bool {
        self.battlefield
            .iter()
            .any(|c| self.live_statics(c).iter().any(|sa| matches!(sa.effect, crate::effect::StaticEffect::NoAlternativeCosts)))
    }

    /// Does this cast leave the card's mana cost unpaid? A face's own cost (an adventure, a split half) is a mana cost,
    /// and a kicker or a buyback is paid beside one.
    pub(crate) fn skips_mana_cost(&self, action: &crate::game::GameAction) -> bool {
        use crate::game::GameAction as A;
        match action {
            A::CastBestow { .. }
            | A::CastFaceDown { .. }
            | A::CastForetold { .. }
            | A::CastMutate { .. }
            | A::CastPlotted { .. }
            | A::CastSpellAlternative { .. }
            | A::CastSpellGrantedAlternative { .. }
            | A::CastFlashback { .. }
            | A::CastFlashbackTap { .. }
            | A::CastMayhem { .. }
            | A::CastHarmonize { .. }
            | A::CastDisturb { .. }
            | A::CastEscape { .. }
            | A::CastFromCommandZone { alternative: true, .. } => true,
            // A grant to play it for its own cost is stamped with that cost.
            A::CastFromZoneWithoutPaying { card_id, .. } => self
                .find_card_anywhere(*card_id)
                .is_some_and(|c| c.granted_alt_cast_cost_eot.as_ref() != Some(&c.definition.cost)),
            _ => false,
        }
    }

    /// Both checks for a cast that doesn't route through the hand path —
    /// flashback, escape, foretell, retrace, harmonize, an alternative cost, a
    /// may-play grant — and the locks on the zone it comes from (Grafdigger's
    /// Cage, Drannith Magistrate).
    pub(crate) fn zone_cast_lock(&self, p: usize, card_id: CardId) -> Result<(), GameError> {
        use crate::card::Zone;
        let Some(card) = self.find_card_anywhere(card_id) else { return Ok(()) };
        if let Some(zone @ (Zone::Graveyard | Zone::Exile)) = self.find_card_zone(card_id)
            && self.cast_from_zone_blocked(p, &card.definition, zone)
        {
            return Err(GameError::CardNotInHand(card_id));
        }
        self.cast_condition_met(p, card)?;
        self.face_cast_lock(p, card)
    }

    /// CR 601.3 — "cast this spell only if …" / "you can't cast this spell unless …" binds a cast from any zone,
    /// a free one too (Rakdos, Lord of Riots from the command zone; Twice Upon a Time from exile).
    pub(crate) fn cast_condition_met(&self, p: usize, card: &CardInstance) -> Result<(), GameError> {
        let Some(cond) = &card.definition.cast_condition else { return Ok(()) };
        // "You may cast this from your graveyard, but not from anywhere else" (Haakon).
        if card.definition.keywords.contains(&crate::card::Keyword::GraveyardCast)
            && (self.casting_hop == Some((card.id, crate::game::HopFrom::Graveyard))
                || self.players[p].graveyard.iter().any(|c| c.id == card.id))
        {
            return Ok(());
        }
        let ctx = crate::game::effects::EffectContext::for_trigger(card.id, p, None, 0);
        // Out of its graveyard as it is announced (CR 601.2a), it is no card there.
        if let Predicate::ValueAtLeast(Value::GraveyardSizeOf(PlayerRef::You), n) = cond
            && self.players[p].graveyard.iter().any(|c| c.id == card.id)
        {
            let others = self.players[p].graveyard_card_count() as i32 - 1;
            return if others >= self.evaluate_value(n, &ctx) { Ok(()) } else { Err(GameError::SelectionRequirementViolated) };
        }
        if self.evaluate_predicate(cond, &ctx) { Ok(()) } else { Err(GameError::SelectionRequirementViolated) }
    }

    /// Both checks against the spell as it will be cast: a half-card cast
    /// (adventure, omen, split, aftermath) or disturb passes the face's
    /// probe (`cast_cost::half_spell_probe`), whose name and types the locks read.
    pub(crate) fn face_cast_lock(&self, p: usize, spell: &CardInstance) -> Result<(), GameError> {
        if self.spell_name_locked(p, spell.definition.name) {
            return Err(GameError::SpellNameLocked);
        }
        match self.cast_lock_for(p, spell, u32::MAX) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
