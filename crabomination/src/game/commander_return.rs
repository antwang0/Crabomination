//! CR 903.9a — "If a commander is in a graveyard or in exile and that object
//! was put into that zone since the last time state-based actions were
//! checked, its owner may put it into the command zone."
//!
//! A prompting owner is asked via a `Decision::CommanderRedirect` once the
//! action settles ([`GameState::pose_commander_return`]); other seats are
//! answered by the decider inside the sweep. A decline is remembered in
//! `commander_return_declined` until the card changes zone.
//!
//! CR 903.9b's hand/library replacement is posed the same way: the event
//! can't suspend, so the card lands and `commander_redirect_offers` is asked
//! after; the rest of the resolution sees it there (Chaos Warp's reveal).

use super::GameState;
use super::types::{GameError, GameEvent, PendingDecision, ResumeContext};
use crate::card::{CardId, Zone};
use crate::decision::{Decision, DecisionAnswer, DeciderKind};

impl GameState {
    /// "Commander enchantment": `aura` stays attached to its commander while that card sits in a face-up zone, on the
    /// battlefield or not (Taught by Vito).
    pub(crate) fn follows_its_commander(&self, aura: &crate::card::CardInstance, host: CardId) -> bool {
        use crate::effect::StaticEffect;
        self.live_statics(aura).iter().any(|sa| matches!(sa.effect, StaticEffect::CommanderEnchantment))
            && self.players.iter().any(|p| p.commanders.contains(&host))
            && match self.find_card_zone(host) {
                Some(Zone::Library | Zone::Hand) | None => {
                    self.stack.iter().any(|i| matches!(i, super::types::StackItem::Spell { card, .. } if card.id == host))
                }
                Some(_) => true,
            }
    }

    /// Whether `id` is the spell beside the planeswalker that leads an
    /// Oathbreaker deck.
    pub(crate) fn is_signature_spell(&self, id: CardId) -> bool {
        self.commander_kind == crate::format::CommanderKind::Oathbreaker
            && self.players.iter().any(|p| {
                p.commanders.contains(&id)
                    && (p.command.iter())
                        .chain(p.graveyard.iter())
                        .chain(p.hand.iter())
                        .chain(p.library.iter())
                        .chain(self.exile.iter())
                        .any(|c| c.id == id && (c.definition.is_instant() || c.definition.is_sorcery()))
            })
    }

    /// Whether commander `id` of `seat` is a signature spell, and what goes
    /// with it isn't on the battlefield under their control.
    pub(crate) fn signature_spell_waits(&self, seat: usize, id: CardId) -> bool {
        self.is_signature_spell(id)
            && !self.battlefield.iter().any(|c| c.controller == seat && self.players[seat].commanders.contains(&c.id))
    }

    /// The SBA sweep's CR 903.9a pass. A prompting owner's commanders are left
    /// for [`pose_commander_return`](Self::pose_commander_return).
    pub(super) fn commander_zone_return_sba(&mut self) {
        for owner in 0..self.players.len() {
            for i in 0..self.players[owner].commanders.len() {
                let id = self.players[owner].commanders[i];
                let zone = self.commander_return_zone(owner, id);
                // There is nothing else to do with a signature spell.
                if let Some(zone) = zone.filter(|_| self.is_signature_spell(id)) {
                    self.return_commander(owner, id, zone);
                    continue;
                }
                let Some(zone) = zone else {
                    if self.commander_return_declined.contains(&id) {
                        self.commander_return_declined.retain(|d| *d != id);
                    }
                    continue;
                };
                if self.commander_return_declined.contains(&id) || self.seat_suspends(owner) {
                    continue;
                }
                // A seat nobody asks leaves one that returns by itself; a script
                // speaks for itself.
                let answer = if matches!(self.decider.kind(), DeciderKind::Auto) && self.commander_comes_back(id, zone) {
                    DecisionAnswer::Bool(false)
                } else {
                    self.decider.decide(&Decision::CommanderRedirect { commander: id, would_be: zone })
                };
                if matches!(answer, DecisionAnswer::Bool(true)) {
                    self.return_commander(owner, id, zone);
                } else {
                    self.commander_return_declined.push(id);
                }
            }
        }
    }

    /// Where commander `id` waits on a CR 903.9a choice: its owner's graveyard
    /// or exile, unless already declined there.
    fn commander_return_zone(&self, owner: usize, id: CardId) -> Option<Zone> {
        if self.players[owner].graveyard.iter().any(|c| c.id == id) {
            Some(Zone::Graveyard)
        } else if self.exile.iter().any(|c| c.id == id) {
            Some(Zone::Exile)
        } else {
            None
        }
    }

    /// [`commander_return_zone`](Self::commander_return_zone), or the hand or
    /// library a CR 903.9b offer left the commander in (still there).
    fn pending_return_zone(&self, owner: usize, id: CardId) -> Option<Zone> {
        self.commander_return_zone(owner, id).or_else(|| {
            if !self.commander_redirect_offers.contains(&id) {
                None
            } else if self.players[owner].hand.iter().any(|c| c.id == id) {
                Some(Zone::Hand)
            } else if self.players[owner].library.iter().any(|c| c.id == id) {
                Some(Zone::Library)
            } else {
                None
            }
        })
    }

    /// Pose a prompting owner's CR 903.9a choice once an action has settled —
    /// before anyone acts again, since every action is refused while it is
    /// pending. One commander at a time; the answer's action poses the next.
    pub(crate) fn pose_commander_return(&mut self) {
        if self.pending_decision.is_some() || self.suspend_signal.is_some() || self.is_game_over() {
            return;
        }
        // A 903.9b offer whose card has moved on since lapses.
        if !self.commander_redirect_offers.is_empty() {
            let offers = std::mem::take(&mut self.commander_redirect_offers);
            self.commander_redirect_offers = offers
                .into_iter()
                .filter(|&id| {
                    self.players.iter().position(|p| p.commanders.contains(&id)).is_some_and(|o| {
                        self.players[o].hand.iter().chain(self.players[o].library.iter()).any(|c| c.id == id)
                    })
                })
                .collect();
        }
        for owner in 0..self.players.len() {
            if self.players[owner].commanders.is_empty() || !self.seat_suspends(owner) {
                continue;
            }
            for i in 0..self.players[owner].commanders.len() {
                let commander = self.players[owner].commanders[i];
                if self.commander_return_declined.contains(&commander) {
                    continue;
                }
                if let Some(would_be) = self.pending_return_zone(owner, commander) {
                    self.pending_decision = Some(Box::new(PendingDecision {
                        decision: Decision::CommanderRedirect { commander, would_be },
                        resume: ResumeContext::CommanderReturn { owner, commander },
                    }));
                    return;
                }
            }
        }
    }

    /// Apply the owner's answer to a posed CR 903.9a choice, then finish the
    /// sweep it was part of. A commander that has moved on since is left alone.
    pub(crate) fn resume_commander_return(
        &mut self,
        owner: usize,
        commander: CardId,
        answer: &DecisionAnswer,
    ) -> Result<Vec<GameEvent>, GameError> {
        let DecisionAnswer::Bool(yes) = *answer else {
            return Err(GameError::DecisionAnswerMismatch);
        };
        let mut evs = Vec::new();
        if let Some(zone) = self.pending_return_zone(owner, commander) {
            if matches!(zone, Zone::Hand | Zone::Library) {
                // CR 903.9b — a one-time offer, answered either way.
                self.commander_redirect_offers.retain(|d| *d != commander);
                if yes {
                    self.return_commander(owner, commander, zone);
                }
            } else if yes {
                self.return_commander(owner, commander, zone);
            } else if !self.commander_return_declined.contains(&commander) {
                self.commander_return_declined.push(commander);
            }
        }
        self.check_state_based_actions_into(&mut evs);
        if self.pending_decision.is_none() {
            self.dispatch_triggers_for_events(&evs);
        }
        Ok(evs)
    }

    /// Move commander `id` from `zone` to its owner's command zone.
    /// CR 614.6 — "shuffle it into its owner's library instead" of a
    /// graveyard (Darksteel Colossus, Progenitus). A commander so shuffled
    /// still meets CR 903.9b's library replacement: its owner may put it into
    /// the command zone instead (a prompting owner is asked once the action
    /// settles).
    pub(crate) fn shuffle_into_library_instead(&mut self, card: crate::card::CardInstance) {
        let (owner, id) = (card.owner, card.id);
        self.players[owner].library.push(card);
        let mut rng = self.rng.draw();
        self.players[owner].library.shuffle(&mut rng);
        self.offer_command_zone_from_library(owner, id);
    }

    /// "Put it on the bottom of its owner's library instead" of a graveyard (Wheel of
    /// Sun and Moon, Quintorius), CR 903.9b's offer included.
    pub(crate) fn bottom_of_library_instead(&mut self, card: crate::card::CardInstance) {
        let (owner, id) = (card.owner, card.id);
        self.players[owner].library.push(card);
        self.offer_command_zone_from_library(owner, id);
    }

    fn offer_command_zone_from_library(&mut self, owner: usize, id: CardId) {
        if self.players[owner].commanders.contains(&id)
            && self.resolve_zone_change(id, Zone::Graveyard, Zone::Library) == Zone::Command
        {
            self.return_commander(owner, id, Zone::Library);
        }
    }

    fn return_commander(&mut self, owner: usize, id: CardId, zone: Zone) {
        let card = match zone {
            Zone::Graveyard => Self::take_card(&mut self.players[owner].graveyard, id),
            Zone::Hand => Self::take_card(&mut self.players[owner].hand, id),
            Zone::Library => Self::take_card(&mut self.players[owner].library, id),
            _ => self.take_from_exile(id),
        };
        let Some(mut card) = card else { return };
        if zone == Zone::Graveyard {
            let mut ev = Vec::new();
            self.note_left_graveyard(owner, id, &mut ev);
            self.scratch.pending_cost_events.extend(ev);
        }
        // CR 400.7 — a new object in the command zone, face up (one exiled
        // face down off its library arrived face down, pod seed 818221).
        card.drop_counters_for_zone_change(Zone::Command);
        card.exiled_with = None;
        card.controller = owner;
        card.reveal();
        // CR 712.6a — front face up off the battlefield and the stack, and nothing written on it.
        card.leave_the_stack();
        card.forget_spell_choices();
        self.players[owner].command.push(card);
        self.offboard_keyword_grants = true;
        self.note_commander_to_command_zone(id, owner);
    }
}

impl GameState {
    /// CR 903.9b — a commander a direct push would put into its owner's hand
    /// or library (a countered spell's "instead" zone: Spell Crumple, Memory
    /// Lapse, Remand; Glimpse of Tomorrow's shuffle) may go to the command
    /// zone. `Some(card)` back when it does not, for the caller to place as
    /// it would have.
    pub(crate) fn commander_zone_redirect(
        &mut self,
        card: crate::card::CardInstance,
        from: Zone,
        to: Zone,
    ) -> Option<crate::card::CardInstance> {
        let owner = card.owner;
        if card.is_token || !self.players.get(owner).is_some_and(|p| p.commanders.contains(&card.id)) {
            return Some(card);
        }
        if self.resolve_zone_change(card.id, from, to) != Zone::Command {
            return Some(card);
        }
        let mut card = card;
        let id = card.id;
        card.drop_counters_for_zone_change(Zone::Command);
        card.exiled_with = None;
        card.controller = owner;
        card.reveal();
        // CR 712.6a — front face up off the battlefield and the stack, and nothing written on it.
        card.leave_the_stack();
        card.forget_spell_choices();
        self.players[owner].command.push(card);
        self.offboard_keyword_grants = true;
        self.note_commander_to_command_zone(id, owner);
        None
    }

    /// Put `card` into `seat`'s hand from `from` (not a draw). CR 903.9b — a
    /// commander bound for its owner's hand may go to the command zone
    /// instead; every effect-driven "put into your hand" funnels here.
    pub(crate) fn put_in_hand(&mut self, seat: usize, mut card: crate::card::CardInstance, from: Zone) {
        if from == Zone::Stack {
            card.leave_the_stack();
        }
        let card = if card.owner == seat && self.players[seat].commanders.contains(&card.id) {
            match self.commander_zone_redirect(card, from, Zone::Hand) {
                Some(card) => card,
                None => return,
            }
        } else {
            card
        };
        self.players[seat].hand.push(card);
    }

    /// [`commander_zone_redirect`](Self::commander_zone_redirect) over a batch
    /// a mass move lifted (a hand or graveyard shuffled into a library): the
    /// commanders that go home leave `cards`. Every mass library move funnels
    /// here, so it also sheds the counters a card keeps elsewhere (CR 122.2:
    /// Learn from the Past shuffled a Skullbriar in with its +1/+1 counter).
    pub(crate) fn commander_zone_redirect_all(
        &mut self,
        cards: &mut Vec<crate::card::CardInstance>,
        from: Zone,
        to: Zone,
    ) {
        for c in cards.iter_mut() {
            c.drop_counters_for_zone_change(to);
        }
        let is_commander =
            |g: &Self, c: &crate::card::CardInstance| g.players.get(c.owner).is_some_and(|p| p.commanders.contains(&c.id));
        if !cards.iter().any(|c| is_commander(self, c)) {
            return;
        }
        for c in std::mem::take(cards) {
            if let Some(c) = self.commander_zone_redirect(c, from, to) {
                cards.push(c);
            }
        }
    }
}

