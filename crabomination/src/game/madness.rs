//! CR 702.35a — madness's second half is a triggered ability: "When this card is
//! exiled this way, its owner may cast it by paying [cost] rather than paying its
//! mana cost. If that player doesn't, they put this card into their graveyard."
//! A Commander game puts it on the stack once the discard's own resolution (or
//! the cast it paid for) is done; a duel keeps the in-place offer
//! (`offer_madness_cast`) until the frozen 2-player pools' next net retrain.

use super::GameState;
use super::types::{GameEvent, Target, TriggerCandidate};
use crate::card::CardId;
use crate::decision::{OptionalKind, PayFor};
use crate::effect::Effect;
use crate::game::effects::EffectContext;
use crate::mana::ManaCost;

impl GameState {
    /// One trigger per discard in `events` whose card madness exiled.
    pub(crate) fn madness_candidates(&self, events: &[GameEvent]) -> Vec<TriggerCandidate> {
        let mut out = Vec::new();
        if !self.commander_game() {
            return out;
        }
        for ev in events {
            let GameEvent::CardDiscarded { player, card_id } = ev else { continue };
            let Some(card) = self.exile.iter().find(|c| c.id == *card_id) else { continue };
            let Some((cost, life)) = self.madness_offer(*player, card) else { continue };
            out.push(TriggerCandidate {
                actor: None,
                source: *card_id,
                effect: Effect::MadnessCast { cost, life },
                controller: *player,
                filter: None,
                subject: None,
                event_amount: 0,
                triggered_by_leave: None,
                triggered_by_etb: false,
                triggered_by_death: false,
                triggered_by_attack: false,
                triggered_by_land_entry: false,
                triggered_by_face_up: false,
                triggered_by_draw: false,
                lifegain_player: None,
                damaged_creature_controller: None,
                from_mana_ability: false,
            });
        }
        out
    }

    /// The madness cost `p` may cast `card` for, printed or granted, and the life
    /// it adds.
    pub(crate) fn madness_offer(&self, p: usize, card: &crate::card::CardInstance) -> Option<(ManaCost, u32)> {
        match card.definition.madness_cost() {
            Some(cost) => Some((cost.clone(), card.definition.madness_life_cost)),
            None => self.granted_madness(p, card).map(|cost| (cost, 0)),
        }
    }

    /// [`Effect::MadnessCast`] resolving for the exiled `ctx.source`.
    pub(crate) fn resolve_madness_cast(
        &mut self,
        cost: &ManaCost,
        life: u32,
        ctx: &EffectContext,
        effect: &Effect,
        events: &mut Vec<GameEvent>,
    ) {
        let p = ctx.controller;
        let Some(id) = ctx.source else { return };
        let Some(spell) = self.exile.iter().find(|c| c.id == id).cloned() else { return };
        let cast = if self.seat_prompts(p) {
            let mut cursor = 0;
            let label = format!("Cast {} for its madness cost {}?", spell.definition.name, cost.summary());
            let kind = OptionalKind::PayMana { cost: Some(cost.clone()), purpose: PayFor::Payoff };
            let Some(yes) = self.ask_seat_bool(&mut cursor, p, label, id, effect, kind) else { return };
            if yes {
                let Some(target) = self.ask_free_cast_target(&mut cursor, &spell, p, effect) else { return };
                self.clear_answer_log();
                let x = self.madness_x(p, cost);
                self.cast_for_madness(p, id, cost, life, x, target, events)
            } else {
                self.clear_answer_log();
                false
            }
        } else {
            self.offer_madness_cast(p, id, cost, life, events)
        };
        // CR 702.35a — not cast: into the graveyard (CR 614.6 redirects apply).
        if !cast && let Some(card) = self.take_from_exile(id) {
            self.route_to_graveyard(card, events);
        }
    }

    /// CR 107.3 — a madness {X} cost (From Under the Floorboards): X is the
    /// largest value the payer can afford.
    pub(crate) fn madness_x(&self, p: usize, cost: &ManaCost) -> Option<u32> {
        cost.has_x().then(|| {
            (1..=20u32).take_while(|&x| self.could_pay_cost(p, &cost.with_x_value(x))).last().unwrap_or(0)
        })
    }

    /// Pay `cost` and `life` and cast the exiled `card_id`; false, with the
    /// payment refunded (CR 601.2h), if either half fails.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn cast_for_madness(
        &mut self,
        p: usize,
        card_id: CardId,
        cost: &ManaCost,
        life: u32,
        x_value: Option<u32>,
        target: Option<Target>,
        events: &mut Vec<GameEvent>,
    ) -> bool {
        // CR 119.4 — a life payment needs that much life.
        if life > 0 && self.players[p].life < life as i32 {
            return false;
        }
        let cost = &x_value.map_or_else(|| cost.clone(), |x| cost.with_x_value(x));
        // Pre-flight: try paying. On failure (unaffordable), decline.
        // Snapshot first — a failed cast must refund the madness payment,
        // the lands it tapped included (CR 601.2h atomicity).
        let snapshot = self.snapshot_payment_state(p);
        let forced_only = self.players[p].manual_mana;
        let mut tap_events = match self.try_pay_with_auto_tap_mode(p, cost, forced_only) {
            Ok(receipt) => {
                self.pay_life_cost(p, receipt.side_effects.life_lost);
                receipt.auto_events
            }
            Err(_) => return false,
        };
        if life > 0 && !self.replace_life_payment(p, life, events) {
            let applied = self.adjust_life_applied(p, -crate::game::life_amount(life));
            if applied < 0 {
                events.push(GameEvent::LifeLost { player: p, amount: (-applied) as u32 });
            }
        }
        match self.cast_card_for_free(
            p,
            card_id,
            crate::card::Zone::Exile,
            target,
            vec![],
            None,
            x_value,
            false,
        ) {
            // Still exiled: a lock or the target gate forbade the cast.
            Ok(mut ev) if self.find_card_zone(card_id) != Some(crate::card::Zone::Exile) => {
                events.append(&mut tap_events);
                events.append(&mut ev);
                if let Some(crate::game::types::StackItem::Spell { card, .. }) = self
                    .stack
                    .iter_mut()
                    .rev()
                    .find(|s| matches!(s, crate::game::types::StackItem::Spell { card, .. } if card.id == card_id))
                {
                    card.cast_via_madness = true;
                }
                true
            }
            _ => {
                self.restore_payment_state(p, snapshot);
                false
            }
        }
    }
}
