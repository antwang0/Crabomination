//! Planeswalker Party's loyalty-ability rules (CR 606): Oath of Teferi's
//! "twice each turn", the copy grants of Jaya's Phoenix, Leori and Repeated
//! Reverberation, Teyo's temporary attack direction and Guff Rewrites
//! History's shuffle-in-and-recast.

use crate::card::{CardId, PlaneswalkerSubtype};
use crate::effect::StaticEffect;
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::GameEvent;
use crate::player::LoyaltyCopyGrant;

impl GameState {
    /// CR 606.3 — Oath of Teferi: `p` controls a permanent letting its
    /// planeswalkers activate loyalty abilities twice each turn.
    pub(crate) fn loyalty_twice_each_turn_for(&self, p: usize) -> bool {
        self.loyalty_twice_granted_this_turn(p) || self.battlefield.iter().any(|c| {
            c.controller == p
                && self.live_statics(c)
                    .iter()
                    .any(|sa| matches!(sa.effect, StaticEffect::LoyaltyAbilitiesTwiceEachTurn))
        })
    }

    pub(crate) fn grant_loyalty_copies(
        &mut self,
        p: usize,
        copies: u32,
        subtype: Option<PlaneswalkerSubtype>,
        once: bool,
    ) {
        self.players[p].loyalty_copy_grants.push(LoyaltyCopyGrant { copies, subtype, once, linked: None, x_ability: false, min_mana: 0 });
    }

    /// Leori — "choose a planeswalker type": `p` picks among the types of
    /// their planeswalkers on the battlefield and in hand, offered most
    /// common first (ties to the first seen), so a seat taking the first
    /// offer copies the type it can use most.
    pub(crate) fn grant_loyalty_copies_of_chosen_type(&mut self, p: usize, effect: &crate::effect::Effect, ctx: &EffectContext) {
        let mut tally: Vec<(PlaneswalkerSubtype, u32)> = Vec::new();
        let hand = self.players[p].hand.iter().map(|c| &c.definition);
        let board = self.battlefield.iter().filter(|c| c.controller == p).map(|c| &c.definition);
        for def in board.chain(hand).filter(|d| d.is_planeswalker()) {
            for t in &def.subtypes.planeswalker_subtypes {
                match tally.iter_mut().find(|(k, _)| k == t) {
                    Some((_, n)) => *n += 1,
                    None => tally.push((*t, 1)),
                }
            }
        }
        if tally.is_empty() {
            return;
        }
        tally.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let texts = tally.iter().map(|(t, _)| format!("{t:?}")).collect();
        let source = ctx.source.unwrap_or(CardId(0));
        let Some(i) = self.ask_controller_mode(p, source, texts, effect) else { return };
        let pick = tally[i.min(tally.len() - 1)].0;
        self.grant_loyalty_copies(p, 1, Some(pick), false);
    }

    /// The ability at the top of the first `depth` stack items is copied `n` times: a triggered ability
    /// of `source`'s above it, so the copies resolve first and may be given new
    /// targets (CR 707.10c).
    fn push_copy_trigger_of(&mut self, depth: usize, p: usize, source: CardId, n: u32) {
        let Some(crate::game::types::StackItem::Trigger { ability_id, .. }) =
            depth.checked_sub(1).and_then(|i| self.stack.get(i))
        else {
            return;
        };
        let effect = crate::effect::Effect::CopyAbility {
            what: crate::effect::Selector::ExactObjects(vec![CardId(*ability_id)]),
            times: crate::effect::Value::Const(n as i32),
        };
        self.push_stack(crate::game::TriggerPush::new(source, p, effect).build());
    }

    /// Called as `source`'s loyalty ability goes on the stack: trigger the
    /// copies `p`'s grants owe it, and spend the one-shot grants that applied.
    pub(crate) fn copy_loyalty_ability_for_grants(&mut self, p: usize, source: CardId) {
        // Rowan's Talent: each Aura of `p`'s on this planeswalker copies it.
        let ability = self.stack.len();
        let auras: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && c.attached_to == Some(source))
            .flat_map(|c| self.live_statics(c).iter().map(move |sa| (c.id, sa)))
            .filter(|(_, sa)| matches!(sa.effect, StaticEffect::CopyAttachedPlaneswalkerLoyaltyAbilities))
            .map(|(id, _)| id)
            .collect();
        for aura in auras {
            for _ in 0..self.trigger_fires(p, aura) {
                self.push_copy_trigger_of(ability, p, aura, 1);
            }
        }
        if self.players[p].loyalty_copy_grants.is_empty() {
            return;
        }
        let types: Vec<PlaneswalkerSubtype> = self
            .battlefield_find(source)
            .map(|c| c.definition.subtypes.planeswalker_subtypes.clone())
            .unwrap_or_default();
        let applies = |g: &LoyaltyCopyGrant| !g.x_ability && g.min_mana == 0 && g.subtype.is_none_or(|t| types.contains(&t));
        let copies: u32 =
            self.players[p].loyalty_copy_grants.iter().filter(|g| applies(g)).map(|g| g.copies).sum();
        if copies == 0 {
            return;
        }
        // A linked grant's spell rider was the same "when you next": it is
        // spent with the grant (Repeated Reverberation).
        let linked: Vec<CardId> = self.players[p]
            .loyalty_copy_grants
            .iter()
            .filter(|g| g.once && applies(g))
            .filter_map(|g| g.linked)
            .collect();
        self.players[p].loyalty_copy_grants.retain(|g| !(g.once && applies(g)));
        if !linked.is_empty() {
            self.delayed_triggers.retain(|dt| {
                !(dt.controller == p
                    && linked.contains(&dt.source)
                    && matches!(dt.kind, crate::game::types::DelayedKind::YourNextInstantSorceryCastThisTurn))
            });
        }
        self.push_copy_trigger_of(ability, p, source, copies);
    }

    /// Magus Lucea Kane — called as an activated ability with {X} in its
    /// activation cost goes on the stack: push the copy a "when you next
    /// activate an ability with {X}" grant owes it, spend the grant and its
    /// linked spell rider.
    pub(crate) fn copy_x_ability_for_grants(&mut self, depth: usize, p: usize, source: CardId) {
        if !self.players[p].loyalty_copy_grants.iter().any(|g| g.x_ability) {
            return;
        }
        let copies: u32 = self.players[p].loyalty_copy_grants.iter().filter(|g| g.x_ability).map(|g| g.copies).sum();
        let linked: Vec<CardId> =
            self.players[p].loyalty_copy_grants.iter().filter(|g| g.x_ability).filter_map(|g| g.linked).collect();
        self.players[p].loyalty_copy_grants.retain(|g| !g.x_ability);
        if !linked.is_empty() {
            self.delayed_triggers.retain(|dt| {
                !(dt.controller == p
                    && linked.contains(&dt.source)
                    && matches!(dt.kind, crate::game::types::DelayedKind::YourNextSpellMatchingThisTurn(_)))
            });
        }
        self.push_copy_trigger_of(depth, p, source, copies);
    }

    /// Dynaheir, Invoker Adept — an ability paid with `spent` mana went on the
    /// stack: a "when you next activate an ability … by spending N or more
    /// mana" grant it meets copies it and is spent.
    pub(crate) fn copy_costly_ability_for_grants(&mut self, depth: usize, p: usize, source: CardId, spent: u32) {
        let Some(pl) = self.players.get(p) else { return };
        if !pl.loyalty_copy_grants.iter().any(|g| g.min_mana > 0 && spent >= g.min_mana) {
            return;
        }
        let copies: u32 = pl.loyalty_copy_grants.iter().filter(|g| g.min_mana > 0 && spent >= g.min_mana).map(|g| g.copies).sum();
        self.players[p].loyalty_copy_grants.retain(|g| !(g.min_mana > 0 && spent >= g.min_mana));
        self.push_copy_trigger_of(depth, p, source, copies);
    }

    /// Teyo's −2: pick left (mode 0) or right (mode 1) until `ctx.controller`'s
    /// next turn; a prompting seat's pick is `attack_direction_pick`.
    pub(crate) fn choose_attack_direction_until_next_turn(&mut self, ctx: &EffectContext) {
        use crate::decision::{Decision, DecisionAnswer};
        let right = if let Some(i) = self.person_picks_direction(ctx) {
            i == 1
        } else if self.seat_prompts(ctx.controller) {
            self.attack_direction_pick(ctx.controller) == 1
        } else {
            matches!(
                self.decider.decide(&Decision::ChooseMode {
                    source: ctx.source.unwrap_or(CardId(0)),
                    num_modes: 2,
                    mode_texts: vec!["Left".into(), "Right".into()],
                }),
                DecisionAnswer::Mode(1)
            )
        };
        let step = if right { -1 } else { 1 };
        self.temporary_attack_direction = Some((step, ctx.controller));
    }

    /// Guff Rewrites History: each permanent's owner shuffles it into their
    /// library; each player who controlled one reveals from the top until a
    /// nonland card, bottoms the rest in a random order and may cast that
    /// card free.
    pub(crate) fn shuffle_in_then_cast_from_top_free(
        &mut self,
        ids: &[CardId],
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        use crate::card::SelectionRequirement as R;
        use crate::effect::{Effect, PlayerRef, Selector, ZoneDest};
        let mut controllers: Vec<usize> = Vec::new();
        for &id in ids {
            let Some(c) = self.battlefield_find(id) else { continue };
            let (controller, owner) = (c.controller, c.owner);
            if !controllers.contains(&controller) {
                controllers.push(controller);
            }
            self.move_card_to(id, &ZoneDest::Library { who: PlayerRef::Seat(owner), pos: crate::effect::LibraryPosition::Top }, ctx, events);
            let _ = self.run_effect(&Effect::ShuffleLibrary { who: PlayerRef::Seat(owner) }, ctx, events);
        }
        for p in controllers {
            let pctx = EffectContext { controller: p, ..ctx.clone() };
            let mine = |f: R| Selector::ExiledThisResolution { filter: f.and(R::OwnedByYou) };
            let _ = self.run_cast_unasked(
                &Effect::Seq(vec![
                    Effect::ExileTopUntilNonland { who: PlayerRef::You },
                    Effect::CastWithoutPayingImmediate {
                        what: mine(R::Nonland),
                        source_zone: crate::card::Zone::Exile,
                        exile_after: false,
                        copy: false,
                        reduce_generic: 0,
                        pay_own_cost: false,
                    },
                    Effect::Move {
                        what: mine(R::Land),
                        to: ZoneDest::Library { who: PlayerRef::You, pos: crate::effect::LibraryPosition::Bottom },
                    },
                ]),
                &pctx,
                events,
            );
        }
    }
}
