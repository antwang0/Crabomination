//! A holiday promo. Tests in `tests/recent_b/together_a.rs`.

use super::cmdr_kit::*;
use crate::card::{ArtifactSubtype, CardDefinition, CardType, EventKind, EventScope, EventSpec, MayPlayDuration, Predicate, SelectionRequirement as R, TriggeredAbility};
use crate::effect::{ActivationTrait, Effect, PlayerRef, Selector};
use crate::mana::{cost, generic, r, w};

/// Feldon's Candy Cane — {1}{R}{W}. Cards leave your graveyard: a Food. Eat one (its own ability, paid for with itself): your top
/// card is yours to play this turn.
pub fn feldons_candy_cane() -> CardDefinition {
    let eaten = Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasArtifactSubtype(ArtifactSubtype::Food) };
    CardDefinition {
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::CardLeftGraveyard, EventScope::YourControl).once_per_batch(),
                effect: Effect::CreateToken { who: PlayerRef::You, count: n(1), definition: arc(crabomination_base::tokens::food_token()) },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::AbilityActivatedWith(ActivationTrait::Sacrifice), EventScope::YourControl).with_filter(eaten),
                effect: Effect::ExileTopAndGrantMayPlay {
                    who: PlayerRef::You,
                    count: n(1),
                    duration: MayPlayDuration::EndOfThisTurn,
                    pay_any_color: false,
                    max_mana_value: None,
                    pay_own_cost: true,
                    uncast_penalty: None,
                },
            },
        ],
        name: "Feldon's Candy Cane",
        cost: cost(&[generic(1), r(), w()]),
        card_types: vec![CardType::Artifact],
        ..Default::default()
    }
}
