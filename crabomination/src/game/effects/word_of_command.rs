//! Word of Command (CR 723): you choose a card out of an opponent's hand, and you are that player
//! while they play it, paying off their lands alone, and again while it resolves.

use super::{EffectContext, EntityRef};
use crate::card::{CardId, ManaFrom, Zone};
use crate::decision::PickValue;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::{GameError, GameEvent, StackItem, Target};

/// One Word of Command being carried out.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Command {
    seat: usize,
    boss: usize,
    /// Who controlled `seat` before (a Mindslaver's turn).
    before: Option<usize>,
    spell: CardId,
    /// The spell is resolving.
    holding: bool,
}

impl GameState {
    /// `Effect::WordOfCommand`.
    pub(super) fn word_of_command(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let boss = ctx.controller;
        let seat = self.resolve_selector(what, ctx).iter().find_map(|e| match e {
            EntityRef::Player(p) => Some(*p),
            _ => None,
        });
        let Some(seat) = seat else { return Ok(()) };
        self.note_hand_seen(boss, seat);
        let cards: Vec<(CardId, String)> =
            self.players[seat].hand.iter().map(|c| (c.id, c.definition.name.to_string())).collect();
        if cards.is_empty() {
            return Ok(());
        }
        // Unasked: the dearest card they can pay for, one that leaves no permanent behind first.
        let best = self.players[seat]
            .hand
            .iter()
            .max_by_key(|c| {
                let d = &c.definition;
                let castable = !d.is_land() && self.could_pay_cost(seat, &d.cost);
                let spent = d.card_types.iter().any(|t| {
                    matches!(t, crate::card::CardType::Instant | crate::card::CardType::Sorcery)
                });
                (castable, spent, d.cost.cmc(), std::cmp::Reverse(c.id))
            })
            .map(|c| c.id);
        let Some(picked) = self.ask_seat_cards_logged(
            &mut 0,
            boss,
            "Choose a card for that player to play".into(),
            ctx.source.unwrap_or(CardId(0)),
            cards,
            1,
            1,
            PickValue::Gain,
            effect,
            best.into_iter().collect(),
        ) else {
            return Ok(());
        };
        self.clear_answer_log();
        let Some(&card) = picked.first() else { return Ok(()) };
        if self.players[seat].hand.iter().any(|c| c.id == card && c.definition.is_land()) {
            return self.commanded_land(seat, card, events);
        }
        let before = self.controlled_by.get(seat).copied().flatten();
        self.commanded = Some(Command { seat, boss, before, spell: card, holding: false });
        self.set_player_controller(seat, Some(boss));
        let cast = Effect::CastWithoutPayingImmediate {
            what: Selector::ExactObjects(vec![card]),
            source_zone: Zone::Hand,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: true,
        };
        let theirs = EffectContext { controller: seat, targets: Vec::new(), ..ctx.clone() };
        // Only mana from their lands, and nobody may decline.
        let done = self.with_sources_only(seat, ManaFrom::Lands, |g, _| g.run_cast_unasked(&cast, &theirs, events));
        self.set_player_controller(seat, before);
        if !self.stack.iter().any(|si| matches!(si, StackItem::Spell { card: c, .. } if c.id == card)) {
            self.commanded = None;
        }
        done
    }

    /// CR 305.2 / 305.3 — a land is played only by the active player with a land drop left.
    fn commanded_land(&mut self, seat: usize, card: CardId, events: &mut Vec<GameEvent>) -> Result<(), GameError> {
        let locked = self.find_card_anywhere(card).is_none_or(|c| self.play_locked_for_all(seat, c));
        if self.active_player_idx != seat || locked || !self.can_player_play_land(seat) {
            return Ok(());
        }
        let Some(land) = self.players[seat].remove_from_hand(card) else { return Ok(()) };
        events.extend(self.place_land_card(seat, land, true)?);
        Ok(())
    }

    /// The target `boss` names for the spell `seat` is made to cast, when that player may choose it.
    pub(super) fn commanded_target(&self, seat: usize, card: CardId, effect: &Effect) -> Option<Target> {
        let c = self.commanded.as_ref().filter(|c| c.seat == seat && c.spell == card)?;
        let pick = self.auto_target_for_effect_avoiding(effect, c.boss, Some(card))?;
        let legal = effect
            .primary_target_filter()
            .is_none_or(|f| self.evaluate_requirement_static(f, &pick, seat, Some(card)));
        (legal && !self.cast_target_unreachable(card, seat, Some(&pick), &[])).then_some(pick)
    }

    /// The commanded spell starts resolving: its controller's choices are the commander's until it is done.
    pub(crate) fn command_takes_hold(&mut self) {
        let Some(c) = self.commanded.as_ref().filter(|c| !c.holding) else { return };
        let (seat, boss, spell) = (c.seat, c.boss, c.spell);
        let top = matches!(self.stack.last(), Some(StackItem::Spell { card, .. }) if card.id == spell);
        if top && self.players.get(boss).is_some_and(|p| p.is_alive()) {
            self.set_player_controller(seat, Some(boss));
            if let Some(c) = self.commanded.as_mut() {
                c.holding = true;
            }
        } else if !self.stack.iter().any(|si| matches!(si, StackItem::Spell { card, .. } if card.id == spell)) {
            self.commanded = None;
        }
    }

    /// … and is done, with no question of its own left open.
    pub(crate) fn command_lets_go(&mut self) {
        if self.pending_decision.is_none()
            && let Some(c) = self.commanded.as_ref().filter(|c| c.holding)
        {
            let (seat, before) = (c.seat, c.before);
            self.commanded = None;
            self.set_player_controller(seat, before);
        }
    }
}
