//! Pariah ("all damage that would be dealt to you is dealt to enchanted
//! creature instead") on an opposing creature turns your damage into theirs —
//! unless that creature answers damage with damage. The generic auto-targeter
//! put a Rograkh seat's Pariah on an opponent's Brash Taunter: every hit on
//! the caster fed Taunter, Taunter hit the caster, and the last two seats
//! drew by CR 104.4b (3-seat pod 31980 game 53).

use crate::card::{CardDefinition, CardInstance, EventKind, EventScope, Keyword};
use crate::effect::StaticEffect;
use crate::game::{GameState, Target};

/// An Aura that sends its controller's damage to the enchanted creature.
pub(super) fn is_redirect_aura(def: &CardDefinition) -> bool {
    def.static_abilities.iter().any(|s| matches!(s.effect, StaticEffect::RedirectControllerDamageToEquippedCreature))
        && def.subtypes.enchantment_subtypes.contains(&crate::card::EnchantmentSubtype::Aura)
}

/// "Whenever this is dealt damage" — Brash Taunter, Boros Reckoner, Stuffy Doll.
fn answers_damage(c: &CardInstance) -> bool {
    c.definition
        .triggered_abilities
        .iter()
        .any(|t| t.event.kind == EventKind::DealtDamage && matches!(t.event.scope, EventScope::SelfSource))
}

/// The host for a redirect Aura: an opposing creature that soaks the damage
/// without answering it, most valuable first (an indestructible one only
/// absorbs); else our own creature that turns it outward (our Brash Taunter)
/// or survives it. `None` skips the cast.
pub(super) fn redirect_aura_host(state: &GameState, seat: usize, aura: &CardInstance, w: &super::bot::EvalWeights) -> Option<Target> {
    let filter = aura.definition.effect.primary_target_filter();
    let legal = |c: &CardInstance| {
        state.computed_is_creature(c)
            && filter
                .as_ref()
                .is_none_or(|f| state.evaluate_requirement_static(f, &Target::Permanent(c.id), seat, Some(aura.id)))
    };
    let indestructible = |c: &CardInstance| state.computed_permanent_on(c).is_some_and(|cp| cp.keywords().contains(&Keyword::Indestructible));
    let theirs = state
        .battlefield
        .iter()
        .filter(|c| !state.same_team(c.controller, seat) && legal(c) && !answers_damage(c))
        .max_by_key(|c| (!indestructible(c), super::bot::permanent_value(state, c.id, w), std::cmp::Reverse(c.id)));
    let host = theirs.or_else(|| {
        state
            .battlefield
            .iter()
            .filter(|c| c.controller == seat && legal(c) && (answers_damage(c) || indestructible(c)))
            .max_by_key(|c| (answers_damage(c), std::cmp::Reverse(c.id)))
    });
    host.map(|c| Target::Permanent(c.id))
}

#[cfg(test)]
mod tests {
    use crate::game::types::{GameAction, Target, TurnStep};

    /// CR 104.4b — Pariah never goes on an opponent's Brash Taunter (its
    /// "deals that much damage to target opponent" comes straight back
    /// through Pariah, a mandatory loop): with Taunter the only opposing
    /// creature and only a plain creature of ours, the cast is skipped.
    #[test]
    fn pariah_skips_a_host_that_answers_damage() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(1, crate::catalog::brash_taunter());
        g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let pariah = g.add_card_to_hand(0, crate::catalog::pariah());
        g.players[0].mana_pool.add(crate::mana::Color::White, 3);
        let w = crate::server::bot::EvalWeights::default();
        let aimed: Vec<Option<Target>> = crate::server::bot::cast_candidates(&g, 0, &w, None)
            .into_iter()
            .filter_map(|(a, _)| match a {
                GameAction::CastSpell { card_id, target, .. } if card_id == pariah => Some(target),
                _ => None,
            })
            .collect();
        assert_eq!(aimed, vec![], "neither Brash Taunter nor our soft Bears");
    }
}
