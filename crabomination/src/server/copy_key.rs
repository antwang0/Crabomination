//! Interchangeable-copy keys for bot sinks that dry-run once per permanent.
//!
//! A sink that scores each of N identical tokens re-runs the same probe N
//! times (Ygra's Foods, Dan Lewis's Equipment). [`CopyKey`] names a creature
//! no observable field separates from another copy, so a refused probe on one
//! stands for all of them.

use crate::card::{CardId, CardInstance};
use crate::game::GameState;
use crate::card::Keyword;
use crate::mana::ColorSet;

/// What a probe of `card` can read that an identical copy might not: the
/// printed card, its token-ness, tap / sickness / damage, its computed P/T,
/// keywords and colors, and how many abilities it has (granted ones
/// included). `None` when a field outside the key could tell copies apart:
/// counters, an attachment either way, a face-down card, damage history.
#[derive(Clone, PartialEq)]
pub(super) struct CopyKey {
    name: &'static str,
    token: bool,
    tapped: bool,
    sick: bool,
    damage: u32,
    power: i32,
    toughness: i32,
    colors: ColorSet,
    keywords: Vec<Keyword>,
    abilities: usize,
}

impl CopyKey {
    pub(super) fn of(state: &GameState, card: &CardInstance, abilities: usize) -> Option<Self> {
        if card.face_down
            || card.counter_sum() != 0
            || card.attached_to.is_some()
            || card.attached_to_player.is_some()
            || !card.damaged_by_this_turn.is_empty()
            || has_attachment(state, card.id)
        {
            return None;
        }
        let cp = state.computed_permanent(card.id)?;
        Some(Self {
            name: card.definition.name,
            token: card.is_token,
            tapped: card.tapped,
            sick: card.summoning_sick,
            damage: card.damage,
            power: cp.power,
            toughness: cp.toughness,
            colors: cp.colors,
            keywords: cp.keywords().to_vec(),
            abilities,
        })
    }
}

fn has_attachment(state: &GameState, id: CardId) -> bool {
    state.battlefield.iter().any(|c| c.attached_to == Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CounterType;

    /// Two untouched Bears share a key; a tap, a counter or an Aura on one
    /// tells it apart (a counter or an attachment keys it out entirely).
    #[test]
    fn a_copy_key_separates_what_a_probe_could_read() {
        let mut g = crate::game::multi_player_game(3);
        let a = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let b = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let key = |g: &GameState, id| CopyKey::of(g, g.battlefield_find(id).unwrap(), 0);
        assert!(key(&g, a).is_some() && key(&g, a) == key(&g, b));
        g.battlefield_find_mut(b).unwrap().tapped = true;
        assert!(key(&g, a) != key(&g, b), "tapped");
        g.battlefield_find_mut(b).unwrap().tapped = false;
        g.battlefield_find_mut(b).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        assert!(key(&g, b).is_none(), "counters");
        let aura = g.add_card_to_battlefield(0, crate::catalog::rancor());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(a);
        assert!(key(&g, a).is_none(), "enchanted");
    }
}
