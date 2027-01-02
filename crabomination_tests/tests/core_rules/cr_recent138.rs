//! The eighty-eighth and eighty-ninth Commander runs: pod-sweep finds.

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// CR 704.3 / 704.5d / 704.5f — the check repeats after a pass whose only
/// action was silent: the Treasure sacrificed to pay the escape sits in the
/// graveyard for the first pass (the Aberration is 1/1), 704.5d removes it,
/// and the repeat must find the 0/0. Bug fix (pod seed 3137768): the repeat
/// keyed on events, token removal emits none, and the Aberration lived.
#[test]
fn cr_704_3_a_silent_token_removal_repeats_the_check() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let aberration = g.add_card_to_battlefield(1, catalog::consuming_aberration());
    let cunning = g.add_card_to_graveyard(0, catalog::satyrs_cunning());
    let gy: Vec<CardId> = (0..2).map(|_| g.add_card_to_graveyard(0, catalog::island())).collect();
    let treasure = g.add_token_to_battlefield(0, &crabomination::game::effects::treasure_token());
    g.clear_sickness(treasure);
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastEscape {
        card_id: cunning,
        exile_cards: gy,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("escape");
    assert!(g.battlefield_find(treasure).is_none(), "the Treasure paid");
    assert!(g.players[0].graveyard.is_empty());
    assert!(g.battlefield_find(aberration).is_none(), "a 0/0 Aberration dies before p0 acts again");
}

/// CR 704.3 / 702.95e — a soulbond pair broken by a control change takes its
/// bonus with it, and the repeat kills the damaged creature it was holding
/// up. Bug fix: the break emits no event and ended the check.
#[test]
fn cr_704_3_a_broken_soulbond_pair_repeats_the_check() {
    let mut g = two_player_game();
    let wolfir = g.add_card_to_battlefield(0, catalog::wolfir_silverheart());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(wolfir).unwrap().soulbond_partner = Some(bear);
    g.battlefield_find_mut(bear).unwrap().soulbond_partner = Some(wolfir);
    assert_eq!(g.computed_permanent(wolfir).unwrap().toughness, 8, "paired: +4/+4");
    g.battlefield_find_mut(wolfir).unwrap().damage = 6;
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    g.check_state_based_actions();
    assert!(g.battlefield_find(wolfir).is_none(), "a 4/4 with 6 damage dies once unpaired");
}

/// CR 702.163a / 704.5n — a Living metal Vehicle is a creature only during
/// its controller's turn, so Equipment on it becomes unattached as the next
/// turn begins, before anyone gets priority. Bug fix (six-seat audit pod, seed
/// 3136558): the type flip emits nothing, the step sweep's gate skipped it,
/// and Swiftfoot Boots stayed on a noncreature Megatron.
#[test]
fn cr_704_5n_equipment_falls_off_living_metal_as_the_turn_passes() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::End;
    g.priority.player_with_priority = 0;
    let megatron = g.add_card_to_battlefield(0, catalog::megatron_destructive_force());
    let boots = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.battlefield_find_mut(boots).unwrap().attached_to = Some(megatron);
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(boots).unwrap().attached_to, Some(megatron), "a creature on its controller's turn");
    for _ in 0..8 {
        if g.active_player_idx == 1 && g.step == TurnStep::Upkeep {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!((g.active_player_idx, g.step), (1, TurnStep::Upkeep));
    assert_eq!(g.battlefield_find(boots).unwrap().attached_to, None, "unattached once it isn't a creature");
}

/// CR 704.3 / 704.5g — Ozai, the Phoenix King is indestructible while its
/// controller has six or more unspent mana; spending the mana on a spell ends
/// that silently, and the lethal damage it carries must kill it before its
/// controller acts again (deathtouch's counts only until the next check, 704.5h). Bug fix (audit pod seed 3140754): the cast's events
/// are all inert, so the post-action sweep was skipped and Ozai lived.
#[test]
fn cr_704_5g_a_lapsed_indestructible_grant_is_swept_after_a_cast() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let ozai = g.add_card_to_battlefield(0, catalog::ozai_the_phoenix_king());
    g.players[0].mana_pool.add(Color::Red, 6);
    {
        let c = g.battlefield_find_mut(ozai).unwrap();
        c.damage = c.toughness() as u32;
    }
    g.check_state_based_actions();
    assert!(g.battlefield_find(ozai).is_some(), "indestructible at six unspent mana");
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt");
    assert!(g.battlefield_find(ozai).is_none(), "five unspent mana: the damage destroys it");
}

/// CR 400.7 / 603.7 — "exile it at the beginning of the next end step" names
/// the permanent: if it died first, the card in the graveyard is a new object
/// and stays there.
#[test]
fn cr_400_7_a_delayed_exile_leaves_a_dead_creature_in_the_graveyard() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::ExileAtNextEndStep { what: Selector::ExactObjects(vec![bear]) }, &ctx).expect("delay");
    g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![bear]) }, &ctx).expect("destroy");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "died");
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "still in the graveyard");
}

/// CR 400.7 — Sneak Attack's "sacrifice the creature at the beginning of the
/// next end step" names the object it put onto the battlefield: blinked by
/// Cloudshift, the returned creature is a new object and stays. Unblinked, the
/// sacrifice still fires (the stamp drawn at its push carries to the dispatch's).
#[test]
fn cr_400_7_a_blinked_sneak_attack_creature_is_not_sacrificed() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::Target;
    for blink in [false, true] {
        let mut g = two_player_game();
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let sneak = g.add_card_to_battlefield(0, catalog::sneak_attack());
        let dragon = g.add_card_to_hand(0, catalog::shivan_dragon());
        g.players[0].mana_pool.add(Color::Red, 1);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![dragon])]));
        g.perform_action(GameAction::ActivateAbility {
            card_id: sneak, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
        })
        .expect("Sneak Attack");
        drain_stack(&mut g);
        assert!(g.battlefield_find(dragon).is_some());
        if blink {
            let shift = g.add_card_to_hand(0, catalog::cloudshift());
            g.players[0].mana_pool.add(Color::White, 1);
            g.perform_action(GameAction::CastSpell {
                card_id: shift,
                target: Some(Target::Permanent(dragon)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Cloudshift");
            drain_stack(&mut g);
            assert!(g.battlefield_find(dragon).is_some(), "blinked back");
        }
        g.step = TurnStep::End;
        g.fire_step_triggers(TurnStep::End);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(dragon).is_some(), blink, "blink={blink}");
    }
}

/// CR 400.7 — a delayed "exile it at the next end step" doesn't follow the
/// card back onto the battlefield after a blink.
#[test]
fn cr_400_7_a_delayed_exile_skips_a_blinked_creature() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::ExileAtNextEndStep { what: Selector::ExactObjects(vec![bear]) }, &ctx).expect("delay");
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "a new object: not exiled");
}

/// CR 400.7 — a delayed body bound to a captured permanent ("destroy that
/// creature at the beginning of the next end step") follows the object, not
/// the card: a blinked creature is a new object and survives; one left alone
/// is destroyed. Bug fix (ninety-second run): a battlefield capture was
/// unstamped, so the body found the blinked card by id.
#[test]
fn cr_400_7_a_captured_permanent_that_blinked_is_a_new_object() {
    use crabomination::effect::{DelayedTriggerKind, Effect, Selector};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let blinked = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let stays = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    for id in [blinked, stays] {
        let delay = Effect::DelayUntilWithCapture {
            kind: DelayedTriggerKind::NextEndStep,
            capture: Selector::ExactObjects(vec![id]),
            body: Box::new(Effect::Destroy { what: Selector::Target(0) }),
        };
        g.resolve_effect(&delay, &ctx).expect("delay");
    }
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    // Cloudshift says "you control": hand the bear over first.
    g.battlefield_find_mut(blinked).expect("bear").controller = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(blinked)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(blinked).is_some(), "a new object: not destroyed");
    assert!(g.battlefield_find(stays).is_none(), "the same object: destroyed");
}

/// CR 400.7 — a plain delayed "exile it if it's still on the battlefield"
/// (Postmortem Lunge, Moira and Teshar, Coalstoke Gearhulk) skips a blinked
/// creature; and a binding made before a creature died doesn't follow it back
/// when it's reanimated. Bug fix (ninety-second run).
#[test]
fn cr_400_7_an_on_battlefield_delayed_exile_binds_the_object() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{DelayedTriggerKind, Effect, Selector, ZoneDest, PlayerRef};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let blinked = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let reanimated = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [blinked, reanimated] {
        let ctx = EffectContext::for_spell(0, Some(Target::Permanent(id)), 0, 0);
        let delay = Effect::DelayUntil {
            kind: DelayedTriggerKind::NextEndStep,
            body: Box::new(Effect::Exile {
                what: Selector::MatchingAmong { inner: std::sync::Arc::new(Selector::Target(0)), filter: R::OnBattlefield },
            }),
        };
        g.resolve_effect(&delay, &ctx).expect("delay");
    }
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![reanimated]) }, &ctx).expect("destroy");
    g.resolve_effect(
        &Effect::Move {
            what: Selector::ExactObjects(vec![reanimated]),
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        },
        &ctx,
    )
    .expect("reanimate");
    assert!(g.battlefield_find(reanimated).is_some());
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(blinked)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(blinked).is_some(), "blinked: a new object");
    assert!(g.battlefield_find(reanimated).is_some(), "reanimated: a new object");
}

/// Eureka — "Starting with you, each player MAY put a permanent card … Repeat
/// this process until no one puts a card onto the battlefield." Each seat is
/// asked once per pass (a UI seat suspends and the pass resumes at its own
/// seat, putting nothing twice); a pass where nobody puts ends it. Bug fix
/// (ninety-second run): every seat auto-put its priciest card, unasked.
#[test]
fn eureka_asks_each_seat_and_repeats_while_anyone_puts() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    let eureka = g.add_card_to_hand(0, catalog::eureka());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    let island = g.add_card_to_hand(0, catalog::island());
    let forest = g.add_card_to_hand(1, catalog::forest());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: eureka, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Eureka");
    drain_stack(&mut g);
    // Seat 0 puts the bear; seat 1 declines; the second pass: seat 0 declines
    // (seat 1 is asked again and declines) — nobody put, so it ends.
    let mut answers = vec![vec![bear], vec![], vec![], vec![]].into_iter();
    let mut asks = 0;
    while let Some(pd) = g.pending_decision.clone() {
        let Decision::ChooseCards { min, max, .. } = pd.decision else { panic!("unexpected ask: {:?}", pd.decision) };
        assert_eq!((min, max), (0, 1), "a may, one card");
        asks += 1;
        let a = answers.next().expect("at most four asks");
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(a))).expect("answer");
        drain_stack(&mut g);
    }
    assert_eq!(asks, 4, "two passes of two seats");
    assert!(g.battlefield_find(bear).is_some(), "seat 0 put the bear");
    assert!(g.players[0].hand.iter().any(|c| c.id == island), "seat 0 kept the Island");
    assert!(g.players[1].hand.iter().any(|c| c.id == forest), "seat 1 declined");
}

/// CR 400.7 — "when that creature dies this turn" (Searing Blood) watches the
/// object: blinked, it's a new object whose later death triggers nothing; the
/// one left alone still triggers. Bug fix (ninety-second run): the watch was
/// keyed on the card id.
#[test]
fn cr_400_7_a_dies_this_turn_watch_does_not_follow_a_blink() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let blinked = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let stays = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [blinked, stays] {
        let ctx = EffectContext::for_spell(1, Some(Target::Permanent(id)), 0, 0);
        let watch = Effect::WhenTargetDiesThisTurn {
            body: Box::new(Effect::GainLife { who: Selector::Player(PlayerRef::Seat(1)), amount: Value::Const(5) }),
            slot: 0,
            filter: None,
        };
        g.resolve_effect(&watch, &ctx).expect("watch");
    }
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(blinked)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    let life = g.players[1].life;
    let ctx = EffectContext::for_spell(1, None, 0, 0);
    let events = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![blinked]) }, &ctx).expect("destroy");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life, "the blinked bear is a new object: no trigger");
    let events = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![stays]) }, &ctx).expect("destroy");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life + 5, "the watched object died");
}

/// CR 400.7 — "whenever that creature deals damage this turn" (Paladin of
/// Prahv's Forecast; Tamiyo, Field Researcher's watch is the same shape) watches
/// the object: blinked, the new object's damage gains nothing. Bug fix
/// (ninety-second run): the watch was keyed on the card id.
#[test]
fn cr_400_7_a_damage_watch_ends_when_its_creature_leaves() {
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let blinked = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let stays = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [blinked, stays] {
        let ctx = EffectContext::for_spell(0, Some(Target::Permanent(id)), 0, 0);
        g.resolve_effect(&Effect::GainLifeWhenTargetDealsDamageThisTurn { slot: 0 }, &ctx).expect("watch");
    }
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(blinked)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    let ping = Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(2) };
    let life = g.players[0].life;
    g.resolve_effect(&ping, &EffectContext::for_ability(blinked, 0, Some(Target::Player(1)))).expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "the blinked bear is a new object: no life");
    g.resolve_effect(&ping, &EffectContext::for_ability(stays, 0, Some(Target::Player(1)))).expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 2, "the watched object dealt 2");
}

/// CR 400.7 — a this-turn registry on a permanent (Vines of Vastwood's "can't
/// be the target of spells or abilities your opponents control this turn")
/// belongs to the object: blinked, the new creature is targetable again; the
/// one left alone stays shielded. Bug fix (ninety-second run): the registries
/// were keyed on the card id until cleanup.
#[test]
fn cr_400_7_a_vines_shield_does_not_follow_a_blink() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let blinked = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let stays = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [blinked, stays] {
        let ctx = EffectContext::for_spell(0, Some(Target::Permanent(id)), 0, 0);
        g.resolve_effect(&Effect::UntargetableByYourOpponentsThisTurn { what: Selector::Target(0) }, &ctx)
            .expect("shield");
    }
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(blinked)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    g.priority.player_with_priority = 1;
    let bolt_at = |g: &mut GameState, id: CardId| {
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(id)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
    };
    assert!(bolt_at(&mut g, stays).is_err(), "the shielded object can't be targeted");
    assert!(bolt_at(&mut g, blinked).is_ok(), "the blinked bear is a new object");
}

/// CR 400.7 — Gideon's Sacrifice sends a player's damage to "the chosen
/// permanent": blinked, the new object is not it, and the damage reaches the
/// player again. Bug fix (ninety-second run): the redirect named the card id.
#[test]
fn cr_400_7_a_damage_redirect_does_not_follow_a_blinked_permanent() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(
        &Effect::RedirectYourDamageToChosen { what: Selector::ExactObjects(vec![bear]), creatures_only: false },
        &ctx,
    )
    .expect("redirect");
    let ping = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(0)), amount: Value::Const(1) };
    let life = g.players[0].life;
    g.resolve_effect(&ping, &EffectContext::for_spell(1, None, 0, 0)).expect("ping");
    assert_eq!(g.players[0].life, life, "redirected onto the bear");
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    g.resolve_effect(&ping, &EffectContext::for_spell(1, None, 0, 0)).expect("ping");
    assert_eq!(g.players[0].life, life - 1, "the blinked bear is a new object: the player is hit");
}

/// CR 400.7 / 615.7 — "prevent the next 3 damage that would be dealt to target
/// creature this turn" shields that object: blinked, the new creature takes the
/// damage. Bug fix (ninety-second run): the shield named the card id.
#[test]
fn cr_400_7_a_prevention_shield_does_not_follow_a_blink() {
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::PreventNextDamage { target: Selector::ExactObjects(vec![bear]), amount: Value::Const(3) }, &ctx)
        .expect("shield");
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    let bolt = Effect::DealDamage { to: Selector::ExactObjects(vec![bear]), amount: Value::Const(2) };
    let events = g.resolve_effect(&bolt, &EffectContext::for_spell(1, None, 0, 0)).expect("damage");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the new object wasn't shielded");
}

/// CR 400.7 — Wilt in the Heat's "if that creature would die this turn, exile
/// it instead" is about that object: blinked, the new creature dies normally.
/// Bug fix (ninety-second run): the mark named the card until cleanup.
#[test]
fn cr_400_7_an_exile_instead_of_dying_mark_does_not_follow_a_blink() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(1, Some(Target::Permanent(bear)), 0, 0);
    g.resolve_effect(&Effect::ExileIfWouldDieThisTurn { what: Selector::Target(0) }, &ctx).expect("mark");
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    let events = g
        .resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![bear]) }, &EffectContext::for_spell(1, None, 0, 0))
        .expect("destroy");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "the new object dies to the graveyard");
}
