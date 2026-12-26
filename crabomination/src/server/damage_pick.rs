//! A damage trigger's target is worth an opposing permanent only when the
//! damage can hurt it. Phyrexian Vindicator redirected its prevented damage
//! into an indestructible Zetalpa, whose Wrathful Raptors trigger aimed the
//! damage back at the Vindicator — prevented and redirected again, a CR
//! 104.4b draw neither bot was forced into (6-seat pod `--pod-decks
//! 1112,1113,1114,1110,1111,1109 --seed 10842 --first 41`).

use crate::effect::{Effect, StaticEffect};
use crate::game::GameState;
use crate::game::types::{ResumeContext, Target};

/// True when `e` deals damage (to whatever it targets).
fn deals_damage(e: &Effect) -> bool {
    match e {
        Effect::DealDamage { .. } | Effect::DealDamageFrom { .. } => true,
        Effect::Seq(v) => v.iter().any(deals_damage),
        Effect::If { then, else_, .. } => deals_damage(then) || deals_damage(else_),
        _ => false,
    }
}

/// What deals a pending trigger's damage: its source, or for "it deals that
/// much damage" the creature the trigger is about (Blazing Sunsteel's ability
/// is the Equipment's own, and its bearer deals the damage).
fn dealer(pending: &crate::game::types::PendingTriggerPush) -> crate::card::CardId {
    use crate::effect::Selector;
    fn subject_deals(e: &Effect) -> bool {
        match e {
            Effect::DealDamageFrom { source: Selector::TriggerSource, .. } => true,
            Effect::Seq(v) => v.iter().any(subject_deals),
            Effect::If { then, else_, .. } => subject_deals(then) || subject_deals(else_),
            _ => false,
        }
    }
    let subject = pending.subject.as_ref().and_then(|e| e.as_card_id());
    subject.filter(|_| subject_deals(&pending.effect)).unwrap_or(pending.source)
}

/// Damage to `id` does nothing lasting: it's indestructible, the damage
/// is prevented (and perhaps thrown back), or it becomes counters or tokens
/// for `id`'s controller — Toralf's tripled excess aimed at Sekki, Seasons'
/// Guide made 792 Spirits (7 seats 32104 game 2811).
fn unhurt(state: &GameState, id: crate::card::CardId) -> bool {
    let Some(c) = state.computed_permanent(id) else { return false };
    let preventable = !state.prevention_off();
    c.keywords().contains(&crate::card::Keyword::Indestructible)
        || state.permanent_prevents_all_damage_to_self(id)
        || state.creature_replaces_damage_with_counters(id).is_some()
        || state.battlefield_find(id).is_some_and(|b| {
            state.live_statics(b).iter().any(|sa| matches!(sa.effect, StaticEffect::PreventDamageToSelfTradingCounters { .. }))
        })
        || preventable
            && state.battlefield_find(id).is_some_and(|b| {
                b.definition.static_abilities.iter().any(|sa| matches!(sa.effect, StaticEffect::PreventDamageToThisRedirect))
            })
}

/// No noncombat damage from `seat` reaches opposing `player` this turn: a
/// blanket shield or protection (`no_damage_reaches`), or a whole-turn
/// prevention shield on them (Comeuppance, which also throws it back).
fn player_unhurt(state: &GameState, player: usize, seat: usize) -> bool {
    use crate::game::types::PreventionTarget as PT;
    state.no_damage_reaches(player, seat)
        || !state.prevention_off()
            && state.turn.prevention_shields.iter().any(|s| {
                matches!(s.target, PT::Player(p) | PT::PlayerAndPermanents(p) | PT::PlayerAndCreatures(p) if p == player)
                    && s.remaining.is_none()
                    && !s.one_event
                    && !s.combat_only
                    && s.source.is_none()
                    && s.source_color.is_none()
                    && s.not_from_controller != Some(seat)
            })
}

/// CR 120.6 — `amount` damage is short of lethal on `id`, and its own
/// "whenever this is dealt damage" trigger adds at least that many +1/+1
/// counters: a repeating ping never catches up (All Will Be One aimed at The
/// Incredible Hulk, 31924 7 seats game 502 — the 52-life face was legal).
fn outgrows(state: &GameState, id: crate::card::CardId, amount: u32, deathtouch: bool) -> bool {
    use crate::effect::{EventKind, EventScope, Selector, Value};
    if amount == 0 || state.lethal_damage_needed(id, deathtouch).is_none_or(|need| amount >= need) {
        return false;
    }
    let Some(c) = state.battlefield_find(id) else { return false };
    c.definition.triggered_abilities.iter().any(|t| {
        t.event.kind == EventKind::DealtDamage
            && t.event.scope == EventScope::SelfSource
            && t.effect
                .find_nested(&|e| match e {
                    Effect::AddCounter {
                        what: Selector::This,
                        kind: crate::card::CounterType::PlusOnePlusOne,
                        amount: Value::Const(n),
                    } if *n >= amount as i32 => Some(()),
                    _ => None,
                })
                .is_some()
    })
}

/// The legal targets minus opposing permanents and players a pending damage
/// trigger can't hurt — `None` when nothing is dropped or no hostile target
/// would be left.
pub(super) fn trim_unhurt(state: &GameState, seat: usize, legal: &[Target]) -> Option<Vec<Target>> {
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    if !deals_damage(&pending.effect) {
        return None;
    }
    let amount = target_damage(&pending.effect, pending.x_value, pending.event_amount).and_then(|n| u32::try_from(n).ok());
    let deathtouch = state
        .computed_permanent(dealer(pending))
        .is_some_and(|c| c.keywords().contains(&crate::card::Keyword::Deathtouch));
    let drop = |t: &Target| match t {
        Target::Permanent(id) => {
            state.battlefield_find(*id).is_some_and(|c| !state.same_team(c.controller, seat))
                && (unhurt(state, *id) || amount.is_some_and(|n| outgrows(state, *id, n, deathtouch)))
        }
        // CR 104.4b — Brash Taunter aimed at a Comeuppance-shielded opponent
        // re-fired forever with three other opponents to pick (31892, 5 seats).
        Target::Player(p) => *p != seat && !state.same_team(*p, seat) && player_unhurt(state, *p, seat),
    };
    let kept: Vec<Target> = legal.iter().filter(|t| !drop(t)).cloned().collect();
    // Never trimmed down to our own face or board: an unhurt opposing
    // permanent ends the chain, our own Pariah-shielded face feeds it
    // (Black Panther behind an opponent's Shalai, seed 923534).
    let hostile_left = kept.iter().any(|t| match t {
        Target::Player(p) => !state.same_team(*p, seat),
        Target::Permanent(id) => state.battlefield_find(*id).is_some_and(|c| !state.same_team(c.controller, seat)),
    });
    (kept.len() < legal.len() && hostile_left).then_some(kept)
}

/// CR 104.4b — the legal targets minus our own permanents a pending damage
/// trigger can't hurt that answer damage with a trigger (Boros Reckoner aimed
/// at itself once indestructible, opponents hexproof: drawn as a mandatory
/// loop the pick could break), the trigger's own source among them. `None`
/// when nothing is dropped or left.
pub(super) fn trim_self_feed(state: &GameState, seat: usize, legal: &[Target]) -> Option<Vec<Target>> {
    use crate::effect::{EventKind, EventScope};
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    if !deals_damage(&pending.effect) {
        return None;
    }
    // What deals the damage counts whatever printed the trigger: Blazing
    // Sunsteel's "dealt damage" trigger is about its bearer, so an
    // indestructible Fifth Doctor aimed its equipment's damage at itself
    // forever (release pod 31923, 4 seats, game 103: the opponent behind
    // Leyline of Sanctity).
    let dealer = dealer(pending);
    let feeds = |id: crate::card::CardId| {
        state.battlefield_find(id).is_some_and(|c| {
            c.controller == seat
                && (id == dealer
                    || c.definition
                        .triggered_abilities
                        .iter()
                        .any(|t| t.event.kind == EventKind::DealtDamage && t.event.scope == EventScope::SelfSource))
        }) && unhurt(state, id)
    };
    let kept: Vec<Target> = legal.iter().filter(|t| !matches!(t, Target::Permanent(id) if feeds(*id))).cloned().collect();
    (!kept.is_empty() && kept.len() < legal.len()).then_some(kept)
}

/// The constant (or X) amount a damage effect deals to its slot-0 target.
fn target_damage(e: &Effect, x: u32, event_amount: u32) -> Option<i32> {
    use crate::effect::{Selector, Value};
    match e {
        Effect::DealDamage { to: Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. }, amount }
        | Effect::DealDamageFrom {
            source: Selector::TriggerSource,
            to: Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. },
            amount,
        } => match amount {
            Value::Const(n) => Some(*n),
            Value::XFromCost => Some(x as i32),
            Value::TriggerEventAmount => i32::try_from(event_amount).ok(),
            _ => None,
        },
        Effect::Seq(v) => v.iter().find_map(|e| target_damage(e, x, event_amount)),
        _ => None,
    }
}

/// `burn_for_lethal`: the opposing player a pending damage trigger kills
/// outright, if one is a legal target. Ajani's Anguish for X=6 aimed its
/// trigger at Gideon the Oathless with the opponent at 6 (FRA burn census,
/// 2026-10-24). Never a face its damage can't reach (a Comeuppance seat).
/// Pods read the amount after CR 614.1 scaling: Ill-Tempered Loner's 8 under
/// Fiery Emancipation and Gratuitous Violence shot a Wolf where the last
/// opponent's 9-life face ended the game (4 seats 32772 game 1418, drawn).
pub(super) fn lethal_face(state: &GameState, seat: usize, legal: &[Target]) -> Option<Target> {
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    let amount = target_damage(&pending.effect, pending.x_value, pending.event_amount)?;
    // A source that left (the Loner died to the damage it answers) has no
    // board identity to scale by; its controller's flat multipliers stand in.
    let dealer = dealer(pending);
    let to_face = |p: usize| match u32::try_from(amount) {
        Ok(n) if state.commander_game() => {
            if state.battlefield_find(dealer).is_some() {
                let scaled = state.scale_damage_to(Some(dealer), crate::game::effects::EntityRef::Player(p), n);
                i32::try_from(scaled).unwrap_or(i32::MAX)
            } else {
                amount.saturating_mul(super::x_self_harm::damage_factor(state, pending.controller))
            }
        }
        _ => amount,
    };
    legal
        .iter()
        .find(|t| {
            matches!(t, Target::Player(p) if *p != seat
                && !state.same_team(*p, seat)
                && state.effective_life(*p) <= to_face(*p)
                && !player_unhurt(state, *p, seat))
        })
        .cloned()
}

/// CR 104.4b — a damage trigger inside a runaway chain (two growth windows of
/// the watch) takes the lowest-life opposing face it can hurt: the chain ends
/// when the opponents do, where chipping creatures one point a time ran the
/// watch to a draw (All Will Be One + Casey Jones + The Red Terror, 400
/// resolutions with the life totals still, 8 seats 32753 game 1293).
pub(super) fn runaway_face(state: &GameState, seat: usize, legal: &[Target]) -> Option<Target> {
    if state.growth_chain_len() < 2 * crate::game::growth_loop::GROWTH_LOOP_WINDOW {
        return None;
    }
    let pd = state.pending_decision.as_ref()?;
    let ResumeContext::TriggerTargetPick { pending, .. } = &pd.resume else { return None };
    if !deals_damage(&pending.effect) {
        return None;
    }
    legal
        .iter()
        .filter_map(|t| match t {
            Target::Player(p)
                if *p != seat
                    && !state.same_team(*p, seat)
                    && !state.player_cant_lose_game(*p)
                    && !player_unhurt(state, *p, seat) =>
            {
                Some((state.effective_life(*p), *p, t))
            }
            _ => None,
        })
        .min_by_key(|&(life, p, _)| (life, p))
        .map(|(_, _, t)| t.clone())
}

/// The pending ask is a further optional slot of a multi-target ability
/// whose slot is hostile (a trigger's "up to N", a loyalty ability's or a
/// spell's "each of up to three targets") and names some of `seat`'s own side: the candidates
/// left once that side is dropped (empty: decline). Jeska's −X at the last
/// opponent named her partner commander and her controller's face — 8 damage
/// at 3 life, a draw (pod 31961 6 seats game 88).
pub(super) fn trim_own_side_of_hostile_slot(state: &GameState, seat: usize, legal: &[Target]) -> Option<Vec<Target>> {
    let pd = state.pending_decision.as_ref()?;
    let (effect, slot, mode) = match &pd.resume {
        ResumeContext::TriggerTargetPick { pending, picked, .. } if !picked.is_empty() => (
            &pending.effect,
            picked.len(),
            pending.mode.filter(|&m| m != crate::game::types::MODE_PICK_DEFERRED),
        ),
        ResumeContext::LoyaltyExtraTargetPick { card_id, ability_index, picked, .. } => {
            let c = state.battlefield_find(*card_id)?;
            (&c.definition.loyalty_abilities.get(*ability_index)?.effect, 1 + picked.len(), None)
        }
        // A spell's cast-time "up to N" slots (Jaya's Immolating Inferno).
        ResumeContext::CastExtraTargetPick { action, .. } => match &**action {
            crate::game::GameAction::CastSpell { card_id, additional_targets, mode, .. }
            | crate::game::GameAction::CastFromCommandZone { card_id, additional_targets, mode, .. } => {
                (&state.find_card_anywhere(*card_id)?.definition.effect, 1 + additional_targets.len(), *mode)
            }
            _ => return None,
        },
        _ => return None,
    };
    if !effect.permanent_slot_is_hostile(u8::try_from(slot).ok()?, mode) {
        return None;
    }
    let ours = |t: &Target| match t {
        Target::Permanent(id) => state.battlefield_find(*id).is_some_and(|c| state.same_team(c.controller, seat)),
        Target::Player(p) => state.same_team(*p, seat),
    };
    legal.iter().any(ours).then(|| legal.iter().filter(|t| !ours(t)).cloned().collect())
}

#[cfg(test)]
mod tests {
    use crate::decision::DecisionAnswer;
    use crate::game::types::{GameAction, Target, TurnStep};

    /// CR 104.4b — Phyrexian Vindicator's redirect skips an indestructible
    /// Zetalpa (its damage would only feed the Raptors loop) for a creature
    /// it can kill.
    #[test]
    fn a_redirect_skips_an_indestructible_target() {
        let mut g = crate::game::multi_player_game(2);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::phyrexian_vindicator());
        let vindicator = g.battlefield.iter().find(|c| c.definition.name == "Phyrexian Vindicator").map(|c| c.id).unwrap();
        let zetalpa = g.add_card_to_battlefield(1, crate::catalog::zetalpa_primal_dawn());
        g.players[0].wants_ui = true;
        let bolt = g.add_card_to_hand(1, crate::catalog::lightning_bolt());
        g.players[1].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(vindicator)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bolt");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("the redirect asks for a target");
        let w = crate::server::bot::EvalWeights::default();
        let answer = crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, false);
        assert!(
            !matches!(answer, DecisionAnswer::Target(Target::Permanent(id)) if id == zetalpa),
            "not the indestructible Zetalpa: {answer:?}"
        );
    }

    /// CR 104.4b — with the opponent's face out of reach (hexproof)
    /// the indestructible Zetalpa stays a candidate: trimming it would leave
    /// only the redirector's own controller, whose damage feeds the chain
    /// (Black Panther behind an opponent's Shalai, seed 923534).
    #[test]
    fn the_trim_never_leaves_only_our_own_side() {
        let mut g = crate::game::multi_player_game(2);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let vindicator = g.add_card_to_battlefield(0, crate::catalog::phyrexian_vindicator());
        let zetalpa = g.add_card_to_battlefield(1, crate::catalog::zetalpa_primal_dawn());
        g.players[0].wants_ui = true;
        let bolt = g.add_card_to_hand(1, crate::catalog::lightning_bolt());
        g.players[1].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(vindicator)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bolt");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        assert!(g.pending_decision.is_some(), "the redirect asks for a target");
        // The opponent's face out of reach: only our own face and Zetalpa.
        let legal = [Target::Player(0), Target::Permanent(zetalpa)];
        assert_eq!(super::trim_unhurt(&g, 0, &legal), None);
    }

    /// CR 104.4b — a loop is a draw only when nothing can stop it. With the
    /// opponent hexproof, an indestructible Boros Reckoner's "that much damage
    /// to any target" aimed at itself re-fired forever (pod_sweep 31126, 6
    /// seats); another creature or our face ends the chain.
    #[test]
    fn a_damage_trigger_does_not_feed_its_own_indestructible_source() {
        let mut g = crate::game::multi_player_game(2);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let mut def = crate::catalog::boros_reckoner();
        def.keywords.push(crate::card::Keyword::Indestructible);
        let reckoner = g.add_card_to_battlefield(0, def);
        let angel = g.add_card_to_battlefield(0, crate::catalog::serra_angel());
        g.add_card_to_battlefield(1, crate::catalog::leyline_of_sanctity());
        g.players[0].wants_ui = true;
        let bolt = g.add_card_to_hand(1, crate::catalog::lightning_bolt());
        g.players[1].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(reckoner)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bolt");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("the Reckoner asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(legal.contains(&Target::Permanent(reckoner)) && !legal.contains(&Target::Player(1)), "{legal:?}");
        let kept = super::trim_self_feed(&g, 0, legal).expect("the Reckoner is trimmed");
        assert!(!kept.contains(&Target::Permanent(reckoner)) && kept.contains(&Target::Permanent(angel)));
        let w = crate::server::bot::EvalWeights::default();
        for eval_modes in [false, true] {
            let answer = crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, eval_modes);
            assert!(!matches!(answer, DecisionAnswer::Target(Target::Permanent(id)) if id == reckoner), "{answer:?}");
        }
    }

    /// CR 104.4b — Brash Taunter's "that much damage to target opponent"
    /// skips an opponent behind Comeuppance: the damage is prevented and
    /// thrown back at the indestructible Taunter, which triggers again. The
    /// bot re-picked the shielded seat forever with two others open (release
    /// pod 31892, 5 seats, game 627: drawn at turn 25 with every seat alive).
    #[test]
    fn a_damage_trigger_skips_an_opponent_whose_damage_is_prevented() {
        use crate::mana::Color;
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let taunter = g.add_card_to_battlefield(0, crate::catalog::brash_taunter());
        g.players[0].wants_ui = true;
        g.players[1].life = 5;
        g.priority.player_with_priority = 1;
        let shield = g.add_card_to_hand(1, crate::catalog::comeuppance());
        g.players[1].mana_pool.add(Color::White, 1);
        g.players[1].mana_pool.add_colorless(3);
        let cast = |g: &mut crate::game::GameState, card_id, target| {
            g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
        };
        cast(&mut g, shield, None).expect("Comeuppance");
        while !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let bolt = g.add_card_to_hand(1, crate::catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        cast(&mut g, bolt, Some(Target::Permanent(taunter))).expect("bolt");
        for _ in 0..6 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("the Taunter asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert_eq!(super::trim_unhurt(&g, 0, legal), Some(vec![Target::Player(2)]), "{legal:?}");
        let w = crate::server::bot::EvalWeights::default();
        let answer = crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, false);
        assert_eq!(answer, DecisionAnswer::Target(Target::Player(2)), "not the Comeuppance seat");
    }

    /// CR 614.1a / 104.3b — a pod's lethal-face pick reads the damage after
    /// its controller's scaling: Ill-Tempered Loner dealt 3 (and killed) under
    /// Fiery Emancipation deals 9, the last opponent's face at 9 (4 seats
    /// 32772 game 1418: the 8 shot a Wolf and the game drew). Duels read it raw.
    #[test]
    fn a_pod_lethal_face_counts_the_damage_tripler() {
        let pick = |commander: bool| {
            let mut g = crate::game::multi_player_game(2);
            g.step = TurnStep::PreCombatMain;
            g.players[0].wants_ui = true;
            if commander {
                let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
                g.players[0].commanders.push(cmdr);
            }
            g.add_card_to_battlefield(0, crate::catalog::fiery_emancipation());
            let loner = g.add_card_to_battlefield(0, crate::catalog::ill_tempered_loner());
            g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
            g.players[1].life = 9;
            let ctx = crate::game::effects::EffectContext::for_spell(1, None, 0, 0);
            let ctx = crate::game::effects::EffectContext { targets: vec![Target::Permanent(loner)], ..ctx };
            let burn = crate::effect::Effect::DealDamage {
                to: crate::effect::Selector::Target(0),
                amount: crate::card::Value::Const(3),
            };
            let ev = g.resolve_effect(&burn, &ctx).expect("burn");
            g.dispatch_triggers_for_events(&ev);
            for _ in 0..4 {
                if g.pending_decision.is_some() {
                    break;
                }
                let _ = g.perform_action(GameAction::PassPriority);
            }
            let pd = g.pending_decision.clone().expect("the Loner asks for a target");
            let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
            super::lethal_face(&g, 0, legal)
        };
        assert_eq!(pick(true), Some(Target::Player(1)), "3 tripled is 9");
        assert_eq!(pick(false), None, "a duel reads the raw 3");
    }

    /// CR 615.1 — `burn_for_lethal`'s face pick skips an opponent in reach of
    /// the damage but behind a whole-turn shield: Sparkmage Apprentice's 1
    /// damage at a Comeuppance seat on 1 life is prevented (and thrown back).
    #[test]
    fn a_lethal_face_behind_a_shield_is_not_lethal() {
        use crate::game::types::{PreventionShield, PreventionTarget};
        let mut g = crate::game::multi_player_game(3);
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[1].life = 1;
        g.players[2].life = 1;
        let mage = g.add_card_to_battlefield(0, crate::catalog::sparkmage_apprentice());
        g.fire_self_etb_triggers(mage, 0);
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("the Apprentice asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert_eq!(super::lethal_face(&g, 0, legal), Some(Target::Player(1)), "the first face in reach");
        g.turn.prevention_shields.push(PreventionShield {
            target: PreventionTarget::Player(1),
            not_from_controller: Some(1),
            ..Default::default()
        });
        assert_eq!(super::lethal_face(&g, 0, legal), Some(Target::Player(2)), "not the shielded seat");
    }

    /// CR 104.4b — an equipment's granted "whenever equipped creature is
    /// dealt damage, it deals that much damage to any target" (Blazing
    /// Sunsteel) is not aimed back at its indestructible bearer: the printed-
    /// trigger screen missed it, and The Fifth Doctor under Mithril Coat
    /// shot itself forever with the opponent behind Leyline of Sanctity
    /// (release pod 31923, 4 seats, game 103).
    #[test]
    fn a_granted_damage_trigger_does_not_feed_its_bearer() {
        let mut g = crate::game::multi_player_game(2);
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let mut def = crate::catalog::grizzly_bears();
        def.keywords.push(crate::card::Keyword::Indestructible);
        let bearer = g.add_card_to_battlefield(0, def);
        let sunsteel = g.add_card_to_battlefield(0, crate::catalog::blazing_sunsteel());
        g.battlefield_find_mut(sunsteel).expect("equipment").attached_to = Some(bearer);
        let angel = g.add_card_to_battlefield(0, crate::catalog::serra_angel());
        g.add_card_to_battlefield(1, crate::catalog::leyline_of_sanctity());
        g.players[0].wants_ui = true;
        let bolt = g.add_card_to_hand(1, crate::catalog::lightning_bolt());
        g.players[1].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(bearer)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bolt");
        for _ in 0..4 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("the Sunsteel trigger asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(legal.contains(&Target::Permanent(bearer)), "{legal:?}");
        let kept = super::trim_self_feed(&g, 0, legal).expect("the bearer is trimmed");
        assert!(!kept.contains(&Target::Permanent(bearer)) && kept.contains(&Target::Permanent(angel)));
        let w = crate::server::bot::EvalWeights::default();
        let answer = crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, true);
        assert!(!matches!(answer, DecisionAnswer::Target(Target::Permanent(id)) if id == bearer), "{answer:?}");
    }

    /// CR 120.6 / 104.4b — All Will Be One's 1-damage ping at The Incredible
    /// Hulk adds a +1/+1 counter for each 1 marked, so a repeating ping never
    /// kills him; the bot drew a 7-seat pod aiming there with the face open
    /// (31924 game 502). A ping big enough to kill him stays a candidate.
    #[test]
    fn a_ping_skips_a_creature_whose_enrage_outgrows_it() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::all_will_be_one());
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let hulk_def = *crate::catalog::bruce_banner().back_face.expect("the Hulk face");
        let hulk = g.add_card_to_battlefield(1, hulk_def);
        g.players[0].wants_ui = true;
        let growth = g.add_card_to_hand(0, crate::catalog::battlegrowth());
        g.players[0].mana_pool.add(crate::mana::Color::Green, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: growth,
            target: Some(Target::Permanent(bears)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Battlegrowth");
        for _ in 0..6 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("All Will Be One asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(legal.contains(&Target::Permanent(hulk)) && legal.contains(&Target::Player(1)), "{legal:?}");
        assert_eq!(super::trim_unhurt(&g, 0, legal), Some(vec![Target::Player(1)]));
        let w = crate::server::bot::EvalWeights::default();
        let answer = crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, false);
        assert_eq!(answer, DecisionAnswer::Target(Target::Player(1)), "the face, not the Hulk");
        // Eight marked: the next 1 is lethal, so the Hulk is fair game again.
        g.battlefield_find_mut(hulk).expect("the Hulk").damage = 7;
        assert_eq!(super::trim_unhurt(&g, 0, legal), None);
    }

    /// Damage to Sekki, Seasons' Guide is prevented and becomes Spirits for
    /// its controller: Toralf's tripled excess aimed there made 792 of them
    /// (7 seats 32104 game 2811). A hostile ping takes the face instead.
    #[test]
    fn a_ping_skips_a_creature_that_turns_damage_into_tokens() {
        let mut g = crate::game::multi_player_game(2);
        g.step = TurnStep::PreCombatMain;
        g.add_card_to_battlefield(0, crate::catalog::all_will_be_one());
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let sekki = g.add_card_to_battlefield(1, crate::catalog::sekki_seasons_guide());
        g.battlefield_find_mut(sekki).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 8);
        g.players[0].wants_ui = true;
        let growth = g.add_card_to_hand(0, crate::catalog::battlegrowth());
        g.players[0].mana_pool.add(crate::mana::Color::Green, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: growth,
            target: Some(Target::Permanent(bears)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Battlegrowth");
        for _ in 0..6 {
            if g.pending_decision.is_some() {
                break;
            }
            let _ = g.perform_action(GameAction::PassPriority);
        }
        let pd = g.pending_decision.clone().expect("All Will Be One asks for a target");
        let crate::decision::Decision::ChooseTarget { legal, .. } = &pd.decision else { panic!("{:?}", pd.decision) };
        assert!(legal.contains(&Target::Permanent(sekki)), "{legal:?}");
        assert_eq!(super::trim_unhurt(&g, 0, legal), Some(vec![Target::Player(1)]));
    }

    /// Bug fix (31961 6 seats game 88): Jeska, Thrice Reborn's −X ("each of
    /// up to three targets") at the last opponent filled its optional slots
    /// with its own partner commander and its controller's face — 8 damage
    /// at 3 life, a draw for a won game. A hostile "up to" fill stops at the
    /// opposing side.
    #[test]
    fn an_up_to_n_damage_fan_out_never_names_its_own_side() {
        use crate::server::bot::{Bot, HeuristicBot};
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.players[0].life = 3;
        g.players[1].life = 5;
        g.players[0].wants_ui = true;
        let jeska = g.add_card_to_battlefield(0, crate::catalog::jeska_thrice_reborn());
        g.battlefield_find_mut(jeska).unwrap().add_counters(crate::card::CounterType::Loyalty, 8);
        let bears = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.perform_action(GameAction::ActivateLoyaltyAbility {
            card_id: jeska,
            ability_index: 1,
            target: Some(Target::Player(1)),
            x_value: Some(8),
        })
        .expect("Jeska's -X");
        for _ in 0..12 {
            if g.is_game_over() || g.stack.is_empty() && g.pending_decision.is_none() {
                break;
            }
            let seat = g.pending_decision.as_ref().map_or(g.priority.player_with_priority, |pd| pd.acting_player());
            let a = HeuristicBot::new().next_action(&g, seat).expect("an answer");
            g.perform_action(a).expect("legal");
        }
        assert_eq!(g.players[0].life, 3, "never its own face");
        assert!(g.battlefield_find(bears).is_some(), "never its own creature");
        assert!(g.players[1].life <= 0 && g.players[2].life < 40, "both opponents are hit");
    }

    /// The same trim on a spell's cast-time "up to N" slots: Jaya's
    /// Immolating Inferno at the last opponent leaves its own side alone.
    #[test]
    fn an_up_to_n_damage_spell_never_names_its_own_side() {
        use crate::server::bot::{Bot, HeuristicBot};
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.players[0].life = 3;
        g.players[1].life = 5;
        g.players[2].life = 0;
        g.players[0].wants_ui = true;
        let legend = g.add_card_to_battlefield(0, crate::catalog::kamahl_heart_of_krosa());
        let jaya = g.add_card_to_hand(0, crate::catalog::jayas_immolating_inferno());
        g.players[0].mana_pool.add(crate::mana::Color::Red, 10);
        g.perform_action(GameAction::CastSpell {
            card_id: jaya,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: Some(5),
        })
        .expect("Jaya's Immolating Inferno");
        for _ in 0..12 {
            if g.is_game_over() || g.stack.is_empty() && g.pending_decision.is_none() {
                break;
            }
            let seat = g.pending_decision.as_ref().map_or(g.priority.player_with_priority, |pd| pd.acting_player());
            let a = HeuristicBot::new().next_action(&g, seat).expect("an answer");
            g.perform_action(a).expect("legal");
        }
        assert_eq!(g.players[0].life, 3, "never its own face");
        assert!(g.battlefield_find(legend).is_some(), "never its own legend");
    }

    /// CR 104.4b — All Will Be One's damage inside a runaway chain goes at the
    /// lowest-life opponent's face, not a creature (8 seats 32753 game 1293);
    /// outside one the ordinary pick stands.
    #[test]
    fn a_runaway_chain_damage_trigger_goes_face() {
        let pick = |chain: u32| {
            let mut g = crate::game::multi_player_game(3);
            g.active_player_idx = 0;
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
            g.players[0].commanders.push(cmdr);
            g.add_card_to_battlefield(0, crate::catalog::all_will_be_one());
            g.add_card_to_battlefield(1, crate::catalog::grizzly_bears());
            g.add_card_to_battlefield(2, crate::catalog::grizzly_bears());
            g.players[2].life = 12;
            g.players[0].wants_ui = true;
            let ctx = crate::game::effects::EffectContext::for_spell(0, None, 0, 0);
            let add = crate::effect::Effect::AddCounter {
                what: crate::effect::Selector::Target(0),
                kind: crate::card::CounterType::PlusOnePlusOne,
                amount: crate::card::Value::ONE,
            };
            let ctx = crate::game::effects::EffectContext { targets: vec![Target::Permanent(cmdr)], ..ctx };
            let ev = g.resolve_effect(&add, &ctx).expect("counter");
            g.dispatch_triggers_for_events(&ev);
            let tag = (g.turn_number * 16 + g.step as u32) & 0x3F;
            g.mandatory_loop_watch.1 = (chain << 6 | tag) << 16;
            let pd = g.pending_decision.clone().expect("All Will Be One asks for a target");
            let w = crate::server::bot::EvalWeights::default();
            crate::server::bot::decide_pending_policy(&g, 0, &w, &pd.decision, false)
        };
        assert_eq!(pick(64), DecisionAnswer::Target(Target::Player(2)));
        assert!(matches!(pick(0), DecisionAnswer::Target(Target::Permanent(_))), "{:?}", pick(0));
    }
}
