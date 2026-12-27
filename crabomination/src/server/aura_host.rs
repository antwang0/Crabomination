//! Aura hosts the generic auto-targeter gets wrong.
//!
//! Pariah ("all damage that would be dealt to you is dealt to enchanted
//! creature instead") on an opposing creature turns your damage into theirs —
//! unless that creature answers damage with damage. The generic auto-targeter
//! put a seat's Pariah on an opponent's Brash Taunter: every hit on the
//! caster fed Taunter, Taunter hit the caster, and the last two seats drew by
//! CR 104.4b (3-seat pod 31980 game 53).
//!
//! An attachment whose own trigger copies its host (Endless Evil, Helm of the
//! Host) never goes on a token doubler: the copies compound (CR 614.13).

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

/// The host for an Aura that copies its host: what it may enchant (Mechanized Production's
/// artifact) with no token multiplier, ours first, one whose copy the legend rule won't take,
/// most valuable; `None` skips the cast. Endless Evil
/// on Adrix and Nev, Twincasters made 920 Adrixes, a board cap (4-seat pod
/// 31983 game 613). `def` is the face being cast (a disturbed Mirrorhall
/// Mimic's Ghastly Mimicry).
pub(super) fn copying_aura_host(
    state: &GameState,
    seat: usize,
    aura: crate::card::CardId,
    def: &CardDefinition,
    w: &super::bot::EvalWeights,
) -> Option<Target> {
    let filter = def.effect.primary_target_filter();
    let sheds_legend = def.triggered_abilities.iter().any(|t| {
        t.effect.any_nested(&|e| matches!(e, crate::effect::Effect::CreateTokenCopyOf { non_legendary: true, .. }))
    });
    let lasts = |c: &CardInstance| sheds_legend || !c.definition.supertypes.contains(&crate::card::Supertype::Legendary);
    state
        .battlefield
        .iter()
        .filter(|c| {
            (filter.is_some() || state.computed_is_creature(c))
                && !GameState::multiplies_tokens(c)
                && filter
                    .as_ref()
                    .is_none_or(|f| state.evaluate_requirement_static(f, &Target::Permanent(c.id), seat, Some(aura)))
        })
        .max_by_key(|c| (c.controller == seat, lasts(c), super::bot::permanent_value(state, c.id, w), std::cmp::Reverse(c.id)))
        .map(|c| Target::Permanent(c.id))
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

    /// CR 614.13 — Endless Evil's upkeep copy of its host compounds on a
    /// token doubler: it goes on the plain creature, never on Adrix and Nev
    /// (920 Adrixes, a board cap; 4-seat pod 31983 game 613). Bug fix.
    #[test]
    fn endless_evil_skips_a_token_doubler_host() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::adrix_and_nev_twincasters());
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let evil = g.add_card_to_hand(0, crate::catalog::endless_evil());
        g.players[0].mana_pool.add(crate::mana::Color::Blue, 3);
        let w = crate::server::bot::EvalWeights::default();
        let aimed: Vec<Option<Target>> = crate::server::bot::cast_candidates(&g, 0, &w, None)
            .into_iter()
            .filter_map(|(a, _)| match a {
                GameAction::CastSpell { card_id, target, .. } if card_id == evil => Some(target),
                _ => None,
            })
            .collect();
        assert_eq!(aimed, vec![Some(Target::Permanent(bears))]);
    }

    /// CR 614.13 — the disturb cast of Mirrorhall Mimic's Ghastly Mimicry
    /// skips a token doubler too: put on an opponent's Mondrak, Glory Dominus
    /// it made 932 Mondraks (7 seats 32191 game 2211). Bug fix.
    #[test]
    fn a_disturbed_ghastly_mimicry_skips_a_token_doubler_host() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(1, crate::catalog::mondrak_glory_dominus());
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let mimic = g.add_card_to_graveyard(0, crate::catalog::mirrorhall_mimic());
        g.players[0].mana_pool.add(crate::mana::Color::Blue, 4);
        let w = crate::server::bot::EvalWeights::default();
        let aimed: Vec<Option<Target>> = crate::server::bot::cast_candidates(&g, 0, &w, None)
            .into_iter()
            .filter_map(|(a, _)| match a {
                GameAction::CastDisturb { card_id, target, .. } if card_id == mimic => Some(target),
                _ => None,
            })
            .collect();
        assert_eq!(aimed, vec![Some(Target::Permanent(bears))]);
    }
}
