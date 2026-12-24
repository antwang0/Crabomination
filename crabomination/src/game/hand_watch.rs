//! Cards that reached a hand this turn, and how: "cards you drew this turn"
//! (Captain Eberhart), "put into your hand this turn" (Quicksilver Servitor),
//! "put into your hand from your library" (Kithkin Brinefarer). Off until a
//! card that asks enters (`Effect::WatchHandArrivals`); then each trigger
//! dispatch compares the hands with what they and the libraries last held,
//! which no path into a hand can miss.

use super::GameState;
use super::types::GameEvent;
use crate::card::CardId;
use crate::effect::KeywordAct;

/// Every hand and library as the last dispatch left them, by seat.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HandWatch {
    hands: Vec<Vec<CardId>>,
    libraries: Vec<Vec<CardId>>,
}

impl GameState {
    fn hand_snapshot(&self) -> HandWatch {
        HandWatch {
            hands: self.players.iter().map(|p| p.hand.iter().map(|c| c.id).collect()).collect(),
            libraries: self.players.iter().map(|p| p.library.iter().map(|c| c.id).collect()).collect(),
        }
    }

    /// Start watching. What was drawn before now this turn is the newest cards
    /// in each hand, as many as its player has drawn.
    pub(crate) fn watch_hand_arrivals(&mut self) {
        if self.hand_watch.is_some() {
            return;
        }
        let drawn: Vec<(CardId, bool)> = self
            .players
            .iter()
            .flat_map(|p| p.hand.iter().rev().take(p.cards_drawn_this_turn as usize).map(|c| (c.id, true)))
            .collect();
        if !drawn.is_empty() {
            self.turn.hand_arrivals.extend(drawn);
        }
        self.hand_watch = Some(Box::new(self.hand_snapshot()));
    }

    /// Record what is new in each hand since the last dispatch; the cards that
    /// came from their owner's library, as events.
    pub(super) fn note_hand_arrivals(&mut self, events: &[GameEvent]) -> Vec<GameEvent> {
        let Some(old) = self.hand_watch.take() else { return Vec::new() };
        let now = self.hand_snapshot();
        let mut out = Vec::new();
        for (p, hand) in now.hands.iter().enumerate() {
            for &id in hand {
                if old.hands.get(p).is_some_and(|h| h.contains(&id)) {
                    continue;
                }
                let drawn = events.iter().any(|e| matches!(e, GameEvent::CardDrawn { card_id, .. } if *card_id == id));
                self.turn.hand_arrivals.retain(|(c, _)| *c != id);
                self.turn.hand_arrivals.push((id, drawn));
                if old.libraries.get(p).is_some_and(|l| l.contains(&id)) {
                    out.push(GameEvent::Acted { act: KeywordAct::PutIntoHandFromLibrary, player: p, card_id: id });
                }
            }
        }
        self.hand_watch = Some(Box::new(now));
        out
    }

    /// `id` reached a hand this turn; with `drawn`, by being drawn.
    pub(crate) fn arrived_in_hand_this_turn(&self, id: CardId, drawn: bool) -> bool {
        self.turn.hand_arrivals.iter().any(|&(c, d)| c == id && (d || !drawn))
    }
}
