//! CR 612 / 611.2b — a text-box exchange that lasts "for as long as [the
//! source] remains on the battlefield" (Exchange of Words). The swap is baked
//! into both instances; this records each side's own text so the source's
//! departure gives it back.

use super::GameState;
use crate::card::{ActivatedAbility, CardId, Keyword, LoyaltyAbility, StaticAbility, TriggeredAbility};

/// A permanent's text box as `Effect::ExchangeTextBoxes` swaps it.
pub(crate) type TextBox =
    (Vec<Keyword>, Vec<StaticAbility>, Vec<ActivatedAbility>, Vec<TriggeredAbility>, Vec<LoyaltyAbility>);

/// One source-bound exchange: each side's own text, `None` once that side
/// has left the battlefield (CR 400.7 — the swap ended with that object).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct TextExchange {
    pub(crate) source: CardId,
    pub(crate) sides: [Option<(CardId, TextBox)>; 2],
}

impl GameState {
    /// The text box of battlefield permanent `id`.
    pub(crate) fn text_box_of(&self, id: CardId) -> Option<TextBox> {
        let d = &self.battlefield_find(id)?.definition;
        Some((
            d.keywords.clone(),
            d.static_abilities.clone(),
            d.activated_abilities.clone(),
            d.triggered_abilities.clone(),
            d.loyalty_abilities.clone(),
        ))
    }

    /// Writes `text` into battlefield permanent `id` (a baked grant: it goes
    /// as the object leaves, CR 400.7).
    pub(crate) fn set_text_box(&mut self, id: CardId, text: TextBox) {
        if let Some(c) = self.battlefield_find_mut(id) {
            let (kw, st, ac, tr, lo) = text;
            let d = c.bake_grant();
            d.keywords = kw;
            d.static_abilities = st;
            d.activated_abilities = ac;
            d.triggered_abilities = tr;
            d.loyalty_abilities = lo;
        }
    }

    /// Called as `id` leaves the battlefield: a side that leaves drops out of
    /// its exchange; a source that leaves ends its exchanges, each remaining
    /// side getting its own text back (CR 611.2b).
    pub(crate) fn end_text_exchanges_on_leave(&mut self, id: CardId) {
        if self.text_exchanges.is_empty()
            || !self.text_exchanges.iter().any(|x| x.source == id || x.sides.iter().flatten().any(|s| s.0 == id))
        {
            return;
        }
        let mut ended = Vec::new();
        self.text_exchanges.retain_mut(|x| {
            for side in &mut x.sides {
                if side.as_ref().is_some_and(|s| s.0 == id) {
                    *side = None;
                }
            }
            if x.source == id {
                ended.extend(x.sides.iter_mut().filter_map(Option::take));
                return false;
            }
            x.sides.iter().any(Option::is_some)
        });
        for (side, text) in ended {
            self.set_text_box(side, text);
        }
    }
}
