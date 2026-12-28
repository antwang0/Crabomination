//! "Whenever a card is put into exile" (The War Doctor, Stonebinder's Familiar), "from your graveyard" (Rakshasa Vizier), "from your
//! library" (Laelia): cards are exiled by effects, by costs, off the stack and by replacements, along paths that don't all say so. While a
//! permanent that listens is in play, exile is compared with what it last held as each action ends, which no path into exile can miss.

use super::GameState;
use super::types::GameEvent;
use crate::card::{CardDefinition, CardId};
use crate::effect::{EventKind, EventScope, exile_from};

/// Exile, and each graveyard and library, as the last action left them.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ExileWatch {
    exiled: Vec<CardId>,
    graveyards: Vec<Vec<CardId>>,
    libraries: Vec<Vec<CardId>>,
    /// What this action's events have told of since: exiled at all, and from a zone they name.
    said: Vec<CardId>,
    placed: Vec<CardId>,
}

fn listens(def: &CardDefinition) -> bool {
    def.triggered_abilities
        .iter()
        .any(|t| matches!(t.event.kind, EventKind::CardExiled | EventKind::CardExiledFrom(_)) && t.event.scope != EventScope::SelfSource)
}

impl GameState {
    /// CR 702.185a — is this card in exile for having been warped? Asked of the card there, not of what it was as it left.
    pub(crate) fn warped_into_exile(&self, id: CardId) -> bool {
        use crate::card::MayPlayDuration::WhileExiledFromALaterTurn;
        self.exile.iter().any(|c| c.id == id && c.may_play_until.is_some_and(|m| m.duration == WhileExiledFromALaterTurn))
    }

    fn exile_snapshot(&self) -> ExileWatch {
        ExileWatch {
            exiled: self.exile.iter().map(|c| c.id).collect(),
            graveyards: self.players.iter().map(|p| p.graveyard.iter().map(|c| c.id).collect()).collect(),
            libraries: self.players.iter().map(|p| p.library.iter().map(|c| c.id).collect()).collect(),
            ..Default::default()
        }
    }

    /// Start watching as a permanent that listens enters; note what `events` tell of.
    pub(super) fn heed_exiles(&mut self, events: &[GameEvent]) {
        if let Some(watch) = &mut self.exile_watch {
            for e in events {
                match e {
                    GameEvent::PermanentExiled { card_id } => watch.said.push(*card_id),
                    GameEvent::CardExiledFrom { card_id, .. } => watch.placed.push(*card_id),
                    _ => {}
                }
            }
            return;
        }
        let entered = |e: &GameEvent| match e {
            GameEvent::PermanentEntered { card_id } => self.battlefield_find(*card_id).is_some_and(|c| listens(&c.definition)),
            _ => false,
        };
        if events.iter().any(entered) {
            self.exile_watch = Some(Box::new(self.exile_snapshot()));
        }
    }

    /// As an action ends: what it put into exile and no event told of is heard now, by `CardExiledFrom` with the zone it came from, and
    /// with none for a listener that asks of no zone. Off once nobody listens.
    pub(super) fn hear_untold_exiles(&mut self) {
        let Some(old) = self.exile_watch.take() else { return };
        if !self.battlefield.iter().any(|c| listens(&c.definition)) {
            return;
        }
        let mut out = Vec::new();
        for card in self.exile.iter().filter(|c| !c.is_token && !old.exiled.contains(&c.id)) {
            let id = card.id;
            let held = |piles: &[Vec<CardId>]| piles.iter().position(|p| p.contains(&id));
            if !old.placed.contains(&id) {
                let origin = held(&old.graveyards)
                    .map(|p| (p, exile_from::GRAVEYARD))
                    .or_else(|| held(&old.libraries).map(|p| (p, exile_from::LIBRARY)));
                if let Some((player, from)) = origin {
                    out.push(GameEvent::CardExiledFrom { card_id: id, player, from });
                }
            }
            if !old.said.contains(&id) {
                out.push(GameEvent::CardExiledFrom { card_id: id, player: card.owner, from: 0 });
            }
        }
        if !out.is_empty() {
            self.dispatch_triggers_for_events(&out);
        }
        self.exile_watch = Some(Box::new(self.exile_snapshot()));
    }
}
