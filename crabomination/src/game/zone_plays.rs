//! What `seat` may play right now out of a graveyard, or off the top of its library, by a
//! permission that isn't the card's own keyword (Crucible of Worlds, Muldrotha, Future Sight).
//! `castable_graveyard` has the keywords; the client shows both.

use super::GameState;
use crate::card::CardInstance;
use crate::game::types::GameAction;
use crate::net::{ZonePlay, ZonePlayHow};

impl GameState {
    pub(crate) fn zone_plays_on(&self, template: &GameState, seat: usize) -> Vec<ZonePlay> {
        let me = &self.players[seat];
        let buried = me.graveyard.iter().filter_map(|c| self.buried_play(template, seat, c));
        let top = me.library.first().and_then(|c| self.play_off_the_top(template, seat, c));
        buried.chain(top).collect()
    }

    fn buried_play(&self, template: &GameState, seat: usize, c: &CardInstance) -> Option<ZonePlay> {
        // Kagha and Coram, of a land milled this turn too.
        let lands = self.player_may_play_land_from_graveyard(seat, c.id) || self.milled_play_owner(seat, c.id).is_some();
        if lands && c.definition.is_land() {
            return self.zone_play(template, c, false, ZonePlayHow::Land, GameAction::PlayLandFromGraveyard(c.id));
        }
        if self.buried_leave(seat, c)
            && !c.definition.is_land()
            && let Some(cast) = self.zone_cast(template, seat, c, false)
        {
            return Some(cast);
        }
        (lands && c.definition.has_modal_land_back())
            .then(|| self.zone_play(template, c, false, ZonePlayHow::LandBack, GameAction::PlayLandBack(c.id)))?
    }

    /// Does something let `seat` cast buried `c` for its cost? Muldrotha; Kess, Lurrus and Karador; Chainer; Noctis;
    /// Osteomancer Adept; Coram.
    pub(crate) fn buried_leave(&self, seat: usize, c: &CardInstance) -> bool {
        self.graveyard_cast_type_available(seat, c.id).is_some()
            || self.graveyard_sac_cast_grant(seat, c.id).is_some()
            || self.graveyard_creature_cast_available(seat, c.id)
            || self.graveyard_cast_life_surcharge(seat, c.id).is_some()
            || self.players[seat].forage_graveyard_casts_turn == Some(self.turn_number)
            || self.milled_play_owner(seat, c.id).is_some()
    }

    fn play_off_the_top(&self, template: &GameState, seat: usize, c: &CardInstance) -> Option<ZonePlay> {
        if c.definition.is_land() {
            return self.zone_play(template, c, true, ZonePlayHow::Land, GameAction::PlayLand(c.id));
        }
        self.zone_cast(template, seat, c, true).or_else(|| {
            c.definition
                .has_modal_land_back()
                .then(|| self.zone_play(template, c, true, ZonePlayHow::LandBack, GameAction::PlayLandBack(c.id)))?
        })
    }

    fn zone_cast(&self, template: &GameState, seat: usize, c: &CardInstance, from_library: bool) -> Option<ZonePlay> {
        let effect = &c.definition.effect;
        let (target, additional_targets) =
            if effect.requires_target() { self.cast_probe_targets(effect, seat, None, false) } else { (None, Vec::new()) };
        let cast = GameAction::CastSpell { card_id: c.id, target, additional_targets, mode: None, x_value: None };
        self.zone_play(template, c, from_library, ZonePlayHow::Cast, cast)
    }

    fn zone_play(
        &self,
        template: &GameState,
        c: &CardInstance,
        from_library: bool,
        how: ZonePlayHow,
        action: GameAction,
    ) -> Option<ZonePlay> {
        Self::would_accept_on(template, action).then(|| ZonePlay {
            card: c.id,
            name: c.definition.name.to_string(),
            from_library,
            needs_target: how == ZonePlayHow::Cast && c.definition.effect.requires_target(),
            how,
        })
    }
}
