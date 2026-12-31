//! Pods only: the last-resort activation pass for the non-mana abilities no
//! shape generator in `main_phase_action_with` covers — an untap (Arbor Elf),
//! a put-onto-the-battlefield (Elvish Piper), a scry, tutor or animate rock.
//! The ability census (`bot_ladder --card-census`) counted ~1,500 printed
//! abilities of played cards that no pod seat ever activated. Each candidate
//! is dry-run and scored against passing; the best improvement is taken, in
//! the post-combat main phase or the end step just before the seat's turn.
//!
//! Two seats never reach it, so the two-player bench pool is untouched.

use crate::game::GameState;
use crate::game::types::{GameAction, Target, TurnStep};

use super::bot::{
    EvalWeights, ability_sink_bits, sink, action_outcome_is_temporary, eval_material, evaluate_action_outcome, mana_upper_bound,
};
use crate::effect::{ActivatedAbility, Effect, Predicate};

/// Cards left below which none is drawn for want of anything better.
const MIN_LIBRARY: usize = 15;

/// "Activate only during your turn, before attackers are declared."
fn before_attackers_only(ab: &ActivatedAbility) -> bool {
    fn steps(p: &Predicate) -> (bool, bool) {
        match p {
            Predicate::CurrentStepIs(s) => (*s == TurnStep::PreCombatMain, *s == TurnStep::PostCombatMain),
            Predicate::All(v) | Predicate::Any(v) => {
                v.iter().map(steps).fold((false, false), |(a, b), (x, y)| (a || x, b || y))
            }
            _ => (false, false),
        }
    }
    ab.condition.as_ref().is_some_and(|c| steps(c) == (true, false))
}

/// The best-scoring uncovered activation `seat` can make in its main phase,
/// if any beats doing nothing.
pub(super) fn pick_generic_ability(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    pick_generic_ability_of(state, seat, w, None)
}

/// [`pick_generic_ability`] over `only`'s abilities.
pub(super) fn pick_generic_ability_of(
    state: &GameState,
    seat: usize,
    w: &EvalWeights,
    only: Option<crate::card::CardId>,
) -> Option<GameAction> {
    // The post-combat main phase: leftover mana, once a turn, with combat
    // settled — half the probes of asking in both main phases. And the end
    // step of the opponent seated just before us: a creature tapped there
    // untaps before it could block, so "tap five untapped Vampires"
    // (Captivating Vampire) and "tap three untapped Zombies" (Cryptbreaker)
    // are free — neither was ever activated in a 6-seat census.
    let window = match state.step {
        TurnStep::PostCombatMain => state.on_active_team(seat),
        TurnStep::End => {
            state.takes_the_next_turn(seat)
        }
        _ => false,
    };
    // And its own first main phase, for what may only be done "before attackers are declared" (Cao Cao).
    let pod = !state.players[seat].commanders.is_empty();
    let early = pod && state.step == TurnStep::PreCombatMain && state.on_active_team(seat);
    if (state.players.len() <= 2 && !state.players[seat].duel_sinks) || !state.stack.is_empty() || !(window || early) {
        return None;
    }
    // What its own generator turned down is asked about once more in a pod: the token maker passes over an exhaust
    // ability (Camera Launcher), the energy one over most shapes. Sacrifices and X from counters stay with theirs.
    let owned = if pod {
        sink::AB_SAC | sink::AB_SAC_DESTROY | sink::AB_X_COUNTERS | sink::AB_GRANT_PLAY | sink::AB_ATTACH
    } else {
        !0
    };
    let owned = if state.players[seat].library.len() < MIN_LIBRARY { owned | sink::AB_DRAW } else { owned };
    let mut baseline: Option<i32> = None;
    let mut mana: Option<u32> = None;
    let mut best: Option<(i32, GameAction)> = None;
    // One probe per printed card: interchangeable copies (no counters, not a
    // creature, attached to the same host) score alike. 278 Transmutation
    // Font tokens (Brudiclad; Equipment under Dan Lewis) made each decision
    // 278 probes, ~20 s (pod seed 30300).
    let mut probed: Vec<(&str, bool, Option<crate::card::CardId>)> = Vec::new();
    for card in state.battlefield.iter().filter(|c| c.controller == seat && only.is_none_or(|id| c.id == id)) {
        let plain = !card.tapped && !card.face_down && card.counter_sum() == 0 && !card.definition.is_creature();
        if plain {
            let key = (card.definition.name, card.is_token, card.attached_to);
            if probed.contains(&key) {
                continue;
            }
            probed.push(key);
        }
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            // A shape a generator above owns (they don't choose an X, so an
            // `{X}` or blight X one stays here), a mana ability, or one whose
            // tap it can't pay this turn.
            let bits = ability_sink_bits(ab);
            if (bits & owned != 0 && !ab.mana_cost.has_x() && !ab.blight_x)
                || bits != 0 && ab.life_cost > 0
                || early && !before_attackers_only(ab)
                || crate::game::actions::is_mana_ability(&ab.effect)
                || ab.remove_counter_x.is_some()
                || ab.energy_x_cost
                || ab.from_hand
                || ab.from_graveyard
                || ab.from_exile
                || ab.from_command_zone
                || (ab.tap_cost && card.tapped)
            {
                continue;
            }
            // A cost-free ability could be taken every tick; the no-progress
            // watch would catch it, but it never needs to start.
            if !ab.tap_cost
                && ab.mana_cost.symbols.is_empty()
                && !ab.sac_cost
                && ab.sac_other_filter.is_none()
                && ab.tap_others_cost.is_none()
                && ab.tap_n_filter.is_none()
                && !ab.return_self_cost
            {
                continue;
            }
            // What the material eval can't see (a library order, a shield
            // held for a removal spell) always scores as passing: skip the
            // probe.
            if matches!(
                ab.effect,
                Effect::Scry { .. }
                    | Effect::Surveil { .. }
                    | Effect::RearrangeTop { .. }
                    | Effect::LookTopArrangeTopOrBottom { .. }
                    | Effect::Regenerate { .. }
                    | Effect::Untap { .. }
                    | Effect::Tap { .. }
            ) {
                continue;
            }
            // An until-end-of-turn gain reads as permanent to the evaluator,
            // and after combat it buys nothing: firebreathing, "gains flying",
            // a manland's animation. Shivan Dragon pumped 119 times after
            // combat or at an end step in 80 self-play games (cube, FRA, SOS,
            // 2026-10-29).
            if ability_is_temporary(&ab.effect)
                || (w.rating_fixes & super::bot::RF_ABILITY != 0 && grants_temporary_trigger(&ab.effect))
            {
                continue;
            }
            let cmc = ab.mana_cost.cmc();
            let budget = *mana.get_or_insert_with(|| mana_upper_bound(state, seat));
            if cmc > 0 && cmc > budget {
                continue;
            }
            // `{X}`: the largest payable X first, at most three that find a
            // target (Geth's X is its target's mana value). Untargeted, the
            // largest X is the one worth asking about — unless X names a mana
            // value exactly (Steel Hellkite's "each nonland permanent with mana
            // value X"), where each mana value on the board is its own answer.
            let exact_x = !ab.effect.requires_target() && sweeps_by_x(&ab.effect);
            // {X}{X} pays for each twice (Death Kiss).
            let pips = ab.mana_cost.symbols.iter().filter(|s| matches!(s, crate::mana::ManaSymbol::X)).count().max(1) as u32;
            let most_x = budget.saturating_sub(cmc) / pips;
            let xs: Vec<Option<u32>> = if ab.blight_x {
                // "Blight X": each mana value in the graveyard it could reach.
                let cap = state.greatest_toughness_of(seat);
                let mut mvs: Vec<u32> =
                    state.players[seat].graveyard.iter().map(|c| c.definition.cost.cmc()).filter(|&mv| mv <= cap).collect();
                mvs.sort_unstable_by(|a, b| b.cmp(a));
                mvs.dedup();
                mvs.into_iter().take(3).map(Some).collect()
            } else if ab.mana_cost.has_x() && exact_x {
                let max = most_x;
                let mut mvs: Vec<u32> = state
                    .battlefield
                    .iter()
                    .filter(|c| !c.definition.is_land())
                    .map(|c| c.definition.cost.cmc())
                    .filter(|&mv| mv <= max)
                    .collect();
                mvs.sort_unstable_by(|a, b| b.cmp(a));
                mvs.dedup();
                mvs.truncate(6);
                mvs.into_iter().map(Some).collect()
            } else if ab.mana_cost.has_x() {
                (1..=most_x).rev().map(Some).collect()
            } else {
                vec![None]
            };
            let mut probes = 0;
            // Every X past an "X target …" ability's legal-target count is the
            // same activation ([`aim_x_activation`]).
            let mut last_x: Option<u32> = None;
            for mut x in xs {
                if probes == if exact_x { 6 } else { 3 } {
                    break;
                }
                let (target, additional_targets) = if ab.effect.requires_target() {
                    let aimed = match x {
                        Some(want) => aim_x_activation(state, seat, card.id, &ab.effect, want).map(|(n, t, extra)| {
                            x = Some(n);
                            (t, extra)
                        }),
                        None => match state.auto_targets_for_effect_all_slots_x(&ab.effect, seat, None, false, Some(card.id), None) {
                            (Some(t), extra) => Some((t, extra)),
                            (None, _) => None,
                        },
                    };
                    let Some((t, extra)) = aimed else { continue };
                    if x.is_some() && std::mem::replace(&mut last_x, x) == x {
                        continue;
                    }
                    (Some(t), extra)
                } else {
                    (None, Vec::new())
                };
                // "Target player …" auto-aims at an opponent; a slot that is
                // a gift (Fertilid's land search) is worth asking about us too.
                let mut targets = vec![target];
                if let Some(Target::Player(p)) = targets[0]
                    && p != seat
                    && additional_targets.is_empty()
                {
                    targets.push(Some(Target::Player(seat)));
                }
                // "Its controller searches" pays whoever had it: our own cheapest first (Arcum Dagsson).
                if pod
                    && let Some(Target::Permanent(id)) = targets[0]
                    && state.battlefield_find(id).is_some_and(|c| c.controller != seat)
                    && additional_targets.is_empty()
                    && x.is_none()
                    && ab.effect.any_nested(&|e| matches!(e, Effect::MayDoBy { body, .. } if matches!(**body, Effect::Search { .. })))
                {
                    let mut own: Vec<_> = state.battlefield.iter().filter(|c| c.controller == seat && c.id != card.id).collect();
                    own.sort_by_key(|c| (!c.is_token, c.definition.cost.cmc(), c.id));
                    let aim = |t: crate::card::CardId| GameAction::ActivateAbility {
                        card_id: card.id,
                        ability_index: idx,
                        target: Some(Target::Permanent(t)),
                        additional_targets: Vec::new(),
                        x_value: None,
                        mode: None,
                    };
                    targets.extend(own.iter().map(|c| c.id).find(|&t| state.would_accept(aim(t))).map(|t| Some(Target::Permanent(t))));
                }
                let mut stop = false;
                for target in targets {
                    let action = GameAction::ActivateAbility {
                        card_id: card.id,
                        ability_index: idx,
                        target,
                        additional_targets: additional_targets.clone(),
                        x_value: x,
                        mode: None,
                    };
                    // An until-end-of-turn gain reads as permanent to the evaluator.
                    if action_outcome_is_temporary(state, &action) {
                        stop = true;
                        break;
                    }
                    probes += 1;
                    let Some(settled) = state.accept(action.clone()) else { continue };
                    // A Class level buys static and triggered abilities the
                    // material eval can't price; one that can be paid is taken.
                    if matches!(ab.effect, Effect::AdvanceClassLevel) {
                        return Some(action);
                    }
                    let base = *baseline.get_or_insert_with(|| eval_material(state, seat, w));
                    if let Some(ev) = evaluate_action_outcome(state, seat, &action, Some(&settled), w)
                        && ev > base
                        && best.as_ref().is_none_or(|(b, _)| ev > *b)
                    {
                        best = Some((ev, action));
                    }
                }
                if stop {
                    break;
                }
                // Without `{X}` there is one action to try; with it and no
                // target, the largest X is the one worth asking about.
                if x.is_none() || (!ab.effect.requires_target() && !exact_x) {
                    break;
                }
            }
        }
    }
    best.map(|(_, a)| a)
}

/// Every gain in `e` ends with the turn or the combat: a stat change, a
/// keyword grant or an animation. A rider that lasts (a draw, a counter)
/// keeps the ability in the probe.
pub(super) fn ability_is_temporary(e: &Effect) -> bool {
    use crate::effect::Duration::{EndOfCombat, EndOfTurn};
    match e {
        Effect::PumpPT { duration: EndOfTurn | EndOfCombat, .. }
        | Effect::SetBasePT { duration: EndOfTurn | EndOfCombat, .. }
        | Effect::SwitchPT { duration: EndOfTurn | EndOfCombat, .. }
        | Effect::GrantKeyword { duration: EndOfTurn | EndOfCombat, .. }
        | Effect::GrantKeywords { duration: EndOfTurn | EndOfCombat, .. }
        | Effect::BecomeCreature { duration: EndOfTurn | EndOfCombat, .. } => true,
        Effect::Seq(v) => !v.is_empty() && v.iter().all(ability_is_temporary),
        Effect::MayDo { body, .. } => ability_is_temporary(body),
        _ => false,
    }
}

/// Slots for an `{X}` activation asked at `want`. "X target …" (CR 601.2c,
/// `TargetsExactlyX`) needs exactly X targets, so X becomes the count the fill
/// found: X = 6 over two legal lands was a rejected activation (Orcish Settlers).
pub(super) fn aim_x_activation(
    state: &GameState,
    seat: usize,
    source: crate::card::CardId,
    effect: &Effect,
    want: u32,
) -> Option<(u32, Target, Vec<Target>)> {
    let (t, extra) = state.auto_targets_for_effect_all_slots_x(effect, seat, None, false, Some(source), Some(want));
    let x = if matches!(effect, Effect::TargetsExactlyX { .. }) { 1 + extra.len() as u32 } else { want };
    Some((x, t?, extra))
}

/// [`super::bot::RF_ABILITY`]: an until-end-of-turn granted trigger (Lyra,
/// Tolarian Archangel's "this turn its combat damage to a player draws
/// two"), which the evaluator scores as permanent; all 36 activations came
/// after combat, where it does nothing.
pub(super) fn grants_temporary_trigger(e: &Effect) -> bool {
    use crate::effect::Duration::{EndOfCombat, EndOfTurn};
    match e {
        Effect::GrantTriggeredAbility { duration: EndOfTurn | EndOfCombat, .. } => true,
        Effect::Seq(v) => !v.is_empty() && v.iter().all(|e| grants_temporary_trigger(e) || ability_is_temporary(e)),
        _ => false,
    }
}

/// A sweep whose filter reads the ability's X ("destroy each nonland permanent
/// with mana value X").
fn sweeps_by_x(e: &Effect) -> bool {
    match e {
        Effect::Seq(v) => v.iter().any(sweeps_by_x),
        Effect::Destroy { what: crate::effect::Selector::EachPermanent(f) }
        | Effect::Exile { what: crate::effect::Selector::EachPermanent(f) } => f.names_x_or_converge(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{ActivatedAbility, CardDefinition, CardType};
    use crate::effect::{PlayerRef, Selector, Value};

    /// Arcum Dagsson trades its own Memnite for the best artifact in the library, not an opponent's for theirs.
    #[test]
    fn arcum_feeds_himself() {
        use crate::catalog;
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::arcum_dagsson()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let arcum = g.add_card_to_battlefield(0, catalog::arcum_dagsson());
        g.clear_sickness(arcum);
        let mine = g.add_card_to_battlefield(0, catalog::memnite());
        g.add_card_to_battlefield(1, catalog::memnite());
        for s in 0..3 {
            g.players[s].wants_ui = true;
            for _ in 0..20 {
                g.add_card_to_library(s, catalog::island());
            }
        }
        g.add_card_to_library(0, catalog::gilded_lotus());
        let taken = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(
            matches!(taken, Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. }) if card_id == arcum && t == mine),
            "{taken:?}"
        );
    }

    /// Steel Hellkite's "{X}: destroy each nonland permanent with mana value X
    /// whose controller it dealt combat damage" asks each mana value on the
    /// board, not only the largest payable X (never activated in 183 decks).
    #[test]
    fn steel_hellkite_picks_the_x_that_destroys_something() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let kite = g.add_card_to_battlefield(0, crate::catalog::steel_hellkite());
        let bears = g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
        g.players[1].creatures_that_combat_damaged_me_this_turn.push(kite);
        g.players[0].mana_pool.add_colorless(5);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(
            matches!(got, Some(GameAction::ActivateAbility { card_id, x_value: Some(2), .. }) if card_id == kite),
            "got {got:?}"
        );
        let _ = bears;
    }

    /// What its generator passes over is still asked about, and what must come before attackers comes then.
    #[test]
    fn a_pod_seat_uses_what_a_generator_turned_down() {
        use crate::server::bot::{Bot, HeuristicBot};
        for (def, step) in [
            (crate::catalog::camera_launcher(), TurnStep::PostCombatMain),
            (crate::catalog::cao_cao_lord_of_wei(), TurnStep::PreCombatMain),
            (crate::catalog::birthing_pod(), TurnStep::PostCombatMain),
        ] {
            let name = def.name;
            let mut g = crate::game::multi_player_game(3);
            g.seat_commanders(0, vec![crate::catalog::kozilek_the_great_distortion()]);
            g.active_player_idx = 0;
            g.step = step;
            g.priority.player_with_priority = 0;
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            for q in [1, 2] {
                for _ in 0..3 {
                    g.add_card_to_hand(q, crate::catalog::craw_wurm());
                }
            }
            for _ in 0..20 {
                g.add_card_to_library(0, crate::catalog::island());
            }
            g.players[0].mana_pool.add_colorless(3);
            g.players[0].mana_pool.add(crate::mana::Color::Green, 1);
            if name == "Birthing Pod" {
                // The Memnite is the least of them, and leads nowhere.
                for d in [crate::catalog::memnite(), crate::catalog::hill_giant()] {
                    g.add_card_to_battlefield(0, d);
                }
                g.add_card_to_library(0, crate::catalog::serra_angel());
            }
            let act = HeuristicBot::new().next_action(&g, 0);
            assert!(matches!(act, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == id), "{name}: {act:?}");
            if name == "Birthing Pod" {
                g.perform_action(act.unwrap()).unwrap();
                crate::game::drain_stack(&mut g);
                let named = |n: &str| g.battlefield.iter().any(|c| c.definition.name == n);
                assert!(named("Serra Angel") && named("Memnite") && !named("Hill Giant"));
            }
        }
    }

    /// CR 601.2c — "{X}{X}{R}, {T}, sacrifice: destroy X target lands"
    /// (Orcish Settlers): asked at X = 6 with two lands on the board, the aim
    /// pays X = 2 and the activation is legal.
    #[test]
    fn exactly_x_activation_pays_for_the_targets_it_found() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let settlers = g.add_card_to_battlefield(0, crate::catalog::orcish_settlers());
        g.clear_sickness(settlers);
        g.add_card_to_battlefield(1, crate::catalog::forest());
        g.add_card_to_battlefield(2, crate::catalog::island());
        g.players[0].mana_pool.add(crate::mana::Color::Red, 1);
        g.players[0].mana_pool.add_colorless(12);
        let effect = g.battlefield_find(settlers).unwrap().definition.activated_abilities[0].effect.clone();
        let (x, target, additional_targets) = aim_x_activation(&g, 0, settlers, &effect, 6).expect("aimed");
        assert_eq!((x, additional_targets.len()), (2, 1));
        let action = GameAction::ActivateAbility {
            card_id: settlers, ability_index: 0, target: Some(target), additional_targets, x_value: Some(x), mode: None,
        };
        assert!(g.accept(action).is_some(), "X = 2 over the two lands is legal");
    }

    /// The Echoverse Fulcrum's "{5}, {T}, exile it: destroy all creatures"
    /// is taken by a duel seat (`duel_sinks`) facing a board it can't match,
    /// and not when the board that goes is its own. A sweep used to carry
    /// the targeted-removal bit, which fenced it out of this sink while
    /// `pick_removal_destroy` skips sweeps: 534 casts and no wipe in 1,200
    /// forced FRA games (2026-11-23 audit).
    #[test]
    fn echoverse_fulcrum_wipes_a_board_it_is_behind_on() {
        let setup = |mine: usize, theirs: usize| {
            let mut g = crate::game::two_player_game();
            g.players[0].duel_sinks = true;
            g.active_player_idx = 0;
            g.step = TurnStep::PostCombatMain;
            g.priority.player_with_priority = 0;
            let f = g.add_card_to_battlefield(0, crate::catalog::the_echoverse_fulcrum());
            for (seat, n) in [(0, mine), (1, theirs)] {
                for _ in 0..n {
                    g.add_card_to_battlefield(seat, crate::catalog::serra_angel());
                }
            }
            g.players[0].mana_pool.add_colorless(5);
            (g, f)
        };
        let (g, f) = setup(0, 3);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == f), "got {got:?}");
        let (g, _) = setup(3, 1);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(got.is_none(), "wiped its own board: {got:?}");
    }

    /// Wizard Class levels up with spare mana in the post-combat main phase
    /// (CR 717.2a; never taken in an 80-group census, seed 28040).
    #[test]
    fn wizard_class_levels_up_with_spare_mana() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let class = g.add_card_to_battlefield(0, crate::catalog::wizard_class());
        for _ in 0..4 {
            g.add_card_to_library(0, crate::catalog::island());
        }
        g.players[0].mana_pool.add(crate::mana::Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(2);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(
            matches!(got, Some(GameAction::ActivateAbility { card_id, ability_index: 0, .. }) if card_id == class),
            "got {got:?}"
        );
    }

    /// Firebreathing after combat buys nothing, and the material eval reads
    /// the +1/+0 as permanent: Shivan Dragon pumped 119 times post-combat
    /// in 80 self-play games before the temporary-ability skip.
    #[test]
    fn a_post_combat_pump_is_not_a_sink() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let d = g.add_card_to_battlefield(0, crate::catalog::shivan_dragon());
        g.clear_sickness(d);
        g.add_card_to_battlefield(0, crate::catalog::undulating_witness());
        g.add_card_to_battlefield(0, crate::catalog::afterthought_sentry());
        g.players[0].mana_pool.add(crate::mana::Color::Red, 4);
        g.players[0].mana_pool.add_colorless(4);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(got.is_none(), "got {got:?}");
    }

    /// Mikaeus, the Lunarch spends a counter to grow three other creatures
    /// rather than growing itself.
    #[test]
    fn mikaeus_spreads_its_counter_over_a_board() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let m = g.add_card_to_battlefield(0, crate::catalog::mikaeus_the_lunarch());
        g.clear_sickness(m);
        g.battlefield_find_mut(m).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 2);
        for _ in 0..3 {
            g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        }
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(
            matches!(got, Some(GameAction::ActivateAbility { card_id, ability_index: 1, .. }) if card_id == m),
            "got {got:?}"
        );
    }

    /// "Target player draws a card" auto-aims at an opponent; the sink also
    /// asks about its own seat and takes the draw for itself.
    #[test]
    fn a_target_player_gift_is_aimed_at_the_bot() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let rod = g.add_card_to_battlefield(
            0,
            CardDefinition {
                name: "Test Scholar's Rod",
                card_types: vec![CardType::Artifact],
                activated_abilities: vec![ActivatedAbility {
                    mana_cost: crate::mana::cost(&[crate::mana::generic(1)]),
                    tap_cost: true,
                    effect: Effect::Draw {
                        who: Selector::Player(PlayerRef::Target(0)),
                        amount: Value::ONE,
                    },
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        for seat in 0..3 {
            for _ in 0..3 {
                g.add_card_to_library(seat, crate::catalog::island());
            }
        }
        g.players[0].mana_pool.add_colorless(1);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(
            matches!(got, Some(GameAction::ActivateAbility { card_id, target: Some(Target::Player(0)), .. }) if card_id == rod),
            "got {got:?}"
        );
    }

    /// Captivating Vampire at the end step of the opponent seated before
    /// us: tapping five Vampires is free there, so the steal is taken — and
    /// not at an earlier opponent's end step (the Vampires would sit tapped
    /// through the next opponent's turn).
    #[test]
    fn captivating_vampire_steals_at_the_end_step_before_our_turn() {
        let mut g = crate::game::multi_player_game(4);
        let cv = g.add_card_to_battlefield(0, crate::catalog::captivating_vampire());
        for _ in 0..4 {
            g.add_card_to_battlefield(0, crate::catalog::vampire_nighthawk());
        }
        g.add_card_to_battlefield(3, crate::catalog::serra_angel());
        g.add_card_to_battlefield(1, crate::catalog::serra_angel());
        g.step = TurnStep::End;
        g.priority.player_with_priority = 0;
        g.active_player_idx = 2;
        assert!(pick_generic_ability(&g, 0, &EvalWeights::default()).is_none(), "seat 3 still to go");
        g.active_player_idx = 3;
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == cv), "got {got:?}");
        g.perform_action(got.unwrap()).expect("activate");
        crate::game::drain_stack(&mut g);
        assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Serra Angel"), "an Angel stolen");
    }

    /// Kinnan's "look at the top five, put a non-Human creature onto the
    /// battlefield" is taken when its seven mana is there. (The census's
    /// "never activated" for it is the cost: a pod seat rarely holds seven
    /// mana after its casts.)
    #[test]
    fn kinnan_digs_for_a_creature() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let k = g.add_card_to_battlefield(0, crate::catalog::kinnan_bonder_prodigy());
        g.clear_sickness(k);
        for _ in 0..5 {
            g.add_card_to_library(0, crate::catalog::serra_angel());
        }
        g.players[0].mana_pool.add(crate::mana::Color::Green, 1);
        g.players[0].mana_pool.add(crate::mana::Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(5);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == k), "got {got:?}");
    }

    /// Interchangeable copies are probed once (a 5-seat pod stalled on 278
    /// Transmutation Font tokens, 278 probes a decision): the pick is still
    /// the first untapped copy, as when every copy was probed.
    #[test]
    fn identical_copies_are_probed_once() {
        let mut g = crate::game::two_player_game();
        g.players[0].duel_sinks = true;
        g.active_player_idx = 0;
        g.step = TurnStep::PostCombatMain;
        g.priority.player_with_priority = 0;
        let fs: Vec<_> = (0..4).map(|_| g.add_card_to_battlefield(0, crate::catalog::the_echoverse_fulcrum())).collect();
        g.battlefield_find_mut(fs[0]).unwrap().tapped = true;
        for _ in 0..3 {
            g.add_card_to_battlefield(1, crate::catalog::serra_angel());
        }
        g.players[0].mana_pool.add_colorless(5);
        let got = pick_generic_ability(&g, 0, &EvalWeights::default());
        assert!(matches!(got, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == fs[1]), "got {got:?}");
    }
}
