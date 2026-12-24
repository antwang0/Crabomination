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
    // CR 614.13 — a copy of a token doubler past the ceiling compounds every
    // later mint: Endless Evil's upkeep copies of a Sakashima clone each
    // entered as Exalted Sunborn, 969 of them (5 seats 32124 game 811).
    let doublings = state.token_doubling_equivalents(seat);
    let runaway = |id: CardId| {
        state.battlefield_find(id).is_some_and(|c| {
            let w = GameState::token_multiplier_weight(c);
            w > 0 && doublings.saturating_add(w) >= crate::recommend::TOKEN_DOUBLER_CEILING
        })
    };
    // CR 104.4b — a copy whose entry starts a mandatory loop: Estrid's
    // Invocation as Enchanted Evening beside Archon of Sun's Grace made every
    // Pegasus an enchantment (8 seats 32171 game 2720).
    let loops = |id: CardId| {
        state
            .battlefield_find(id)
            .is_some_and(|c| super::loop_hazard::entry_starts_loop(state, seat, &c.copiable_definition(), w))
    };
    // CR 701.36 — a clone *token* entering as a recurring populater is
    // self-replicating: each populate copies the clone, which enters as
    // another populater. A Sakashima token beside Nesting Dovehawk under four
    // Ojer Taqs made 82 Dovehawks and a 4,096-deep stack (7 seats 32342 game
    // 631). Commander seats only.
    let token_clone = state.battlefield_find(source).is_some_and(|c| c.is_token)
        && state.players.get(seat).is_some_and(|p| !p.commanders.is_empty());
    // CR 707.2 — so is one entering as a self-ETB token copier: Astral
    // Dragon's two copies of a Cursed Mirror token each entered as another
    // Astral Dragon, 404 of them (2 seats 32390 game 1802).
    let replicates = |id: CardId| {
        use crate::effect::Effect;
        token_clone
            && state.battlefield_find(id).is_some_and(|c| {
                c.copiable_definition().triggered_abilities.iter().any(|t| {
                    let self_etb = t.event.kind == crate::card::EventKind::EntersBattlefield
                        && t.event.scope == crate::card::EventScope::SelfSource;
                    matches!(t.event.kind, crate::card::EventKind::StepBegins(_))
                        && t.effect.any_nested(&|e| matches!(e, Effect::Populate { .. }))
                        || self_etb
                            && t.effect.any_nested(&|e| {
                                matches!(e, Effect::CreateTokenCopyOf { .. } | Effect::CreateTokenCopiesHasteSac { .. })
                            })
                })
            })
    };
    let mut ranked: Vec<(CardId, (bool, bool, bool), i32)> = candidates
        .iter()
        .map(|&(id, _)| {
            let clash = !legend_safe && copies_held_legend(state, seat, source, id);
            let avoid = clash || runaway(id) || loops(id) || replicates(id);
            (id, (avoid, locks_own(id), runaway(id)), permanent_value(state, id, w))
        })
        .collect();
    // Stable: equal values keep the engine's offer order (highest power first).
    ranked.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
    let pick = ranked.first().filter(|(_, (avoid, ..), _)| !*avoid || min > 0).map(|(id, ..)| *id);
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

    /// CR 614.13 — an entering clone declines a doubler at the ceiling:
    /// Endless Evil's upkeep copies of a Sakashima clone each entered as
    /// Exalted Sunborn, 969 of them (5 seats 32124 game 811).
    #[test]
    fn a_clone_declines_a_runaway_doubler() {
        let mut g = crate::game::multi_player_game(3);
        let sunborn = g.add_card_to_battlefield(0, catalog::exalted_sunborn());
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::parallel_lives());
        }
        let clone = g.add_card_to_battlefield(0, catalog::sakashima_of_a_thousand_faces());
        assert_eq!(pick(&g, clone, 0), vec![sunborn], "five doublings: the doubler");
        for _ in 0..5 {
            g.add_card_to_battlefield(0, catalog::parallel_lives());
        }
        assert_eq!(pick(&g, clone, 0), vec![], "nine: a tenth is the ceiling");
    }

    /// CR 104.4b — an entering clone skips a copy whose arrival starts a
    /// mandatory loop: a Draconic Visitor copy beside Ganax makes each
    /// Dragon's Treasure a Dragon (Estrid's Invocation as Enchanted Evening
    /// beside Archon of Sun's Grace drew 8 seats 32171 game 2720).
    #[test]
    fn a_clone_skips_a_copy_that_starts_a_loop() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        g.add_card_to_battlefield(0, catalog::ganax_astral_hunter());
        let visitor = g.add_card_to_battlefield(1, catalog::draconic_visitor());
        let clone = g.add_card_to_battlefield(0, catalog::clone_card());
        assert_eq!(pick(&g, clone, 0), vec![], "only Ganax and the Visitor");
        let angel = g.add_card_to_battlefield(2, catalog::serra_angel());
        assert_eq!(pick(&g, clone, 0), vec![angel]);
        assert_ne!(pick(&g, clone, 1), vec![visitor]);
    }

    /// CR 701.36 — a clone token declines a recurring populater: each
    /// populate would copy the clone, which enters as another populater (82
    /// Nesting Dovehawks, 7 seats 32342 game 631). A nontoken clone may.
    #[test]
    fn a_clone_token_declines_a_recurring_populater() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        let hawk = g.add_card_to_battlefield(0, catalog::nesting_dovehawk());
        let clone = g.add_card_to_battlefield(0, catalog::sakashima_of_a_thousand_faces());
        assert_eq!(pick(&g, clone, 0), vec![hawk], "a card clone");
        g.battlefield_find_mut(clone).unwrap().is_token = true;
        assert_eq!(pick(&g, clone, 0), vec![], "a token clone");
    }

    /// CR 707.2 / 104.4b — a clone token declines a self-ETB token copier:
    /// Astral Dragon's copies of a Cursed Mirror token each entered as
    /// another Astral Dragon aiming at the Mirror again (404 Dragons, 2 seats
    /// 32390 game 1802). A card clone may; another creature is still copied.
    #[test]
    fn a_clone_token_declines_a_self_etb_token_copier() {
        let mut g = crate::game::multi_player_game(2);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        let dragon = g.add_card_to_battlefield(0, catalog::astral_dragon());
        let mirror = g.add_card_to_battlefield(0, catalog::cursed_mirror());
        assert_eq!(pick(&g, mirror, 0), vec![dragon], "a card clone");
        g.battlefield_find_mut(mirror).unwrap().is_token = true;
        assert_eq!(pick(&g, mirror, 0), vec![], "a token clone");
        let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
        assert_eq!(pick(&g, mirror, 0), vec![angel]);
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

/// "Exile any number of creatures you control, then return them" (Another
/// Round) drops a doubler whose blink runs away under an entering-copy
/// trigger ([`GameState::blink_copy_runs_away`], CR 707.2): Another Round for
/// X 2 blinked Exalted Sunborn three times under Preston, the Vanisher (8
/// seats 32101 game 2742). A resolving spell that repeats the pile is priced
/// at all X + 1 blinks: no copy trigger resolves between its passes (X 7, 8
/// seats 32742 game 2389). `None` when nothing is dropped or `min` forbids it.
pub(super) fn trim_runaway_blink_pile(
    state: &GameState,
    seat: usize,
    source: CardId,
    candidates: &[(CardId, String)],
    min: u32,
) -> Option<Vec<(CardId, String)>> {
    let def = super::bot::optional_trigger_def(state, source)?;
    if !GameState::effect_blinks(&def.effect) && !def.triggered_abilities.iter().any(|t| GameState::effect_blinks(&t.effect)) {
        return None;
    }
    let blinks = state
        .scratch
        .resolving_spell_snapshot
        .as_ref()
        .filter(|r| r.card_id == source && def.effect.any_nested(&|e| matches!(e, crate::effect::Effect::Repeat { .. })))
        .map_or(1, |r| r.x_value.saturating_add(1));
    let keep: Vec<_> = candidates.iter().filter(|(id, _)| !state.blinks_copy_runs_away(seat, *id, blinks)).cloned().collect();
    (keep.len() >= min as usize && keep.len() < candidates.len()).then_some(keep)
}

/// A blink trigger's target pick (Felidar Guardian, Teleportation Circle)
/// without a doubler whose blink runs away under an entering-copy trigger
/// ([`GameState::blink_copy_runs_away`], CR 707.2); `None` when nothing is
/// dropped or nothing else is legal.
pub(super) fn blink_safe_targets(state: &GameState, legal: &[crate::game::Target]) -> Option<Vec<crate::game::Target>> {
    let pd = state.pending_decision.as_ref()?;
    let crate::game::types::ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    if !GameState::effect_blinks(&pending.effect) {
        return None;
    }
    let runaway = |t: &crate::game::Target| {
        matches!(t, crate::game::Target::Permanent(id) if state.blink_copy_runs_away(pending.controller, *id))
    };
    let safe: Vec<_> = legal.iter().filter(|t| !runaway(t)).cloned().collect();
    (!safe.is_empty() && safe.len() < legal.len()).then_some(safe)
}

/// The pending blink trigger's every legal target runs away
/// ([`GameState::blink_copy_runs_away`]): an optional one declines.
pub(super) fn blink_all_runaway(state: &GameState, legal: &[crate::game::Target]) -> bool {
    let Some(pd) = state.pending_decision.as_ref() else { return false };
    let crate::game::types::ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return false };
    GameState::effect_blinks(&pending.effect)
        && !legal.is_empty()
        && legal.iter().all(|t| matches!(t, crate::game::Target::Permanent(id) if state.blink_copy_runs_away(pending.controller, *id)))
}

/// A trigger's removal pick without a permanent whose leave mints run past
/// the board gate ([`GameState::removal_mint_runs_away`]); `None` when nothing
/// is dropped or nothing else is legal.
pub(super) fn removal_safe_targets(state: &GameState, legal: &[crate::game::Target]) -> Option<Vec<crate::game::Target>> {
    let pd = state.pending_decision.as_ref()?;
    let crate::game::types::ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    let safe: Vec<_> = legal.iter().filter(|t| !state.removal_mint_runs_away(&pending.effect, t)).cloned().collect();
    (!safe.is_empty() && safe.len() < legal.len()).then_some(safe)
}

/// The legal targets a pending trigger's +1/+1 counters can land on without
/// growing a power-counting leave mint past the board gate
/// ([`GameState::counter_mint_runs_away`]); `None` when nothing is dropped.
pub(super) fn counter_safe_targets(state: &GameState, legal: &[crate::game::Target]) -> Option<Vec<crate::game::Target>> {
    let pd = state.pending_decision.as_ref()?;
    let crate::game::types::ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    let mut ctx = crate::game::effects::EffectContext::for_trigger(pending.source, pending.controller, None, pending.event_amount as usize);
    ctx.trigger_source = pending.subject;
    let safe: Vec<_> = legal.iter().filter(|t| !state.counter_mint_runs_away(&pending.effect, &ctx, t)).cloned().collect();
    (!safe.is_empty() && safe.len() < legal.len()).then_some(safe)
}

#[cfg(test)]
mod blink_tests {
    use crate::game::types::{GameAction, Target, TurnStep};

    /// CR 603.2d / 707.2 — a blink of a Starfield Vocalist under Preston, the
    /// Vanisher is copied once per Vocalist-doubled Preston fire: with nine
    /// out it runs the doublers past the ceiling (95 Vocalists, 7 seats 32792
    /// game 51); alone it doesn't.
    #[test]
    fn a_blinked_trigger_doubler_under_an_entering_copier_runs_away() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        let first = g.add_card_to_battlefield(0, crate::catalog::starfield_vocalist());
        assert!(!g.blink_copy_runs_away(0, first));
        for _ in 0..8 {
            g.add_card_to_battlefield(0, crate::catalog::starfield_vocalist());
        }
        assert!(g.blink_copy_runs_away(0, first));
    }

    /// CR 707.2 — Another Round's "exile any number of creatures you
    /// control" leaves out an Exalted Sunborn that Preston + Delney would copy
    /// to eleven doublers (X 2 blinked it three times and aborted a pod on
    /// memory, 8 seats 32101 game 2742).
    #[test]
    fn another_rounds_pick_leaves_out_a_runaway_doubler() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        g.add_card_to_battlefield(0, crate::catalog::delney_streetwise_lookout());
        let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        g.players[0].wants_ui = true;
        let round = g.add_card_to_hand(0, crate::catalog::another_round());
        g.players[0].mana_pool.add(crate::mana::Color::White, 3);
        g.perform_action(GameAction::CastSpell { card_id: round, target: None, additional_targets: vec![], mode: None, x_value: Some(0) })
            .expect("Another Round");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("Another Round asks which creatures");
        let crate::decision::Decision::ChooseCards { source, candidates, min, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(candidates.iter().any(|(id, _)| *id == sunborn), "{candidates:?}");
        let keep = super::trim_runaway_blink_pile(&g, 0, *source, candidates, *min).expect("the Sunborn is left out");
        assert!(keep.iter().all(|(id, _)| *id != sunborn) && !keep.is_empty(), "{keep:?}");
    }

    /// CR 707.2 — Another Round X 7 under Preston alone: one blink of an
    /// Exalted Sunborn is two doublings, but its eight passes queue eight
    /// Preston copies before any resolves (8 seats 32742 game 2389: 885 Rumor
    /// Gatherers, a 4,096-item stack). X 0 keeps it.
    #[test]
    fn another_rounds_pick_prices_every_pass() {
        for (x, dropped) in [(0u32, false), (7, true)] {
            let mut g = crate::game::multi_player_game(2);
            g.step = TurnStep::PreCombatMain;
            g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
            let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
            g.players[0].wants_ui = true;
            let round = g.add_card_to_hand(0, crate::catalog::another_round());
            g.players[0].mana_pool.add(crate::mana::Color::White, 3 + 2 * x);
            g.perform_action(GameAction::CastSpell { card_id: round, target: None, additional_targets: vec![], mode: None, x_value: Some(x) })
                .expect("Another Round");
            for _ in 0..4 {
                if g.pending_decision.is_some() {
                    break;
                }
                let _ = g.perform_action(GameAction::PassPriority);
            }
            let pd = g.pending_decision.clone().expect("Another Round asks which creatures");
            let crate::decision::Decision::ChooseCards { source, candidates, min, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
            let keep = super::trim_runaway_blink_pile(&g, 0, *source, candidates, *min);
            assert_eq!(keep.is_some_and(|k| k.iter().all(|(id, _)| *id != sunborn)), dropped, "X {x}");
        }
    }

    /// CR 707.2 — Felidar Guardian's blink skips an Exalted Sunborn that
    /// Preston, the Vanisher + Delney would copy to eleven doublers (the
    /// trigger-side twin of the pod's Semester's End gate, 6 seats 32101 game
    /// 815); a Bear stays a fine target.
    #[test]
    fn a_blink_trigger_skips_a_doubler_an_entering_copier_runs_away() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        g.add_card_to_battlefield(0, crate::catalog::delney_streetwise_lookout());
        let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        g.players[0].wants_ui = true;
        let felidar = g.add_card_to_hand(0, crate::catalog::felidar_guardian());
        g.players[0].mana_pool.add(crate::mana::Color::White, 4);
        g.perform_action(GameAction::CastSpell { card_id: felidar, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("Felidar");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("Felidar asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(legal.contains(&Target::Permanent(sunborn)), "{legal:?}");
        let safe = super::blink_safe_targets(&g, legal).expect("the Sunborn is dropped");
        assert!(!safe.contains(&Target::Permanent(sunborn)) && !safe.is_empty(), "{safe:?}");
    }

    /// CR 603.2d — Elesh Norn, Mother of Machines fires Preston, the Vanisher
    /// twice for a blinked Exalted Sunborn: two doublings go 2 -> 6 -> 70 (7
    /// seats 32325 game 187, The Mind Stone's blink). An opponent's Norn stops
    /// the copy altogether.
    #[test]
    fn elesh_norn_doubles_an_entering_copiers_fires_on_a_blinked_doubler() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        let sunborn = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        let token = g.add_card_to_battlefield(0, crate::catalog::exalted_sunborn());
        g.battlefield_find_mut(token).unwrap().is_token = true;
        assert!(!g.blink_copy_runs_away(0, sunborn), "one fire: 2 + 4");
        let norn = g.add_card_to_battlefield(0, crate::catalog::elesh_norn_mother_of_machines());
        assert!(g.blink_copy_runs_away(0, sunborn), "two fires: 2 + 4, then 6 + 64");
        g.battlefield_find_mut(norn).unwrap().controller = 1;
        assert_eq!(g.entering_copy_mint(0, g.battlefield_find(sunborn).unwrap()), 0, "an opponent's Norn: no fire");
    }

    /// CR 603.2d — bug fix (7 seats 32792 game 51, action cap): under Preston
    /// and forty Starfield Vocalist copies a blinked Knight of the White Orchid
    /// is 41 Knight copies whose searches trigger 41 times each; the blink
    /// runs away though it mints no doubler. Two Vocalists: a dozen triggers.
    #[test]
    fn a_blink_whose_copies_flood_the_stack_runs_away() {
        let mut g = crate::game::multi_player_game(3);
        g.add_card_to_battlefield(0, crate::catalog::preston_the_vanisher());
        let knight = g.add_card_to_battlefield(0, crate::catalog::knight_of_the_white_orchid());
        let mut vocalist = || {
            let v = g.add_card_to_battlefield(0, crate::catalog::starfield_vocalist());
            g.battlefield_find_mut(v).unwrap().is_token = true;
        };
        vocalist();
        vocalist();
        assert!(!g.blink_copy_runs_away(0, knight), "3 copies x 2 triggers x 3 fires");
        for _ in 0..38 {
            let v = g.add_card_to_battlefield(0, crate::catalog::starfield_vocalist());
            g.battlefield_find_mut(v).unwrap().is_token = true;
        }
        assert!(g.blink_copy_runs_away(0, knight), "41 copies x 2 triggers x 41 fires");
    }
}
