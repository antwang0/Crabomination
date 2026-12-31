//! Resolutions where players name what is lost, or got back, card by card:
//! Forgotten Lore's chain, Descent into Madness, Call to the Void, a
//! graveyard put in order, an echo paid with permanents.

use super::EffectContext;
use crate::card::{CardId, SelectionRequirement as R};
use crate::decision::{OptionalKind, PayFor, PickValue};
use crate::effect::{Effect, LibraryPosition, PlayerRef, Selector, Value, ZoneDest};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent};

impl GameState {
    /// `Effect::LoreChain`. Every question comes before the first payment, so
    /// a resumed pass asks again and pays once.
    pub(super) fn lore_chain(
        &mut self,
        who: &Selector,
        cost: &crate::mana::ManaCost,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let me = ctx.controller;
        let Some(chooser) = self.resolve_selector(who, ctx).into_iter().find_map(|e| match e {
            super::EntityRef::Player(p) => Some(p),
            _ => None,
        }) else {
            return Ok(());
        };
        let source = ctx.source.unwrap_or(CardId(0));
        // The chooser gives up the least it can.
        let mut left: Vec<(CardId, u32, String)> = self.players[me]
            .graveyard
            .iter()
            .map(|c| (c.id, c.definition.cost.cmc(), c.definition.name.to_string()))
            .collect();
        left.sort_by_key(|&(id, mv, _)| (mv, id));
        let (mut cursor, mut last, mut due) = (0, None, crate::mana::ManaCost::default());
        while !left.is_empty() {
            let Some(pick) = self.ask_seat_cards_logged(
                &mut cursor,
                chooser,
                "Choose a card in that graveyard".into(),
                source,
                left.iter().map(|(id, _, n)| (*id, n.clone())).collect(),
                1,
                1,
                PickValue::Cost,
                effect,
                vec![left[0].0],
            ) else {
                return Ok(());
            };
            let id = pick.first().copied().unwrap_or(left[0].0);
            left.retain(|c| c.0 != id);
            last = Some(id);
            let mut next = due.clone();
            next.symbols.extend(cost.symbols.iter().cloned());
            if left.is_empty() || !self.could_pay_cost(me, &next) {
                break;
            }
            let name = self.find_card_anywhere(id).map(|c| c.definition.name).unwrap_or_default();
            let Some(again) = self.ask_seat_bool(
                &mut cursor,
                me,
                format!("{name} was chosen. Pay {} for another choice?", cost.summary()),
                source,
                effect,
                OptionalKind::PayMana { cost: Some(cost.clone()), purpose: PayFor::Payoff },
            ) else {
                return Ok(());
            };
            if !again {
                break;
            }
            due = next;
        }
        self.clear_answer_log();
        if !due.symbols.is_empty() && !self.pay_mana_cost_with_picks(me, &due, None, events) {
            return Ok(());
        }
        let Some(id) = last else { return Ok(()) };
        self.run_effect(
            &Effect::Move { what: Selector::ExactObjects(vec![id]), to: ZoneDest::Hand(PlayerRef::Seat(me)) },
            ctx,
            events,
        )
    }

    /// `Effect::ReorderGraveyard`: a seat that is asked names its cards from
    /// the top down; anyone else leaves them be.
    pub(super) fn reorder_graveyard(&mut self, ctx: &EffectContext, effect: &Effect) -> Result<(), GameError> {
        let me = ctx.controller;
        let cards: Vec<(CardId, String)> =
            self.players[me].graveyard.iter().rev().map(|c| (c.id, c.definition.name.to_string())).collect();
        if cards.len() < 2 {
            return Ok(());
        }
        let as_is: Vec<CardId> = cards.iter().map(|c| c.0).collect();
        let Some(order) = self.choose_up_to_cards(
            me,
            "Put your graveyard in order, top card first".into(),
            ctx.source.unwrap_or(CardId(0)),
            cards,
            as_is.len() as u32,
            PickValue::Gain,
            effect,
            as_is,
        ) else {
            return Ok(());
        };
        // What wasn't named stays under what was, as it lay.
        let graveyard = &mut self.players[me].graveyard;
        graveyard.sort_by_key(|c| order.iter().position(|id| *id == c.id).map_or(0, |at| order.len() - at));
        Ok(())
    }

    /// `Effect::EachPlayerExilesPermanentsOrHand`.
    pub(super) fn each_player_exiles_permanents_or_hand(
        &mut self,
        count: &Value,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let n = self.evaluate_value(count, ctx).max(0) as usize;
        let (mut cursor, mut doomed) = (0, Vec::new());
        for seat in self.seats_in_turn_order_from(self.active_player_idx) {
            // Cheapest first: tokens, then by mana value; a spare hand card before a board one.
            let mut cards: Vec<(CardId, (u32, bool), String)> = self
                .battlefield
                .iter()
                .filter(|c| c.controller == seat)
                .map(|c| (c, true))
                .chain(self.players[seat].hand.iter().map(|c| (c, false)))
                .map(|(c, board)| {
                    let mv = if c.is_token { 0 } else { 1 + c.definition.cost.cmc() };
                    (c.id, (mv, board), c.definition.name.to_string())
                })
                .collect();
            cards.sort_by_key(|c| (c.1, c.0));
            let owed = n.min(cards.len());
            let auto: Vec<CardId> = cards.iter().take(owed).map(|c| c.0).collect();
            if owed == cards.len() {
                doomed.extend(auto);
                continue;
            }
            let Some(mut picks) = self.ask_seat_cards_logged(
                &mut cursor,
                seat,
                format!("Exile {owed} from among permanents you control and cards in your hand"),
                ctx.source.unwrap_or(CardId(0)),
                cards.into_iter().map(|(id, _, name)| (id, name)).collect(),
                owed as u32,
                owed as u32,
                PickValue::Cost,
                effect,
                auto.clone(),
            ) else {
                return Ok(());
            };
            for id in auto {
                if picks.len() < owed && !picks.contains(&id) {
                    picks.push(id);
                }
            }
            doomed.extend(picks);
        }
        self.clear_answer_log();
        self.run_effect(&Effect::Move { what: Selector::ExactObjects(doomed), to: ZoneDest::Exile }, ctx, events)
    }

    /// `Effect::EachPlayerSecretlyDooms`. A player with only one side to
    /// choose from chooses from that one (CR 608.2d).
    pub(super) fn each_player_secretly_dooms(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let (mut cursor, mut doomed) = (0, Vec::new());
        for seat in self.seats_in_turn_order_from(ctx.controller) {
            for own in [true, false] {
                let mut cards: Vec<(CardId, i32, String)> = self
                    .battlefield
                    .iter()
                    .filter(|c| (c.controller == seat) == own && self.computed_is_creature(c))
                    .map(|c| (c.id, self.effective_power(c), c.definition.name.to_string()))
                    .collect();
                // Their own least creature, the table's greatest other.
                cards.sort_by_key(|&(id, power, _)| (if own { power } else { -power }, id));
                let Some(&(first, ..)) = cards.first() else { continue };
                let (prompt, value) = if own {
                    ("Secretly choose a creature you control", PickValue::Cost)
                } else {
                    ("Secretly choose a creature you don't control", PickValue::Gain)
                };
                let Some(pick) = self.ask_seat_cards_logged(
                    &mut cursor,
                    seat,
                    prompt.into(),
                    ctx.source.unwrap_or(CardId(0)),
                    cards.into_iter().map(|(id, _, name)| (id, name)).collect(),
                    1,
                    1,
                    value,
                    effect,
                    vec![first],
                ) else {
                    return Ok(());
                };
                let id = pick.first().copied().unwrap_or(first);
                if !doomed.contains(&id) {
                    doomed.push(id);
                }
            }
        }
        self.clear_answer_log();
        self.run_effect(&Effect::Destroy { what: Selector::ExactObjects(doomed) }, ctx, events)
    }

    /// `take` off the top of `p`'s library to hand, `rest` to its bottom.
    pub(crate) fn gather_revealed(
        &mut self,
        p: usize,
        take: Vec<CardId>,
        rest: Vec<CardId>,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) {
        let who = PlayerRef::Seat(p);
        let count = Value::Const(rest.len() as i32);
        let body = Effect::Seq(vec![
            Effect::Move { what: Selector::ExactObjects(take), to: ZoneDest::Hand(who.clone()) },
            Effect::Move {
                what: Selector::ExactObjects(rest),
                to: ZoneDest::Library { who: who.clone(), pos: LibraryPosition::Bottom },
            },
            Effect::OrderLibraryBottom { who, count },
        ]);
        if let Ok(mut evs) = self.resolve_effect_driven(&body, ctx) {
            events.append(&mut evs);
        }
    }

    /// The permanents a prompting seat gives up for an echo; `None` when suspended.
    pub(super) fn echo_sacrifice_picks(
        &mut self,
        cursor: &mut usize,
        id: CardId,
        seat: usize,
        filter: &R,
        count: u32,
        effect: &Effect,
    ) -> Option<Vec<CardId>> {
        let cands = self.sacrifice_candidates(seat, filter, Some(id));
        if cands.len() < count as usize {
            return Some(Vec::new());
        }
        let auto = self.auto_pick_sacrifices(&cands, count as usize, Some(id), false, false);
        let named = cands
            .iter()
            .map(|&c| (c, self.battlefield_find(c).map(|c| c.definition.name.to_string()).unwrap_or_default()))
            .collect();
        let picks = self.ask_seat_cards_logged(
            cursor,
            seat,
            format!("Choose {count} to sacrifice for the echo"),
            id,
            named,
            count,
            count,
            PickValue::Cost,
            effect,
            auto.clone(),
        )?;
        Some(if picks.len() == count as usize { picks } else { auto })
    }
}
