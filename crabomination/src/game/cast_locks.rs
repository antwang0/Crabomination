//! CR 101.2 / 601.2 — the "can't cast" locks a spell meets whatever zone it is
//! cast from. The hand path asks them around its timing gate; the zone paths
//! (a commander from the command zone) share these, so a lock can't be walked
//! around by casting from somewhere other than a hand.

use super::GameState;
use super::actions::cast_static;
use crate::card::{CardId, CardInstance, Predicate, Value};
use crate::effect::{PlayerRef, StaticEffect};
use crate::game::{GameAction, GameError};

impl GameState {
    /// CR 101.2 — Memory Vessel's "can't play cards from their hand": a land
    /// play or a cast of a card in the acting player's hand while their
    /// `hand_locked_until_turn_of` is armed.
    pub(crate) fn hand_play_lock_rejection(&self, action: &GameAction) -> Option<GameError> {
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
                && self.reaches_foe(c.controller, p)
        }) {
            return true;
        }
        // Circu, Dimir Lobotomist — an opponent of the caster controls a
        // permanent, and a card exiled with it shares this spell's name;
        // Exclusion Ritual binds every player, its controller included.
        if self.battlefield.iter().any(|c| {
            self.live_statics(c).iter().any(|sa| match sa.effect {
                crate::effect::StaticEffect::OpponentsCantCastNamesExiledWithSource => self.reaches_foe(c.controller, p),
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

        // Know Evil — the same until another player's next turn.
        if self.players[p]
            .locks_until_turn_of
            .iter()
            .any(|l| l.spells.as_ref().is_some_and(|f| self.evaluate_requirement_on_card(f, card, p)))
        {
            return Some(GameError::CantCastNoncreature);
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

    /// `card` as the spell `action` makes of it (CR 601.2a-b): the face, a disturbed back, a nameless 2/2.
    pub(crate) fn spell_announced<'a>(card: &'a CardInstance, action: &GameAction) -> std::borrow::Cow<'a, CardInstance> {
        use std::borrow::Cow;
        let face = match action {
            GameAction::CastDisturb { .. } => Some(super::cast_cost::disturb_probe(card)),
            GameAction::CastAftermath { .. } => card.definition.split.as_ref().map(|s| {
                super::cast_cost::half_spell_probe(card, Some(card.definition.half_name(1)), &s.right.cost, &s.right.card_types)
            }),
            GameAction::CastPrototype { .. } | GameAction::CastFaceDown { .. } | GameAction::CastBestow { .. } => Self::as_cast(card, action),
            _ => Self::other_face(card, action),
        };
        face.map_or(Cow::Borrowed(card), Cow::Owned)
    }

    /// CR 202.3e — the mana value `spell` has on the stack as `action` announces it. `None` while its X is still to be asked for.
    fn announced_mana_value(&self, caster: usize, spell: &CardInstance, action: &GameAction) -> Option<u32> {
        let x = action.x_announced();
        if x.is_none() && spell.definition.cost.has_x() && self.seat_prompts(caster) {
            return None;
        }
        Some(Self::spell_mana_value(spell, x.unwrap_or(0)))
    }

    /// The locks that ask a spell's mana value: Void Winnower, Lavinia, Angel of Eternal Dawn, Sanctum Prelate, Living Breakthrough.
    pub(crate) fn mana_value_lock(&self, caster: usize, spell: &CardInstance, action: &GameAction) -> Option<GameError> {
        let mv = self.announced_mana_value(caster, spell, action)?;
        let creature = self.computed_is_creature(spell);
        let mut lands = None;
        let mut above_lands = || {
            mv > *lands.get_or_insert_with(|| {
                self.battlefield.iter().filter(|p| p.controller == caster && self.is_land_now(p)).count() as u32
            })
        };
        let theirs = |seat: usize| !self.same_team(seat, caster);
        if self.players.iter().enumerate().any(|(i, pl)| pl.opponents_cant_cast_mv.contains(&mv) && theirs(i)) {
            return Some(GameError::SpellNameLocked);
        }
        let barred = self.battlefield.iter().any(|c| {
            self.live_statics(c).iter().any(|sa| {
                self.static_active_is(&sa.effect, c, |e| match e {
                    StaticEffect::OpponentsCantCastEvenMv => mv % 2 == 0 && theirs(c.controller),
                    StaticEffect::OpponentsCantCastAboveTurnsBegun => mv > self.turns_begun_by(caster) && theirs(c.controller),
                    StaticEffect::NoncreatureSpellsWithChosenManaValueCantBeCast => !creature && c.chosen_number == Some(mv),
                    _ => false,
                }) || (matches!(sa.effect, StaticEffect::OpponentsCantCastNoncreatureAboveLandCount)
                    && !creature
                    && theirs(c.controller)
                    && above_lands())
            })
        });
        barred.then_some(GameError::SilencedThisTurn)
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
        self.action_lock_rejection_of(p, &probe, self.cast_lock_scan(), Some(card)).is_some()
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

    /// When in the turn, and beside whom, `p` may cast `def` at all: "cast this spell only during combat" (Cauldron Dance), "..
    /// before blockers are declared" (Blaze of Glory), ".. after" (Flash Foliage), ".. before attackers are declared" (Master
    /// Warcraft: up to the declare attackers step, CR 506.8a), ".. before combat or during combat before blockers are declared" (Berserker's
    /// Frenzy); CR 205.4e, a legendary instant or sorcery.
    pub(crate) fn cast_window_open(&self, p: usize, def: &crate::card::CardDefinition) -> bool {
        use crate::TurnStep as S;
        let combat = self.step.is_combat_phase();
        let early = || matches!(self.step, S::Untap | S::Upkeep | S::Draw | S::PreCombatMain | S::BeginCombat | S::DeclareAttackers);
        !(def.cast_only_during_combat && !combat
            || def.cast_only_after_blockers && !(combat && self.blockers_declared)
            || def.cast_only_before_blockers && !matches!(self.step, S::BeginCombat | S::DeclareAttackers)
            || def.cast_only_before_attackers && !(early() && self.step != S::DeclareAttackers && self.combat_phases_this_turn <= 1)
            || def.cast_only_before_blockers_step && !early())
            && self.legendary_spell_castable(p, def)
    }

    /// CR 601.3 — "cast this spell only if …" / "you can't cast this spell unless …" binds a cast from any zone,
    /// a free one too (Rakdos, Lord of Riots from the command zone; Twice Upon a Time from exile).
    pub(crate) fn cast_condition_met(&self, p: usize, card: &CardInstance) -> Result<(), GameError> {
        if !self.cast_window_open(p, &card.definition) {
            return Err(GameError::SelectionRequirementViolated);
        }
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
