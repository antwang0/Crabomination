//! A card cast without paying its mana cost is cast by whichever of its faces the effect allows (CR 601.3e, 709.3a, 712.11b,
//! 715.3a): cascading into Bonecrusher Giant may be Stomp, and into Valki it is not Tibalt (CR 702.85a). While it is announced
//! the card wears the face where it is, so every check and cost reads that spell; on the stack it is the whole card again,
//! marked as the ordinary cast of that face marks it.

use std::sync::Arc;

use super::GameState;
use super::types::{CastFace, GameAction};
use crate::card::{CardDefinition, CardId, CardInstance, SelectionRequirement, Zone};
use crate::effect::Effect;

/// A face its caster chose over the front.
pub(crate) struct FreeFace {
    /// The card as that spell alone.
    pub shown: CardInstance,
    cast: GameAction,
}

/// `ResolutionScratch::worn_face`: `card` in its zone, announced as `cast`; `whole` is what it is otherwise.
#[derive(Clone)]
pub(crate) struct WornFace {
    card: CardId,
    cast: GameAction,
    whole: Arc<CardDefinition>,
}

impl GameState {
    /// The faces of `card` but its front that `player` could cast for free from `zone` and `fits` allows.
    fn free_faces(&self, card: &CardInstance, player: usize, zone: Zone, fits: &SelectionRequirement) -> Vec<FreeFace> {
        let front = &card.definition;
        Self::other_faces(card)
            .into_iter()
            .map(|(shown, effect, cast)| {
                if matches!(cast, GameAction::CastSpellBack { .. }) {
                    return FreeFace { shown, cast };
                }
                let extra = if front.adventure.is_some() { front.adventure_additional_cast_cost.clone() } else { Vec::new() };
                let def = CardDefinition {
                    effect: effect.clone(),
                    additional_cast_cost: extra,
                    cast_condition: None,
                    // Its mana value is the half's own.
                    split: None,
                    ..(*shown.definition.arc()).clone()
                };
                let mut shown = CardInstance::new(card.id, def, card.owner);
                shown.controller = card.controller;
                FreeFace { shown, cast }
            })
            .filter(|f| self.evaluate_requirement_on_card(fits, &f.shown, player) && self.free_face_castable(&f.shown, player, zone))
            .collect()
    }

    fn free_face_castable(&self, shown: &CardInstance, player: usize, zone: Zone) -> bool {
        (zone == Zone::Hand || !self.cast_from_zone_blocked(player, &shown.definition, zone))
            && !self.resolution_cast_locked(player, shown)
            && self.auto_cast_aim(shown, player, 0).is_some()
    }

    /// The face `player` casts `card` by; inner `None`, its front. The dearest leads. `fits` as in
    /// `Effect::CastFreeNaming`. Outer `None` is a suspend.
    pub(crate) fn ask_free_face(
        &mut self,
        cursor: &mut usize,
        card: &CardInstance,
        player: usize,
        zone: Zone,
        fits: Option<&SelectionRequirement>,
        rerun: &Effect,
    ) -> Option<Option<FreeFace>> {
        let Some(fits) = fits.filter(|_| self.asks_immediate_cast(player)) else { return Some(None) };
        let mut faces: Vec<Option<FreeFace>> = self.free_faces(card, player, zone, fits).into_iter().map(Some).collect();
        if faces.is_empty() {
            return Some(None);
        }
        if self.free_face_castable(card, player, zone) {
            faces.insert(0, None);
        }
        let of = |f: &Option<FreeFace>| f.as_ref().map_or(card, |f| &f.shown).definition.arc();
        faces.sort_by_key(|f| std::cmp::Reverse(of(f).cost.cmc()));
        let at = if faces.len() == 1 {
            0
        } else {
            let names = faces.iter().map(|f| of(f).half_name(0).to_string()).collect();
            let prompt = format!("Cast which half of {}?", card.definition.name);
            self.ask_seat_option(cursor, player, prompt, card.id, names, rerun)?
        };
        Some(faces.swap_remove(at))
    }

    /// `cast`, with `card` announced as `face`.
    pub(crate) fn wearing<R>(&mut self, card: CardId, face: Option<FreeFace>, cast: impl FnOnce(&mut Self) -> R) -> R {
        let Some(face) = face else { return cast(self) };
        let Some(c) = self.find_card_anywhere_mut(card) else { return cast(self) };
        let whole = c.definition.arc();
        c.set_definition(face.shown.definition.arc());
        self.scratch.worn_face = Some(Box::new(WornFace { card, cast: face.cast, whole }));
        let out = cast(self);
        // Not cast: the card is itself again where it was.
        if let Some(worn) = self.scratch.worn_face.take()
            && let Some(c) = self.find_card_anywhere_mut(card)
        {
            c.set_definition(worn.whole);
        }
        out
    }

    /// `card`, paid for and on its way to the stack, is the whole card cast by the face it wore.
    pub(crate) fn take_off_face(&mut self, card: &mut CardInstance) -> CastFace {
        use GameAction as A;
        if self.scratch.worn_face.as_ref().is_none_or(|w| w.card != card.id) {
            return CastFace::Front;
        }
        let Some(worn) = self.scratch.worn_face.take() else { return CastFace::Front };
        card.set_definition(worn.whole);
        match worn.cast {
            A::CastAdventure { .. } => card.adventuring = true,
            A::CastOmen { .. } => card.omen_casting = true,
            A::CastSplitRight { .. } => card.split_cast = Some(1),
            A::CastSpellBack { .. } => {
                card.play_back_face();
                return CastFace::Back;
            }
            _ => {}
        }
        CastFace::Front
    }
}
