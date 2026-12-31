//! CR 702.26 — permanents phased out and held by a source: they phase in
//! when it leaves (Out of Time) or on its own trigger (The Pandorica's
//! untap).

use crate::card::{CardId, KeywordSlice};
use crate::game::GameState;
use crate::game::types::GameEvent;

impl GameState {
    /// CR 702.26 — a phased-out permanent returns to the battlefield with its
    /// counters, so a keyword counter re-arms the instance-keyword gate. The
    /// one way back for every phase-in path.
    pub(crate) fn phase_in_card(&mut self, mut c: crate::card::CardInstance) {
        self.board_instance_keywords |= !c.keyword_counters.is_empty();
        if self.leaves_bf_lki.contains_key(&c.id) {
            self.leaves_bf_lki.remove(&c.id);
        }
        // Phased in, it is held by nothing any more.
        c.phased_out_by = None;
        // CR 702.26i — an Aura / Equipment that phased out directly phases in
        // unattached once its host has left the battlefield (no unattach
        // trigger, 702.26j). A host still phased out is still there.
        if let Some(h) = c.attached_to
            && self.battlefield.find_by_id(h).is_none()
            && !self.phased_out.iter().any(|p| p.id == h)
        {
            c.attached_to = None;
        }
        let id = c.id;
        self.battlefield.push(c);
        // CR 702.26f — a control effect that ended meanwhile no longer affects it.
        if self.temporary_control.iter().any(|tc| tc.card == id && tc.lapsed) {
            let all = std::mem::take(&mut self.temporary_control);
            let ended: Vec<bool> = all.iter().map(|tc| tc.card == id && tc.lapsed).collect();
            self.temporary_control = self.settle_temporary_control(all, &ended);
        }
    }

    /// CR 702.26 — phase out `ids` and anything attached to them (702.26g),
    /// held by `holder` when it is an "until [source] leaves" phase-out.
    /// Returns how many permanents phased out.
    pub(crate) fn phase_out_permanents(
        &mut self,
        mut ids: crate::fxhash::HashSet<CardId>,
        holder: Option<CardId>,
        events: &mut Vec<GameEvent>,
    ) -> u32 {
        let mut phased = 0u32;
        // Spatial Binding — "can't phase out" refuses every phasing, not only
        // the untap step's (CR 702.26).
        ids.retain(|id| {
            !self.computed_permanent(*id).is_some_and(|cp| cp.keywords().has_kw(&crate::card::Keyword::CantPhaseOut))
        });
        if ids.is_empty() {
            return 0;
        }
        let attached: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.attached_to.is_some_and(|h| ids.contains(&h)))
            .map(|c| c.id)
            .collect();
        ids.extend(attached);
        let mut idx = 0;
        while idx < self.battlefield.len() {
            if ids.contains(&self.battlefield[idx].id) {
                self.keep_stacked_lki(self.battlefield[idx].id);
                let mut c = self.battlefield.remove(idx);
                // CR 702.26e — a phased-out permanent is treated as though it
                // doesn't exist, so it leaves combat (a cast / ETB phase-out
                // can fire mid-combat — Talon Gates, Reality Ripple).
                self.remove_from_combat(c.id);
                c.phased_out_by = holder;
                events.push(GameEvent::PermanentPhasedOut { card_id: c.id });
                self.phased_out.push(c);
                phased += 1;
            } else {
                idx += 1;
            }
        }
        for id in ids {
            self.end_effects_tracking(id);
        }
        phased
    }

    /// CR 702.26f — "for as long as" effects that track a permanent phasing out
    /// (a Sower, a Tidebinder) end: they can no longer see it.
    pub(crate) fn end_effects_tracking(&mut self, id: CardId) {
        self.remove_effects_from_source(id);
        // "Doesn't untap for as long as you control Dungeon Geists"; a hand shown while it remains.
        for i in 0..self.battlefield.len() {
            if self.battlefield[i].untap_locked_while_present == Some(id) {
                self.battlefield[i].release_untap_lock();
            }
        }
        if self.hands_shown_while.iter().any(|(s, _)| *s == id) {
            self.hands_shown_while.retain(|(s, _)| *s != id);
        }
        let tracks = |tc: &crate::game::TempControl| tc.source == Some(id) && !tc.by_static;
        if self.temporary_control.iter().any(tracks) {
            let all = std::mem::take(&mut self.temporary_control);
            let ended: Vec<bool> = all.iter().map(tracks).collect();
            self.temporary_control = self.settle_temporary_control(all, &ended);
        }
    }

    /// Phase in every permanent phased out "until" `source` does something.
    /// Under a phase-in lock they stay out, held by nothing, and return with
    /// their controller's untap step once the lock ends.
    pub(crate) fn phase_in_held_by(&mut self, source: CardId, events: &mut Vec<GameEvent>) {
        if self.phase_in_locked() {
            for c in self.phased_out.iter_mut().filter(|c| c.phased_out_by == Some(source)) {
                c.phased_out_by = None;
            }
            return;
        }
        // Asked once, and only when something is held (this runs on every leave).
        let mut tapped: Option<bool> = None;
        let mut i = 0;
        let mut phased_in: Vec<CardId> = Vec::new();
        while i < self.phased_out.len() {
            if self.phased_out[i].phased_out_by == Some(source) {
                let mut c = self.phased_out.remove(i);
                // CR 800.4a — a departed owner's card leaves the game rather
                // than phase in: the departure pass exiled a permanent the
                // departing seat controlled but didn't own, and its leaving
                // phased in that seat's own Etali (held by Out of Time) before
                // the phased-out list was cleared (six-seat audit pod, seed
                // 172001). `return_linked_exiles` has the exile twin.
                if !self.players.get(c.owner).is_some_and(|pl| pl.is_alive()) {
                    continue;
                }
                c.phased_out_by = None;
                let id = c.id;
                phased_in.push(id);
                self.phase_in_card(c);
                // Oubliette taps the creature (as it is now, layers applied),
                // not the Auras that came along.
                if self.battlefield_find(id).is_some_and(|c| self.computed_is_creature(c))
                    && *tapped.get_or_insert_with(|| {
                        // As it left: a Copy Enchantment is itself again by now.
                        self.died_card_snapshots
                            .get(&source)
                            .or_else(|| self.find_card_anywhere(source))
                            .is_some_and(|s| s.definition.held_creatures_phase_in_tapped)
                    })
                    && let Some(c) = self.battlefield_find_mut(id)
                {
                    c.tapped = true;
                }
            } else {
                i += 1;
            }
        }
        for card_id in phased_in {
            events.push(GameEvent::PermanentPhasedIn { card_id });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::card::Keyword;

    /// CR 702.26 — Spatial Binding's "can't phase out" refuses an effect's
    /// phase-out (Teferi's Protection), not only the untap step's phasing.
    #[test]
    fn cr_702_26_a_permanent_that_cant_phase_out_stays_through_an_effect() {
        let mut g = crate::game::two_player_game();
        let mut d = crate::catalog::grizzly_bears();
        d.keywords.push(Keyword::CantPhaseOut);
        let pinned = g.add_card_to_battlefield(0, d);
        let free = g.add_card_to_battlefield(0, crate::catalog::hill_giant());
        let n = g.phase_out_permanents([pinned, free].into_iter().collect(), None, &mut Vec::new());
        assert_eq!(n, 1);
        assert!(g.battlefield_find(pinned).is_some());
        assert!(g.phased_out.iter().any(|c| c.id == free));
    }

    /// CR 702.26 — a permanent phases in with its counters. A keyword counter
    /// that phased out across a cleanup (which recounts the instance-keyword
    /// gate over the battlefield only) came back through The Pandorica's and
    /// `SwapPhasedState` (Time and Tide) paths without re-arming the gate: a flying
    /// counter on a Pandorica-held Steelbane Hydra (pod seed 5306015).
    #[test]
    fn cr_702_26_a_held_permanent_phases_in_with_its_keyword_counters() {
        let mut g = crate::game::two_player_game();
        let src = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let id = g.add_card_to_battlefield(1, crate::catalog::hill_giant());
        let pos = g.battlefield.iter().position(|c| c.id == id).unwrap();
        let mut c = g.battlefield.remove(pos);
        c.keyword_counters.add(Keyword::Flying, 1);
        c.phased_out_by = Some(src);
        g.phased_out.push(c);
        g.board_instance_keywords = false; // what the cleanup recount leaves
        g.phase_in_held_by(src, &mut Vec::new());
        assert!(g.battlefield_find(id).is_some());
        assert!(g.board_instance_keywords, "the flying counter re-arms the gate");
    }

    /// CR 800.4a — a departed owner's card leaves the game; it does not phase
    /// in when its holder lets go (an Etali held by Out of Time, six-seat
    /// audit pod seed 172001).
    #[test]
    fn cr_800_4a_a_departed_owners_card_does_not_phase_in() {
        let mut g = crate::game::two_player_game();
        let src = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let id = g.add_card_to_battlefield(1, crate::catalog::hill_giant());
        let mut c = g.battlefield.take_by_id(id).unwrap();
        c.phased_out_by = Some(src);
        g.phased_out.push(c);
        g.players[1].eliminated = true;
        g.phase_in_held_by(src, &mut Vec::new());
        assert!(g.battlefield_find(id).is_none());
        assert!(g.phased_out.is_empty());
    }

    /// CR 800.4a — a phased-out permanent the departing seat controlled stops
    /// being theirs before the departure's control reverts run: exiling a
    /// stolen holder phases its held cards in, and a stolen Kate Stewart came
    /// back still under the departed seat (six-seat audit pod seed 172001).
    #[test]
    fn cr_800_4a_a_held_permanent_does_not_phase_in_under_a_departed_seat() {
        let mut g = crate::game::two_player_game();
        // p0's cards, both under p1's control with no effect under it.
        let holder = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let id = g.add_card_to_battlefield(0, crate::catalog::hill_giant());
        g.battlefield_find_mut(holder).unwrap().controller = 1;
        let mut c = g.battlefield.take_by_id(id).unwrap();
        c.controller = 1;
        c.phased_out_by = Some(holder);
        g.phased_out.push(c);
        g.players[1].eliminated = true;
        g.objects_leave_with_player(1, &mut Vec::new());
        assert!(g.battlefield.iter().all(|c| c.controller != 1), "nothing stays under the departed seat");
        assert!(g.phased_out.iter().all(|c| c.controller != 1));
    }
}
