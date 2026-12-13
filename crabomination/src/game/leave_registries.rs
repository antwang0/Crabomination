//! CR 400.7 — the this-turn registries keyed on a permanent describe that
//! object; a card that leaves the battlefield and comes back is a new object
//! with none of them (Vines of Vastwood's shield, Interdict's lock, an exert,
//! a damage redirect on it, a once-each-turn trigger spent).

use crate::card::CardId;
use crate::game::GameState;

impl GameState {
    /// Forget `id`'s per-object registries as it leaves the battlefield. Each is
    /// read before it's written: they sit in CoW groups a `retain` would unshare.
    pub(crate) fn forget_object_registries(&mut self, id: CardId) {
        if self.shroud_waivers.iter().any(|(c, _)| *c == id) {
            self.shroud_waivers.retain(|(c, _)| *c != id);
        }
        if self.untargetable_by_opponents_of.iter().any(|(c, _)| *c == id) {
            self.untargetable_by_opponents_of.retain(|(c, _)| *c != id);
        }
        if self.abilities_locked_this_turn.contains(&id) {
            self.abilities_locked_this_turn.retain(|c| *c != id);
        }
        if self.exerted_this_turn.contains(&id) {
            self.exerted_this_turn.retain(|c| *c != id);
        }
        if self.face_down_revealed_to.iter().any(|(c, _)| *c == id) {
            self.face_down_revealed_to.retain(|(c, _)| *c != id);
        }
        if self.turn.permanents_gained_counter_this_turn.contains(&id) {
            self.turn.permanents_gained_counter_this_turn.remove(&id);
        }
        // A redirect from it or onto it (Karona's Zealot, Soltari Guerrillas).
        let names = |from: CardId, to: Option<CardId>| from == id || to == Some(id);
        if self.turn.turn_damage_redirect.iter().any(|(c, to)| names(*c, to.as_permanent_id())) {
            self.turn.turn_damage_redirect.retain(|(c, to)| !names(*c, to.as_permanent_id()));
        }
        if self.turn.next_combat_damage_to_controller.contains(&id) {
            self.turn.next_combat_damage_to_controller.retain(|c| *c != id);
        }
        if self.turn.next_combat_damage_redirect.iter().any(|(c, to)| names(*c, Some(*to))) {
            self.turn.next_combat_damage_redirect.retain(|(c, to)| !names(*c, Some(*to)));
        }
        // A prevention shield on it, or soaking only its damage (CR 615.7).
        let shield_names = |sh: &crate::game::types::PreventionShield| {
            sh.target == crate::game::types::PreventionTarget::Permanent(id) || sh.source == Some(id)
        };
        if self.turn.prevention_shields.iter().any(shield_names) {
            self.turn.prevention_shields.retain(|sh| !shield_names(sh));
        }
        // A player's damage redirected onto it (Gideon's Sacrifice, Turn the Tables).
        if self.damage_redirect_this_turn.iter().any(|(_, to, _)| *to == id) {
            self.damage_redirect_this_turn.retain(|(_, to, _)| *to != id);
        }
        if self.combat_damage_redirect_this_turn.iter().any(|(_, to)| *to == id) {
            self.combat_damage_redirect_this_turn.retain(|(_, to)| *to != id);
        }
    }

    /// A once-each-turn trigger an earlier object of card `id` spent is unspent
    /// for the one entering now. Kept through the leave itself: the departed
    /// object's look-back (CR 603.10a) still answers to its own budget.
    pub(crate) fn forget_spent_once_triggers(&mut self, id: CardId) {
        if self.triggered_once_per_turn_used.iter().any(|(c, _)| *c == id) {
            self.triggered_once_per_turn_used.retain(|(c, _)| *c != id);
        }
    }
}
