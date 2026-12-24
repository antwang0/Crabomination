//! A resolving trigger's "you may" whose body would carry the battlefield past
//! the board gate is declined: Firebender Ascension's "you may copy that
//! ability" doubled Myrel, Shield of Argive's Soldier mint to 983 Soldiers, a
//! board cap (31963 7 seats game 1216).

use crate::decision::{Decision, OptionalKind};
use crate::game::GameState;
use crate::game::effects::EffectContext;
use crate::game::types::{ResumeContext, Target};

/// The pending ask is a resolving trigger's `MayDo` whose body, beside the
/// stack's own mints, carries the board past [`crate::recommend::BOARD_GATE`].
/// Small boards answer at once unless the controller's doublers could make
/// one mint a board (eleven Anointed Processions: 2,048 Overgrowths).
/// An offer another seat takes (`AnyPlayerMayAccept`: Zagorka, Mother of
/// Sanctum's Sanctum for each opponent) is priced for `seat`, the one asked.
pub(super) fn may_body_passes_board_gate(state: &GameState, seat: usize) -> bool {
    let Some(pd) = state.pending_decision.as_ref() else { return false };
    let Decision::OptionalTrigger { description, kind: OptionalKind::MayBody, .. } = &pd.decision else { return false };
    let ResumeContext::Trigger { source, controller, target, remaining, trigger_source_ent, x_value, .. } = &pd.resume else {
        return false;
    };
    let offer = remaining.find_nested(&|e| match e {
        crate::effect::Effect::AnyPlayerMayAccept { prompt, accepted, .. } if prompt == description => Some(&**accepted),
        _ => None,
    });
    let payee = if offer.is_some() { seat } else { *controller };
    if state.battlefield.len() < crate::recommend::MAX_BATTLEFIELD / 4 && state.token_doubling_equivalents(payee) < 7 {
        return false;
    }
    let Some(body) = offer.or_else(|| super::bot::find_maydo_body(remaining, description)) else { return false };
    let mut ctx = EffectContext::for_trigger(*source, payee, target.clone(), 0);
    ctx.x_value = *x_value;
    ctx.trigger_source = *trigger_source_ent;
    // The stack's own mints land too; a copied ability resolves first, and
    // the original below it reads the copy's tokens when its count scales
    // with the board (Myrel's X), so a copy counts twice.
    let made = state.effect_token_estimate(body, &ctx);
    // CR 111.1 / 603.2 — a land token it makes fires the seat's landfall mints
    // (Zagorka, Mother of Sanctum's Sanctum under doublers on a Scute Swarm
    // board — the cast gates' lands × landfall term; 7 seats 32201 game 1870
    // took Sanctums at ~120 permanents and capped on Verdant Kraken's
    // mandatory upkeep land, legal growth).
    let lands = state.effect_land_entry_estimate(body, &ctx);
    let made = if lands > 0 { made.saturating_add(lands.saturating_mul(state.landfall_token_estimate(payee))) } else { made };
    // A mintless body never holds: past the gate the bare sum declined every
    // "you may" (a draw, a scry) along with the mints.
    if made == 0 {
        return false;
    }
    let copies = body.any_nested(&|e| matches!(e, crate::effect::Effect::CopyAbility { .. }));
    state.battlefield.len() as i64 + state.pending_stack_tokens() + made * (1 + i64::from(copies))
        > crate::recommend::BOARD_GATE as i64
}

/// The pending ask is a resolving trigger's free `MayPayBy` whose "if you
/// don't" mints for another seat, on a crowded board: the bot pays.
/// Charismatic Conqueror's "tap it, or I make a Vampire" was declined for 459
/// Squirrels, a board cap (8 seats 32213 game 3472).
pub(super) fn free_pay_denies_a_crowded_mint(state: &GameState, seat: usize) -> bool {
    use crate::effect::Effect;
    let Some(pd) = state.pending_decision.as_ref() else { return false };
    let Decision::OptionalTrigger { description, .. } = &pd.decision else { return false };
    let ResumeContext::Trigger { source, controller, target, remaining, trigger_source_ent, .. } = &pd.resume else {
        return false;
    };
    if state.battlefield.len() < crate::recommend::BOARD_GATE / 4 {
        return false;
    }
    let Some(else_) = remaining.find_nested(&|e| match e {
        Effect::MayPayBy { description: d, mana_cost, else_: Some(e), .. } if d == description && mana_cost.cmc() == 0 => {
            Some(&**e)
        }
        _ => None,
    }) else {
        return false;
    };
    let mut ctx = EffectContext::for_trigger(*source, *controller, target.clone(), 0);
    ctx.trigger_source = *trigger_source_ent;
    let to_other = else_.find_nested(&|e| match e {
        Effect::CreateToken { who, .. } => Some(state.resolve_players(who, &ctx)),
        _ => None,
    });
    to_other.is_some_and(|to| to.iter().any(|&p| p != seat)) && state.effect_token_estimate(else_, &ctx) > 0
}

/// An optional blink slot ("you may exile target creature you control, then
/// return it" — Conjurer's Closet) drops a creature whose own ETB mints,
/// beside the stack's, would carry the board past the gate: five Closets on
/// Avenger of Zendikar over ~70 lands made 855 Plants (5 seats 31997 game
/// 914). `Some(rest)` when a candidate is dropped (`rest` may be empty).
pub(super) fn trim_board_bound_blinks(state: &GameState, legal: &[Target]) -> Option<Vec<Target>> {
    use crate::card::{EventKind, EventScope};
    use crate::effect::Effect;
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    if !pending.effect.any_nested(&|e| matches!(e, Effect::ExileAndReturnUnderYourControl { .. } | Effect::ExileAndReturnToOwner { .. })) {
        return None;
    }
    let room = crate::recommend::BOARD_GATE as i64 - state.battlefield.len() as i64 - state.pending_stack_tokens();
    let mints = |id| {
        let Some(c) = state.battlefield_find(id) else { return 0 };
        c.definition
            .triggered_abilities
            .iter()
            .filter(|t| t.event.kind == EventKind::EntersBattlefield && t.event.scope == EventScope::SelfSource)
            .map(|t| {
                let mut ctx = EffectContext::for_trigger(id, c.controller, None, 0);
                ctx.source = Some(id);
                state.effect_token_estimate(&t.effect, &ctx)
            })
            .sum::<i64>()
    };
    let kept: Vec<Target> = legal.iter().filter(|t| !matches!(t, Target::Permanent(id) if mints(*id) > room)).cloned().collect();
    (kept.len() < legal.len()).then_some(kept)
}

/// CR 104.4a — an optional blink slot drops `seat`'s creature whose own ETB
/// harm on re-entry (damage scaled by `seat`'s multipliers) is lethal to
/// `seat`: Conjurer's Closet blinked Themberchaud under Panharmonicon for 27
/// to every seat at 17 life, an eight-seat draw (8 seats 32774 game 1299).
/// Pods only. `Some(rest)` when a candidate is dropped (`rest` may be empty).
pub(super) fn trim_self_killing_blinks(state: &GameState, seat: usize, legal: &[Target]) -> Option<Vec<Target>> {
    use crate::effect::Effect;
    if !state.commander_game() {
        return None;
    }
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    if !pending.effect.any_nested(&|e| matches!(e, Effect::ExileAndReturnUnderYourControl { .. } | Effect::ExileAndReturnToOwner { .. })) {
        return None;
    }
    let lethal = |id| {
        let Some(c) = state.battlefield_find(id).filter(|c| c.controller == seat) else { return false };
        let (loss, damage) = super::x_self_harm::etb_harm_of(state, seat, c);
        let total = loss.saturating_add(damage.saturating_mul(super::x_self_harm::damage_factor(state, seat)));
        total > 0 && total >= state.effective_life(seat)
    };
    let kept: Vec<Target> = legal.iter().filter(|t| !matches!(t, Target::Permanent(id) if lethal(*id))).cloned().collect();
    (kept.len() < legal.len()).then_some(kept)
}

#[cfg(test)]
mod tests {
    use crate::decision::{Decision, DecisionAnswer};
    use crate::game::types::{Attack, AttackTarget, GameAction, TurnStep};
    use crate::server::bot::{Bot, HeuristicBot};

    /// Bug fix (31963 7 seats game 1216): Firebender Ascension's "you may copy
    /// that ability" at a Myrel, Shield of Argive trigger whose copy would
    /// carry the board past the gate is declined; on a small board it's taken.
    #[test]
    fn a_may_copy_of_a_mint_past_the_board_gate_is_declined() {
        let ask = |soldiers: usize| {
            let mut g = crate::game::multi_player_game(3);
            g.players[0].wants_ui = true;
            let asc = g.add_card_to_battlefield(0, crate::catalog::firebender_ascension());
            g.battlefield_find_mut(asc).unwrap().add_counters(crate::card::CounterType::Quest, 3);
            let myrel = g.add_card_to_battlefield(0, crate::catalog::myrel_shield_of_argive());
            g.clear_sickness(myrel);
            for _ in 0..soldiers {
                g.add_card_to_battlefield(0, crate::catalog::elite_vanguard());
            }
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::DeclareAttackers;
            g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: myrel, target: AttackTarget::Player(1) }]))
                .expect("attack");
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::OptionalTrigger { description, .. } if description == "Copy that ability?")
                {
                    return HeuristicBot::new().next_action(&g, 0);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to copy");
        };
        let yes = Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true)));
        assert_eq!(ask(10), yes, "a small board copies");
        assert_ne!(ask(300), yes, "300 copied, then 600 from the original, past a 302-permanent board");
    }

    /// Bug fix (32213 8 seats game 3472): on a crowded board the bot taps its
    /// entering creature for Charismatic Conqueror rather than hand the
    /// Conqueror's controller a Vampire (459 were made); the predicate is off
    /// on a small board.
    #[test]
    fn a_free_tap_denies_charismatic_conquerors_vampire_on_a_crowded_board() {
        let ask = |filler: usize| {
            let mut g = crate::game::multi_player_game(3);
            g.players[1].wants_ui = true;
            g.add_card_to_battlefield(0, crate::catalog::charismatic_conqueror());
            for _ in 0..filler {
                g.add_card_to_battlefield(2, crate::catalog::forest());
            }
            g.active_player_idx = 1;
            g.priority.player_with_priority = 1;
            g.step = TurnStep::PreCombatMain;
            let bear = g.add_card_to_hand(1, crate::catalog::grizzly_bears());
            g.players[1].mana_pool.add(crate::mana::Color::Green, 2);
            g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
                .expect("cast");
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::OptionalTrigger { .. })
                {
                    return (super::free_pay_denies_a_crowded_mint(&g, 1), HeuristicBot::new().next_action(&g, 1));
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to tap");
        };
        assert!(!ask(10).0, "a small board answers on its merits");
        let (crowded, answer) = ask(crate::recommend::BOARD_GATE / 4);
        assert!(crowded);
        assert_eq!(answer, Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true))));
    }

    /// Zagorka, Mother of Sanctum's "you may create a Sanctum" land token fires
    /// every Scute Swarm's landfall (seen in 32201 7 seats game 1870): past the
    /// gate it's declined, on a plain board it's taken.
    #[test]
    fn a_may_land_token_under_a_landfall_board_is_declined() {
        let ask = |swarms: usize| {
            let mut g = crate::game::multi_player_game(3);
            g.players[0].wants_ui = true;
            g.add_card_to_battlefield(0, crate::catalog::zagorka_mother_of_sanctum());
            for _ in 0..7 {
                g.add_card_to_battlefield(0, crate::catalog::forest());
            }
            for _ in 0..swarms {
                g.add_card_to_battlefield(0, crate::catalog::scute_swarm());
            }
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PostCombatMain;
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::OptionalTrigger { description, .. } if description == "Create a Sanctum?")
                {
                    return HeuristicBot::new().next_action(&g, 0);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to create a Sanctum");
        };
        let yes = Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true)));
        assert_eq!(ask(0), yes, "a plain board takes the land");
        assert_ne!(ask(400), yes, "400 Scute Swarms would copy themselves");
    }

    /// Zagorka's offer to each opponent (`AnyPlayerMayAccept`) is priced for
    /// the opponent asked: a Sanctum on their Scute board fires their landfall.
    #[test]
    fn an_offered_land_token_under_the_askeds_landfall_board_is_declined() {
        let prompt = "Create a Sanctum? You can't attack its owner during your next turn.";
        let ask = |swarms: usize| {
            let mut g = crate::game::multi_player_game(3);
            g.players[1].wants_ui = true;
            g.add_card_to_battlefield(0, crate::catalog::zagorka_mother_of_sanctum());
            for _ in 0..7 {
                g.add_card_to_battlefield(1, crate::catalog::forest());
            }
            for _ in 0..swarms {
                g.add_card_to_battlefield(1, crate::catalog::scute_swarm());
            }
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PostCombatMain;
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::OptionalTrigger { description, .. } if description == prompt)
                {
                    return HeuristicBot::new().next_action(&g, pd.acting_player());
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never offered a Sanctum");
        };
        let yes = Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true)));
        assert_eq!(ask(0), yes, "a plain board takes the land");
        assert_ne!(ask(500), yes, "500 Scute Swarms would copy themselves");
    }

    /// Bug fix (31980 8 seats game 261): Ondu Spiritdancer's "you may create a
    /// token that's a copy of it" under eleven Anointed Processions mints
    /// 2,048 Overgrowths on a board of twenty — the small-board shortcut
    /// answered before the doublers were read. One Procession still copies.
    #[test]
    fn a_may_mint_under_a_doubler_stack_is_declined_on_a_small_board() {
        let ask = |processions: usize| {
            let mut g = crate::game::multi_player_game(3);
            g.players[0].wants_ui = true;
            for _ in 0..processions {
                g.add_card_to_battlefield(0, crate::catalog::anointed_procession());
            }
            g.add_card_to_battlefield(0, crate::catalog::ondu_spiritdancer());
            let forest = g.add_card_to_battlefield(0, crate::catalog::forest());
            let growth = g.add_card_to_hand(0, crate::catalog::overgrowth());
            g.players[0].mana_pool.add(crate::mana::Color::Green, 3);
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PreCombatMain;
            g.perform_action(GameAction::CastSpell {
                card_id: growth,
                target: Some(crate::game::Target::Permanent(forest)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Overgrowth");
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::OptionalTrigger { .. })
                {
                    return HeuristicBot::new().next_action(&g, 0);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to copy");
        };
        let yes = Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true)));
        assert_eq!(ask(1), yes, "two Overgrowths");
        assert_ne!(ask(11), yes, "2,048 Overgrowths");
    }

    /// Bug fix (32139 7 seats game 246, `--a dflt`): Ondu Spiritdancer's copy
    /// of Smothering Tithe under three Doubling Seasons is eight Tithes, 64
    /// Treasures an opponent's draw — declined at seven seats; one Doubling
    /// Season at four seats (two Tithes, four a draw) still copies.
    #[test]
    fn a_copy_of_an_each_opponent_mint_under_doublers_is_declined() {
        let ask = |seats: usize, seasons: usize| {
            let mut g = crate::game::multi_player_game(seats);
            g.players[0].wants_ui = true;
            for _ in 0..seasons {
                g.add_card_to_battlefield(0, crate::catalog::doubling_season());
            }
            g.add_card_to_battlefield(0, crate::catalog::ondu_spiritdancer());
            let tithe = g.add_card_to_hand(0, crate::catalog::smothering_tithe());
            g.players[0].mana_pool.add(crate::mana::Color::White, 1);
            g.players[0].mana_pool.add_colorless(3);
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PreCombatMain;
            g.perform_action(GameAction::CastSpell {
                card_id: tithe,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Smothering Tithe");
            for _ in 0..40 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::OptionalTrigger { .. })
                {
                    return HeuristicBot::new().next_action(&g, 0);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked to copy");
        };
        let yes = Some(GameAction::SubmitDecision(DecisionAnswer::Bool(true)));
        assert_eq!(ask(4, 1), yes, "two Tithes, two Treasures a draw");
        assert_ne!(ask(7, 3), yes, "eight Tithes, 64 Treasures a draw");
    }

    /// Bug fix (31997 5 seats game 914): five Conjurer's Closets blinked
    /// Avenger of Zendikar over ~70 lands each end step to 855 Plants. The
    /// optional blink stays empty once Avenger's Plants pass the board gate;
    /// on a small board it's taken.
    #[test]
    fn an_optional_blink_past_the_board_gate_stays_empty() {
        let ask = |lands: usize| {
            let mut g = crate::game::multi_player_game(2);
            g.players[0].wants_ui = true;
            g.add_card_to_battlefield(0, crate::catalog::conjurers_closet());
            let avenger = g.add_card_to_battlefield(0, crate::catalog::avenger_of_zendikar());
            for _ in 0..lands {
                g.add_card_to_battlefield(0, crate::catalog::forest());
            }
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PostCombatMain;
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::ChooseTarget { .. })
                {
                    return (HeuristicBot::new().next_action(&g, 0), avenger);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked for the Closet's target");
        };
        let (a, avenger) = ask(10);
        let take = Some(GameAction::SubmitDecision(DecisionAnswer::Target(crate::game::Target::Permanent(avenger))));
        assert_eq!(a, take, "ten Plants");
        assert_eq!(ask(870).0, Some(GameAction::SubmitDecision(DecisionAnswer::DeclineTarget)), "870 Plants");
    }

    /// CR 104.4a — a pod seat doesn't blink Themberchaud (X damage to each
    /// player, X its Mountains) when the re-entry kills it: at 9 life with ten
    /// Mountains the Closet stays empty, at 11 it blinks (8 seats 32774 game
    /// 1299: under Panharmonicon, 27 to every seat at 17 life — a draw).
    #[test]
    fn an_optional_blink_whose_etb_kills_its_controller_stays_empty() {
        let ask = |life: i32| {
            let mut g = crate::game::multi_player_game(3);
            let cmdr = g.add_card_to_hand(0, crate::catalog::grizzly_bears());
            g.players[0].commanders.push(cmdr);
            g.players[0].wants_ui = true;
            g.players[0].life = life;
            g.add_card_to_battlefield(0, crate::catalog::conjurers_closet());
            let dragon = g.add_card_to_battlefield(0, crate::catalog::themberchaud());
            for _ in 0..10 {
                g.add_card_to_battlefield(0, crate::catalog::mountain());
            }
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = TurnStep::PostCombatMain;
            for _ in 0..20 {
                if let Some(pd) = g.pending_decision.as_ref()
                    && matches!(&pd.decision, Decision::ChooseTarget { .. })
                {
                    return (HeuristicBot::new().next_action(&g, 0), dragon);
                }
                let a = match g.pending_decision.as_ref() {
                    Some(pd) => HeuristicBot::new().next_action(&g, pd.acting_player()).expect("an answer"),
                    None => GameAction::PassPriority,
                };
                g.perform_action(a).expect("legal");
            }
            panic!("never asked for the Closet's target");
        };
        assert_eq!(ask(9).0, Some(GameAction::SubmitDecision(DecisionAnswer::DeclineTarget)), "10 damage at 9 life");
        let (a, dragon) = ask(11);
        let take = Some(GameAction::SubmitDecision(DecisionAnswer::Target(crate::game::Target::Permanent(dragon))));
        assert_eq!(a, take, "11 life survives the 10");
    }
}
