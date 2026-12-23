//! CR 613.1f — "Cards in graveyards lose all abilities" (Yixlid Jailer).
//!
//! The cards themselves are rewritten rather than every reader asked: flashback,
//! dredge, Anger, Tarmogoyf's own size and Emrakul's shuffle are all read off a
//! graveyard card's definition. `Graveyard::push` mutes what arrives while one
//! is out, and every pile, the battlefield and the stack unmute what they admit.
//! A "when this dies" reads the permanent as it left and is untouched (CR 603.10a).

use super::GameState;
use crate::effect::StaticEffect;

impl GameState {
    /// Bring every graveyard in line with whether such a static is in play.
    pub(crate) fn sync_graveyard_mute(&mut self) {
        let on = self.battlefield.iter().any(|c| {
            self.live_statics(c).iter().any(|sa| matches!(sa.effect, StaticEffect::GraveyardCardsLoseAbilities))
        });
        if on == self.graveyards_muted {
            return;
        }
        self.graveyards_muted = on;
        for p in self.players.iter_mut() {
            p.graveyard.set_muted(on);
        }
    }
}
