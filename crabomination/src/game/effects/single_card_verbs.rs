//! Resolutions one card each prints: Drain Power, Long List of the Ents'
//! chapters, Tezzeret, Cruel Machinist's last ability.

use super::{EffectContext, EntityRef};
use crate::card::{CardId, CounterType, SelectionRequirement as R};
use crate::decision::PickValue;
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};

impl GameState {
    /// The spell `cid` goes to its owner's hand as it resolves, as if bought
    /// back (`Effect::SpellReturnsToHandOnResolve`).
    pub(crate) fn stamp_returns_to_hand(&mut self, cid: CardId) {
        for it in self.stack.iter_mut() {
            if let crate::game::types::StackItem::Spell { card, .. } = it
                && card.id == cid
            {
                card.bought_back = true;
            }
        }
    }

    /// `Effect::DrainPower`: `who` activates the first mana ability of each
    /// untapped land that asks for no more than the tap, then the whole pool
    /// is lost and yours, spending restrictions and all.
    pub(super) fn drain_power(
        &mut self,
        who: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let Some(p) = self.resolve_selector(who, ctx).into_iter().find_map(|e| match e {
            EntityRef::Player(p) => Some(p),
            _ => None,
        }) else {
            return Ok(());
        };
        let lands: Vec<CardId> = self
            .battlefield
            .iter()
            .filter(|c| c.controller == p && !c.tapped && self.is_land_now(c))
            .map(|c| c.id)
            .collect();
        // The abilities are activated by `p`, off the resolving spell's stack item.
        let holder = std::mem::replace(&mut self.priority.player_with_priority, p);
        for id in lands {
            let Some(c) = self.battlefield_find(id) else { continue };
            let ability = c.definition.activated_abilities.iter().cloned().chain(self.granted_abilities_for(id)).enumerate().find_map(|(i, a)| {
                (a.tap_cost
                    && a.mana_cost.symbols.is_empty()
                    && a.life_cost == 0
                    && !a.sac_cost
                    && crate::game::actions::is_mana_ability_public(&a.effect))
                .then_some(i)
            });
            if let Some(i) = ability {
                let _ = self.activate_mana_source_into(id, i, None, events);
            }
        }
        self.priority.player_with_priority = holder;
        let lost = self.players[p].mana_pool.clone();
        self.run_effect(&Effect::LoseUnspentMana { who: PlayerRef::Seat(p) }, ctx, events)?;
        self.players[ctx.controller].mana_pool.absorb(&lost);
        Ok(())
    }

    /// `Effect::NoteTypeForNextSpell`: the pick is among the types the table
    /// suggests, less those this Saga has noted.
    pub(super) fn note_type_for_next_spell(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let Some(src) = ctx.source else { return Ok(()) };
        let noted = self.battlefield_find(src).map(|c| c.noted_creature_types.clone()).unwrap_or_default();
        let open: Vec<_> =
            self.creature_type_suggestions(ctx.controller).into_iter().filter(|t| !noted.contains(t)).collect();
        if open.is_empty() {
            return Ok(());
        }
        let names = open.iter().map(|t| format!("{t:?}")).collect();
        let mut cursor = 0;
        let Some(i) =
            self.ask_seat_option(&mut cursor, ctx.controller, "Note a creature type".into(), src, names, effect)
        else {
            return Ok(());
        };
        self.clear_answer_log();
        let kind = open[i];
        if let Some(c) = self.battlefield_find_mut(src) {
            c.noted_creature_types.push(kind);
        }
        self.run_effect(
            &Effect::OnYourNextSpellMatchingThisTurn {
                filter: R::Creature.and(R::HasCreatureType(kind)),
                body: Box::new(Effect::SpellEntersWithCounters {
                    what: Selector::TriggerSource,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                }),
            },
            ctx,
            events,
        )
    }

    /// `Effect::PutHandFaceDownAsConstructs`; a headless seat keeps the creatures
    /// and lands it could play and puts down the rest.
    pub(super) fn put_hand_face_down_as_constructs(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let cards: Vec<(CardId, String)> =
            self.players[me].hand.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        if cards.is_empty() {
            return Ok(());
        }
        let all: Vec<CardId> = cards.iter().map(|c| c.0).collect();
        let Some(picks) = self.choose_up_to_cards(
            me,
            "Put any number of cards onto the battlefield face down as 5/5s".into(),
            ctx.source.unwrap_or(CardId(0)),
            cards,
            all.len() as u32,
            PickValue::Gain,
            effect,
            all,
        ) else {
            return Ok(());
        };
        let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(me), tapped: false };
        for id in picks {
            self.face_down_onto_battlefield(
                id,
                crate::card::CardInstance::turn_face_down_as_construct,
                &dest,
                ctx,
                events,
            );
        }
        Ok(())
    }
}
