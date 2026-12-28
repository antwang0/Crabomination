//! `Effect::ChooseOneAmong` / `ChooseSomeAmong` — "choose a [card or
//! permanent]" (or N of them) made on resolution (CR 608.2d), not targeted:
//! the chosen run `chosen`, the rest run `other` (Deadly Vanity, Zimone's
//! Hypothesis, Author of Shadows, Haunting Voyage).

use crate::card::CardId;
use crate::decision::PickValue;
use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crate::game::effects::EffectContext;
use crate::game::types::GameEvent;
use crate::game::{GameError, GameState};

/// The pick is something its chooser wants: a friendly body on it (a +1/+1
/// counter, a keyword), a free turn-face-up, a play grant, becoming or
/// minting a copy of it, attaching it, casting it, or returning it to your
/// hand or battlefield.
fn pick_is_gain(e: &Effect) -> bool {
    match e {
        // "One of them", then who gets it (Gilgamesh).
        Effect::WithTargets { body, .. } => match &**body {
            Effect::ChooseOneAmong { chosen, .. } => pick_is_gain(chosen),
            b => pick_is_gain(b),
        },
        Effect::TurnFaceUpFree { .. }
        | Effect::GrantMayPlay { .. }
        | Effect::BecomeCopyOf { .. }
        | Effect::BecomeCopyOfExiledCard { .. }
        | Effect::Assimilate { .. }
        // Banked with the source to cast later (King Narfi's Betrayal).
        | Effect::ExileLinked { .. }
        | Effect::CreateTokenCopyOf { who: PlayerRef::You, .. }
        | Effect::Attach { .. }
        | Effect::AttachAnyNumberTo { .. }
        | Effect::CastWithoutPayingImmediate { .. }
        | Effect::CopyCardAndCastFree { .. }
        | Effect::CopyCardMayCast { .. }
        | Effect::CopyCardsAndCastFreeUpTo { .. }
        | Effect::CopyCardsAndCastFreeTotalMv { .. }
        | Effect::CastImmediateForLife { .. }
        | Effect::CastImmediateAnyManaType { .. }
        // The pick's next hit doubles on a won flip (Desperate Gambit).
        | Effect::CoinFlipDoubleOrPreventNextDamage { .. }
        // "Exile any number of creatures you control, then return them" (Another Round).
        | Effect::ExileAndReturnToOwner { what: Selector::SeparatedPile { chosen: true } } => true,
        // The pick is the model the rest copy (Sakashima's Will): the best one.
        Effect::BecomeCopyOfFor { source: Selector::SeparatedPile { chosen: true }, .. } => true,
        // The pick deals the damage (Crush Underfoot's Giant): the biggest one.
        Effect::DealDamageEqualToPower { source: Selector::SeparatedPile { chosen: true }, .. } => true,
        Effect::Move { to, .. } => matches!(
            to,
            ZoneDest::Hand(PlayerRef::You | PlayerRef::OwnerOfMoved)
                | ZoneDest::Battlefield { controller: PlayerRef::You, .. }
                // Banked with the source to be played later (Esper Valigarmanda).
                | ZoneDest::ExileWithSourceStamp
        ),
        Effect::Seq(v) => v.iter().any(pick_is_gain),
        // "Tap it; when you do, gain control of …" (Nihiloor): the pick buys
        // a steal. X pinned off the pick (Yannik) reads through.
        Effect::WithX { body, .. } => pick_is_gain(body),
        Effect::Reflexive { body } | Effect::ReflexiveTrigger { body } => {
            matches!(
                **body,
                Effect::GainControl { .. }
                    | Effect::GainControlWhileYouControlSource { .. }
                    | Effect::GainControlWhileSourceRemains { .. }
            ) || pick_is_gain(body)
        }
        other => other.prefers_friendly_target(),
    }
}

/// The step a pick body starts with, through an X pinned off the pick
/// (Yannik's `WithX` around its exile).
fn pick_head(e: &Effect) -> &Effect {
    match e {
        Effect::WithX { body, .. } => match &**body {
            Effect::Seq(v) => v.first().unwrap_or(body),
            b => b,
        },
        other => other,
    }
}

impl GameState {
    /// `what`'s cards / permanents, best pick first for `seat`: for a gain the
    /// biggest body then the priciest (`seat`'s own permanents before any
    /// other's); for a harm an opponent's priciest permanent or card (a hand,
    /// a graveyard — not one the resolving `payee` gets back, Neyam), then the
    /// least valuable of the rest.
    fn rank_picks(&self, ids: &[CardId], seat: usize, gain: bool, payee: usize) -> Vec<CardId> {
        let body_and_mv = |id: CardId| -> (i32, u32) {
            match (self.computed_permanent(id), self.battlefield_find(id)) {
                (Some(cp), Some(c)) => (cp.power.saturating_add(cp.toughness), c.definition.cost.cmc()),
                _ => self.find_card_anywhere(id).map_or((0, 0), |c| {
                    let d = &c.definition;
                    (d.power.max(0) + d.toughness.max(0), d.cost.cmc())
                }),
            }
        };
        let mut ranked = ids.to_vec();
        if gain {
            // Stable: equal picks keep resolution order.
            ranked.sort_by_key(|&id| {
                let foreign = self.battlefield_find(id).is_some_and(|c| c.controller != seat);
                (foreign, std::cmp::Reverse(body_and_mv(id)))
            });
        } else {
            ranked.sort_by_key(|&id| {
                let theirs = match self.battlefield_find(id) {
                    Some(c) => (!self.same_team(c.controller, seat)).then_some(c),
                    None => self
                        .find_card_anywhere(id)
                        .filter(|c| !self.same_team(c.owner, seat) && !self.same_team(c.owner, payee)),
                };
                match theirs {
                    Some(c) => (0, std::cmp::Reverse(c.definition.cost.cmc()), (0, 0)),
                    None => {
                        let (body, mv) = body_and_mv(id);
                        (1, std::cmp::Reverse(0), (i64::from(mv), i64::from(body)))
                    }
                }
            });
        }
        ranked
    }

    /// Which way the pick cuts for its chooser. "Choose up to one …, destroy
    /// the rest" (Duneblast) keeps the pick, so it is a gain and none is legal;
    /// an imprint of your own card (Prototype Portal's from hand, Idris's
    /// artifact) banks the best one.
    fn pick_cuts_as_gain(&self, ids: &[CardId], seat: usize, chosen: &Effect) -> (bool, bool) {
        // Bouncing your own permanents is a cost, not a card back (Stormfront Riders, Skyline Savior).
        let first = if let Effect::Seq(v) = chosen { v.first().unwrap_or(chosen) } else { chosen };
        if matches!(first, Effect::Move { to: ZoneDest::Hand(_), .. })
            && ids.iter().all(|id| self.battlefield_find(*id).is_some_and(|c| c.controller == seat))
        {
            return (false, false);
        }
        let keeps = matches!(chosen, Effect::Noop);
        let imprint = matches!(
            pick_head(chosen),
            Effect::ExileTaggedWithSource { .. } | Effect::ExileUntilSourceLeaves { .. }
        )
            && ids.iter().all(|id| match self.battlefield_find(*id) {
                Some(c) => c.controller == seat,
                None => true,
            });
        // Exiling the chooser's own permanents to the source is a price
        // (Mechtitan Core's four), not a bank of cards to cast later.
        let own_fuel = matches!(pick_head(chosen), Effect::ExileLinked { .. })
            && ids.iter().all(|id| self.battlefield_find(*id).is_some_and(|c| c.controller == seat));
        (keeps || imprint || (pick_is_gain(chosen) && !own_fuel), keeps)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose_one_among(
        &mut self,
        what: &Selector,
        chooser: &PlayerRef,
        chosen: &Effect,
        other: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        self.choose_some_among(what, chooser, 1, false, chosen, other, ctx, events, effect)
    }

    /// The shared body: `chooser` picks `n` of `what` (any number to `n` when
    /// `up_to`, or when the pick is a survivor — `chosen` is `Noop`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose_some_among(
        &mut self,
        what: &Selector,
        chooser: &PlayerRef,
        n: usize,
        up_to: bool,
        chosen: &Effect,
        other: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let mut ids: Vec<CardId> = self
            .resolve_selector(what, ctx)
            .into_iter()
            .filter_map(|e| e.as_card_id())
            .collect();
        // CR 303.4f — the host picked for an Aura is one it can enchant (Nomad Mythmaker).
        if let Effect::AttachAuraFromGraveyardTo { aura, host: Selector::SeparatedPile { .. } } = chosen
            && let Some(aura) = self.resolve_selector(aura, ctx).into_iter().find_map(|e| e.as_card_id())
        {
            ids.retain(|&h| !self.attach_hosts_for(aura, Some(h), false, ctx.controller).is_empty());
        }
        // The Aura coming back is attached to one it can enchant (Reins of the Vinesteed).
        if let Effect::ReturnSelfAttachedTo { host: Selector::SeparatedPile { .. } } = chosen
            && let Some(aura) = ctx.source
        {
            ids.retain(|&h| !self.attach_hosts_for(aura, Some(h), false, ctx.controller).is_empty());
        }
        // CR 701.3b — "attach target Aura to another creature": one it isn't on and can enchant (Crown of the Ages).
        if let Effect::Attach { what, to: Selector::SeparatedPile { .. } } = chosen {
            let moved = self.resolve_selector(what, ctx).into_iter().filter_map(|e| e.as_permanent_id());
            let auras: Vec<CardId> =
                moved.filter(|&id| self.battlefield_find(id).is_some_and(crate::game::as_attached::is_aura_now)).collect();
            if !auras.is_empty() {
                ids.retain(|&h| auras.iter().any(|&a| self.aura_can_move_to(a, h)));
            }
        }
        let Some(seat) = self.resolve_player(chooser, ctx) else { return Ok(()) };
        if ids.is_empty() || n == 0 {
            // A resumed pick whose candidates all left while it waited (a
            // "while you control" steal ended under it) has nothing to apply
            // its answer to: spend it, or it leaks into the next ask.
            if matches!(self.scratch.stashed_resolution_answer, Some(crate::decision::DecisionAnswer::Cards(_))) {
                clear_opt_scratch!(self.stashed_resolution_answer);
            }
            return Ok(());
        }
        let source = ctx.source.unwrap_or(CardId(0));
        let candidates: Vec<(CardId, String)> = ids
            .iter()
            .filter_map(|id| self.find_card_anywhere(*id).map(|c| (*id, c.definition.name.to_string())))
            .collect();
        let (mut gain, keeps) = self.pick_cuts_as_gain(&ids, seat, chosen);
        // A gain body pays the resolving controller; an opponent choosing it
        // for them (Neyam Shai Murad's "that player chooses") is choosing
        // what to give away, so it hands over the least.
        if gain && !keeps && !self.same_team(seat, ctx.controller) {
            gain = false;
        }
        let mut default = self.rank_picks(&ids, seat, gain, ctx.controller);
        // What a creature becomes a copy of is the best there is, whoever
        // controls it (Cytoshape). Duels keep their order for the nets.
        if self.commander_game() && matches!(pick_head(chosen), Effect::BecomeCopyOfFor { .. }) {
            let size = |id: &CardId| {
                self.computed_permanent(*id).map_or(0, |cp| cp.power.saturating_add(cp.toughness))
            };
            default.sort_by_key(|id| std::cmp::Reverse(size(id)));
        }
        // Goliath Hatchery draws for the most toxic.
        if let Effect::Draw { amount: crate::effect::Value::TotalToxicOf(_), .. } = chosen {
            default.sort_by_key(|id| std::cmp::Reverse(self.total_toxic(*id)));
        }
        // A survivor pick never spares an opponent's permanent by default.
        if keeps {
            default.retain(|id| self.battlefield_find(*id).is_none_or(|c| c.controller == seat));
        }
        // "Any number" of a harm needs none of the chooser's own (min is 0),
        // and of a gain none of an opponent's (Gix's Command's counters).
        if up_to {
            default.retain(|id| {
                self.battlefield_find(*id).is_none_or(|c| self.same_team(c.controller, seat) == gain)
            });
        }
        // A blink's default skips tokens (they'd cease to exist) and what the
        // chooser doesn't own (it'd return to its owner).
        if matches!(chosen, Effect::ExileAndReturnToOwner { .. }) {
            default.retain(|id| {
                self.battlefield_find(*id).is_none_or(|c| !c.is_token && c.owner == seat)
            });
        }
        default.truncate(n);
        // A forced pick asks for at least one (as many as there are, to `n`),
        // so a bot answering a harm gives up its least valuable, not nothing.
        let min = if keeps || up_to { 0 } else { n.min(ids.len()) as u32 };
        let value = if gain { PickValue::Gain } else { PickValue::Cost };
        let prompt = if n == 1 { "Choose one.".to_string() } else { format!("Choose {n}.") };
        let picked = if self.seat_prompts(seat) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto) {
            self.ask_seat_cards(seat, prompt, source, candidates, min, n as u32, value, effect)
        } else {
            Some(default.clone())
        };
        let Some(mut picked) = picked else { return Ok(()) };
        picked.dedup();
        // A short forced answer is topped up from the default pick.
        for id in default {
            if picked.len() >= min as usize {
                break;
            }
            if !picked.contains(&id) {
                picked.push(id);
            }
        }
        let rest: Vec<CardId> = ids.into_iter().filter(|id| !picked.contains(id)).collect();
        if picked.is_empty() && !keeps && !up_to {
            return Ok(());
        }
        self.separated_piles = (picked, rest);
        self.run_piles_then_clear(chosen, other, ctx, events)
    }

    /// The front of a transformed permanent (CR 707.8a), as it is or last was.
    pub(super) fn other_face_of(&self, id: CardId) -> Option<std::sync::Arc<crate::card::CardDefinition>> {
        self.source_or_last_known(id).filter(|c| c.transformed).and_then(|c| c.front_face.clone())
    }

    /// [`Self::give_other_face`] for every token just made copying `source`.
    pub(super) fn copy_faces_of(&mut self, source: CardId, minted: &[CardId]) {
        if let Some(front) = self.other_face_of(source) {
            for &token in minted {
                self.give_other_face(token, Some(&front));
            }
        }
    }

    pub(super) fn give_other_face(&mut self, token: CardId, front: Option<&std::sync::Arc<crate::card::CardDefinition>>) {
        if let Some(front) = front
            && let Some(c) = self.battlefield_find_mut(token)
        {
            c.copy_shows_back(front.clone());
        }
    }

    /// CR 702.164b — a creature's total toxic value.
    pub(super) fn total_toxic(&self, id: CardId) -> i32 {
        self.computed_permanent(id).map_or(0, |c| {
            c.keywords().iter().map(|k| if let crate::card::Keyword::Toxic(n) = k { *n as i32 } else { 0 }).sum()
        })
    }

    /// `Effect::ExchangeGreatest` — each of the two players' greatest-mana-value
    /// `filter` permanent; its controller picks among ties (Juxtapose).
    pub(super) fn exchange_greatest(
        &mut self,
        with: &PlayerRef,
        filter: &crate::card::SelectionRequirement,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let Some(them) = self.resolve_player(with, ctx).filter(|&q| q != me) else { return Ok(()) };
        let mut cursor = 0;
        let mut pair = [CardId(0); 2];
        for (slot, seat) in [me, them].into_iter().enumerate() {
            let mine: Vec<(CardId, u32)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat && self.evaluate_requirement_static_on(filter, c, me, ctx.source))
                .map(|c| (c.id, c.definition.cost.cmc()))
                .collect();
            let Some(top) = mine.iter().map(|m| m.1).max() else { return Ok(()) };
            let tied: Vec<CardId> = mine.iter().filter(|m| m.1 == top).map(|m| m.0).collect();
            // The least of them is the one to give away.
            let default = self.rank_picks(&tied, seat, false, seat);
            pair[slot] = if let [only] = tied[..] {
                only
            } else {
                let candidates = tied
                    .iter()
                    .filter_map(|id| self.battlefield_find(*id).map(|c| (*id, c.definition.name.to_string())))
                    .collect();
                let Some(pick) = self.ask_seat_cards_logged(
                    &mut cursor,
                    seat,
                    "Choose which of your greatest to exchange".into(),
                    ctx.source.unwrap_or(CardId(0)),
                    candidates,
                    1,
                    1,
                    PickValue::Cost,
                    effect,
                    default.first().copied().into_iter().collect(),
                ) else {
                    return Ok(());
                };
                pick.first().copied().unwrap_or(tied[0])
            };
        }
        self.clear_answer_log();
        self.layer_control(pair[0], them, None);
        self.layer_control(pair[1], me, None);
        Ok(())
    }

    /// `Effect::ChoosePerDistinctPower` — the controller picks, power by power
    /// (lowest first), one permanent of each power, or with `up_to` may pass
    /// on a power. Every pick is asked before the piles run; a power with one
    /// candidate is no choice unless it may be passed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose_per_distinct_power(
        &mut self,
        filter: &crate::card::SelectionRequirement,
        up_to: bool,
        chosen: &Effect,
        other: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        use crate::game::types::Target;
        let p = ctx.controller;
        let mut cands: Vec<(CardId, i32, bool, u32, i32)> = self
            .battlefield
            .iter()
            .filter(|c| self.evaluate_requirement_on_card(filter, c, p))
            .map(|c| {
                let (pw, tg) =
                    self.computed_permanent(c.id).map(|cp| (cp.power, cp.toughness)).unwrap_or((c.power(), c.toughness()));
                (c.id, pw, c.controller == p, c.definition.cost.cmc(), tg)
            })
            .collect();
        // Per power, the headless pick first: own before theirs, own highest
        // value first, theirs lowest first.
        cands.sort_by(|a, b| {
            a.1.cmp(&b.1).then(b.2.cmp(&a.2)).then_with(|| {
                if a.2 { (b.3, b.4).cmp(&(a.3, a.4)) } else { (a.3, a.4).cmp(&(b.3, b.4)) }
            })
        });
        let asks = self.seat_prompts(p) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto);
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut picked: Vec<CardId> = Vec::new();
        let mut i = 0;
        while i < cands.len() {
            let power = cands[i].1;
            let group: Vec<(CardId, bool)> =
                cands[i..].iter().take_while(|c| c.1 == power).map(|c| (c.0, c.2)).collect();
            i += group.len();
            let headless = if up_to { group.first().filter(|g| g.1).map(|g| g.0) } else { group.first().map(|g| g.0) };
            if !asks || (group.len() == 1 && !up_to) {
                picked.extend(headless);
                continue;
            }
            let legal: Vec<Target> = group.iter().map(|g| Target::Permanent(g.0)).collect();
            let Some(pick) = self.ask_seat_target_maybe_logged(
                &mut cursor,
                p,
                format!("Choose a creature with power {power}"),
                source,
                legal,
                effect,
                up_to,
            ) else {
                return Ok(());
            };
            if let Some(Target::Permanent(id)) = pick {
                picked.push(id);
            }
        }
        self.clear_answer_log();
        let rest: Vec<CardId> = cands.iter().map(|c| c.0).filter(|id| !picked.contains(id)).collect();
        self.separated_piles = (picked, rest);
        self.run_piles_then_clear(chosen, other, ctx, events)
    }

    /// `Effect::ChoosePerManaValue` — the controller picks, value by value,
    /// one of `what` with that mana value (or with `up_to` may pass). Every
    /// pick is asked before the piles run. Headless: the best per value.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose_per_mana_value(
        &mut self,
        what: &Selector,
        values: &[u32],
        up_to: bool,
        chosen: &Effect,
        other: &Effect,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let ids: Vec<CardId> = self.resolve_selector(what, ctx).into_iter().filter_map(|e| e.as_card_id()).collect();
        let (gain, _) = self.pick_cuts_as_gain(&ids, p, chosen);
        let ranked: Vec<(CardId, u32, String)> = self
            .rank_picks(&ids, p, gain, p)
            .into_iter()
            .filter_map(|id| self.find_card_anywhere(id).map(|c| (id, c.definition.cost.cmc(), c.definition.name.to_string())))
            .collect();
        let asks = self.seat_prompts(p) || !matches!(self.decider.kind(), crate::decision::DeciderKind::Auto);
        let value = if gain { PickValue::Gain } else { PickValue::Cost };
        let source = ctx.source.unwrap_or(CardId(0));
        let mut cursor = 0;
        let mut picked: Vec<CardId> = Vec::new();
        for &v in values {
            let group: Vec<(CardId, String)> =
                ranked.iter().filter(|c| c.1 == v && !picked.contains(&c.0)).map(|c| (c.0, c.2.clone())).collect();
            let Some(&(headless, _)) = group.first() else { continue };
            if !asks || (group.len() == 1 && !up_to) {
                picked.push(headless);
                continue;
            }
            let min = u32::from(!up_to);
            let Some(pick) = self.ask_seat_cards_logged(
                &mut cursor,
                p,
                format!("Choose a card with mana value {v}"),
                source,
                group,
                min,
                1,
                value,
                effect,
                vec![headless],
            ) else {
                return Ok(());
            };
            picked.extend(pick.first().copied().or((!up_to).then_some(headless)));
        }
        self.clear_answer_log();
        let rest: Vec<CardId> = ids.into_iter().filter(|id| !picked.contains(id)).collect();
        self.separated_piles = (picked, rest);
        self.run_piles_then_clear(chosen, other, ctx, events)
    }
}
