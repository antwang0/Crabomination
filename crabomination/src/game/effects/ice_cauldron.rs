//! Ice Cauldron: a spell put on ice with the mana that will help pay for it.

use super::{EffectContext, GameState};
use crate::card::{CardId, CounterType, MayPlayDuration};
use crate::decision::PickValue;
use crate::effect::{Effect, Selector, Value, ZoneDest};
use crate::game::types::{GameError, GameEvent};
use crate::mana::{Color, SpendRestriction};

/// What an Ice Cauldron remembers: the mana last spent on its {X}, colorless apart, and the last
/// card exiled with it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Iced {
    pub(crate) source: CardId,
    mana: Vec<(Color, u32)>,
    colorless: u32,
    card: Option<CardId>,
}

impl GameState {
    /// `Effect::IceASpell`.
    pub(super) fn ice_a_spell(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let Some(source) = ctx.source else { return Ok(()) };
        let me = ctx.controller;
        let cards: Vec<(CardId, String, u32)> = self.players[me]
            .hand
            .iter()
            .filter(|c| !c.definition.is_land())
            .map(|c| (c.id, c.definition.name.to_string(), c.definition.cost.cmc()))
            .collect();
        let dearest = cards.iter().max_by_key(|(id, _, mv)| (*mv, std::cmp::Reverse(*id))).map(|c| c.0);
        let mut picked = Vec::new();
        if let Some(dearest) = dearest {
            let Some(ids) = self.ask_seat_cards_logged(
                &mut 0,
                me,
                "Exile a nonland card? You may cast it for as long as it remains exiled".into(),
                source,
                cards.into_iter().map(|(id, name, _)| (id, name)).collect(),
                0,
                1,
                PickValue::Gain,
                effect,
                vec![dearest],
            ) else {
                return Ok(());
            };
            picked = ids;
        }
        self.clear_answer_log();
        if self.battlefield_find(source).is_some() {
            let colored: u32 = ctx.mana_spent_by_color.iter().map(|(_, n)| n).sum();
            let before = self.iced.iter().find(|i| i.source == source).and_then(|i| i.card);
            self.iced.retain(|i| i.source != source);
            self.iced.push(Iced {
                source,
                mana: ctx.mana_spent_by_color.clone(),
                colorless: ctx.x_value.saturating_sub(colored),
                card: picked.first().copied().or(before),
            });
        }
        let mut steps = Vec::new();
        if !picked.is_empty() {
            let card = || Selector::ExactObjects(picked.clone());
            steps.push(Effect::Move { what: card(), to: ZoneDest::Exile });
            steps.push(Effect::GrantMayPlay {
                what: card(),
                duration: MayPlayDuration::WhileExiled,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            });
        }
        steps.push(Effect::AddCounter { what: Selector::This, kind: CounterType::Charge, amount: Value::ONE });
        self.run_effect(&Effect::Seq(steps), ctx, events)
    }

    /// `ManaPayload::NotedForLastExiled`: the noted mana, spendable on that card alone.
    pub(super) fn add_noted_mana(&mut self, seat: usize, source: Option<CardId>, times: u32, events: &mut Vec<GameEvent>) {
        let Some(iced) = source.and_then(|s| self.iced.iter().find(|i| i.source == s)).cloned() else { return };
        // Nothing exiled yet: the mana is made and pays for nothing.
        let only = SpendRestriction::OnlyCard(iced.card.map_or(0, |c| c.0));
        let pool = &mut self.players[seat].mana_pool;
        for (color, n) in iced.mana {
            pool.add_restricted(color, n * times, only);
            events.push(GameEvent::ManaAdded { player: seat, color, source });
        }
        if iced.colorless > 0 {
            pool.add_restricted_colorless(iced.colorless * times, only);
            events.push(GameEvent::ColorlessManaAdded { player: seat, source });
        }
    }
}
