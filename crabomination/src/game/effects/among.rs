//! Values read over a selector's cards: the distinct card types among them
//! (Occult Epiphany, CR 205.2a) and the opponents who control one of them
//! (Sudden Salvation).

use crate::effect::Selector;
use crate::game::effects::{EffectContext, EntityRef};
use crate::game::GameState;

impl GameState {
    fn among_card_ids(&self, sel: &Selector, ctx: &EffectContext) -> Vec<crate::card::CardId> {
        self.resolve_selector(sel, ctx)
            .into_iter()
            .filter_map(|e| match e {
                EntityRef::Permanent(c) | EntityRef::Card(c) => Some(c),
                _ => None,
            })
            .collect()
    }

    /// CR 608.2h — the card types of an object: as it is on the battlefield, as it last was there if this resolution
    /// took it off, or as its card is.
    pub(crate) fn card_types_as_it_was(&self, id: crate::card::CardId) -> Vec<crate::card::CardType> {
        if let Some(cp) = self.computed_permanent(id) {
            return cp.card_types().to_vec();
        }
        self.target_lki(id)
            .or_else(|| self.lki_snapshot(id))
            .or_else(|| self.find_card_anywhere(id))
            .map(|c| c.definition.card_types.clone())
            .unwrap_or_default()
    }

    /// `Value::CardTypesAmong` — CR 205.2a card types, each counted once.
    pub(crate) fn card_types_among(&self, sel: &Selector, ctx: &EffectContext) -> i32 {
        let mut seen: Vec<crate::card::CardType> = Vec::new();
        for id in self.among_card_ids(sel, ctx) {
            // A card in exile or a graveyard is the card, whatever it was in play.
            let types = self
                .computed_permanent(id)
                .map(|cp| cp.card_types().to_vec())
                .or_else(|| self.find_card_anywhere(id).map(|c| c.definition.card_types.clone()));
            for t in types.unwrap_or_default() {
                if !seen.contains(&t) {
                    seen.push(t);
                }
            }
        }
        seen.len() as i32
    }

    /// `Value::OpponentsControllingAnyOf` — opponents of the resolving
    /// controller who control at least one of the selected permanents.
    pub(crate) fn opponents_controlling_any_of(&self, sel: &Selector, ctx: &EffectContext) -> i32 {
        let opponents = self.opponents_of(ctx.controller);
        let mut seen: Vec<usize> = Vec::new();
        for id in self.among_card_ids(sel, ctx) {
            if let Some(c) = self.battlefield_find(id)
                && opponents.contains(&c.controller)
                && !seen.contains(&c.controller)
            {
                seen.push(c.controller);
            }
        }
        seen.len() as i32
    }

    /// `Predicate::AnOpponentsTopCardSharesCardTypeWith` — Gandalf, Westward
    /// Voyager: some living opponent's top card shares a card type with the
    /// card `sel` names (the spell that triggered it).
    pub(crate) fn an_opponents_top_card_shares_type(&self, sel: &Selector, ctx: &EffectContext) -> bool {
        let types: Vec<crate::card::CardType> = self
            .among_card_ids(sel, ctx)
            .into_iter()
            .flat_map(|id| self.card_types_as_it_was(id))
            .collect();
        self.opponents_of(ctx.controller).into_iter().filter(|&o| self.players[o].is_alive()).any(|o| {
            self.players[o]
                .library
                .first()
                .is_some_and(|top| top.definition.card_types.iter().any(|t| types.contains(t)))
        })
    }
}
