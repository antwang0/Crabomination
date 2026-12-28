//! CR 602.2 — keyword activations that use the stack: equip, fortify,
//! reconfigure, crew, saddle, cycling, landcycling and reinforce put their
//! ability on the stack once paid, so it can be responded to or copied.

use super::effects::EffectContext;
use super::{GameError, GameEvent, GameState, Target, TriggerPush};
use crate::card::{CardId, Keyword, KeywordSlice};
use crate::effect::{Effect, Selector};

impl GameState {
    /// CR 602.2a / 602.2e — put a paid keyword activation's ability on the
    /// stack, then announce it: `AbilityActivated` (queued in `events`),
    /// `BecameTarget` (valiant, heroic-style listeners) and `ChoseTargets`.
    pub(crate) fn push_keyword_ability(
        &mut self,
        p: usize,
        source: CardId,
        effect: Effect,
        target: Option<CardId>,
        (sacrificed, life_paid): (bool, u32),
        events: &mut Vec<GameEvent>,
    ) {
        self.push_stack(
            TriggerPush::new(source, p, effect).target(target.map(Target::Permanent)).activated(true).build(),
        );
        self.note_keyword_activation(p, source, sacrificed, life_paid, events);
        if let Some(t) = target {
            self.dispatch_triggers_for_events(&[GameEvent::BecameTarget { target: t, caster: p, by: Some(source) }]);
            events.push(GameEvent::ChoseTargets { chooser: p, object: source });
            events.extend(self.note_crime(p, &[Target::Permanent(t)]));
        }
        self.give_priority_after_action(p);
    }

    /// The host checks an equip / fortify / reconfigure shares at activation
    /// and resolution that its target filter doesn't carry: not itself, no
    /// creature Equipment without reconfigure (CR 301.5c), "can't be
    /// equipped", "can be attached only to" and protection (CR 702.16d).
    pub(crate) fn keyword_attach_barred(&self, equipment: CardId, host: CardId, fortify: bool) -> Option<GameError> {
        let eq = self.battlefield.find_by_id(equipment)?;
        if host == equipment {
            return Some(GameError::InvalidTarget);
        }
        if !fortify && eq.definition.has_reconfigure().is_none() && self.permanent_is_creature(equipment) {
            return Some(GameError::NotEquipment(equipment));
        }
        if !fortify
            && self.computed_permanent(host).is_some_and(|c| c.keywords().has_kw(&Keyword::CantBeEquipped))
        {
            return Some(GameError::InvalidTarget);
        }
        if let Some(f) = &eq.definition.attach_only_filter
            && !self.evaluate_requirement_static(f, &Target::Permanent(host), eq.controller, Some(equipment))
        {
            return Some(GameError::InvalidTarget);
        }
        if self.is_protected_from(equipment, host) {
            return Some(GameError::TargetHasProtection(host));
        }
        None
    }

    /// `Effect::KeywordAttach` — the ability's target already passed its
    /// filter (CR 608.2b); a host it can't legally go onto leaves the source
    /// where it is (CR 701.3b), as does a source that left the battlefield.
    pub(crate) fn resolve_keyword_attach(&mut self, to: &Selector, ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(src) = ctx.source else { return };
        let Some(host) = self.resolve_selector(to, ctx).iter().find_map(|e| e.as_permanent_id()) else { return };
        let Some(c) = self.battlefield.find_by_id(src) else { return };
        let fortify = c.definition.has_fortify().is_some();
        if c.attached_to == Some(host) || self.keyword_attach_barred(src, host, fortify).is_some() {
            return;
        }
        let Some(c) = self.battlefield.find_by_id_mut(src) else { return };
        let old = c.attached_to.replace(host);
        if let Some(prev) = old {
            let (def, ctrl) = (std::sync::Arc::clone(&c.definition), c.controller);
            self.note_unattached(src, &def, ctrl, prev);
        }
        events.push(GameEvent::AttachmentMoved { attachment: src, attached_to: Some(host) });
    }

    /// `Effect::BecomeCrewed` — CR 702.122a / 702.122e: the Vehicle becomes an
    /// artifact creature until end of turn and becomes crewed (its crewers'
    /// "whenever this crews" heard the payment, CR 702.122b).
    pub(crate) fn resolve_become_crewed(&mut self, crew: &[CardId], ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        use super::layers::{AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification};
        let Some(vehicle) = ctx.source.filter(|&v| self.battlefield.find_by_id(v).is_some()) else { return };
        let ts = self.next_timestamp();
        self.add_continuous_effect(ContinuousEffect {
            timestamp: ts,
            source: vehicle,
            affected: AffectedPermanents::Source,
            layer: Layer::L4Type,
            sublayer: None,
            duration: EffectDuration::UntilEndOfTurn,
            modification: Modification::AddCardType(crate::card::CardType::Creature),
        });
        events.push(GameEvent::VehicleCrewed { vehicle, crew: crew.to_vec(), resolved: true });
    }

    /// `Effect::BecomeSaddled` — CR 702.171a: the Mount becomes saddled until
    /// end of turn.
    pub(crate) fn resolve_become_saddled(&mut self, riders: &[CardId], ctx: &EffectContext, events: &mut Vec<GameEvent>) {
        let Some(mount) = ctx.source else { return };
        let Some(m) = self.battlefield.find_by_id_mut(mount) else { return };
        m.saddled = true;
        events.push(GameEvent::MountSaddled { mount, riders: riders.to_vec(), resolved: true });
    }

    /// An activated ability of `source` is waiting on the stack — a bot's
    /// keyword action whose effect hasn't landed yet needn't be repeated.
    pub(crate) fn keyword_ability_pending(&self, source: CardId) -> bool {
        self.stack.iter().any(|it| matches!(it, super::StackItem::Trigger { source: s, activated: true, .. } if *s == source))
    }

    /// `Effect::NinjutsuEnter` — CR 702.49c: the ninja enters tapped and
    /// attacking `defender` (bypassing the declare-attackers gates), if it is
    /// still in the zone it was revealed from (CR 400.7). A command-zone ninja
    /// (CR 702.49d) is taken by hand: `move_card_to` doesn't scan that zone.
    pub(crate) fn resolve_ninjutsu_enter(
        &mut self,
        defender: super::types::AttackTarget,
        command: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        use crate::effect::{PlayerRef, ZoneDest};
        let (Some(ninja), p) = (ctx.source, ctx.controller) else { return };
        let Some(pl) = self.players.get(p) else { return };
        let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: true };
        if command {
            let Some(pos) = pl.command.iter().position(|c| c.id == ninja) else { return };
            let card = self.players[p].command.remove(pos);
            self.offboard_keyword_grants = true;
            self.place_card_in_dest(card, p, &dest, events);
        } else {
            if !pl.hand.iter().any(|c| c.id == ninja) {
                return;
            }
            let ninja_ctx = EffectContext::for_trigger(ninja, p, None, 0);
            self.move_card_to(ninja, &dest, &ninja_ctx, events);
        }
        self.put_into_combat_attacking(ninja, defender);
    }

    /// `Effect::CycleDraw`'s body: "draw a card" (Dredge can replace it,
    /// CR 702.52), or — when the cycled card was a nonland and `seat` controls
    /// Unpredictable Cyclone now — exile until a card sharing a type, cast it
    /// free, the rest on the bottom in a random order.
    pub(crate) fn cycling_draw_body(&self, types: &[crate::card::CardType], seat: usize) -> Effect {
        use crate::card::SelectionRequirement as R;
        let cyclone = !types.is_empty()
            && !types.contains(&crate::card::CardType::Land)
            && self.battlefield.iter().any(|c| {
                c.controller == seat
                    && self.live_statics(c).iter().any(|sa| {
                        matches!(sa.effect, crate::effect::StaticEffect::CyclingDrawBecomesSharedTypeCast)
                    })
            });
        if !cyclone {
            return crate::effect::shortcut::draw(1);
        }
        let shares = types.iter().map(|t| R::HasCardType(t.clone())).reduce(|a, b| a.or(b)).unwrap_or(R::Any);
        Effect::Seq(vec![
            Effect::ExileTopUntilMatching { filter: shares.clone() },
            Effect::CastWithoutPayingImmediate {
                what: Selector::ExiledThisResolution { filter: shares },
                source_zone: crate::card::Zone::Exile,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            },
            Effect::BottomInRandomOrder { what: Selector::ExiledThisResolution { filter: R::Any } },
        ])
    }
}
