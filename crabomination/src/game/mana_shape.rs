//! Shape questions about a printed mana ability: can an estimate count it,
//! how much and which colours it makes, is its amount a runtime value.
//!
//! Shared by `server::bot::available_mana` and
//! `game::actions::mana_summary_of` (PERF `(-317)`); here because `actions.rs`
//! must not depend on `server::bot`, and one copy beats two hand-written ones.
//!
//! Every function is pure in the ability/effect (no board, instance or seat),
//! which is what makes `mana_summary_of`'s per-definition pack sound.

use crate::effect::{ActivatedAbility, Effect, ManaPayload};

// ⚠ `#[inline]` on each of these is load-bearing: `release-fast` has 16
// codegen units and no LTO, so without it a cross-module callee is a call
// (moving the file without it cost +0.10..0.18 %). `accumulate_mana_colors_seq`
// keeps `#[inline(never)]` — PERF `(-136)`'s deliberate out-of-line recursion.

/// The mana of an ability that reveals cards from a hand first (Metalworker);
/// any other effect is itself.
#[inline]
pub(crate) fn mana_body(eff: &Effect) -> &Effect {
    match eff {
        Effect::RevealAnyNumberFromHand { then, .. } => then,
        _ => eff,
    }
}

#[inline]
pub(crate) fn accumulate_mana_colors(eff: &Effect, set: &mut crate::mana::ColorSet) {
    match eff {
        Effect::AddMana { pool, .. } => accumulate_payload_colors(pool, set),
        // The recursion is the only `call` site and it fires on 1 % of asks;
        // out of line the rest pay no frame. See `(-136)`.
        Effect::Seq(v) => accumulate_mana_colors_seq(v, set),
        Effect::RevealAnyNumberFromHand { then, .. } => accumulate_mana_colors_seq(std::slice::from_ref(then), set),
        _ => {}
    }
}

#[inline(never)]
pub(crate) fn accumulate_mana_colors_seq(v: &[Effect], set: &mut crate::mana::ColorSet) {
    v.iter().for_each(|e| accumulate_mana_colors(e, set));
}

#[inline]
pub(crate) fn accumulate_payload_colors(pool: &ManaPayload, set: &mut crate::mana::ColorSet) {
    match pool {
        ManaPayload::Colors(cs) | ManaPayload::OfColors(cs, _) => {
            cs.iter().for_each(|c| set.insert(*c))
        }
        ManaPayload::OfColor(c, _) => set.insert(*c),
        ManaPayload::AnyOneColor(_)
        | ManaPayload::AnyColorInCommanderIdentity
        | ManaPayload::CircledColors
        | ManaPayload::AnyColors(_)
        | ManaPayload::DifferentColors(_)
        | ManaPayload::EachOfDifferentColors { .. }
        | ManaPayload::AnyColorOpponentCouldProduce
        | ManaPayload::AnyColorYouCouldProduce
        | ManaPayload::AnyColorABasicLandYouControlCouldProduce
        | ManaPayload::AnyColorAGateYouControlCouldProduce
        | ManaPayload::AnyTypeALandYouControlCouldProduce(_)
        | ManaPayload::AnyTypeAGateYouControlCouldProduce
        | ManaPayload::AnyTypeTriggerSourceProduces
        | ManaPayload::AnyTypeSacrificedLandProduces
        | ManaPayload::AnyTypeUntappedLandCouldProduce
        | ManaPayload::NotedForLastExiled
        | ManaPayload::DevotionOfChosenColor => *set = crate::mana::ColorSet::all(),
        ManaPayload::Colorless(_) => {}
        // Could produce any single color the rock was set to — treat as
        // potentially any color for the bot's mana-base reasoning.
        ManaPayload::ChosenColorOfSource
        | ManaPayload::DraftNotedColorOfSource
        | ManaPayload::ImprintedCardColor
        | ManaPayload::AnyColorAmongLegendaries
        | ManaPayload::AnyColorAmongLegendaryCreatureCardsInYourGraveyard
        | ManaPayload::AnyColorAmongCardsInYourGraveyard
        | ManaPayload::AnyColorOfSource
        | ManaPayload::AnyColorAmongExiledWithSource
        | ManaPayload::AnyColorAmongYourPermanents
        | ManaPayload::AnyColorAmongPermanents
        | ManaPayload::OneOfEachColorAmongYourPermanents
        | ManaPayload::OneOfEachColorAmongYourMonocoloredPermanents
        | ManaPayload::OneOfEachColorAmongExiledWithSource => *set = crate::mana::ColorSet::all(),
        ManaPayload::Restricted(inner, _) | ManaPayload::RestrictedToChosenType(inner)
                    | ManaPayload::RestrictedToChosenTypePlain(inner)
                    | ManaPayload::RestrictedToChosenTypeOrAbility(inner)
                    | ManaPayload::RestrictedToChosenTypeSpellOrAbility(inner)
                    | ManaPayload::RestrictedToChosenTypeOrLegendary(inner)
                    | ManaPayload::RestrictedToChosenColorMono(inner) => {
            accumulate_payload_colors(inner, set)
        }
    }
}

/// A mana ability the bot is willing to count toward affordability: it
/// costs a tap and nothing the bot would regret.
///
/// Colour-choice sources and painland life costs count (auto-tap uses them);
/// sources that consume a real resource (sacrifice, discard, exile, energy)
/// don't, so the bot never commits to lines that spend what it would keep.
#[inline]
pub(crate) fn is_countable_mana_ability(a: &ActivatedAbility) -> bool {
    !a.sac_cost && countable_but_for_its_sacrifice(a)
}

/// [`is_countable_mana_ability`], a Treasure's "Sacrifice this" allowed.
#[inline]
pub(crate) fn countable_but_for_its_sacrifice(a: &ActivatedAbility) -> bool {
    a.tap_cost
        && a.mana_cost.symbols.is_empty()
        && a.sac_other_filter.is_none()
        && a.sac_other_second.is_none()
        && a.sac_other_each.is_empty()
        && a.bounce_other_filter.is_none()
        && a.tap_other_filter.is_none()
        && a.untap_others_cost.is_none()
        && a.tap_n_filter.is_none()
        && a.exile_other_filter.is_none()
        && a.discard_cost.is_none()
        && !a.exile_self_cost
        && a.energy_cost == 0
        && a.collect_evidence_cost.is_none()
        && !a.forage_cost
        && a.condition.is_none()
        && !a.from_graveyard
        && !a.from_hand
        && matches!(mana_body(&a.effect), Effect::AddMana { .. })
}

/// A mana ability whose X is a non-mana cost the activator sizes — "{T},
/// Sacrifice X Goats: Add X mana" (Springjack Pasture), "{T}, Tap X untapped
/// tokens you control: Add X mana" (Hazel). Activated with no X it makes
/// nothing, so the auto-tapper sizes it to the shortfall instead. "Remove X
/// storage counters" (the storage lands) is one more.
/// ⚠ An `x`-sized cost added here wants its arm in `x_sized_mana_capacity`.
#[inline]
pub(crate) fn is_x_sized_mana_ability(a: &ActivatedAbility) -> bool {
    (a.sac_other_x || a.tap_n_x || a.remove_counter_x.is_some()) && !a.mana_cost.has_x()
}

/// Whether a mana ability makes mana only *some* payments may spend —
/// Gideon's Memorial's "spend this mana only to cast planeswalker spells",
/// Cavern of Souls' chosen-type mana. A rider (`SpendRestriction::is_rider`)
/// permits every payment, so it is not one.
///
/// Kept out of the auto-tapper's source table (the kind-aware
/// `pay_with_restricted_sources` retry taps them when they may fund the
/// payment); listed, one was tapped for a pip it could not pay (Gideon's
/// Memorial, 2026-11-22).
pub(crate) fn mana_is_spend_restricted(eff: &Effect) -> bool {
    let Effect::AddMana { pool, .. } = mana_body(eff) else { return false };
    match pool {
        ManaPayload::Restricted(_, r) => !r.is_rider(),
        ManaPayload::RestrictedToChosenType(_)
        | ManaPayload::RestrictedToChosenTypePlain(_)
        | ManaPayload::RestrictedToChosenTypeOrAbility(_)
        | ManaPayload::RestrictedToChosenTypeSpellOrAbility(_)
        | ManaPayload::RestrictedToChosenTypeOrLegendary(_)
        | ManaPayload::RestrictedToChosenColorMono(_) => true,
        _ => false,
    }
}

/// Are the colours a mana ability makes read off the instance or the board
/// (`GameState::live_palette`)?
pub(crate) fn palette_is_live(eff: &Effect) -> bool {
    let Effect::AddMana { pool, .. } = mana_body(eff) else { return false };
    matches!(
        pool,
        ManaPayload::ChosenColorOfSource
            | ManaPayload::AnyColorOfSource
            | ManaPayload::DevotionOfChosenColor
            | ManaPayload::ImprintedCardColor
            | ManaPayload::AnyColorAmongLegendaries
            | ManaPayload::AnyColorAmongLegendaryCreatureCardsInYourGraveyard
            | ManaPayload::AnyColorAmongCardsInYourGraveyard
            | ManaPayload::AnyColorAmongYourPermanents
            | ManaPayload::AnyColorAmongPermanents
            | ManaPayload::OneOfEachColorAmongYourPermanents
            | ManaPayload::OneOfEachColorAmongYourMonocoloredPermanents
            | ManaPayload::AnyColorAmongExiledWithSource
            | ManaPayload::OneOfEachColorAmongExiledWithSource
    )
}

/// Whether a mana ability's amount is a runtime `Value` rather than a
/// constant — [`mana_ability_output`] reports one for those, which is a
/// *lower* bound and so cannot be spent as a per-colour budget.
#[inline]
pub(crate) fn mana_amount_is_dynamic(eff: &Effect) -> bool {
    use crate::effect::Value;
    let Effect::AddMana { pool, .. } = mana_body(eff) else { return false };
    let dynamic = |v: &Value| !matches!(v, Value::Const(_));
    match pool {
        ManaPayload::Colorless(v)
        | ManaPayload::OfColor(_, v)
        | ManaPayload::OfColors(_, v)
        | ManaPayload::AnyOneColor(v)
        | ManaPayload::AnyColors(v)
        | ManaPayload::DifferentColors(v) => dynamic(v),
        ManaPayload::Colors(_) | ManaPayload::EachOfDifferentColors { .. } => false,
        // The rest are board-dependent palettes `mana_ability_output` answers
        // with a flat one — never a bound.
        _ => true,
    }
}

/// `(most mana produced, colors it could be, produces true colorless)` for
/// a mana ability's effect. Dynamic amounts (`{T}: add {G} equal to this
/// creature's power`) count as one -- enough to keep the source visible
/// without inventing a board state to measure it against.
#[inline]
pub(crate) fn mana_ability_output(eff: &Effect) -> (u32, crate::mana::ColorSet, bool) {
    use crate::effect::Value;
    use crate::mana::{Color, ColorSet};
    let mut colors = ColorSet::empty();
    accumulate_mana_colors(eff, &mut colors);
    let amount_of = |v: &Value| match v {
        Value::Const(n) => (*n).max(0) as u32,
        _ => 1,
    };
    let Effect::AddMana { pool, .. } = mana_body(eff) else { return (0, colors, false) };
    let (amount, colorless) = match pool {
        ManaPayload::Colors(cs) => (cs.len() as u32, false),
        ManaPayload::Colorless(v) => (amount_of(v), true),
        ManaPayload::OfColor(_, v) | ManaPayload::OfColors(_, v) => (amount_of(v), false),
        ManaPayload::AnyOneColor(v) | ManaPayload::AnyColors(v) | ManaPayload::DifferentColors(v) => {
            for c in Color::ALL {
                colors.insert(c);
            }
            (amount_of(v), false)
        }
        ManaPayload::EachOfDifferentColors { each, colors: n } => {
            for c in Color::ALL {
                colors.insert(c);
            }
            (u32::from(*each) * u32::from(*n), false)
        }
        // "Any color an opponent's land could produce" and friends: the
        // exact palette depends on a board read this estimate doesn't do,
        // so assume the source is live for any color.
        _ => {
            for c in Color::ALL {
                colors.insert(c);
            }
            (1, true)
        }
    };
    (amount, colors, colorless)
}

#[cfg(test)]
mod tests {
    use crate::catalog;
    use crate::game::*;
    use crate::mana::{cost, g, SpellKind};

    /// CR 605.3b — a source sacrificed by one of the restricted-source
    /// retries (`pay_with_restricted_sources`) keeps its mana and its death
    /// when the payment still comes up short. Castle Garenbrig's six-{G}
    /// ability, tried only on the retry, sacrifices two Eldrazi Spawns for its
    /// {2}; the seven-{G} cost still fails. Only the first attempt's
    /// sacrifices were carried, so the Spawns' {C}{C} and deaths vanished.
    #[test]
    fn cr_605_3b_a_restricted_retrys_sacrificed_source_stands() {
        let mut game = two_player_game();
        game.add_card_to_battlefield(0, catalog::castle_garenbrig());
        for _ in 0..2 {
            game.add_card_to_battlefield(0, catalog::forest());
        }
        let spawn = crabomination_base::tokens::eldrazi_spawn_token();
        let spawns = [game.add_token_to_battlefield(0, &spawn), game.add_token_to_battlefield(0, &spawn)];
        let kind = SpellKind { creature: true, ..Default::default() };
        let res = game.try_pay_with_auto_tap_kind(0, &cost(&[g(), g(), g(), g(), g(), g(), g()]), false, &kind);
        assert!(res.is_err(), "six {{G}} can't pay seven");
        assert!(spawns.iter().all(|&s| game.battlefield_find(s).is_none()), "the retry sacrificed both Spawns");
        assert_eq!(game.players[0].mana_pool.total(), 2, "their {{C}}{{C}} floats");
        let died = game
            .scratch
            .pending_cost_events
            .iter()
            .filter(|e| matches!(e, crate::game::types::GameEvent::CreatureDied { .. }))
            .count();
        assert_eq!(died, 2, "both deaths are queued");
    }
}
