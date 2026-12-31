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
        // "For as long as this remains" names that object, not the one that comes back (Suncleanser).
        for i in 0..self.battlefield.len() {
            if self.battlefield[i].chosen_permanent == Some(id)
                && self
                    .live_statics(&self.battlefield[i])
                    .iter()
                    .any(|sa| matches!(sa.effect, crate::effect::StaticEffect::CantHaveCountersPutOn { .. }))
            {
                self.battlefield[i].chosen_permanent = None;
            }
        }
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
        // CR 702.99c — a card is encoded on this creature while it is here.
        for i in 0..self.exile.len() {
            if self.exile[i].encoded_on == Some(id) {
                self.exile[i].encoded_on = None;
            }
        }
        if self.face_down_revealed_to.iter().any(|(c, _)| *c == id) {
            self.face_down_revealed_to.retain(|(c, _)| *c != id);
        }
        // "Until end of turn" of the spell it was (`effects/reword.rs`).
        if self.turn.recolored_spells.contains(&id) || self.turn.reworded_spells.contains(&id) {
            self.turn.recolored_spells.retain(|c| *c != id);
            self.turn.reworded_spells.retain(|c| *c != id);
        }
        // A redirect from it or onto it (Karona's Zealot, Soltari Guerrillas).
        let names = |from: CardId, to: Option<CardId>| from == id || to == Some(id);
        if self.turn.turn_damage_redirect.iter().any(|(c, to)| names(*c, to.as_permanent_id())) {
            self.turn.turn_damage_redirect.retain(|(c, to)| !names(*c, to.as_permanent_id()));
        }
        if self.turn.next_combat_damage_to_controller.contains(&id) {
            self.turn.next_combat_damage_to_controller.retain(|c| *c != id);
        }
        if self.turn.standing_damage.contains(&id) {
            self.turn.standing_damage.retain(|c| *c != id);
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
        // ... or on damage it would deal (Awe Strike). Here and not at the entry: one
        // on a permanent spell follows it onto the battlefield (CR 400.7c).
        if self.damage_prevented_sources.iter().any(|s| s.source == id) {
            self.damage_prevented_sources.retain(|s| s.source != id);
        }
        // A player's damage redirected onto it (Gideon's Sacrifice, Turn the Tables).
        if self.damage_redirect_this_turn.iter().any(|(_, to, _)| *to == id) {
            self.damage_redirect_this_turn.retain(|(_, to, _)| *to != id);
        }
        for p in 0..self.players.len() {
            if self.players[p].creature_damage_bearer == Some(id) {
                self.players[p].creature_damage_bearer = None;
            }
        }
        if self.combat_damage_redirect_this_turn.iter().any(|(_, to)| *to == id) {
            self.combat_damage_redirect_this_turn.retain(|(_, to)| *to != id);
        }
        if self.unblocked_damage_redirect_this_turn.iter().any(|(_, to)| *to == id) {
            self.unblocked_damage_redirect_this_turn.retain(|(_, to)| *to != id);
        }
    }

    /// What an earlier object of card `id` did or had this turn, forgotten as
    /// the new one enters: a once-each-turn trigger spent, counters put on it,
    /// a fight, a face-up turn, "can't block", Wilt in the Heat's "exile it
    /// instead", Desperate Gambit's doubling, Blood of the Martyr's spent
    /// redirect. Kept through the leave itself: the departed object's
    /// look-back (CR 603.10a) and its own death replacement still read them.
    pub(crate) fn forget_prior_object_turn_state(&mut self, id: CardId) {
        if self.iced.iter().any(|i| i.source == id) {
            self.iced.retain(|i| i.source != id);
        }
        if self.triggered_once_per_turn_used.iter().any(|(c, _)| *c == id) {
            self.triggered_once_per_turn_used.retain(|(c, _)| *c != id);
        }
        macro_rules! drop_ids {
            ($($f:ident)*) => {$(
                if self.$f.contains(&id) {
                    self.$f.retain(|c| *c != id);
                }
            )*};
        }
        // Damage shields and combat rules an effect put on the old one (Maze of
        // Ith, Chain of Silence), and what its abilities had done.
        drop_ids!(all_damage_prevented_by_this_turn assigns_no_combat_damage_this_turn attack_despite_defender_this_turn
            doubled_damage_sources_this_turn combat_damage_prevented_creatures combat_damage_prevented_to_this_turn
            combat_damage_prevented_by_this_turn damage_exiles_victim_eot healed_instead_of_destroyed_eot damage_denies_regen_eot
            sources_marked_this_turn targeting_damage_prevented_this_turn);
        macro_rules! drop_pairs {
            ($($f:ident)*) => {$(
                if self.$f.iter().any(|(c, _)| *c == id) {
                    self.$f.retain(|(c, _)| *c != id);
                }
            )*};
        }
        drop_pairs!(tripled_combat_damage_to_opponents damage_locked_until_turn_of attack_player_requirements);
        if self.cant_block_pairs.iter().any(|(a, b)| *a == id || *b == id) {
            self.cant_block_pairs.retain(|(a, b)| *a != id && *b != id);
        }
        // "Other than that creature" (Intimidation Bolt, Terrifying Presence).
        let spares = |l: &(crate::card::SelectionRequirement, usize, Vec<CardId>)| l.2.contains(&id);
        if self.turn.attack_locks.iter().chain(&self.turn.block_locks).any(spares) {
            self.turn.attack_locks.iter_mut().for_each(|l| l.2.retain(|c| *c != id));
            self.turn.block_locks.iter_mut().for_each(|l| l.2.retain(|c| *c != id));
        }
        if self.prevent_combat_damage_except == Some(crate::card::SelectionRequirement::IsObject(id)) {
            self.prevent_combat_damage_except = Some(crate::card::SelectionRequirement::IsObject(CardId(0)));
        }
        // A once-each-turn permission, a tax paid, a source named, a lure: all the old one's
        // (Lurrus, Leonin Arbiter, Dark Sphere, Gideon Jura).
        for p in 0..self.players.len() {
            let lure = |l: &(CardId, CardId, u32)| l.0 == id || l.1 == id;
            if self.players[p].graveyard_sac_cast_sources_this_turn.contains(&id) {
                self.players[p].graveyard_sac_cast_sources_this_turn.retain(|c| *c != id);
            }
            if self.players[p].statics_ignored_this_turn.contains(&id) {
                self.players[p].statics_ignored_this_turn.retain(|c| *c != id);
            }
            if self.players[p].halved_sources.contains(&id) {
                self.players[p].halved_sources.retain(|c| *c != id);
            }
            if self.players[p].mirrored_sources.iter().any(|(c, _)| *c == id) {
                self.players[p].mirrored_sources.retain(|(c, _)| *c != id);
            }
            if self.players[p].attack_lure.is_some_and(|(c, _)| c == id) {
                self.players[p].attack_lure = None;
            }
            if self.players[p].creature_attack_lures.iter().any(lure) {
                self.players[p].creature_attack_lures.retain(|l| !lure(l));
            }
        }
        if self.ability_resolutions_this_turn.contains_key(&id) {
            self.ability_resolutions_this_turn.remove(&id);
        }
        if self.per_subject_trigger_uses.keys().any(|(w, s)| *w == id || *s == id) {
            self.per_subject_trigger_uses.retain(|(w, s), _| *w != id && *s != id);
        }
        let acted = |c: &crate::card::CardInstance| {
            c.attacked_this_turn
                || c.times_attacked_this_turn != 0
                || c.blocked_this_turn
                || c.attacked_own_turn
                || c.attacked_last_turn
                || c.tapped_this_turn
                || c.has_damage_history()
                || c.cold_any(|k| k.combat_defenders.is_some() || k.times_attacked_this_game != 0)
        };
        if self.battlefield_find(id).is_some_and(acted)
            && let Some(c) = self.battlefield_find_mut(id)
        {
            c.attacked_this_turn = false;
            c.times_attacked_this_turn = 0;
            if c.times_attacked_this_game != 0 {
                c.times_attacked_this_game = 0;
            }
            c.attacked_players = 0;
            c.blocked_this_turn = false;
            c.attacked_own_turn = false;
            c.attacked_last_turn = false;
            c.tapped_this_turn = false;
            c.tapped_again_this_turn = false;
            c.forget_damage_history();
            if c.combat_defenders.is_some() {
                c.combat_defenders = None;
            }
        }
        let t = &self.turn;
        let stale = t.p1p1_put_this_turn.iter().any(|(c, _)| *c == id)
            || t.counter_put_this_turn.iter().any(|(c, _)| *c == id)
            || t.counter_batches.iter().any(|(c, _)| *c == id)
            || t.adapt_waivers.contains(&id)
            || t.dies_to_exile_eot.contains(&id)
            || t.cant_block_this_turn.contains(&id)
            || t.turned_face_up_this_turn.contains(&id)
            || t.fought_this_turn.contains(&id)
            || t.combat_damage_becomes_draws.contains(&id)
            || t.double_next_damage_from.contains(&id)
            || t.next_combat_damage.iter().any(|(c, _)| *c == id)
            || t.mirrormind_used.contains(&id)
            || t.battle_attackers_this_turn.contains(&id)
            || t.more_loyalty_uses.iter().any(|(c, _)| *c == id);
        if !stale {
            return;
        }
        let t = &mut self.turn;
        t.p1p1_put_this_turn.retain(|(c, _)| *c != id);
        t.counter_put_this_turn.retain(|(c, _)| *c != id);
        t.counter_batches.retain(|(c, _)| *c != id);
        t.adapt_waivers.retain(|c| *c != id);
        t.dies_to_exile_eot.remove(&id);
        t.dies_exiled_with.retain(|(c, _)| *c != id);
        t.cant_block_this_turn.retain(|c| *c != id);
        t.turned_face_up_this_turn.remove(&id);
        t.fought_this_turn.remove(&id);
        t.combat_damage_becomes_draws.retain(|c| *c != id);
        t.double_next_damage_from.retain(|c| *c != id);
        t.next_combat_damage.retain(|(c, _)| *c != id);
        t.mirrormind_used.retain(|c| *c != id);
        t.battle_attackers_this_turn.retain(|c| *c != id);
        t.more_loyalty_uses.retain(|(c, _)| *c != id);
    }
}
