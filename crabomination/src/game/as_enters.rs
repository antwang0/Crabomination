//! CR 614.12 — the "as this permanent enters" replacements, and the one
//! funnel every battlefield entry runs them through.
//!
//! CR 614.12a makes the choice before the permanent enters, so appliers run
//! inside the battlefield hop, not off an `EntersBattlefield` trigger. All
//! four hops — cast (`stack.rs`), universal move (`effects/movement.rs`),
//! land drop (`actions.rs::play_land`), token mint
//! (`mod.rs::mint_token_with_counters`) — go through this funnel; before it,
//! each applier was wired to a different subset (a reanimated Corrupted
//! Shapeshifter chose no body, a played Cavern of Souls named no type).

use crate::card::CardId;
use crate::game::GameState;

impl GameState {
    /// CR 614.12 — apply every as-enters replacement that asks a question or
    /// rewrites the entering permanent's characteristics, in one order, from
    /// one place. Called by all four battlefield-entry paths.
    ///
    /// Order: the free-form `as_enters_effect` first, then the two mode
    /// pickers (they only rewrite the permanent's own line).
    ///
    /// Not here: `enters_as_copy` (CR 707.2), which needs the controller and
    /// an event sink. The mint, land drop (Vesuva) and universal move (Clone)
    /// apply it before this funnel; the cast path after.
    #[doc(hidden)] // reachable from the out-of-crate test suite, like `actions`/`stack`
    pub fn apply_as_enters_replacements(&mut self, card_id: CardId) {
        if self.has_as_enters_replacement(card_id) {
            self.apply_as_enters_effect(card_id);
            self.apply_as_enters_mode_pickers(card_id);
        }
        self.apply_unleash(card_id);
        self.apply_riot(card_id);
        self.apply_matching_enters_with(card_id);
    }

    /// CR 614.12 — each `StaticEffect::MatchingEntersWith` of the entrant's
    /// controller whose filter it matches runs its effect on it, in
    /// battlefield order. Behind the ETB-counter lane, clear on almost every
    /// board.
    fn apply_matching_enters_with(&mut self, card_id: CardId) {
        use crate::effect::StaticEffect;
        if !self.battlefield.has_etb_counter_static() {
            return;
        }
        let Some(ctrl) = self.battlefield.find_by_id(card_id).map(|c| c.controller) else { return };
        let target = crate::game::Target::Permanent(card_id);
        let mut runs = Vec::new();
        for src in &self.battlefield {
            if src.controller != ctrl || src.id == card_id {
                continue;
            }
            for sa in &src.definition.static_abilities {
                let Some(StaticEffect::MatchingEntersWith { filter, effect }) = self.active_static(&sa.effect, src)
                else {
                    continue;
                };
                if self.evaluate_requirement_static(filter, &target, ctrl, Some(src.id)) {
                    runs.push((src.id, (**effect).clone()));
                }
            }
        }
        for (src, effect) in runs {
            let mut ctx = crate::game::effects::EffectContext::for_ability(src, ctrl, Some(target.clone()));
            ctx.targets = vec![target.clone()];
            if let Ok(events) = self.resolve_as_enters_driven(&effect, &ctx)
                && !events.is_empty()
            {
                self.scratch.pending_cost_events.extend(events);
            }
        }
    }

    /// How many instances of `kw` the entering permanent has, printed or
    /// granted by a static already in effect (CR 614.12). The computed read
    /// only runs for a permanent that prints it or while a grant is in scope.
    fn entering_keyword_count(&self, card_id: CardId, kw: &crate::card::Keyword) -> usize {
        use crate::card::KeywordSlice;
        let Some(c) = self.battlefield.find_by_id(card_id) else { return 0 };
        if !c.definition.keywords.has_kw(kw) && !self.keyword_grant_in_scope(|k| k == kw) {
            return 0;
        }
        self.computed_permanent(card_id).map_or(0, |cp| cp.keywords().iter().filter(|k| *k == kw).count())
    }

    /// Ask `decision` of `seat` off the stack, as `drive_suspensions` does: a
    /// person through `rehearsal.rs`; a bot has nowhere to park it, so its
    /// policy answers.
    pub(crate) fn ask_entering(&mut self, seat: usize, decision: &crate::decision::Decision) -> crate::decision::DecisionAnswer {
        if let Some(answer) = self.rehearsed_answer(seat, decision) {
            return answer;
        }
        if self.seat_prompts(seat) {
            crate::server::bot::decide_pending_policy(
                self,
                seat,
                &crate::server::bot::EvalWeights::default(),
                decision,
                false,
            )
        } else {
            self.decider.decide(decision)
        }
    }

    /// CR 702.98a — unleash, asked before the permanent enters (614.12a). A
    /// yes rides `pending_etb_counters`, which every entry path places with
    /// its other entering counters.
    fn apply_unleash(&mut self, card_id: CardId) {
        let Some(ctrl) = self.battlefield.find_by_id(card_id).map(|c| c.controller) else { return };
        if self.entering_keyword_count(card_id, &crate::card::Keyword::Unleash) == 0 {
            return;
        }
        let decision = crate::decision::Decision::OptionalTrigger {
            source: card_id,
            description: "Unleash — enter with a +1/+1 counter?".into(),
            kind: crate::decision::OptionalKind::FreeUpside,
        };
        if matches!(self.ask_entering(ctrl, &decision), crate::decision::DecisionAnswer::Bool(true))
            && let Some(c) = self.battlefield.find_by_id_mut(card_id)
        {
            c.pending_etb_counters.push((crate::card::CounterType::PlusOnePlusOne, 1));
        }
    }

    /// CR 702.136a — riot: a +1/+1 counter (riding `pending_etb_counters`)
    /// or haste for as long as it stays on the battlefield, once per instance
    /// (702.136b). Mode 0 is haste, mode 1 the counter.
    fn apply_riot(&mut self, card_id: CardId) {
        use crate::card::Keyword;
        let Some(ctrl) = self.battlefield.find_by_id(card_id).map(|c| c.controller) else { return };
        // Riot a funding mana gave the spell (Domri, Chaos Bringer) rides the
        // pending grants rather than the definition; take it here, so the
        // keyword isn't granted again once it has entered.
        let mut granted = 0;
        if self.pending_etb_keyword_grants.iter().any(|(id, kw, _)| *id == card_id && *kw == Keyword::Riot) {
            let before = self.pending_etb_keyword_grants.len();
            self.pending_etb_keyword_grants.retain(|(id, kw, _)| !(*id == card_id && *kw == Keyword::Riot));
            granted = before - self.pending_etb_keyword_grants.len();
        }
        for _ in 0..self.entering_keyword_count(card_id, &Keyword::Riot) + granted {
            let named = self.person_picks_option(ctrl, Some(card_id), "Riot", 2, || vec!["Haste".into(), "+1/+1 counter".into()]);
            let counter = if let Some(i) = named {
                i == 1
            } else if self.seat_prompts(ctrl) {
                !self.riot_prefers_haste(card_id, ctrl)
            } else {
                let decision = crate::decision::Decision::ChooseMode {
                    source: card_id,
                    num_modes: 2,
                    mode_texts: vec!["Haste".into(), "+1/+1 counter".into()],
                };
                matches!(self.decider.decide(&decision), crate::decision::DecisionAnswer::Mode(1))
            };
            if counter {
                if let Some(c) = self.battlefield.find_by_id_mut(card_id) {
                    c.pending_etb_counters.push((crate::card::CounterType::PlusOnePlusOne, 1));
                }
            } else {
                let ctx = crate::game::effects::EffectContext::for_ability(card_id, ctrl, None);
                let haste = crate::effect::Effect::GrantKeyword {
                    what: crate::effect::Selector::This,
                    keyword: Keyword::Haste,
                    duration: crate::effect::Duration::Permanent,
                };
                let _ = self.resolve_as_enters_driven(&haste, &ctx);
            }
        }
    }

    /// A seat's riot pick: haste only when it can still attack with the
    /// creature this turn and needs the haste to.
    fn riot_prefers_haste(&self, card_id: CardId, ctrl: usize) -> bool {
        use crate::game::types::TurnStep;
        self.on_active_team(ctrl)
            && self.step < TurnStep::DeclareAttackers
            && self.battlefield.find_by_id(card_id).is_some_and(|c| {
                c.summoning_sick
                    && !c.has_keyword(&crate::card::Keyword::Haste)
                    && self.computed_permanent(card_id).is_some_and(|cp| cp.power > 0 && !cp.keywords().contains(&crate::card::Keyword::Haste))
            })
    }

    /// A prompting seat's `enters_as_choice` body (Primal Clay, Corrupted
    /// Shapeshifter), read statically — a probe can't run mid-entry: power
    /// (none with defender, more with evasion) plus toughness, which counts
    /// double while the opponents' creatures could kill the seat. Ties keep
    /// the earlier mode.
    pub(crate) fn entering_body_pick(&self, seat: usize, modes: &[crate::card::EntersChoiceMode]) -> usize {
        use crate::card::Keyword;
        let threat: i32 = self
            .battlefield
            .iter()
            .filter(|c| !self.same_team(c.controller, seat) && self.players.get(c.controller).is_some_and(|p| p.is_alive()))
            .filter_map(|c| self.computed_permanent_on(c))
            .filter(|cp| cp.card_types().contains(&crate::card::CardType::Creature))
            .map(|cp| cp.power.clamp(0, 1_000))
            .fold(0, i32::saturating_add);
        let pressed = self.players.get(seat).is_some_and(|p| threat >= p.life);
        let score = |m: &crate::card::EntersChoiceMode| {
            let has = |k: Keyword| m.keywords.contains(&k);
            let (p, t) = (m.power.max(0), m.toughness.max(0));
            let offence = if has(Keyword::Defender) {
                0
            } else {
                p * if has(Keyword::Flying) || has(Keyword::Menace) || has(Keyword::Trample) { 3 } else { 2 }
            };
            let vigilance = if has(Keyword::Vigilance) { t / 2 } else { 0 };
            offence + t * if pressed { 2 } else { 1 } + vigilance
        };
        let mut best = 0;
        for (i, m) in modes.iter().enumerate().skip(1) {
            if score(m) > score(&modes[best]) {
                best = i;
            }
        }
        best
    }

    /// One battlefield lookup answering "does any of the three appliers have
    /// anything to do?". Every entry path calls the funnel and almost no
    /// permanent carries one of these, so the negative is the hot case and it
    /// costs one lookup rather than three. CR 614.12 / 113.10b: they are the
    /// entrant's own abilities, so one entering stripped (a shockland or
    /// Cavern of Souls under Blood Moon, Metallic Mimic under Humility) has none.
    fn has_as_enters_replacement(&self, card_id: CardId) -> bool {
        self.battlefield.find_by_id(card_id).is_some_and(|c| {
            c.definition.as_enters_effect.is_some()
                || c.definition.enters_as_choice.is_some()
                || c.definition.enter_modes.is_some()
        }) && !self.lost_all_abilities(card_id)
    }

    /// The two mode pickers, which never suspend: a prompting seat's body pick
    /// is [`entering_body_pick`](Self::entering_body_pick); `enter_modes` (the
    /// Siege cycle) takes the decider's answer, mode 0 for a prompting seat. Split out so the land drop can run them *after* its
    /// `as_enters_effect` resumes.
    pub(crate) fn apply_as_enters_mode_pickers(&mut self, card_id: CardId) {
        self.apply_enters_as_choice(card_id);
        self.apply_enters_mode_choice(card_id);
    }

    /// CR 614.12a on the land drop: as [`apply_as_enters_replacements`], but
    /// the free-form replacement's ask is left in `suspend_signal` rather than
    /// driven through the decider. Returns `true` when it suspended, in which
    /// case the caller owns parking it — the mode pickers have not run and
    /// the entry is unfinished. Only the land drop needs this: it has no
    /// stack item to park on and cannot be replayed (the drop is spent).
    pub(crate) fn apply_as_enters_replacements_suspending(&mut self, card_id: CardId) -> bool {
        if !self.has_as_enters_replacement(card_id) {
            return false;
        }
        self.apply_as_enters_effect_suspending(card_id);
        if self.suspend_signal.is_some() {
            return true;
        }
        self.apply_as_enters_mode_pickers(card_id);
        false
    }
}

#[cfg(test)]
mod tests {
    use crate::decision::DecisionAnswer;

    /// CR 614.12 — an as-enters replacement applied off the stack (a
    /// state-based move while a vote waits on its next voter) resolves on its
    /// own answer channel: the parked vote's ballot is still there after.
    #[test]
    fn cr_614_12_off_stack_as_enters_keeps_a_parked_resolutions_answers() {
        let mut g = crate::game::multi_player_game(3);
        let cavern = g.add_card_to_battlefield(0, crate::catalog::cavern_of_souls());
        g.scratch.resolution_answer_log = vec![DecisionAnswer::Amount(0)];
        g.apply_as_enters_replacements(cavern);
        assert_eq!(g.scratch.resolution_answer_log, vec![DecisionAnswer::Amount(0)]);
    }
}
