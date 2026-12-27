//! CR conformance for this run's engine work:
//! - CR 113.3 — any-player activated abilities (Damping Engine).
//! - CR 120.4a — excess damage redirected before the damage event.
//! - CR 208.3a — a P/T-modifying effect on a noncreature permanent is created
//!   anyway and applies once that permanent becomes a creature.
//! - CR 611.2c — "for as long as this remains tapped" continuous effects.

use crabomination::card::{CardType, CounterType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Duration, Effect, Selector, Value};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target};
use crabomination::game::*;
use crabomination::TurnStep;

fn activate(g: &mut GameState, id: CardId, idx: usize) {
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: idx,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    drain_stack(g);
}

// ── CR 113.3 — abilities ────────────────────────────────────────────────────

/// CR 113.3 — an ability flagged "any player may activate this" is usable by a
/// player who doesn't control the source; ordinary abilities are not.
#[test]
fn cr_113_3_any_player_may_activate_a_flagged_ability() {
    let mut g = two_player_game();
    let engine = g.add_card_to_battlefield(0, catalog::damping_engine());
    let jar = g.add_card_to_battlefield(0, catalog::memory_jar());
    // Damping Engine's option is the permanent leader's alone.
    for _ in 0..3 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    g.priority.player_with_priority = 1;
    assert!(
        g.perform_action(GameAction::ActivateAbility {
            card_id: jar,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err(),
        "an ordinary ability stays with its controller"
    );
    activate(&mut g, engine, 0);
    assert!(g.players[1].statics_ignored_this_turn.contains(&engine));
}

// ── CR 120.4a — excess damage ───────────────────────────────────────────────

/// CR 120.4a — the redirect happens before the damage is dealt, so the creature
/// is marked for exactly lethal and only the rest lands on its controller.
#[test]
fn cr_120_4a_excess_is_split_off_before_the_damage_event() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[1].life;
    let ctx = crabomination::game::effects::EffectContext::for_spell(
        0,
        Some(Target::Permanent(bear)),
        0,
        0,
    );
    g.resolve_effect(
        &Effect::DealDamageExcessToController {
            to: Selector::Target(0),
            amount: Value::Const(6),
        },
        &ctx,
    )
    .expect("resolve");
    assert_eq!(g.players[1].life, life - 4, "6 minus the lethal 2 spilled over");
    assert!(g.battlefield_find(bear).is_none());
}

/// CR 120.4a — a deathtouch source makes everything past 1 damage excess.
#[test]
fn cr_120_4a_deathtouch_makes_one_damage_lethal() {
    let mut g = two_player_game();
    let rats = g.add_card_to_battlefield(0, catalog::typhoid_rats());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[1].life;
    let ctx = crabomination::game::effects::EffectContext::for_ability(
        rats,
        0,
        Some(Target::Permanent(bear)),
    );
    g.resolve_effect(
        &Effect::DealDamageExcessToController {
            to: Selector::Target(0),
            amount: Value::Const(6),
        },
        &ctx,
    )
    .expect("resolve");
    assert_eq!(g.players[1].life, life - 5, "only 1 was needed on the body");
}

// ── CR 208.3a — P/T effects on noncreature permanents ───────────────────────

/// CR 208.3a — a +N/+N effect created against a noncreature permanent exists
/// and starts applying the moment that permanent becomes a creature.
#[test]
fn cr_208_3a_pump_on_a_noncreature_applies_once_it_animates() {
    let mut g = two_player_game();
    let jar = g.add_card_to_battlefield(0, catalog::memory_jar());
    let ctx = crabomination::game::effects::EffectContext::for_spell(
        0,
        Some(Target::Permanent(jar)),
        0,
        0,
    );
    g.resolve_effect(
        &Effect::PumpPT {
            what: Selector::Target(0),
            power: Value::Const(1),
            toughness: Value::Const(1),
            duration: Duration::EndOfTurn,
        },
        &ctx,
    )
    .expect("pump");
    assert!(!g.computed_permanent(jar).unwrap().card_types().contains(&CardType::Creature));
    g.resolve_effect(
        &Effect::BecomeCreature {
            what: Selector::Target(0),
            power: Value::Const(3),
            toughness: Value::Const(3),
            creature_types: vec![],
            keywords: vec![],
            duration: Duration::EndOfTurn,
        },
        &ctx,
    )
    .expect("animate");
    let cp = g.computed_permanent(jar).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4), "the banked pump is live now");
}

// ── CR 611.2c — "for as long as" durations ──────────────────────────────────

/// CR 611.2c — the affected set is locked in when the effect starts, and the
/// effect ends when its stated condition (the source staying tapped) fails.
#[test]
fn cr_611_2c_while_source_tapped_locks_its_set_and_expires_on_untap() {
    let mut g = two_player_game();
    let weaponry = g.add_card_to_battlefield(0, catalog::thran_weaponry());
    let early = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(2);
    activate(&mut g, weaponry, 0);
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(g.computed_permanent(early).unwrap().power, 4);
    assert_eq!(g.computed_permanent(late).unwrap().power, 2, "joined after the lock-in");
    g.battlefield_find_mut(weaponry).unwrap().tapped = false;
    g.check_state_based_actions();
    assert_eq!(g.computed_permanent(early).unwrap().power, 2);
}

// ── CR 209 / 210 — loyalty and defense ──────────────────────────────────────

/// CR 209.1 / 306.5b — a planeswalker enters with loyalty counters equal to its
/// printed loyalty, and that number is its loyalty off the battlefield too.
#[test]
fn cr_209_1_planeswalker_enters_with_its_printed_loyalty() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let def = catalog::saheeli_sublime_artificer();
    let printed = def.base_loyalty;
    assert!(printed > 0, "the printed loyalty is the off-battlefield value");
    let pw = g.add_card_to_battlefield(0, def);
    assert_eq!(g.battlefield_find(pw).unwrap().counter_count(CounterType::Loyalty), printed);
}

/// CR 210.1 / 310.4b — a battle enters with defense counters equal to its
/// printed defense.
#[test]
fn cr_210_1_battle_enters_with_its_printed_defense() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let def = catalog::invasion_of_zendikar();
    let printed = def.defense;
    assert!(printed > 0);
    let battle = g.add_card_to_battlefield(0, def);
    assert_eq!(g.battlefield_find(battle).unwrap().counter_count(CounterType::Defense), printed);
}

// ── CR 308 — Kindred ────────────────────────────────────────────────────────

/// CR 308.1/308.2 — a kindred card has another card type and carries creature
/// types, so a type lord's anthem sees it as a Goblin without it being a
/// creature.
#[test]
fn cr_308_2_kindred_permanents_carry_creature_types_without_being_creatures() {
    use crabomination::card::{CardType, CreatureType};
    let mut g = two_player_game();
    let altar = g.add_card_to_battlefield(0, catalog::altar_of_the_goyf());
    let cp = g.computed_permanent(altar).unwrap();
    assert!(cp.card_types().contains(&CardType::Artifact));
    assert!(!cp.card_types().contains(&CardType::Creature), "a kindred artifact isn't a creature");
    assert!(cp.subtypes().creature_types.contains(&CreatureType::Lhurgoyf), "but it has the type");
}

// ── CR 603.2c / 603.3d / 603.4 / 603.6 — the graveyard walk ──────────────────
// `dispatch_triggers_for_events` walks graveyards for `FromYourGraveyard`
// triggers under the battlefield walk's rules: fan-out by kind, "once each
// turn" capping a batch at one fire and spending its slot only when the
// intervening if holds, "one or more" capping a batch without a turn cap.

/// CR 603.6 — a graveyard-resident "whenever an opponent gains life" fires
/// once per life-gain event in a batch, as it would from the battlefield.
#[test]
fn cr_603_6_a_graveyard_trigger_fans_out_per_matching_event() {
    let mut g = two_player_game();
    g.add_card_to_graveyard(0, catalog::punishing_fire());
    g.dispatch_triggers_for_events(&[
        GameEvent::LifeGained { player: 1, amount: 2 },
        GameEvent::LifeGained { player: 1, amount: 3 },
    ]);
    assert_eq!(g.stack.len(), 2, "one Punishing Fire trigger per life gain");
}

/// A graveyard-resident "once each turn" draw trigger behind an intervening
/// if — Sneaky Snacker's shape before it was re-keyed off the third draw
/// itself (`NthCardDrawnThisTurn`); these tests pin the engine machinery.
fn graveyard_once_per_turn_drawer() -> crabomination::card::CardDefinition {
    use crabomination::card::{EventKind, EventScope, EventSpec, Predicate};
    use crabomination::effect::PlayerRef;
    let mut def = catalog::sneaky_snacker();
    def.triggered_abilities[0].event = EventSpec::new(EventKind::CardDrawn, EventScope::FromYourGraveyard)
        .with_filter(Predicate::PlayerDrewAtLeastThisTurn { who: PlayerRef::You, n: 3 })
        .once_per_turn();
    def
}

/// CR 603.3d — a graveyard-resident "once each turn" trigger fires once for a
/// batch of three draws and not again that turn.
#[test]
fn cr_603_3d_a_graveyard_once_per_turn_trigger_fires_once_a_batch_and_once_a_turn() {
    let mut g = two_player_game();
    g.add_card_to_graveyard(0, graveyard_once_per_turn_drawer());
    let c = g.add_card_to_library(0, catalog::forest());
    g.players[0].cards_drawn_this_turn = 3;
    let draw = GameEvent::CardDrawn { player: 0, card_id: c };
    g.dispatch_triggers_for_events(&[draw.clone(), draw.clone(), draw.clone()]);
    assert_eq!(g.stack.len(), 1, "a draw-three batch mints one trigger");
    g.dispatch_triggers_for_events(&[draw]);
    assert_eq!(g.stack.len(), 1, "the slot is spent for the turn");
}

/// CR 603.4 — a failed intervening if does not spend the once-per-turn slot:
/// the second draw fails the "drew three" condition, the third fires.
#[test]
fn cr_603_4_a_failed_intervening_if_keeps_the_graveyard_once_per_turn_slot() {
    let mut g = two_player_game();
    g.add_card_to_graveyard(0, graveyard_once_per_turn_drawer());
    let c = g.add_card_to_library(0, catalog::forest());
    let draw = GameEvent::CardDrawn { player: 0, card_id: c };
    g.players[0].cards_drawn_this_turn = 2;
    g.dispatch_triggers_for_events(std::slice::from_ref(&draw));
    assert!(g.stack.is_empty(), "the second draw is not the third");
    g.players[0].cards_drawn_this_turn = 3;
    g.dispatch_triggers_for_events(&[draw]);
    assert_eq!(g.stack.len(), 1, "the third draw fires");
}

/// CR 603.2c — "whenever one or more cards leave your graveyard" fires once
/// for a batch of two and again for the next batch (no per-turn cap).
#[test]
fn cr_603_2c_once_per_batch_fires_once_a_batch_and_again_next_batch() {
    let mut g = two_player_game();
    let hunter = g.add_card_to_battlefield(0, catalog::attuned_hunter());
    let c = g.add_card_to_library(0, catalog::forest());
    let left = GameEvent::CardLeftGraveyard { player: 0, card_id: c };
    g.dispatch_triggers_for_events(&[left.clone(), left.clone()]);
    assert_eq!(g.stack.len(), 1, "two cards leaving at once mint one trigger");
    drain_stack(&mut g);
    g.dispatch_triggers_for_events(&[left]);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(hunter).unwrap().counter_count(CounterType::PlusOnePlusOne),
        2,
        "a later batch fires again"
    );
}

/// CR 603.2c on the **defender's** side: "whenever an opponent attacks you
/// and/or one or more planeswalkers you control" is one trigger a
/// declaration, not one an attacker.
///
/// ⚠ The `ControllerAttackedByOpponent` listener walk in `combat.rs` runs
/// once per attacker and pushed with **no once-key at all**, so
/// `once_per_batch` was silently ignored on every card with that scope —
/// Cunning Rhetoric exiled a card for each attacking creature. The key is
/// carried through the listener list now, and the batch set is declared
/// outside the per-attacker loop because the batch is the whole declaration.
#[test]
fn cr_603_2c_a_defender_side_attack_trigger_fires_once_a_declaration() {
    let mut g = two_player_game();
    let _rhetoric = g.add_card_to_battlefield(0, catalog::cunning_rhetoric());
    let attackers: Vec<_> =
        (0..3).map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears())).collect();
    for &a in &attackers {
        g.clear_sickness(a);
    }
    for _ in 0..6 {
        g.add_card_to_library(1, catalog::forest());
    }
    let before = g.players[1].library.len();
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(
        attackers.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(0) }).collect(),
    ))
    .expect("three attackers");
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.len(), before - 1,
        "three attackers, one trigger");
}

/// CR 603.2c — "whenever one or more creatures you control with flying deal
/// combat damage to a player" (Mu Yanling, Wind Rider) fires once for two
/// flyers connecting in one damage batch, not once per dealer.
#[test]
fn cr_603_2c_one_or_more_combat_damage_fires_once_a_damage_batch() {
    let mut g = two_player_game();
    let mu = g.add_card_to_battlefield(0, catalog::mu_yanling_wind_rider());
    g.battlefield_find_mut(mu).unwrap().counters.insert(CounterType::Loyalty, 5);
    let a = g.add_card_to_battlefield(0, catalog::suntail_hawk());
    let b = g.add_card_to_battlefield(0, catalog::storm_crow());
    g.clear_sickness(a);
    g.clear_sickness(b);
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::forest());
    }
    let hand = g.players[0].hand.len();
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no block");
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18, "both flyers connected");
    assert_eq!(g.players[0].hand.len(), hand + 1, "one draw for the batch");
}

/// CR 603.2c — "whenever one or more other creatures you control die"
/// (Vengeful Townsfolk) fires once for a batch of two deaths and again for a
/// later death in the same turn: a batch cap, not a turn cap.
#[test]
fn cr_603_2c_one_or_more_deaths_fires_once_a_batch_and_again_later_in_the_turn() {
    let mut g = two_player_game();
    let vt = g.add_card_to_battlefield(0, catalog::vengeful_townsfolk());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[
        GameEvent::CreatureDied { card_id: a },
        GameEvent::CreatureDied { card_id: b },
    ]);
    assert_eq!(g.stack.len(), 1, "two deaths at once mint one trigger");
    drain_stack(&mut g);
    g.dispatch_triggers_for_events(&[GameEvent::CreatureDied { card_id: a }]);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(vt).unwrap().counter_count(CounterType::PlusOnePlusOne),
        2,
        "a later death fires again"
    );
}

// ── CR 605.3a / 118.3 — paying a "you may pay" mid-resolution ─────────────

/// CR 605.3a — a "you may pay {R}" trigger resolving with an empty pool taps
/// the controller's Mountain for it (the echo path), instead of silently
/// failing the payment: Punishing Fire comes back to hand.
#[test]
fn cr_605_3a_a_you_may_pay_trigger_taps_a_land_when_the_pool_is_empty() {
    let mut g = two_player_game();
    let fire = g.add_card_to_graveyard(0, catalog::punishing_fire());
    let mountain = g.add_card_to_battlefield(0, catalog::mountain());
    assert_eq!(g.players[0].mana_pool.total(), 0);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 1, amount: 2 }]);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == fire), "Punishing Fire returned");
    assert!(g.battlefield_find(mountain).unwrap().tapped, "the Mountain paid for it");
}

/// CR 605.3a — with no source to tap the payment fails and the body is
/// skipped, as before.
#[test]
fn cr_605_3a_an_unfundable_you_may_pay_runs_nothing() {
    let mut g = two_player_game();
    let fire = g.add_card_to_graveyard(0, catalog::punishing_fire());
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 1, amount: 2 }]);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == fire), "stays in the graveyard");
}

// ── CR 603.6 — `EntersBattlefield` fans out over a simultaneous batch ────────
// A `CreateToken { count: 3 }` pushes three `PermanentEntered` events into one
// batch, and until `EventKind::EntersBattlefield` joined `event_kind_fans_out`
// a `YourControl`/`AnyPlayer` watcher fired ONCE for all of them: Soul Warden
// gained 1 life off Spectral Procession's three tokens. 332 catalog factories
// carry such a trigger and the whole suite passed either way, so these three
// are the gate.

/// CR 603.6 — the singular printed wording ("whenever another creature
/// enters") fires once per entering creature, end to end through the real
/// token-mint path.
#[test]
fn cr_603_6_an_etb_watcher_fires_once_per_entering_token() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let life = g.players[0].life;
    let spell = g.add_card_to_hand(0, catalog::spectral_procession());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 10);
    g.players[0].mana_pool.add_colorless(10);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Spectral Procession");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.definition.name == "Spirit").count(),
        3,
        "three tokens entered in one batch"
    );
    assert_eq!(g.players[0].life, life + 3, "one Soul Warden trigger per token, not one per batch");
}

/// CR 603.6 / 603.2c — "whenever one or more tokens … enter, put **that many**
/// +1/+1 counters": one trigger for the batch, counting every token in it.
#[test]
fn cr_603_6_woodland_champion_counts_the_whole_token_batch() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let champ = g.add_card_to_battlefield(0, catalog::woodland_champion());
    let spell = g.add_card_to_hand(0, catalog::spectral_procession());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 10);
    g.players[0].mana_pool.add_colorless(10);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Spectral Procession");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(champ).unwrap().counter_count(CounterType::PlusOnePlusOne),
        3,
        "that many — one counter per token in the batch"
    );
}

/// CR 603.6 — the plural printed wording ("whenever **one or more** … enter")
/// pins itself with `once_per_batch` and mints one trigger for the batch.
/// Satoru draws one card however many uncast nontoken creatures arrive at once.
#[test]
fn cr_603_6_a_plural_etb_wording_mints_one_trigger_for_the_batch() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::satoru_the_infiltrator());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let c = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[
        GameEvent::PermanentEntered { card_id: a },
        GameEvent::PermanentEntered { card_id: b },
        GameEvent::PermanentEntered { card_id: c },
    ]);
    assert_eq!(g.stack.len(), 1, "one card for the batch, not one per creature");
}

/// The same batch against a singular watcher mints one trigger per match —
/// the contrast that makes the pin above mean something.
#[test]
fn cr_603_6_a_singular_etb_wording_mints_one_trigger_per_match() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let c = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[
        GameEvent::PermanentEntered { card_id: a },
        GameEvent::PermanentEntered { card_id: b },
        GameEvent::PermanentEntered { card_id: c },
    ]);
    assert_eq!(g.stack.len(), 3, "one Soul Warden trigger per entering creature");
}

// ── CR 603.6 — the rest of the fan-out list ─────────────────────────────────
// The `EntersBattlefield` pass above was the first row of a census of every
// `EventKind` the catalog triggers on under a scope a batch can carry several
// events for. Five more kinds were missing, each probed against a real batch
// first and each reading 1 where the printed card wants N. One gate per kind,
// plus the plural wordings that now have to pin themselves.

/// CR 603.6 — "whenever **a** card is put into an opponent's graveyard" is per
/// card, so a five-card mill is five +1/+1 counters, not one.
#[test]
fn cr_603_6_put_into_graveyard_fans_out_per_card() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let haunt = g.add_card_to_battlefield(0, catalog::the_haunt_of_hightower());
    for _ in 0..8 {
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    let scour = g.add_card_to_hand(0, catalog::tome_scour());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 5);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: scour,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Tome Scour");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(haunt).unwrap().counter_count(CounterType::PlusOnePlusOne),
        5,
        "one counter per card that hit the graveyard"
    );
}

/// CR 603.6 — Moonshadow prints the plural ("whenever **one or more**
/// permanent cards are put into your graveyard"), so the same five-card mill
/// sheds exactly one -1/-1 counter.
#[test]
fn cr_603_6_a_plural_graveyard_wording_sheds_one_counter_for_the_batch() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let moon = g.add_card_to_battlefield(0, catalog::moonshadow());
    // `add_card_to_battlefield` skips the entry replacement, so stamp the six
    // -1/-1 counters the card enters with by hand.
    g.battlefield_find_mut(moon).unwrap().add_counters(CounterType::MinusOneMinusOne, 6);
    let before = g.battlefield_find(moon).unwrap().counter_count(CounterType::MinusOneMinusOne);
    assert_eq!(before, 6);
    for _ in 0..8 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let scour = g.add_card_to_hand(0, catalog::tome_scour());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 5);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: scour,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Tome Scour");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(moon).unwrap().counter_count(CounterType::MinusOneMinusOne),
        before - 1,
        "one counter for the batch, not one per card"
    );
}

/// CR 603.6 — "whenever **a** land card is put into your graveyard" is per
/// land: Slogurk takes five counters off a five-land mill.
#[test]
fn cr_603_6_land_put_into_graveyard_fans_out_per_land() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let slog = g.add_card_to_battlefield(0, catalog::slogurk_the_overslime());
    for _ in 0..8 {
        g.add_card_to_library(0, catalog::forest());
    }
    let scour = g.add_card_to_hand(0, catalog::tome_scour());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 5);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: scour,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Tome Scour");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(slog).unwrap().counter_count(CounterType::PlusOnePlusOne),
        5,
        "one counter per milled land"
    );
}

/// CR 603.2c — landfall is "whenever **a** land you control enters": two lands
/// entering in one batch (a blink, Entish Restoration's search) are two
/// triggers. `LandPlayed` read a batch as one until it joined
/// `event_kind_fans_out`.
#[test]
fn cr_603_2c_landfall_fans_out_per_land() {
    let mut g = two_player_game();
    let kudzu = g.add_card_to_battlefield(0, catalog::vinelasher_kudzu());
    let a = g.add_card_to_battlefield(0, catalog::forest());
    let b = g.add_card_to_battlefield(0, catalog::forest());
    g.dispatch_triggers_for_events(&[
        GameEvent::LandPlayed { player: 0, card_id: a, played: false, from_hand: false },
        GameEvent::LandPlayed { player: 0, card_id: b, played: false, from_hand: false },
    ]);
    let from_kudzu = g
        .stack
        .iter()
        .filter(|item| matches!(item, StackItem::Trigger { source, .. } if *source == kudzu))
        .count();
    assert_eq!(from_kudzu, 2, "one landfall trigger per land");
}

/// CR 603.6 — "whenever you create **a** token" is per token: three Spirits
/// from one Spectral Procession drain for three.
#[test]
fn cr_603_6_token_created_fans_out_per_token() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, catalog::mirkwood_bats());
    let life = g.players[1].life;
    let spell = g.add_card_to_hand(0, catalog::spectral_procession());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 10);
    g.players[0].mana_pool.add_colorless(10);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Spectral Procession");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 3, "one drain per token, not one per batch");
}

/// CR 603.6 — "whenever **a** creature you control explores" is per explore.
#[test]
fn cr_603_6_explored_fans_out_per_explore() {
    let mut g = two_player_game();
    let walker = g.add_card_to_battlefield(0, catalog::wildgrowth_walker());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[
        GameEvent::Explored { card_id: a, controller: 0, explored_land: false },
        GameEvent::Explored { card_id: b, controller: 0, explored_land: false },
    ]);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(walker).unwrap().counter_count(CounterType::PlusOnePlusOne),
        2,
        "one counter per exploring creature"
    );
}

/// CR 603.6 — "whenever **a** creature deals damage to you, put a gold counter
/// on **it**" is per creature, and two attackers really do arrive as two
/// `DamageDealt` events in one batch. Pinned, only the first attacker would be
/// walled.
#[test]
fn cr_603_6_player_damaged_fans_out_per_source() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(1, catalog::aurification());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for id in [a, b] {
        g.clear_sickness(id);
    }
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
    ])
    .expect("attack");
    while g.step != TurnStep::CombatDamage {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
    drain_stack(&mut g);
    let gold: u32 = [a, b]
        .iter()
        .filter_map(|id| g.battlefield_find(*id))
        .map(|c| c.counter_count(CounterType::Gold))
        .sum();
    assert_eq!(gold, 2, "a gold counter on each attacker, not just the first");
}

/// CR 603.6 — "whenever **a** creature is exiled from the battlefield" is per
/// creature.
#[test]
fn cr_603_6_card_exiled_fans_out_per_card() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::soulherder());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[
        GameEvent::PermanentExiled { card_id: a },
        GameEvent::PermanentExiled { card_id: b },
    ]);
    assert_eq!(g.stack.len(), 2, "one Soulherder trigger per exiled creature");
}

/// The graveyard walk is the battlefield walk's twin and has to carry the same
/// rules. `EventKind::PutIntoGraveyard` is a `is_graveyard_self_source_kind`,
/// so a `SelfSource` "when this is put into a graveyard from anywhere" fires
/// out of the graveyard the card just landed in — and a mill puts BOTH a
/// `CardPutIntoGraveyard` and a `CardMilled` for it in the batch. The
/// subject dedupe that the battlefield walk got has to be there too, or a
/// "from anywhere" drawer draws two cards for one mill. (The vehicle was Ichor
/// Wellspring until its trigger was read "from the battlefield", as printed.)
#[test]
fn cr_603_6_a_milled_self_source_graveyard_trigger_fires_once() {
    use crabomination::card::{CardDefinition, EventKind, EventScope, EventSpec, TriggeredAbility};
    let mut g = two_player_game();
    g.add_card_to_library(
        0,
        CardDefinition {
            name: "Test Anywhere Drawer",
            card_types: vec![CardType::Artifact],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::PutIntoGraveyard, EventScope::SelfSource),
                effect: Effect::Draw { who: Selector::You, amount: Value::ONE },
            }],
            ..Default::default()
        },
    );
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::forest()); // something to draw
    }
    let before = g.players[0].hand.len();
    let evs = g
        .resolve_effect(
            &crabomination::effect::Effect::Mill {
                who: Selector::Player(crabomination::effect::PlayerRef::You),
                amount: Value::ONE,
            },
            &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0),
        )
        .expect("mill one");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(
        g.players[0].hand.len(),
        before + 1,
        "one card reaching the graveyard is one trigger, whichever records the batch carries",
    );
}

/// CR 400.7 — two "whenever another creature dies, return it to the
/// battlefield" triggers for one death: the first returns the card, and the
/// second finds a new object on the battlefield and does nothing. The move
/// used to blink it (leave and re-enter), killing nothing but firing every
/// leave and enter trigger again — two Missys looped 404 times that way.
#[test]
fn cr_400_7_a_second_return_it_trigger_does_nothing() {
    use crabomination::card::{CardDefinition, EventKind, EventScope, EventSpec, TriggeredAbility};
    use crabomination::effect::{PlayerRef, ZoneDest};
    let returner = || CardDefinition {
        name: "Test Returner",
        card_types: vec![CardType::Enchantment],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::CreatureDied, EventScope::AnyPlayer),
            effect: Effect::Move {
                what: Selector::TriggerSource,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            },
        }],
        ..Default::default()
    };
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, returner());
    g.add_card_to_battlefield(0, returner());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let evs = g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![bear]) }, &ctx).expect("destroy");
    g.dispatch_triggers_for_events(&evs);
    assert_eq!(g.stack.len(), 2, "both return triggers");
    let entered = g.resolve_top_of_stack().expect("first");
    assert!(g.battlefield_find(bear).is_some(), "returned");
    g.dispatch_triggers_for_events(&entered);
    let second = g.resolve_top_of_stack().expect("second");
    assert!(
        !second.iter().any(|e| matches!(e, GameEvent::PermanentEntered { .. } | GameEvent::CreatureDied { .. })),
        "the second return moves nothing: {second:?}"
    );
    assert!(g.battlefield_find(bear).is_some());
}

/// CR 704.3 — "for as long as this remains tapped" ends in the untap step, where nobody has priority: what
/// that kills is settled before the upkeep's first player acts (Endoskeleton; four-seat salted pod, seed
/// 35287 game 55). A headless seat leaves tapped what holds its own creature up.
#[test]
fn cr_704_3_what_untapping_ends_is_settled_before_the_upkeep() {
    for mine in [false, true] {
        let mut g = two_player_game();
        for seat in [0, 0, 1, 1] {
            g.add_card_to_library(seat, catalog::island());
        }
        let brace = g.add_card_to_battlefield(0, catalog::endoskeleton());
        let bear = g.add_card_to_battlefield(usize::from(!mine), catalog::grizzly_bears());
        g.players[0].mana_pool.add_colorless(2);
        let go = GameAction::ActivateAbility {
            card_id: brace, ability_index: 0, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
        };
        g.perform_action(go).expect("activate");
        drain_stack(&mut g);
        g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::MinusOneMinusOne, 2);
        while !(g.turn_number == 3 && g.step == TurnStep::Upkeep) {
            assert!(g.battlefield_find(bear).is_some());
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!((g.battlefield_find(brace).unwrap().tapped, g.battlefield_find(bear).is_some()), (mine, mine));
    }
}
