//! Contraptions (Unstable). Each player has a Contraption deck and three
//! sprockets, one of which holds their CRANK! counter (sprocket 3 as the game
//! starts). Assembling puts the deck's top card face up onto a sprocket; as
//! its controller's upkeep begins the counter moves on, and they crank any
//! number of the Contraptions there. One bound for anywhere but the
//! battlefield or exile goes to its owner's scrapyard.

use super::GameState;
use super::types::{GameError, GameEvent, TriggerPush};
use crate::card::{ArtifactSubtype, CardDefinition, CardId, CardInstance, CreatureType};
use crate::decision::PickValue;
use crate::effect::{Effect, KeywordAct, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::game::effects::EffectContext;

const SPROCKETS: u8 = 3;

impl GameState {
    /// Give `seat` a Contraption deck, top card first. Returns the new ids.
    pub fn seat_contraption_deck(&mut self, seat: usize, cards: Vec<CardDefinition>) -> Vec<CardId> {
        cards
            .into_iter()
            .map(|def| {
                let id = CardId(self.next_id);
                self.next_id = self.next_id.saturating_add(1);
                self.players[seat].contraption_deck.push(CardInstance::new(id, def, seat));
                id
            })
            .collect()
    }

    /// `card` onto its owner's scrapyard.
    pub(crate) fn scrap(&mut self, mut card: CardInstance) {
        if !card.counters.is_empty() {
            card.counters.clear();
        }
        if !card.keyword_counters.is_empty() {
            card.keyword_counters.clear();
        }
        card.controller = card.owner;
        if !card.is_token {
            self.players[card.owner].scrapyard.push(card);
        }
    }

    /// The sprocket after `seat`'s CRANK! counter.
    fn next_sprocket(&self, seat: usize) -> u8 {
        self.players[seat].crank_sprocket % SPROCKETS + 1
    }

    fn contraptions_on(&self, seat: usize, sprocket: u8) -> impl Iterator<Item = &CardInstance> {
        self.battlefield.iter().filter(move |c| {
            c.controller == seat
                && c.sprocket == sprocket
                && c.definition.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Contraption)
        })
    }

    /// The crank a turn begins with. Off the stack, so it resolves before
    /// anyone has priority; what it cranked triggers above the step's own.
    pub(crate) fn upkeep_crank(&mut self, events: &mut Vec<GameEvent>) {
        let seat = self.active_player_idx;
        if self.players[seat].crank_sprocket == 0 || !(1..=SPROCKETS).any(|s| self.contraptions_on(seat, s).next().is_some()) {
            return;
        }
        self.push_stack(TriggerPush::new(CardId(0), seat, Effect::CrankNextSprocket).build());
        if let Ok(done) = self.resolve_top_of_stack() {
            events.extend(done);
        }
    }

    /// Steamflogger Boss: how many Contraptions a Rigger of `seat`'s puts
    /// together for each it would.
    fn rigger_scale(&self, seat: usize, assembler: Option<CardId>) -> u32 {
        let rigger = assembler.and_then(|id| self.battlefield_find(id)).is_some_and(|c| {
            let (every, types) = self.creature_types_now(c);
            c.controller == seat && (every || types.contains(&CreatureType::Rigger))
        });
        if !rigger {
            return 1;
        }
        let bosses = self
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .flat_map(|c| self.live_statics(c).iter())
            .filter(|sa| matches!(sa.effect, StaticEffect::RiggersAssembleTwo))
            .count() as u32;
        1 << bosses.min(5)
    }

    pub(crate) fn assemble_contraptions(
        &mut self,
        amount: &Value,
        settled: bool,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let source = ctx.source.unwrap_or(CardId(0));
        let scale = if settled { 1 } else { self.rigger_scale(p, ctx.source) };
        let wanted = self.evaluate_value(amount, ctx).max(0) as u32 * scale;
        // What is left rides on the re-run: the ones before it are out already.
        for left in (1..=wanted).rev() {
            let Some(top) = self.players[p].contraption_deck.first() else { break };
            let name = top.definition.name;
            let soonest = self.next_sprocket(p);
            // Listed soonest first: a headless seat takes the first.
            let order: Vec<u8> = (0..SPROCKETS).map(|k| (soonest - 1 + k) % SPROCKETS + 1).collect();
            let rest = Effect::AssembleContraptions { amount: Value::Const(left as i32), settled: true };
            let ballot = order.iter().map(|s| format!("Sprocket {s}")).collect();
            let prompt = format!("Assemble {name} onto which sprocket?");
            let mut cursor = 0;
            let Some(pick) = self.ask_seat_option(&mut cursor, p, prompt, source, ballot, &rest) else { return Ok(()) };
            self.clear_answer_log();
            let card = self.players[p].contraption_deck.remove(0);
            let id = card.id;
            let dest = ZoneDest::Battlefield { controller: PlayerRef::Seat(p), tapped: false };
            self.place_card_in_dest(card, p, &dest, events);
            self.set_sprocket(id, order[pick]);
        }
        Ok(())
    }

    fn set_sprocket(&mut self, id: CardId, sprocket: u8) {
        let Some(c) = self.battlefield_find_mut(id) else { return };
        c.sprocket = sprocket;
        let p = c.controller;
        if self.players[p].crank_sprocket == 0 {
            self.players[p].crank_sprocket = SPROCKETS;
        }
    }

    pub(crate) fn reassemble_contraption(
        &mut self,
        what: &Selector,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let Some(id) = self.resolve_selector(what, ctx).into_iter().find_map(|e| e.as_permanent_id()) else { return Ok(()) };
        let soonest = self.next_sprocket(p);
        let order: Vec<u8> = (0..SPROCKETS).map(|k| (soonest - 1 + k) % SPROCKETS + 1).collect();
        let ballot = order.iter().map(|s| format!("Sprocket {s}")).collect();
        let prompt = "Reassemble it onto which sprocket?".to_string();
        let mut cursor = 0;
        let Some(pick) = self.ask_seat_option(&mut cursor, p, prompt, ctx.source.unwrap_or(CardId(0)), ballot, effect) else {
            return Ok(());
        };
        self.clear_answer_log();
        let take = Effect::GainControl { what: Selector::ExactObjects(vec![id]), to: None, duration: crate::effect::Duration::Permanent };
        self.run_effect(&take, ctx, events)?;
        self.set_sprocket(id, order[pick]);
        Ok(())
    }

    pub(crate) fn crank_next_sprocket(
        &mut self,
        ctx: &EffectContext,
        events: &mut Vec<GameEvent>,
        effect: &Effect,
    ) -> Result<(), GameError> {
        let p = ctx.controller;
        let next = self.next_sprocket(p);
        let ready: Vec<(CardId, String)> =
            self.contraptions_on(p, next).map(|c| (c.id, c.definition.name.to_string())).collect();
        let mut picked = Vec::new();
        if !ready.is_empty() {
            let auto: Vec<CardId> = ready.iter().map(|c| c.0).filter(|&id| self.worth_cranking(p, id)).collect();
            let max = ready.len() as u32;
            let prompt = format!("Sprocket {next}: crank which Contraptions?");
            let Some(v) = self.choose_up_to_cards(
                p,
                prompt,
                ctx.source.unwrap_or(CardId(0)),
                ready,
                max,
                PickValue::Gain,
                effect,
                auto,
            ) else {
                return Ok(());
            };
            picked = v;
        }
        self.players[p].crank_sprocket = next;
        events.extend(
            picked.into_iter().map(|card_id| GameEvent::Acted { act: KeywordAct::CrankedContraption, player: p, card_id }),
        );
        Ok(())
    }

    /// [`SelectionRequirement::PowerAtMostItsControllersBuriedCreatures`](crate::card::SelectionRequirement).
    pub(crate) fn power_at_most_buried_creatures(&self, card: &CardInstance) -> bool {
        let buried = self.players[card.controller].graveyard.iter().filter(|c| c.definition.is_creature()).count() as i32;
        self.computed_is_creature(card) && self.computed_permanent(card.id).map_or_else(|| card.power(), |cp| cp.power) <= buried
    }

    /// A headless seat cranks all but what could only hurt it: a body whose
    /// one target it would aim at an opponent's, when only its own will do.
    fn worth_cranking(&self, seat: usize, id: CardId) -> bool {
        let Some(c) = self.battlefield_find(id) else { return false };
        c.definition.triggered_abilities.iter().all(|t| {
            if !t.effect.requires_target() || t.effect.prefers_friendly_target() {
                return true;
            }
            match self.auto_target_for_ability(&t.effect, seat, id) {
                Some(super::types::Target::Permanent(host)) => {
                    self.battlefield_find(host).is_none_or(|h| h.controller != seat)
                }
                Some(super::types::Target::Player(q)) => q != seat,
                None => false,
            }
        })
    }
}
