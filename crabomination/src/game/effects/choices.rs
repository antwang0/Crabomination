//! CR 608.2d — a choice an effect calls for as it resolves is the named
//! player's. Arms that read the engine's default first (`self.decider`) ask
//! here, so a seat at a UI — a person or a pod's bot — makes its own.

use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer, OptionalKind, PickValue};
use crate::effect::shortcut::{choose_some_then, chosen_one};
use crate::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crate::game::GameState;

/// "Put a card milled this way into your hand": `max` of `ids`, or up to it.
pub(super) fn pick_to_hand(ids: Vec<CardId>, max: i32, up_to: bool) -> Effect {
    choose_some_then(
        Selector::ExactObjects(ids),
        PlayerRef::You,
        Value::Const(max),
        up_to,
        Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::You) },
    )
}

impl GameState {
    /// Whether a mid-resolution choice is put to `seat`. A duel's bots prompt
    /// too, but were trained on the engine's default, so there only a player
    /// tapping their own mana is asked.
    pub(crate) fn poses_choices(&self, seat: usize) -> bool {
        self.seat_prompts(seat) && (self.commander_game() || self.players[seat].manual_mana)
    }

    /// [`Self::poses_choices`] for a choice where the engine's default plays
    /// better than a bot's generic answer: only a person is asked.
    pub(super) fn poses_to_person(&self, seat: usize) -> bool {
        self.seat_prompts(seat) && self.players[seat].manual_mana
    }

    /// An arm's one yes/no, before anything it changes. `None` is a suspend.
    pub(super) fn pose_bool(
        &mut self,
        seat: usize,
        prompt: String,
        source: CardId,
        kind: OptionalKind,
        effect: &Effect,
    ) -> Option<bool> {
        let yes = self.ask_seat_bool(&mut 0, seat, prompt, source, effect, kind)?;
        self.clear_answer_log();
        Some(yes)
    }

    /// "Each opponent exiles a … they own": every asked opponent of `you` picks
    /// one of its `options`, in turn order, before any moves (CR 101.4). The
    /// seats nobody asks are absent. `None` is a suspend.
    pub(super) fn each_opponent_picks_one(
        &mut self,
        you: usize,
        source: CardId,
        prompt: &str,
        options: impl Fn(&Self, usize) -> Vec<CardId>,
        effect: &Effect,
    ) -> Option<Vec<(usize, CardId)>> {
        let mut cursor = 0;
        let mut picks = Vec::new();
        for q in self.opponents_of(you) {
            if !self.poses_choices(q) {
                continue;
            }
            let candidates: Vec<(CardId, String)> = options(self, q)
                .into_iter()
                .filter_map(|id| self.find_card_anywhere(id).map(|c| (id, c.definition.name.to_string())))
                .collect();
            let Some(&(first, _)) = candidates.first() else { continue };
            let picked = self.ask_seat_cards_logged(
                &mut cursor,
                q,
                prompt.to_string(),
                source,
                candidates,
                1,
                1,
                PickValue::Cost,
                effect,
                vec![first],
            )?;
            picks.push((q, picked.first().copied().unwrap_or(first)));
        }
        if cursor > 0 {
            self.clear_answer_log();
        }
        Some(picks)
    }

    /// A choice made as a permanent enters, which has nowhere to park: a pod
    /// seat's policy answers it (`ask_entering`).
    pub(super) fn as_enters_answer(&mut self, seat: usize, decision: &Decision) -> DecisionAnswer {
        if self.commander_game() { self.ask_entering(seat, decision) } else { self.decider.decide(decision) }
    }
}
