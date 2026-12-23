//! "Choose a card name" (CR 201.3): the ask, and what its quick picks may show.

use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};
use crate::effect::Effect;
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::PendingEffectState;

impl GameState {
    /// `namer`'s card name; a headless seat takes the first of `suggestions`.
    /// `None`: the question is parked, and `effect` runs again once answered.
    pub(super) fn name_a_card(
        &mut self,
        namer: usize,
        suggestions: Vec<String>,
        ctx: &EffectContext,
        effect: &Effect,
    ) -> Option<String> {
        if let Some(name) = self.scratch.names_this_resolution.get(&namer).cloned() {
            self.scratch.names_this_resolution.remove(&namer);
            return Some(name);
        }
        let decision = Decision::NameCard {
            source: ctx.source.unwrap_or(CardId(0)),
            source_name: ctx.source_name.unwrap_or_default().to_string(),
            suggestions,
            restriction: None,
        };
        if self.poses_choices(namer) {
            let pending = PendingEffectState::StashNamePending { player: namer };
            self.suspend_signal = Some(Box::new((decision, pending, effect.clone())));
            return None;
        }
        match self.decider.decide(&decision) {
            DecisionAnswer::NamedCard(name) => Some(name),
            _ => Some(String::new()),
        }
    }

    /// A person's quick picks name only cards they could know of: the ranking
    /// a bot plays by reads the opponent's hand and library.
    pub(crate) fn without_hidden_names(&self, mut decision: Decision, seat: usize) -> Decision {
        let Decision::NameCard { suggestions, .. } = &mut decision else { return decision };
        if !self.poses_to_person(seat) {
            return decision;
        }
        let bit = crate::card::seat_bit(seat);
        let open = |c: &&crate::card::CardInstance| !c.face_down || c.controller == seat;
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        seen.extend(self.battlefield.iter().chain(self.exile.iter()).filter(open).map(|c| c.definition.name));
        for (p, pl) in self.players.iter().enumerate() {
            seen.extend(pl.graveyard.iter().chain(pl.command.iter()).map(|c| c.definition.name));
            let hidden = pl.hand.iter().chain(pl.library.iter());
            seen.extend(hidden.filter(|c| p == seat || c.known_to & bit != 0).map(|c| c.definition.name));
        }
        suggestions.retain(|n| seen.contains(n.as_str()));
        decision
    }
}
