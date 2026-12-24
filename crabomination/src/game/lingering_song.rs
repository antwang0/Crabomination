//! Titania's Song: "If this enchantment leaves the battlefield, this effect
//! continues until end of turn." The static's three layer effects are gathered
//! while it is there; as it goes they are resolved ones until cleanup.

use std::sync::Arc;

use super::GameState;
use super::layers::{AffectedPermanents, ContinuousEffect, EffectDuration, Layer, Modification, PtSublayer};
use crate::card::{CardId, CardType, SelectionRequirement as R};
use crate::effect::StaticEffect;

impl GameState {
    /// `id` is leaving the battlefield (its definition still at hand, wherever it is).
    pub(crate) fn linger_artifact_song(&mut self, id: CardId) {
        let Some(c) = self.find_card_anywhere(id) else { return };
        let sings = self
            .live_statics(c)
            .iter()
            .any(|sa| matches!(sa.effect, StaticEffect::NoncreatureArtifactsLoseAbilities));
        if !sings || c.face_down {
            return;
        }
        let affected = AffectedPermanents::CardMatch {
            source_controller: c.controller,
            requirement: Arc::new(R::Artifact.and(R::Not(Arc::new(R::Creature)))),
        };
        let timestamp = c.object_timestamp();
        for (layer, sublayer, modification) in [
            (Layer::L4Type, None, Modification::AddCardType(CardType::Creature)),
            (Layer::L6Ability, None, Modification::RemoveAllAbilities),
            (Layer::L7PowerTough, Some(PtSublayer::SetValue), Modification::SetPowerToughnessToManaValue),
        ] {
            self.continuous_effects.push(ContinuousEffect {
                timestamp,
                source: id,
                affected: affected.clone(),
                layer,
                sublayer,
                duration: EffectDuration::UntilEndOfTurn,
                modification,
            });
        }
    }
}
