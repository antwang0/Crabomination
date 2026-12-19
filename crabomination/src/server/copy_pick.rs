//! "Enter as a copy of [a permanent]" (Clone, Cursed Mirror, Vesuva): which
//! permanent the bot copies. The generic battlefield `Gain` pick ranked the
//! seat's own permanents first and gave legends a premium, so a Clone copied
//! its controller's commander and the legend rule (CR 704.5j) binned one of
//! the two at once. The copy is ours whoever controls the original, so
//! candidates rank by value alone, and a legend we already hold is skipped
//! unless the copy drops the name or the supertype. A copier that locks what
//! it copies (Wall of Stolen Identity) takes an opponent's creature first.

use super::bot::{EvalWeights, permanent_value};
use crate::card::{CardId, EntersAsCopy, Supertype};
use crate::decision::DecisionAnswer;
use crate::game::GameState;

/// True when copying `id` would hand `seat` a second legend of a name it
/// already controls (CR 704.5j).
fn copies_held_legend(state: &GameState, seat: usize, copier: CardId, id: CardId) -> bool {
    let Some(cp) = state.computed_permanent(id) else { return false };
    if !cp.supertypes().contains(&Supertype::Legendary) {
        return false;
    }
    let name = cp.def.name;
    state
        .battlefield
        .iter()
        .any(|c| c.controller == seat && c.id != copier && state.computed_permanent_on(c).is_some_and(|o| o.def.name == name))
}

/// The bot's answer to `apply_enters_as_copy`'s `ChooseCards`, or `None` when
/// `source` isn't an entering copier whose candidates are all on the
/// battlefield (graveyard / exile copy sources keep the generic pick).
pub(super) fn decide_copy_source(
    state: &GameState,
    seat: usize,
    w: &EvalWeights,
    source: CardId,
    candidates: &[(CardId, String)],
    min: u32,
) -> Option<DecisionAnswer> {
    let spec: &EntersAsCopy = state.battlefield_find(source)?.definition.enters_as_copy.as_ref()?;
    if spec.from_graveyards
        || spec.from_exile_with_counter.is_some()
        || !candidates.iter().all(|(id, _)| state.battlefield_find(*id).is_some())
    {
        return None;
    }
    let legend_safe = spec.non_legendary || spec.keep_name;
    // Wall of Stolen Identity taps and locks what it copies: an opponent's first.
    let locks_own = |id: CardId| spec.lock_copied && state.battlefield_find(id).is_some_and(|c| state.same_team(c.controller, seat));
    let mut ranked: Vec<(CardId, (bool, bool), i32)> = candidates
        .iter()
        .map(|&(id, _)| {
            let clash = !legend_safe && copies_held_legend(state, seat, source, id);
            (id, (clash, locks_own(id)), permanent_value(state, id, w))
        })
        .collect();
    // Stable: equal values keep the engine's offer order (highest power first).
    ranked.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
    let pick = ranked.first().filter(|(_, (clash, _), _)| !*clash || min > 0).map(|(id, ..)| *id);
    Some(DecisionAnswer::Cards(pick.into_iter().collect()))
}

/// Populate's pick (CR 701.36) drops a token whose copy runs away
/// ([`GameState::populate_copy_runs_away`]) while another remains: Nesting
/// Dovehawk took a Mondrak token each combat to 988 (8 seats 32063 game 2968).
pub(super) fn trim_runaway_populate(
    state: &GameState,
    seat: usize,
    source: CardId,
    candidates: &[(CardId, String)],
) -> Option<Vec<(CardId, String)>> {
    use crate::effect::Effect;
    let def = super::bot::optional_trigger_def(state, source)?;
    let populate = |e: &Effect| e.any_nested(&|e| matches!(e, Effect::Populate { .. }));
    if !(populate(&def.effect)
        || def.triggered_abilities.iter().any(|t| populate(&t.effect))
        || def.activated_abilities.iter().any(|a| populate(&a.effect)))
    {
        return None;
    }
    let keep: Vec<_> = candidates.iter().filter(|(id, _)| !state.populate_copy_runs_away(seat, *id)).cloned().collect();
    (!keep.is_empty() && keep.len() < candidates.len()).then_some(keep)
}

/// "Each other token becomes a copy of the chosen one" (Brudiclad's pick)
/// drops a token that grows every later mint — a doubler, a token copier, an
/// "additional token" rider — while another remains: Brudiclad made every
/// token a Worldwalker Helm, 628 Maps and 344 Helms (3 seats 32092 game 260).
pub(super) fn trim_runaway_copy_pile(
    state: &GameState,
    source: CardId,
    candidates: &[(CardId, String)],
) -> Option<Vec<(CardId, String)>> {
    use crate::effect::{Effect, Selector, StaticEffect as S};
    let def = super::bot::optional_trigger_def(state, source)?;
    let copies_chosen = |e: &Effect| {
        e.any_nested(&|e| match e {
            Effect::ChooseOneAmong { other, .. } => other.any_nested(&|o| {
                matches!(o, Effect::BecomeCopyOf { source: Selector::SeparatedPile { chosen: true }, .. })
            }),
            _ => false,
        })
    };
    if !def.triggered_abilities.iter().any(|t| copies_chosen(&t.effect)) && !copies_chosen(&def.effect) {
        return None;
    }
    let grows = |id: CardId| {
        state.battlefield_find(id).is_some_and(|c| {
            GameState::multiplies_tokens(c)
                || state.live_statics(c).iter().any(|sa| {
                    matches!(
                        sa.effect,
                        S::TokenCreationAddsToken { .. }
                            | S::ArtifactTokenCreationAddsToken { .. }
                            | S::CreatureTokenCreationAddsToken { .. }
                            | S::TokenCreationAddsTokenPerToken { .. }
                    )
                })
        })
    };
    let keep: Vec<_> = candidates.iter().filter(|(id, _)| !grows(*id)).cloned().collect();
    (!keep.is_empty() && keep.len() < candidates.len()).then_some(keep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    fn pick(g: &GameState, copier: CardId, min: u32) -> Vec<CardId> {
        let candidates: Vec<(CardId, String)> =
            g.battlefield.iter().filter(|c| c.id != copier && g.computed_is_creature(c)).map(|c| (c.id, String::new())).collect();
        match decide_copy_source(g, 0, &EvalWeights::default(), copier, &candidates, min) {
            Some(DecisionAnswer::Cards(v)) => v,
            other => panic!("not a copy pick: {other:?}"),
        }
    }

    /// CR 614.13 — Brudiclad's "each other token becomes a copy" skips a
    /// token that grows later mints while another remains (Worldwalker Helm
    /// copies: 628 Maps, 3 seats 32092 game 260).
    #[test]
    fn a_copy_pile_skips_a_token_that_grows_mints() {
        let mut g = crate::game::multi_player_game(3);
        let brudiclad = g.add_card_to_battlefield(0, catalog::brudiclad_telchor_engineer());
        let token = |g: &mut GameState, def| {
            let id = g.add_card_to_battlefield(0, def);
            g.battlefield_find_mut(id).unwrap().is_token = true;
            (id, String::new())
        };
        let helm = token(&mut g, catalog::worldwalker_helm());
        let mondrak = token(&mut g, catalog::mondrak_glory_dominus());
        let bear = token(&mut g, catalog::grizzly_bears());
        let all = vec![helm.clone(), mondrak, bear.clone()];
        assert_eq!(trim_runaway_copy_pile(&g, brudiclad, &all), Some(vec![bear]));
        assert_eq!(trim_runaway_copy_pile(&g, brudiclad, &[helm]), None, "nothing else to copy");
    }

    /// CR 701.36 / 614.13 — populate skips a token whose copy runs away while
    /// another remains: with three Mondrak tokens out a fourth is 3 + 8
    /// doublings. Nesting Dovehawk populated a Mondrak each combat to 988
    /// (8 seats 32063 game 2968).
    #[test]
    fn populate_skips_a_runaway_doubler_token() {
        let mut g = crate::game::multi_player_game(4);
        let hawk = g.add_card_to_battlefield(0, catalog::nesting_dovehawk());
        let token = |g: &mut GameState, def| {
            let id = g.add_card_to_battlefield(0, def);
            g.battlefield_find_mut(id).unwrap().is_token = true;
            (id, String::new())
        };
        let mondraks: Vec<_> = (0..3).map(|_| token(&mut g, catalog::mondrak_glory_dominus())).collect();
        let bear = token(&mut g, catalog::grizzly_bears());
        let all: Vec<_> = mondraks.iter().cloned().chain([bear.clone()]).collect();
        assert_eq!(trim_runaway_populate(&g, 0, hawk, &all), Some(vec![bear]));
        assert_eq!(trim_runaway_populate(&g, 0, hawk, &mondraks), None, "nothing else to copy");
    }

    /// CR 704.5j — a copy of a legend its controller already holds loses one
    /// of the two to the legend rule, so the bot copies something else; a
    /// legend of another name, or a copy that "isn't legendary", is fine.
    #[test]
    fn copier_skips_a_legend_it_already_controls() {
        let mut g = crate::game::multi_player_game(4);
        let thalia = g.add_card_to_battlefield(0, catalog::thalia_guardian_of_thraben());
        let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let mirror = g.add_card_to_battlefield(0, catalog::cursed_mirror());
        assert_eq!(pick(&g, mirror, 0), vec![bears], "an opponent's Bears, not a second Thalia");
        let spark = g.add_card_to_battlefield(0, catalog::spark_double());
        assert_eq!(pick(&g, spark, 1), vec![thalia], "Spark Double's copy isn't legendary");
        // A legend of a name the seat doesn't hold is no clash, whoever controls it.
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, catalog::thalia_guardian_of_thraben());
        let ragavan = g.add_card_to_battlefield(2, catalog::ragavan_nimble_pilferer());
        let mirror = g.add_card_to_battlefield(0, catalog::cursed_mirror());
        assert_eq!(pick(&g, mirror, 0), vec![ragavan]);
    }

    /// Wall of Stolen Identity taps and locks the creature it copies, so the
    /// bot copies an opponent's creature over a bigger one of its own.
    #[test]
    fn locking_copier_copies_an_opponents_creature() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, catalog::colossal_dreadmaw());
        let bears = g.add_card_to_battlefield(2, catalog::grizzly_bears());
        let wall = g.add_card_to_battlefield(0, catalog::wall_of_stolen_identity());
        assert_eq!(pick(&g, wall, 0), vec![bears]);
    }

    /// A "you may" copier declines rather than copy only a held legend; a
    /// forced one still answers.
    #[test]
    fn optional_copier_declines_when_every_pick_clashes() {
        let mut g = crate::game::multi_player_game(3);
        let thalia = g.add_card_to_battlefield(0, catalog::thalia_guardian_of_thraben());
        let mirror = g.add_card_to_battlefield(0, catalog::cursed_mirror());
        assert!(pick(&g, mirror, 0).is_empty());
        assert_eq!(pick(&g, mirror, 1), vec![thalia]);
    }
}
