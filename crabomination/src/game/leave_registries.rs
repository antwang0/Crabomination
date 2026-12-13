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

    /// What an earlier object of card `id` did or had this turn, forgotten as
    /// the new one enters: a once-each-turn trigger spent, counters put on it,
    /// a fight, a face-up turn, "can't block", Wilt in the Heat's "exile it
    /// instead", Desperate Gambit's doubling, Blood of the Martyr's spent
    /// redirect. Kept through the leave itself: the departed object's
    /// look-back (CR 603.10a) and its own death replacement still read them.
    pub(crate) fn forget_prior_object_turn_state(&mut self, id: CardId) {
        if self.triggered_once_per_turn_used.iter().any(|(c, _)| *c == id) {
            self.triggered_once_per_turn_used.retain(|(c, _)| *c != id);
        }
        let t = &self.turn;
        let stale = t.p1p1_put_this_turn.iter().any(|(c, _)| *c == id)
            || t.counter_put_this_turn.iter().any(|(c, _)| *c == id)
            || t.adapt_waivers.contains(&id)
            || t.dies_to_exile_eot.contains(&id)
            || t.cant_block_this_turn.contains(&id)
            || t.turned_face_up_this_turn.contains(&id)
            || t.fought_this_turn.contains(&id)
            || t.combat_damage_becomes_draws.contains(&id)
            || t.double_next_damage_from.contains(&id)
            || t.martyr_redirects_spent.contains(&id);
        if !stale {
            return;
        }
        let t = &mut self.turn;
        t.p1p1_put_this_turn.retain(|(c, _)| *c != id);
        t.counter_put_this_turn.retain(|(c, _)| *c != id);
        t.adapt_waivers.retain(|c| *c != id);
        t.dies_to_exile_eot.remove(&id);
        t.cant_block_this_turn.retain(|c| *c != id);
        t.turned_face_up_this_turn.remove(&id);
        t.fought_this_turn.remove(&id);
        t.combat_damage_becomes_draws.retain(|c| *c != id);
        t.double_next_damage_from.retain(|c| *c != id);
        t.martyr_redirects_spent.retain(|c| *c != id);
    }
}
