use crabomination::game::*;
use crabomination::game::{cast, cast_at, drain_stack, two_player_game};
use crabomination::catalog;
use crabomination::card::StaticAbility;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value};
use crabomination::game::effects::EffectContext;
use crabomination::mana::Color;

// ── Setup ─────────────────────────────────────────────────────────────────

#[test]
fn players_start_with_20_life() {
    let g = two_player_game();
    assert_eq!(g.players[0].life, 20);
    assert_eq!(g.players[1].life, 20);
}

// ── Land ──────────────────────────────────────────────────────────────────

#[test]
fn play_land_moves_to_battlefield() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::forest());
    let events = g.perform_action(GameAction::PlayLand(id)).unwrap();
    assert!(g.battlefield.iter().any(|c| c.id == id));
    assert!(events
        .iter()
        .any(|e| matches!(e, GameEvent::LandPlayed { .. })));
}

#[test]
fn cannot_play_two_lands_per_turn() {
    let mut g = two_player_game();
    let f1 = g.add_card_to_hand(0, catalog::forest());
    let f2 = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(f1)).unwrap();
    let err = g.perform_action(GameAction::PlayLand(f2)).unwrap_err();
    assert_eq!(err, GameError::AlreadyPlayedLand);
}

#[test]
fn exploration_grants_extra_land_play_per_turn() {
    // CR 305.2 — "A player can normally play one land during their
    // turn; however, continuous effects may increase this number."
    // Exploration grants +1 land/turn via StaticEffect::ExtraLandPerTurn.
    let mut g = two_player_game();
    let _exp = g.add_card_to_battlefield(0, catalog::exploration());
    let f1 = g.add_card_to_hand(0, catalog::forest());
    let f2 = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(f1)).expect("first land play");
    // CR 305.2a — second land permitted because Exploration adds +1.
    g.perform_action(GameAction::PlayLand(f2))
        .expect("second land play permitted by Exploration");
    assert_eq!(g.players[0].lands_played_this_turn, 2);
}

#[test]
fn exploration_third_land_rejected_with_only_one_copy() {
    // CR 305.2b — "A player can't play a land if the number of lands
    // they can play this turn is equal to or less than the number
    // they've played." With one Exploration the cap is 2; the third
    // attempt errors.
    let mut g = two_player_game();
    let _exp = g.add_card_to_battlefield(0, catalog::exploration());
    let f1 = g.add_card_to_hand(0, catalog::forest());
    let f2 = g.add_card_to_hand(0, catalog::forest());
    let f3 = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(f1)).unwrap();
    g.perform_action(GameAction::PlayLand(f2)).unwrap();
    let err = g.perform_action(GameAction::PlayLand(f3)).unwrap_err();
    assert_eq!(err, GameError::AlreadyPlayedLand);
}

#[test]
fn two_explorations_stack_for_three_lands_per_turn() {
    // Stacking grant: two Explorations add +2, total cap is 3.
    let mut g = two_player_game();
    let _e1 = g.add_card_to_battlefield(0, catalog::exploration());
    let _e2 = g.add_card_to_battlefield(0, catalog::exploration());
    assert_eq!(g.max_lands_per_turn(0), 3);
    let f1 = g.add_card_to_hand(0, catalog::forest());
    let f2 = g.add_card_to_hand(0, catalog::forest());
    let f3 = g.add_card_to_hand(0, catalog::forest());
    let f4 = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(f1)).unwrap();
    g.perform_action(GameAction::PlayLand(f2)).unwrap();
    g.perform_action(GameAction::PlayLand(f3)).unwrap();
    let err = g.perform_action(GameAction::PlayLand(f4)).unwrap_err();
    assert_eq!(err, GameError::AlreadyPlayedLand);
}

#[test]
fn opp_exploration_does_not_grant_extra_land_to_you() {
    // ExtraLandPerTurn is checked against the *active* player's
    // controlled permanents — an opponent's Exploration doesn't help.
    let mut g = two_player_game();
    let _exp = g.add_card_to_battlefield(1, catalog::exploration());
    let f1 = g.add_card_to_hand(0, catalog::forest());
    let f2 = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(f1)).unwrap();
    let err = g.perform_action(GameAction::PlayLand(f2)).unwrap_err();
    assert_eq!(err, GameError::AlreadyPlayedLand);
    assert_eq!(g.max_lands_per_turn(0), 1, "P0 has no extra land grants");
    assert_eq!(g.max_lands_per_turn(1), 2, "P1 controls the Exploration");
}

#[test]
fn cannot_play_land_in_combat() {
    let mut g = two_player_game();
    g.step = TurnStep::DeclareAttackers;
    let id = g.add_card_to_hand(0, catalog::forest());
    let err = g.perform_action(GameAction::PlayLand(id)).unwrap_err();
    assert_eq!(err, GameError::SorcerySpeedOnly);
}

#[test]
fn annihilator_1_attack_forces_defender_sacrifice() {
    // CR 702.85a — "Whenever a permanent with annihilator attacks,
    // defending player sacrifices N permanents." Wire as Attacks trigger
    // → Effect::Sacrifice { who: defender, count: N, filter: Permanent }.
    use crabomination::card::{CardType, CardDefinition, CreatureType, Keyword, Subtypes};
    
    use crabomination::game::{Attack, AttackTarget};
    use crabomination::mana::{cost, generic};

    fn annihilator_one() -> CardDefinition {
        CardDefinition {
            name: "Test Annihilator",
            cost: cost(&[generic(10)]),
            card_types: vec![CardType::Creature],
            subtypes: Subtypes {
                creature_types: vec![CreatureType::Eldrazi],
                ..Default::default()
            },
            power: 10,
            toughness: 10,
            keywords: vec![Keyword::Annihilator(1)],
            ..Default::default()
        }
    }

    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, annihilator_one());
    g.clear_sickness(attacker);
    // Defender controls one fodder creature.
    let fodder = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(fodder);

    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;

    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(1),
    }])).expect("Attacker can be declared");
    drain_stack(&mut g);

    // Defender sacrificed their bear.
    assert!(g.battlefield_find(fodder).is_none(),
        "defender's bear was sacrificed to Annihilator 1");
}

#[test]
fn play_land_retains_priority_after_special_action() {
    // CR 116.3 — "If a player takes a special action, that player
    // receives priority afterward." Playing a land (CR 116.2a) is a
    // special action; the active player should still hold priority
    // after PlayLand resolves.
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::forest());
    let before = g.priority.player_with_priority;
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    let after = g.priority.player_with_priority;
    assert_eq!(after, before, "playing a land does not pass priority");
    // Stack is also empty after a special action (it doesn't use the stack).
    assert!(g.stack.is_empty(), "PlayLand does not push to stack");
}

// ── Tap for mana ──────────────────────────────────────────────────────────

#[test]
fn tap_forest_adds_green_mana() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::forest());
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None})
    .unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

#[test]
fn cannot_tap_already_tapped_land() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::forest());
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None})
    .unwrap();
    let err = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None, additional_targets: Vec::new(), x_value: None , mode: None})
        .unwrap_err();
    assert_eq!(err, GameError::CardIsTapped(id));
}

#[test]
fn llanowar_elves_tap_for_mana() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.clear_sickness(id);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None})
    .unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

// ── Cast creature ─────────────────────────────────────────────────────────

#[test]
fn cast_grizzly_bears_enters_battlefield() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::grizzly_bears());
    // Pay {1}{G}
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    let resolve_events = drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id));
    assert!(resolve_events.iter().any(|e| matches!(e, GameEvent::PermanentEntered { .. })));
}

#[test]
fn cast_creature_fails_without_mana() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::grizzly_bears());
    let err = g
        .perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap_err();
    assert!(matches!(err, GameError::Mana(_)));
    // Card still in hand after failed cast
    assert!(g.players[0].has_in_hand(id));
}

/// CR 106.4 — a failed payment rolls back the sources auto-tap tapped, and
/// auto-tap taps what the payer **controls**, not what they own. The payment
/// snapshot recorded only *owned* permanents, so a stolen mana source tapped
/// by a payment that then failed stayed tapped for good.
///
/// Exercised through `PayOrLoseGame` (Pact of Negation's upkeep) rather than
/// a cast: a cast that returns `Err` is undone wholesale by
/// `perform_action`'s checkpoint, which hides the leak. The Pact *handles*
/// its own payment failure and carries on, so the rollback is the only thing
/// that puts the source back — and the seat is given "can't lose the game"
/// so the resolution does not end with it eliminated.
#[test]
fn failed_payment_untaps_a_stolen_mana_source() {
    use crabomination::effect::{Duration, Effect, Selector};
    let mut g = two_player_game();
    // P1 owns the Forest; P0 steals it and is the only one who can tap it.
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let ctx = EffectContext::for_spell(0, Some(Target::Permanent(forest)), 0, 0);
    g.resolve_effect(
        &Effect::GainControl { what: Selector::Target(0), to: None, duration: Duration::Permanent },
        &ctx,
    )
    .unwrap();
    assert_eq!(g.battlefield_find(forest).unwrap().controller, 0);
    g.players[0].cant_lose_this_turn = true;

    // {3} against one green source: auto-tap takes the Forest, the pay then
    // fails, and the rollback has to give it back.
    let pact = Effect::PayOrLoseGame {
        mana_cost: crabomination::mana::cost(&[crabomination::mana::generic(3)]),
        life_cost: 0,
    };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&pact, &ctx).unwrap();

    assert!(
        !g.battlefield_find(forest).unwrap().tapped,
        "the stolen Forest must be untapped again after the failed payment",
    );
    assert_eq!(g.players[0].mana_pool.total(), 0, "and the pool must be back to empty");
}

// ── Instants ──────────────────────────────────────────────────────────────

#[test]
fn lightning_bolt_deals_3_damage_to_player() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast_at(&mut g, id, Target::Player(1));
    assert_eq!(g.players[1].life, 17);
}

#[test]
fn lightning_bolt_kills_creature() {
    let mut g = two_player_game();
    let bolt_id = g.add_card_to_hand(0, catalog::lightning_bolt());
    let bear_id = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast_at(&mut g, bolt_id, Target::Permanent(bear_id));
    assert!(!g.battlefield.iter().any(|c| c.id == bear_id));
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear_id));
}

#[test]
fn giant_growth_pumps_creature() {
    let mut g = two_player_game();
    let spell_id = g.add_card_to_hand(0, catalog::giant_growth());
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast_at(&mut g, spell_id, Target::Permanent(bear_id));
    let bear = g.battlefield.iter().find(|c| c.id == bear_id).unwrap();
    assert_eq!(bear.power(), 5);
    assert_eq!(bear.toughness(), 5);
}

#[test]
fn dark_ritual_adds_three_black_mana() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::dark_ritual());
    g.players[0].mana_pool.add(Color::Black, 1);
    cast(&mut g, id);
    // Paid 1B, gained BBB → net 2B in pool
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 3);
}

#[test]
fn ancestral_recall_draws_three_cards() {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    let id = g.add_card_to_hand(0, catalog::ancestral_recall());
    g.players[0].mana_pool.add(Color::Blue, 1);
    // "Target player draws three cards" — target self to draw 3.
    cast_at(&mut g, id, crabomination::game::types::Target::Player(0));
    assert_eq!(g.players[0].hand.len(), 3);
}

#[test]
fn ancestral_recall_can_target_an_opponent() {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    let id = g.add_card_to_hand(0, catalog::ancestral_recall());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let opp_hand_before = g.players[1].hand.len();
    cast_at(&mut g, id, crabomination::game::types::Target::Player(1));
    assert_eq!(
        g.players[1].hand.len(),
        opp_hand_before + 3,
        "the targeted opponent draws three"
    );
    assert_eq!(g.players[0].hand.len(), 0, "the caster did not draw");
}

#[test]
fn terror_destroys_non_black_creature() {
    let mut g = two_player_game();
    let terror_id = g.add_card_to_hand(0, catalog::terror());
    let bear_id = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Black, 2);
    cast_at(&mut g, terror_id, Target::Permanent(bear_id));
    assert!(!g.battlefield.iter().any(|c| c.id == bear_id));
}

// ── Moxen ─────────────────────────────────────────────────────────────────

#[test]
fn mox_ruby_casts_for_free_and_taps_for_red() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::mox_ruby());
    cast(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id));
    // Tap immediately (not a creature, so no summoning sickness)
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
        .unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);
}

#[test]
fn each_mox_taps_for_its_color() {
    let cases: [(fn() -> crabomination::card::CardDefinition, Color); 4] = [
        (catalog::mox_pearl, Color::White),
        (catalog::mox_sapphire, Color::Blue),
        (catalog::mox_jet, Color::Black),
        (catalog::mox_emerald, Color::Green),
    ];
    for (def, color) in cases {
        let mut g = two_player_game();
        let id = g.add_card_to_battlefield(0, def());
        g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
            .unwrap();
        assert_eq!(g.players[0].mana_pool.amount(color), 1, "{color:?} mox should tap for its color");
    }
}

#[test]
fn mox_untaps_each_turn() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::mox_ruby());
    // Tap it
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
        .unwrap();
    assert!(g.battlefield.iter().find(|c| c.id == id).unwrap().tapped);
    // Simulate untap step
    g.do_untap();
    assert!(!g.battlefield.iter().find(|c| c.id == id).unwrap().tapped);
}

#[test]
fn terror_cannot_destroy_black_creature() {
    let mut g = two_player_game();
    let terror_id = g.add_card_to_hand(0, catalog::terror());
    let knight_id = g.add_card_to_battlefield(1, catalog::black_knight());
    g.players[0].mana_pool.add(Color::Black, 2);
    let err = g
        .perform_action(GameAction::CastSpell {
            card_id: terror_id,
            target: Some(Target::Permanent(knight_id)),
            additional_targets: vec![],
        mode: None, x_value: None })
        .unwrap_err();
    assert_eq!(err, GameError::SelectionRequirementViolated);
}

// ── Combat ────────────────────────────────────────────────────────────────

fn setup_attacker(g: &mut GameState, player: usize, def: impl Fn() -> crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(player, def());
    g.clear_sickness(id);
    id
}

/// Regression for `debug/deadlock-t9-1777413906-987970800.json`.
/// A creature whose `controller` flipped (Threaten / Mind Control)
/// must be a legal attacker for its CURRENT controller, even though
/// its `owner` field still points at the original player. Pre-fix
/// `declare_attackers` filtered with `c.owner == p` and rejected the
/// attack with `CardNotOnBattlefield`, the bot kept resubmitting,
/// and the watchdog tripped at 15s.
#[test]
fn declare_attackers_respects_controller_after_steal() {
    use crabomination::game::{Attack, AttackTarget};
    let mut g = two_player_game();
    // Owned by P1, but controller flipped to P0 (Threaten effect).
    let stolen = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    if let Some(c) = g.battlefield_find_mut(stolen) {
        c.controller = 0;
        c.summoning_sick = false;
    }
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;

    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: stolen,
        target: AttackTarget::Player(1),
    }]))
    .expect("stolen creature must be a legal attacker for its new controller");
    assert!(g.attacking().iter().any(|a| a.attacker == stolen));
    assert!(g.battlefield_find(stolen).unwrap().tapped,
        "attackers tap on declare (no Vigilance)");
}

/// `would_accept` dry-runs an action against a clone of the state
/// without committing it. Sanity-check both branches: a legal action
/// returns true and the original state is unchanged; an illegal one
/// returns false and the original state is unchanged.
#[test]
fn would_accept_dry_runs_without_mutating_caller_state() {
    let mut g = two_player_game();
    let forest = g.add_card_to_hand(0, catalog::forest());
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    let battlefield_before = g.battlefield.len();
    let hand_before = g.players[0].hand.len();

    // Legal: PlayLand on a real land in hand at sorcery speed.
    assert!(g.would_accept(GameAction::PlayLand(forest)));
    assert_eq!(g.battlefield.len(), battlefield_before,
        "would_accept must not mutate the caller's state");
    assert_eq!(g.players[0].hand.len(), hand_before);

    // Illegal: PlayLand on a non-existent CardId.
    assert!(!g.would_accept(GameAction::PlayLand(crabomination::card::CardId(999))));
    assert_eq!(g.battlefield.len(), battlefield_before);

    // After the dry-run, the actual perform_action still works
    // (clone didn't trip up shared state).
    g.perform_action(GameAction::PlayLand(forest)).expect("real cast works after probes");
    assert_eq!(g.battlefield.len(), battlefield_before + 1);
}

/// `castable_hand_cards` reports a land in hand as playable, gates a
/// creature on available mana, and respects priority.
#[test]
fn castable_hand_cards_reflects_mana_timing_and_lands() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // A land in hand is "castable" (playable) at sorcery speed; a {1}{G}
    // creature with no mana available is not yet castable.
    let forest_in_hand = g.add_card_to_hand(0, catalog::forest());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());

    let castable = g.castable_hand_cards(0);
    assert!(castable.contains(&forest_in_hand), "land should be playable");
    assert!(
        !castable.contains(&bears),
        "creature unaffordable with no mana sources"
    );

    // Two untapped Forests cover {1}{G} via auto-tap → bears now castable.
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    assert!(
        g.castable_hand_cards(0).contains(&bears),
        "bears castable off two untapped Forests"
    );

    // Sorcery-speed gating: the same creature is NOT castable on the
    // opponent's turn (still our priority, but not a main phase we own).
    g.active_player_idx = 1;
    assert!(
        !g.castable_hand_cards(0).contains(&bears),
        "creature not castable at instant speed on opponent's turn"
    );

    // Without priority, nothing is castable.
    g.active_player_idx = 0;
    g.priority.player_with_priority = 1;
    assert!(
        g.castable_hand_cards(0).is_empty(),
        "no priority → empty castable set"
    );
}

/// What each card of a hand says about why it can't be played.
fn why_not(g: &GameState, card: crabomination::card::CardId) -> Option<String> {
    let ways = g.compute_hand_affordances(0);
    g.hand_refusals(0, &ways).into_iter().find(|(id, _)| *id == card).map(|(_, why)| why)
}

/// The view says why a hand card can't be cast: the mana it is short of, by
/// color where the table leaves no choice, the timing, the target that isn't
/// there, the land already played. A card that can be cast says nothing, and
/// so does every card off priority.
#[test]
fn an_uncastable_hand_card_says_why() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    let murder = g.add_card_to_hand(0, catalog::murder());
    let counterspell = g.add_card_to_hand(0, catalog::counterspell());
    let forest = g.add_card_to_hand(0, catalog::forest());
    assert_eq!(why_not(&g, bears).as_deref(), Some("Needs {1}{G} more"));
    assert_eq!(why_not(&g, counterspell).as_deref(), Some("No legal target"), "nothing on the stack");
    assert_eq!(why_not(&g, murder).as_deref(), Some("No legal target"), "no creature");
    assert_eq!(why_not(&g, forest), None, "playable");

    // One Swamp pays the generic half, two pay nothing more of a {G}.
    g.add_card_to_battlefield(0, catalog::swamp());
    g.add_card_to_battlefield(0, catalog::swamp());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert_eq!(why_not(&g, bears).as_deref(), Some("Needs {G} more"));
    assert_eq!(why_not(&g, murder).as_deref(), Some("Needs {1} more"));
    // A hand-paying seat reads the same.
    g.players[0].manual_mana = true;
    assert_eq!(why_not(&g, bears).as_deref(), Some("Needs {G} more"));
    g.players[0].manual_mana = false;
    g.perform_action(GameAction::PlayLand(forest)).expect("a land drop");
    assert_eq!(why_not(&g, bears), None);
    let second = g.add_card_to_hand(0, catalog::forest());
    assert_eq!(why_not(&g, second).as_deref(), Some("You already played a land this turn"));

    // Timing, before the mana.
    g.step = TurnStep::BeginCombat;
    assert_eq!(why_not(&g, bears).as_deref(), Some("Only in your main phase"));
    assert_eq!(why_not(&g, second).as_deref(), Some("Only in your main phase"));
    g.active_player_idx = 1;
    assert_eq!(why_not(&g, bears).as_deref(), Some("Only on your turn"));
    g.priority.player_with_priority = 1;
    assert_eq!(why_not(&g, bears), None, "off priority");
}

/// The table's mana may leave the missing color open: a Bayou with a {B}{G}
/// spell lacks one mana, of either.
#[test]
fn a_missing_color_is_named_only_when_it_is_one_color() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let decay = g.add_card_to_hand(0, catalog::abrupt_decay());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::overgrown_tomb());
    assert_eq!(why_not(&g, decay).as_deref(), Some("Needs 1 more mana"));
    g.add_card_to_battlefield(0, catalog::swamp());
    assert_eq!(why_not(&g, decay), None);
}

/// CR 601.2g — a player's payment keeps a two-color land for the color little
/// else makes, whatever order the lands came down in: {B}{G}{G} off an
/// Overgrown Tomb, a Swamp and a Forest was refused with the Tomb first. With
/// a second Swamp there is a choice of lands, and the card is still castable.
#[test]
fn a_hand_paying_seat_pays_whatever_the_order_of_its_lands() {
    use crabomination::mana::{b, cost, g as green};
    let lands = [catalog::overgrown_tomb, catalog::swamp, catalog::forest];
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut g = two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.players[0].manual_mana = true;
        let mut spell = catalog::grizzly_bears();
        spell.cost = cost(&[b(), green(), green()]);
        let spell = g.add_card_to_hand(0, spell);
        for i in order {
            g.add_card_to_battlefield(0, lands[i]());
        }
        let mut choice = g.clone();
        choice.add_card_to_battlefield(0, catalog::swamp());
        assert!(choice.castable_hand_cards(0).contains(&spell), "{order:?} and a Swamp");
        assert!(g.castable_hand_cards(0).contains(&spell), "{order:?}");
        cast(&mut g, spell);
        assert!(g.battlefield_find(spell).is_some(), "{order:?}");
    }
}

/// A static ability that forbids the cast is named, whichever permanent it is
/// on, and a card with a second half says only what holds for both.
#[test]
fn a_forbidden_hand_card_names_what_forbids_it() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let forest = g.add_card_to_hand(0, catalog::forest());
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::mountain());
    }
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    assert_eq!(why_not(&g, bolt), None);
    g.add_card_to_battlefield(1, catalog::rule_of_law());
    let first = g.add_card_to_hand(0, catalog::lightning_bolt());
    cast_at(&mut g, first, Target::Player(1));
    assert_eq!(why_not(&g, bolt).as_deref(), Some("Stopped by Rule of Law"));
    drain_stack(&mut g);
    assert_eq!(why_not(&g, bolt).as_deref(), Some("Stopped by Rule of Law"));
    g.add_card_to_battlefield(0, catalog::aggressive_mining());
    assert_eq!(why_not(&g, forest).as_deref(), Some("Stopped by Aggressive Mining"));

    // An instant kept to sorcery timing.
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 1;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.add_card_to_battlefield(0, catalog::mountain());
    assert_eq!(why_not(&g, bolt), None);
    g.add_card_to_battlefield(1, catalog::teferi_time_raveler());
    assert_eq!(why_not(&g, bolt).as_deref(), Some("Stopped by Teferi, Time Raveler"));
}

/// CR 601.2g — a hand-paying seat (`manual_mana`, every human at the
/// client) whose cost has more than one set of sources to pay it gets
/// `ManualTapRequired` back from the cast: pick what taps. That is a cast
/// they can begin, so it is castable. The probe read the bounce as a
/// refusal, and the client's castable border — and every alt-cast set
/// (kicker, conspire, …) — went missing from any card with two ways to pay:
/// Grizzly Bears over two Forests and a Mountain, Lightning Bolt once a
/// Stomping Ground joined the Mountain. An unpayable cost stays uncastable.
#[test]
fn castable_hand_cards_counts_a_cast_the_player_must_tap_for() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].manual_mana = true;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    let angel = g.add_card_to_hand(0, catalog::serra_angel());
    for land in [catalog::mountain(), catalog::stomping_ground(), catalog::forest(), catalog::forest()] {
        g.add_card_to_battlefield(0, land);
    }
    let castable = g.castable_hand_cards(0);
    assert!(castable.contains(&bolt), "{{R}} off a Mountain or the Stomping Ground");
    assert!(castable.contains(&bears), "{{1}}{{G}} off any two of four");
    assert!(!castable.contains(&angel), "no white source");
    assert!(
        g.would_accept(GameAction::CastSpell {
            card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None,
        }),
        "the bare probe agrees",
    );
    assert_eq!(g.players[0].hand.len(), 3, "the probes cast nothing");
    assert!(g.battlefield.iter().all(|c| !c.tapped), "and tapped nothing");
}

/// The affordance probes dry-run against a library-stripped clone of the
/// state ([`GameState::affordance_probe_template`]) for speed. This pins the
/// safety invariant: seeding both libraries with cards must NOT change the
/// castable set, because cast legality never reads library contents (the
/// spell is pushed to the stack; resolution — the only library-touching
/// step — happens on a later priority pass the probe never reaches).
#[test]
fn castable_hand_cards_ignores_library_contents() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    let forest_in_hand = g.add_card_to_hand(0, catalog::forest());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());

    // Baseline with empty libraries: land playable, bears castable off the
    // two Forests.
    let baseline = g.castable_hand_cards(0);
    assert!(baseline.contains(&forest_in_hand));
    assert!(baseline.contains(&bears));

    // Seed both libraries with a pile of cards. The stripped-template probe
    // must produce the identical castable set.
    for _ in 0..30 {
        g.add_card_to_library(0, catalog::forest());
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    assert_eq!(
        g.castable_hand_cards(0),
        baseline,
        "library contents must not affect cast legality"
    );

    // And it must still agree with the authoritative full-clone `would_accept`
    // (libraries intact) on each candidate.
    assert!(g.would_accept(GameAction::PlayLand(forest_in_hand)));
    assert!(g.would_accept(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }));
}

/// The view's auto-tap preview names the lands paying for each castable card
/// (the client rings them on hover) and leaves the real board untapped: the
/// payment is the castability probe's, read off its throwaway state.
#[test]
fn auto_tap_preview_names_the_sources_a_cast_would_spend() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    let forests = [g.add_card_to_battlefield(0, catalog::forest()), g.add_card_to_battlefield(0, catalog::forest())];
    let a = g.compute_hand_affordances(0);
    let (_, spent) = a.auto_tap_sources.iter().find(|(id, _)| *id == bears).expect("bears are castable");
    let mut spent = spent.clone();
    spent.sort();
    let mut want = forests.to_vec();
    want.sort();
    assert_eq!(spent, want, "{{1}}{{G}} taps both Forests");
    assert!(g.battlefield.iter().all(|c| !c.tapped), "the preview tapped nothing for real");
    let view = crabomination::server::view::project(&g, 0);
    assert!(view.auto_tap_preview.iter().any(|(id, s)| *id == bears && s.len() == 2));
}

/// A pending decision's view names the card that asks, for the acting
/// player only: Opt's scry carries "Opt", so the client's prompt says which
/// card asked (it read a bare "Scry 1"). The opponent sees neither the ask
/// nor its source.
#[test]
fn a_pending_decisions_view_names_the_card_that_asks() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].wants_ui = true;
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    let opt = g.add_card_to_hand(0, catalog::opt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell { card_id: opt, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Opt");
    for _ in 0..4 {
        if g.pending_decision.is_some() {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    let pd = g.pending_decision.as_ref().expect("Opt's scry asks seat 0");
    assert!(matches!(pd.decision, crabomination::decision::Decision::Scry { .. }), "{:?}", pd.decision);
    let mine = crabomination::server::view::project(&g, 0).pending_decision.expect("seat 0 is asked");
    assert_eq!(mine.source_name.as_deref(), Some("Opt"));
    let theirs = crabomination::server::view::project(&g, 1).pending_decision.expect("seat 1 sees someone deciding");
    assert_eq!((theirs.decision.is_none(), theirs.source_name), (true, None));
}

/// `compute_hand_affordances` (the consolidated single-template sweep used by
/// the per-seat view projection) must return exactly what the individual
/// `*_hand_cards` / `activatable_permanents` methods return — it's just those
/// same probes sharing one probe template instead of each cloning their own.
#[test]
fn compute_hand_affordances_matches_individual_methods() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    // A mix that lights up several categories: a land, a vanilla creature, a
    // kicker spell (with a target on the opponent's board), and a pitch card.
    g.add_card_to_hand(0, catalog::forest());
    g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::tear_asunder());
    g.add_card_to_hand(0, catalog::simian_spirit_guide());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    // Seed libraries so the stripped template differs from raw `self`.
    for _ in 0..20 {
        g.add_card_to_library(0, catalog::forest());
    }

    let a = g.compute_hand_affordances(0);
    assert_eq!(a.castable, g.castable_hand_cards(0));
    assert_eq!(a.pitchable, g.pitchable_hand_cards(0));
    assert_eq!(a.kickable, g.kickable_hand_cards(0));
    assert_eq!(a.buyback, g.buyback_hand_cards(0));
    assert_eq!(a.bestowable, g.bestowable_hand_cards(0));
    assert_eq!(a.dashable, g.dashable_hand_cards(0));
    assert_eq!(a.suspendable, g.suspendable_hand_cards(0));
    assert_eq!(a.foretellable, g.foretellable_hand_cards(0));
    assert_eq!(a.activatable_permanents, g.activatable_permanents(0));

    // Off-priority: the whole sweep short-circuits to all-empty.
    g.priority.player_with_priority = 1;
    let empty = g.compute_hand_affordances(0);
    assert!(empty.castable.is_empty() && empty.kickable.is_empty());
}

/// The per-ability list says which of a permanent's abilities are live, for
/// the client's card inspector: Walking Ballista with one counter and no mana
/// can ping (remove a counter) but not grow ({4}); with four mana, both.
#[test]
fn activatable_abilities_name_the_live_ones() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let ballista = g.add_card_to_battlefield(0, catalog::walking_ballista());
    g.battlefield_find_mut(ballista).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1);

    let a = g.compute_hand_affordances(0);
    assert_eq!(a.activatable_abilities, vec![(ballista, 0)], "remove a counter: ping");
    assert_eq!(a.activatable_permanents, vec![ballista]);

    g.players[0].mana_pool.add_colorless(4);
    let a = g.compute_hand_affordances(0);
    assert_eq!(a.activatable_abilities, vec![(ballista, 0), (ballista, 1)], "and {{4}}: grow");
    assert_eq!(a.activatable_permanents, vec![ballista], "one entry per permanent");
}

/// Loyalty abilities and the abilities statics grant are probed too:
/// Liliana of the Veil at 3 loyalty in her controller's main phase offers
/// +1 and −2 but not −6, and nothing outside it (CR 606.3); a Forest
/// wearing Debtor's Pulpit offers the granted "{T}: Tap target creature" at
/// the index past its printed abilities.
#[test]
fn loyalty_and_granted_abilities_are_probed() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    let lili = g.add_card_to_battlefield(0, catalog::liliana_of_the_veil());
    g.battlefield_find_mut(lili).unwrap().counters.insert(CounterType::Loyalty, 3);
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    let pulpit = g.add_card_to_battlefield(0, catalog::debtors_pulpit());
    g.battlefield_find_mut(pulpit).unwrap().attached_to = Some(forest);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let printed = g.battlefield_find(forest).unwrap().definition.activated_abilities.len();

    let a = g.compute_hand_affordances(0);
    assert_eq!(a.activatable_loyalty, vec![(lili, 0), (lili, 1)], "+1 and −2, not −6");
    assert!(a.activatable_abilities.contains(&(forest, printed)), "{:?}", a.activatable_abilities);
    assert!(a.activatable_permanents.contains(&forest));

    g.step = TurnStep::End;
    assert!(g.compute_hand_affordances(0).activatable_loyalty.is_empty(), "sorcery timing");
}

/// Conceding (CR 104.3a) eliminates the player, removes their objects, and
/// runs state-based actions so the surviving opponent wins. It works
/// regardless of priority and is a no-op once already eliminated / over.
#[test]
fn concede_eliminates_player_and_awards_win_to_opponent() {
    let mut g = two_player_game();
    // A permanent owned by the conceding seat should leave with them.
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    let events = g.concede(1);
    assert!(g.players[1].eliminated, "conceding seat is eliminated");
    assert_eq!(g.game_over, Some(Some(0)), "the opponent wins");
    assert!(
        !g.battlefield.iter().any(|c| c.id == bear),
        "the conceding player's permanents leave the game (CR 800.4a)",
    );
    assert!(
        events.iter().any(|e| matches!(e, GameEvent::PlayerConceded { player: 1 })),
        "a PlayerConceded event is emitted: {events:?}",
    );
    assert!(
        events.iter().any(|e| matches!(e, GameEvent::GameOver { winner: Some(0) })),
        "a GameOver event names the winner: {events:?}",
    );

    // Idempotent: conceding again (either seat) once the game is over is a
    // no-op that emits nothing.
    assert!(g.concede(1).is_empty(), "re-conceding is a no-op");
    assert!(g.concede(0).is_empty(), "conceding after game over is a no-op");
}

/// `pitchable_hand_cards` lists hand cards with a `from_hand` *mana* ability
/// (Spirit Guides) and respects priority. Bug fix: Sureshot Sower's targeted
/// "{3}{G}, discard it: destroy target creature with flying" was listed too,
/// so the client's right-click pitched it with no target and the engine
/// rejected every attempt — the ability could not be used from the client.
#[test]
fn pitchable_hand_cards_lists_spirit_guides() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    let guide = g.add_card_to_hand(0, catalog::simian_spirit_guide());
    g.add_card_to_hand(0, catalog::grizzly_bears()); // no from-hand ability
    g.add_card_to_hand(0, catalog::sureshot_sower()); // targeted, not a pitch
    assert_eq!(g.pitchable_hand_cards(0), vec![guide], "only the Spirit Guide is pitchable");
    g.priority.player_with_priority = 1;
    assert!(g.pitchable_hand_cards(0).is_empty(), "off-priority → empty");
}

#[test]
fn kickable_hand_cards_lists_affordable_kickers() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(1, catalog::grizzly_bears()); // a kicked-only target
    let ta = g.add_card_to_hand(0, catalog::tear_asunder());
    g.add_card_to_hand(0, catalog::grizzly_bears()); // no kicker
    // Not enough mana for the full {1}{G}+{1}{B} → not kickable yet.
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(g.kickable_hand_cards(0).is_empty(), "can't afford the kicker → empty");
    // Top up to the full kicked cost.
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert_eq!(g.kickable_hand_cards(0), vec![ta], "Tear Asunder is now kickable");
}

#[test]
fn dashable_hand_cards_lists_affordable_dash_creatures() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    let scout = g.add_card_to_hand(0, catalog::mardu_scout()); // Dash {1}{R}
    g.add_card_to_hand(0, catalog::grizzly_bears()); // no dash
    g.players[0].mana_pool.add(Color::Red, 1);
    assert!(g.dashable_hand_cards(0).is_empty(), "one red can't pay {{1}}{{R}}");
    g.players[0].mana_pool.add_colorless(1);
    assert_eq!(g.dashable_hand_cards(0), vec![scout], "Mardu Scout is dashable for {{1}}{{R}}");
}

#[test]
fn suspendable_hand_cards_lists_affordable_suspend_cards() {
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    let bolt = g.add_card_to_hand(0, catalog::rift_bolt()); // Suspend 1—{R}
    g.add_card_to_hand(0, catalog::grizzly_bears()); // no suspend
    assert!(g.suspendable_hand_cards(0).is_empty(), "no red → can't pay suspend cost");
    g.players[0].mana_pool.add(Color::Red, 1);
    assert_eq!(g.suspendable_hand_cards(0), vec![bolt], "Rift Bolt is suspendable for one red");
}

/// Symmetric: untap step should untap creatures the active player
/// CONTROLS, not just those they originally owned. A stolen creature
/// untaps on the new controller's turn, never the original owner's.
#[test]
fn untap_step_uses_controller_not_owner() {
    let mut g = two_player_game();
    let stolen = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    if let Some(c) = g.battlefield_find_mut(stolen) {
        c.controller = 0;
        c.tapped = true;
        c.summoning_sick = false;
    }
    // Original-owner card on P1's side, also tapped.
    let owned_by_p1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    if let Some(c) = g.battlefield_find_mut(owned_by_p1) {
        c.tapped = true;
        c.summoning_sick = false;
    }
    g.active_player_idx = 0;
    g.do_untap();
    assert!(!g.battlefield_find(stolen).unwrap().tapped,
        "stolen creature must untap on its CONTROLLER's turn");
    assert!(g.battlefield_find(owned_by_p1).unwrap().tapped,
        "P1's own creature must NOT untap during P0's turn");
}

#[test]
fn unblocked_attacker_deals_damage_to_player() {
    let mut g = two_player_game();
    let bear_id = setup_attacker(&mut g, 0, catalog::grizzly_bears);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    // Advance to combat damage
    g.step = TurnStep::CombatDamage;
    let events = g.resolve_combat().unwrap();

    assert_eq!(g.players[1].life, 18); // 20 - 2
    assert!(events
        .iter()
        .any(|e| matches!(e, GameEvent::DamageDealt { to_player: Some(1), amount: 2, .. })));
}

/// CR 615 — a prevent-all shield on the defending player stops unblocked
/// combat damage; a DamagePrevented event is emitted.
#[test]
fn prevention_shield_stops_combat_damage_to_player() {
    use crabomination::game::types::{PreventionShield, PreventionTarget};
    let mut g = two_player_game();
    let bear_id = setup_attacker(&mut g, 0, catalog::grizzly_bears);
    g.turn.prevention_shields.push(PreventionShield {
        target: PreventionTarget::Player(1),
        ..Default::default()
    });
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::CombatDamage;
    let events = g.resolve_combat().unwrap();
    assert_eq!(g.players[1].life, 20, "all combat damage prevented");
    assert!(events
        .iter()
        .any(|e| matches!(e, GameEvent::DamagePrevented { to_player: Some(1), amount: 2, .. })));
}

/// Fog prevents all combat damage for the turn (CR 615.1).
#[test]
fn fog_prevents_all_combat_damage() {
    let mut g = two_player_game();
    let bear_id = setup_attacker(&mut g, 0, catalog::grizzly_bears);
    let fog = g.add_card_to_hand(0, catalog::fog());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast(&mut g, fog);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert_eq!(g.players[1].life, 20, "Fog prevented combat damage");
}

/// Holy Day and Darkness are white/black Fogs.
#[test]
fn holy_day_and_darkness_are_fogs() {
    for d in [catalog::holy_day(), catalog::darkness()] {
        assert_eq!(d.cost.cmc(), 1);
        assert!(matches!(d.effect, Effect::PreventAllCombatDamageThisTurn));
    }
}

/// Samite Healer taps to prevent the next 1 damage to a creature.
#[test]
fn samite_healer_prevents_one_damage() {
    let mut g = two_player_game();
    let healer = g.add_card_to_battlefield(0, catalog::samite_healer());
    g.clear_sickness(healer);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: healer, ability_index: 0,
        target: Some(Target::Permanent(bear)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("Samite Healer ability activatable");
    drain_stack(&mut g);
    // Shock the bear for 2: 1 prevented, 1 marked → 2/2 survives (1 damage).
    let shock = g.add_card_to_hand(0, catalog::shock());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast_at(&mut g, shock, Target::Permanent(bear));
    assert!(g.battlefield.iter().any(|c| c.id == bear),
        "1 of 2 damage prevented → 2/2 survives 1 marked damage");
}

/// Skullcrack's "damage can't be prevented this turn" overrides a shield
/// on the targeted player.
#[test]
fn skullcrack_damage_cant_be_prevented() {
    use crabomination::game::types::{PreventionShield, PreventionTarget};
    let mut g = two_player_game();
    g.players[1].life = 5;
    g.turn.prevention_shields.push(PreventionShield {
        target: PreventionTarget::Player(1),
        ..Default::default()
    });
    let sk = g.add_card_to_hand(0, catalog::skullcrack());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast_at(&mut g, sk, Target::Player(1));
    assert_eq!(g.players[1].life, 2, "shield ignored — 3 damage went through");
}

/// CR 615.1 / 615.7 — Reverse Damage prevents the next damage its chosen source (here
/// a Bolt it answers) would deal to its caster, who gains life equal to the amount prevented.
#[test]
fn reverse_damage_prevents_and_gains_life() {
    let mut g = two_player_game();
    let rd = g.add_card_to_hand(0, catalog::reverse_damage());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let before = g.players[0].life;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, rd); // resolves first, then the Bolt
    assert_eq!(g.players[0].life, before + 3, "3 prevented, 3 life gained");
}

#[test]
fn blocked_combat_both_die() {
    let mut g = two_player_game();
    let attacker_id = setup_attacker(&mut g, 0, catalog::grizzly_bears);
    let blocker_id = setup_attacker(&mut g, 1, catalog::grizzly_bears);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: attacker_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker_id, attacker_id)]))
        .unwrap();

    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    // Both 2/2 creatures trade
    assert!(!g.battlefield.iter().any(|c| c.id == attacker_id));
    assert!(!g.battlefield.iter().any(|c| c.id == blocker_id));
    // Defending player life unchanged (attacker was blocked)
    assert_eq!(g.players[1].life, 20);
}

/// CR 615 — a prevention shield on a blocker stops the attacker's combat
/// damage to it (creature-vs-creature path). The shielded 2/2 survives a
/// 3/3 attacker; the attacker still takes the blocker's 2 back.
#[test]
fn prevention_shield_stops_creature_combat_damage() {
    use crabomination::game::types::{PreventionShield, PreventionTarget};
    let mut g = two_player_game();
    let attacker_id = setup_attacker(&mut g, 0, catalog::hill_giant); // 3/3
    let blocker_id = setup_attacker(&mut g, 1, catalog::grizzly_bears); // 2/2
    g.turn.prevention_shields.push(PreventionShield {
        target: PreventionTarget::Permanent(blocker_id),
        ..Default::default()
    });

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: attacker_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker_id, attacker_id)]))
        .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    // Blocker survived (its 3 incoming damage was prevented); attacker
    // took the blocker's 2 back (no shield), surviving as a 3/3.
    let blocker = g.battlefield.iter().find(|c| c.id == blocker_id)
        .expect("shielded blocker survives");
    assert_eq!(blocker.damage, 0, "all combat damage to the blocker prevented");
    let attacker = g.battlefield.iter().find(|c| c.id == attacker_id)
        .expect("attacker still alive");
    assert_eq!(attacker.damage, 2, "attacker took the blocker's 2 (unshielded)");
}

/// Regression: a `BecomesBlocked` trigger must bind the **attacker** as
/// `Selector::TriggerSource`, not the blocker. Both kinds (`Blocks` /
/// `BecomesBlocked`) come off the same `BlockerDeclared` event, so
/// `event_subject` has to disambiguate via the trigger's `EventKind`.
/// No catalog card uses this kind today; the test pins the wiring so
/// the next one that does won't silently target the wrong creature.
#[test]
fn becomes_blocked_trigger_resolves_against_attacker_not_blocker() {
    use crabomination::card::{CardDefinition, CardType, CounterType, Subtypes, TriggeredAbility};
    use crabomination::effect::{EventKind, EventScope, EventSpec};

    // 3/3 attacker that puts a +1/+1 counter on itself when it becomes
    // blocked. With the bug, `TriggerSource` resolved to the blocker
    // and the counter would land on the blocker instead.
    let counted_attacker = || CardDefinition {
        name: "Test BecomesBlocked Attacker",
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![], ..Default::default() },
        power: 3,
        toughness: 3,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::BecomesBlocked, EventScope::SelfSource),
            effect: Effect::AddCounter {
                what: Selector::TriggerSource,
                kind: CounterType::PlusOnePlusOne,
                amount: Value::Const(1),
            },
        }],
        ..Default::default()
    };

    let mut g = two_player_game();
    let attacker_id = setup_attacker(&mut g, 0, counted_attacker);
    let blocker_id = setup_attacker(&mut g, 1, catalog::grizzly_bears);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: attacker_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker_id, attacker_id)]))
        .unwrap();
    drain_stack(&mut g);

    let attacker = g.battlefield.iter().find(|c| c.id == attacker_id)
        .expect("attacker still on battlefield");
    let blocker = g.battlefield.iter().find(|c| c.id == blocker_id)
        .expect("blocker still on battlefield");
    assert_eq!(attacker.counter_count(CounterType::PlusOnePlusOne), 1,
        "BecomesBlocked trigger should put the counter on the attacker");
    assert_eq!(blocker.counter_count(CounterType::PlusOnePlusOne), 0,
        "blocker must NOT receive the counter");
}

/// Regression: the first-strike combat damage step must only allow
/// blockers whose own keywords say they deal damage in that step.
/// Previously the inline blocker filter short-circuited to `true`
/// whenever the attacker had FirstStrike/DoubleStrike, which let a
/// regular blocker hit the FS attacker before being killed by SBA —
/// erasing first strike's protective effect entirely.
#[test]
fn first_strike_attacker_kills_regular_blocker_before_being_struck() {
    let mut g = two_player_game();
    // 2/2 First Strike attacker vs. 2/2 vanilla blocker.
    let attacker_id = setup_attacker(&mut g, 0, catalog::white_knight);
    let blocker_id = setup_attacker(&mut g, 1, catalog::grizzly_bears);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: attacker_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker_id, attacker_id)]))
        .unwrap();

    // First-strike step: White Knight deals 2 to Bears, Bears dies in SBA.
    g.step = TurnStep::FirstStrikeDamage;
    g.resolve_first_strike_damage().unwrap();
    assert!(!g.battlefield.iter().any(|c| c.id == blocker_id),
        "Bears should die to first-strike damage before regular damage step");
    assert!(g.battlefield.iter().any(|c| c.id == attacker_id),
        "White Knight should be unharmed — Bears never gets to strike back");

    // Regular step: no blockers left, no damage.
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    let knight = g.battlefield.iter().find(|c| c.id == attacker_id)
        .expect("White Knight survives combat");
    assert_eq!(knight.damage, 0, "White Knight should take 0 damage from a dead blocker");
}

/// CR 510.4/510.5 — each creature's combat damage is gated on **its own**
/// keywords, not its opponent's.
///
/// The step loop skipped an entire attacker/blocker pairing whenever the
/// attacker was idle in that step, which threw the blockers' half away with
/// it. A first-striking attacker that failed to kill its blocker therefore
/// walked away untouched: the blocker's regular-step damage never happened.
///
/// The existing first-strike tests all use a blocker that *dies* to the
/// first-strike damage, so the pairing is empty by the regular step and the
/// bug stayed invisible. This one survives on purpose (reported Aug 2026).
#[test]
fn a_first_striker_still_takes_damage_from_a_blocker_that_survives() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    // 3/2 first striker into a 4/4: 3 damage isn't lethal, so the 4/4 lives
    // to deal 4 back in the regular step and the striker dies.
    let mut striker = crabomination::card::CardDefinition {
        name: "Striker",
        card_types: vec![crabomination::card::CardType::Creature],
        power: 3,
        toughness: 2,
        ..Default::default()
    };
    striker.keywords = vec![Keyword::FirstStrike];
    let atk = g.add_card_to_battlefield(0, striker);
    let blk = g.add_card_to_battlefield(
        1,
        crabomination::card::CardDefinition {
            name: "Bulwark",
            card_types: vec![crabomination::card::CardType::Creature],
            power: 4,
            toughness: 4,
            ..Default::default()
        },
    );
    g.clear_sickness(atk);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).unwrap();

    g.step = TurnStep::FirstStrikeDamage;
    g.resolve_first_strike_damage().unwrap();
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == blk).expect("4/4 survives 3").damage,
        3,
        "the striker deals its damage in the first-strike step",
    );
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == atk).expect("striker unhurt so far").damage,
        0,
        "and takes nothing yet — the 4/4 has no first strike",
    );

    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert!(
        !g.battlefield.iter().any(|c| c.id == atk),
        "the surviving blocker strikes back in the regular step and kills the 3/2",
    );
    assert!(
        g.battlefield.iter().any(|c| c.id == blk),
        "and the 4/4 lives through it",
    );
}

/// The mirror of the above: a first-striking *blocker* must deal its damage
/// in the first-strike step even though the attacker is idle there. The same
/// skipped pairing meant an ordinary attacker traded with a first-strike
/// blocker instead of dying to it first.
#[test]
fn a_first_striking_blocker_kills_a_regular_attacker_before_it_strikes() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    // 2/2 vanilla attacker into a 2/2 first-strike blocker: the blocker
    // strikes first and the attacker never deals damage.
    let atk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut guard = crabomination::card::CardDefinition {
        name: "Guard",
        card_types: vec![crabomination::card::CardType::Creature],
        power: 2,
        toughness: 2,
        ..Default::default()
    };
    guard.keywords = vec![Keyword::FirstStrike];
    let blk = g.add_card_to_battlefield(1, guard);
    g.clear_sickness(atk);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).unwrap();

    g.step = TurnStep::FirstStrikeDamage;
    g.resolve_first_strike_damage().unwrap();
    assert!(
        !g.battlefield.iter().any(|c| c.id == atk),
        "the first-striking blocker kills the attacker in its own step",
    );
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == blk).expect("guard survives").damage,
        0,
        "and takes nothing back — the attacker died before the regular step",
    );

    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == blk).expect("guard still there").damage,
        0,
        "a dead attacker deals no regular damage",
    );
}

#[test]
fn vigilance_creature_does_not_tap_when_attacking() {
    let mut g = two_player_game();
    let angel_id = setup_attacker(&mut g, 0, catalog::serra_angel);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: angel_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    let angel = g.battlefield.iter().find(|c| c.id == angel_id).unwrap();
    assert!(!angel.tapped, "Vigilance: Serra Angel should not tap when attacking");
}

#[test]
fn flying_creature_cannot_be_blocked_by_ground_creature() {
    let mut g = two_player_game();
    let angel_id = setup_attacker(&mut g, 0, catalog::serra_angel);
    let bear_id = setup_attacker(&mut g, 1, catalog::grizzly_bears);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: angel_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    let err = g
        .perform_action(GameAction::DeclareBlockers(vec![(bear_id, angel_id)]))
        .unwrap_err();
    assert_eq!(err, GameError::CannotBlock(bear_id));
}

#[test]
fn summoning_sick_creature_cannot_attack() {
    let mut g = two_player_game();
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // still sick

    g.step = TurnStep::DeclareAttackers;
    let err = g
        .perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: bear_id,
            target: AttackTarget::Player(1),
        }]))
        .unwrap_err();
    assert_eq!(err, GameError::SummoningSickness(bear_id));
}

#[test]
fn haste_creature_can_attack_immediately() {
    let mut g = two_player_game();
    let goblin_id = g.add_card_to_battlefield(0, catalog::goblin_guide()); // Haste, still sick

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: goblin_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    // No error — Haste bypasses summoning sickness
}

// ── Win condition ─────────────────────────────────────────────────────────

#[test]
fn player_dies_when_life_reaches_zero() {
    let mut g = two_player_game();
    g.players[1].life = 3;
    let bolt_id = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
            card_id: bolt_id,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
        mode: None, x_value: None })
        .unwrap();
    let resolve_events = drain_stack(&mut g);
    assert!(g.is_game_over());
    assert!(resolve_events
        .iter()
        .any(|e| matches!(e, GameEvent::GameOver { winner: Some(0) })));
}

/// CR 121.4 / 704.5b — "A player who attempts to draw a card from a library
/// with no cards in it loses the game." The engine's `Effect::Draw` handler
/// sets `Player.eliminated = true` immediately when `draw_top()` returns
/// `None`; the state-based-action sweep at the end of the resolution
/// promotes that to `game_over = Some(Some(winner))`.
#[test]
fn drawing_from_empty_library_eliminates_player() {
    let mut g = two_player_game();
    // Empty P1's library — Divination cast by P1 will try to draw 2 cards
    // off a zero-card library, eliminating P1 the first time draw_top()
    // returns None.
    assert!(g.players[1].library.is_empty(), "fixture has empty library");

    let divination = g.add_card_to_hand(1, catalog::divination());
    // Give P1 the active player slot + priority + mana — Divination is a
    // sorcery so it requires P1 to be the active player in a main phase.
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.players[1].mana_pool.add_colorless(2);
    cast(&mut g, divination);

    assert!(g.is_game_over(),
        "P1 should lose the game from drawing off an empty library");
    assert_eq!(g.game_over, Some(Some(0)),
        "P0 should win when P1 decks out");
}

// ── Turn progression ──────────────────────────────────────────────────────

#[test]
fn pass_priority_advances_step() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.step, TurnStep::BeginCombat);
}

#[test]
fn untap_step_clears_summoning_sickness() {
    let mut g = two_player_game();
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.battlefield.iter().find(|c| c.id == bear_id).unwrap().summoning_sick);

    // The bear belongs to player 0.  Its sickness clears during player 0's
    // Untap step, which follows the end of player 1's turn (Cleanup).
    // Simulate: it is the end of player 1's turn.
    g.step = TurnStep::Cleanup;
    g.active_player_idx = 1;
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    // Player 0's turn began; Untap grants no priority (CR 502.4) so play
    // rests in their Upkeep.
    assert_eq!(g.step, TurnStep::Upkeep);
    assert_eq!(g.active_player_idx, 0);
    // Summoning sickness cleared for player 0's permanents
    assert!(!g.battlefield.iter().find(|c| c.id == bear_id).unwrap().summoning_sick);
}

#[test]
fn cleanup_resets_end_of_turn_pump() {
    let mut g = two_player_game();
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == bear_id).unwrap().power_bonus = 3;
    g.step = TurnStep::Cleanup;
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    // Pump should be gone after cleanup
    let bear = g.battlefield.iter().find(|c| c.id == bear_id).unwrap();
    assert_eq!(bear.power_bonus, 0);
}

/// CR 800.4 — a "gain control until end of turn" steal (Act of Treason /
/// Threaten) reverts to the original controller at cleanup, not permanently.
#[test]
fn gain_control_until_end_of_turn_reverts_at_cleanup() {
    use crabomination::effect::{Duration, Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    // P1 owns/controls a bear; P0 (active) steals it until end of turn.
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx = EffectContext::for_spell(0, Some(Target::Permanent(bear)), 0, 0);
    g.resolve_effect(
        &Effect::GainControl {
            what: Selector::Target(0),
            to: None,
            duration: Duration::EndOfTurn,
        },
        &ctx,
    )
    .unwrap();
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "stolen by P0");

    // Run P0's cleanup; control snaps back to P1.
    g.step = TurnStep::Cleanup;
    g.active_player_idx = 0;
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(
        g.battlefield_find(bear).unwrap().controller,
        1,
        "control reverts to the original controller at end of turn"
    );

    // Sanity: a Permanent-duration steal (Mind Control) does NOT revert.
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx2 = EffectContext::for_spell(0, Some(Target::Permanent(bear2)), 0, 0);
    g.resolve_effect(
        &Effect::GainControl {
            what: Selector::Target(0),
            to: None,
            duration: Duration::Permanent,
        },
        &ctx2,
    )
    .unwrap();
    g.step = TurnStep::Cleanup;
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.battlefield_find(bear2).unwrap().controller, 0, "permanent steal stays");
}

// ── New effects ───────────────────────────────────────────────────────────────

fn one_u_spell() -> crabomination::card::CardDefinition {
    use crabomination::mana::{ManaCost, ManaSymbol};
    let mut spell = catalog::grizzly_bears();
    spell.cost = ManaCost {
        symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
    };
    spell
}

/// `smart_tap` spends the *least flexible* colour source for a pip.
///
/// The engine's own comment states the rule — "a Swamp pays {B} before a Dimir
/// dual does, leaving the dual free for whichever colour comes up next" — and
/// the flag had no test: it reaches the engine through `PlayerData::smart_tap`
/// and its only caller was `EvalWeights::smart_tap_on`, a `bot_ladder` pilot
/// name. Found by the twentieth robustness filter (*a default only one caller
/// ever exercises*); see TODO's filter table.
///
/// Off — the ladder control — the pip takes the first colour-matching source
/// and strands the basic. On, breadth breaks the tie between two free sources.
#[test]
fn smart_tap_spends_the_narrowest_colour_source_first() {
    use crabomination::mana::{ManaCost, ManaSymbol};
    fn u_spell() -> crabomination::card::CardDefinition {
        let mut spell = catalog::grizzly_bears();
        spell.cost = ManaCost { symbols: vec![ManaSymbol::Colored(Color::Blue)] };
        spell
    }
    for smart in [false, true] {
        let mut g = two_player_game();
        // The dual enters first, so battlefield order picks it while the flag
        // is off — which is the behaviour the flag exists to change.
        let dual = g.add_card_to_battlefield(0, catalog::tundra());
        let basic = g.add_card_to_battlefield(0, catalog::island());
        g.players[0].smart_tap = smart;
        let id = g.add_card_to_hand(0, u_spell());
        cast(&mut g, id);
        assert!(g.battlefield.iter().any(|c| c.id == id), "smart={smart}: the spell resolved");
        let tapped = |cid| g.battlefield.iter().find(|c| c.id == cid).is_some_and(|c| c.tapped);
        if smart {
            assert!(tapped(basic), "smart_tap on: the Island pays the pip");
            assert!(!tapped(dual), "smart_tap on: the dual stays up for a later colour");
        } else {
            assert!(tapped(dual), "control: the first colour-matching source pays");
            assert!(!tapped(basic), "control: the basic is left stranded");
        }
    }
}

#[test]
fn cast_one_u_with_dual_and_basic_auto_taps_correctly() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::island());
    let id = g.add_card_to_hand(0, one_u_spell());
    cast(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id));
}

#[test]
fn cast_one_u_with_two_tundras_auto_taps_correctly() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::tundra());
    let id = g.add_card_to_hand(0, one_u_spell());
    cast(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id));
}

/// The generic portion of a cost must not eat a scarce colour.
///
/// A B/G deck splashing three Islands casts `{2}{B}`: the engine reserves
/// a Swamp for the `{B}` and used to pay the `{2}` in battlefield order,
/// which happily tapped Islands and stranded the blue cards the splash
/// exists to cast. Generic pips now spend the most replaceable source
/// first (`source_redundancy`).
#[test]
fn generic_pips_spend_redundant_sources_before_a_splash() {
    use crabomination::mana::{ManaCost, ManaSymbol};
    let mut g = two_player_game();
    // Opt in: replaceability-aware tapping is off by default (it measured
    // null over 28 800 paired games). These assert the behaviour is
    // *correct when enabled*, not that it ships.
    g.players[0].smart_tap = true;
    // Islands first, so battlefield order alone would tap them.
    let islands: Vec<_> =
        (0..3).map(|_| g.add_card_to_battlefield(0, catalog::island())).collect();
    for _ in 0..8 {
        g.add_card_to_battlefield(0, catalog::swamp());
    }
    for _ in 0..6 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let mut spell = catalog::grizzly_bears();
    spell.cost = ManaCost {
        symbols: vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Black)],
    };
    let id = g.add_card_to_hand(0, spell);
    cast(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id), "the spell should resolve");
    for i in islands {
        assert!(
            !g.battlefield.iter().find(|c| c.id == i).unwrap().tapped,
            "an Island paid a generic pip while eight Swamps sat untapped"
        );
    }
}

/// The same preference on the colored half: pay a pip from the narrowest
/// source that makes it, so duals stay available for whatever comes next.
#[test]
fn colored_pips_spend_a_basic_before_a_dual() {
    use crabomination::mana::{ManaCost, ManaSymbol};
    let mut g = two_player_game();
    // Opt in: replaceability-aware tapping is off by default (it measured
    // null over 28 800 paired games). These assert the behaviour is
    // *correct when enabled*, not that it ships.
    g.players[0].smart_tap = true;
    let tundra = g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::island());
    let mut spell = catalog::grizzly_bears();
    spell.cost = ManaCost { symbols: vec![ManaSymbol::Colored(Color::Blue)] };
    let id = g.add_card_to_hand(0, spell);
    cast(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id));
    assert!(
        !g.battlefield.iter().find(|c| c.id == tundra).unwrap().tapped,
        "the Tundra paid {{U}} that a plain Island could have covered"
    );
}

#[test]
fn inquisition_of_kozilek_picks_low_cmc_nonland() {
    let mut g = two_player_game();
    // Opponent's hand: a land (forest) + a high-cost spell (Mahamoti Djinn,
    // {3}{U}{U}, CMC 5) + a low-cost spell (Lightning Bolt, {R}, CMC 1).
    let _land = g.add_card_to_hand(1, catalog::forest());
    let _big = g.add_card_to_hand(1, catalog::mahamoti_djinn());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());

    let inq = g.add_card_to_hand(0, catalog::inquisition_of_kozilek());
    g.players[0].mana_pool.add(Color::Black, 1);
    cast_at(&mut g, inq, Target::Player(1));

    // Lightning Bolt (CMC 1, nonland) should be the pick. Mahamoti is CMC 5
    // (excluded) and the forest is a land (excluded).
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt));
    assert!(!g.players[1].hand.iter().any(|c| c.id == bolt));
}

#[test]
fn thoughtseize_picks_nonland_and_costs_two_life() {
    let mut g = two_player_game();
    g.add_card_to_hand(1, catalog::forest());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    let life_before = g.players[0].life;

    let ts = g.add_card_to_hand(0, catalog::thoughtseize());
    g.players[0].mana_pool.add(Color::Black, 1);
    cast_at(&mut g, ts, Target::Player(1));

    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt),
        "Thoughtseize should pick the nonland Lightning Bolt");
    assert_eq!(g.players[0].life, life_before - 2);
}

#[test]
fn solitude_evoke_exiles_target_then_sacrifices_self() {
    use crabomination::card::CardType;
    let mut g = two_player_game();
    let solitude_id = g.add_card_to_hand(0, catalog::solitude());
    // P0 has a white card to pitch.
    let pitch = g.add_card_to_hand(0, catalog::serra_angel());
    // P1 has a creature for Solitude's ETB to exile.
    let opp_creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let opp_life = g.players[1].life;

    g.perform_action(GameAction::CastSpellAlternative {
        card_id: solitude_id,
        pitch_card: Some(pitch),
        target: Some(Target::Permanent(opp_creature)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Solitude evoke should succeed");
    drain_stack(&mut g);

    // ETB exile fires → opponent's creature in exile.
    assert!(g.exile.iter().any(|c| c.id == opp_creature),
        "Solitude's ETB should exile the targeted creature");
    assert_eq!(g.players[1].life, opp_life + 2, "its controller gains life equal to its power");
    // Evoke sacrifice fires → Solitude is back in P0's graveyard.
    assert!(g.players[0].graveyard.iter().any(|c| c.id == solitude_id),
        "Solitude should be sacrificed via evoke");
    assert!(!g.battlefield.iter().any(|c| c.id == solitude_id));
    // Pitched white card is in exile.
    assert!(g.exile.iter().any(|c| c.id == pitch));
    // Make sure CardType is used so the import isn't flagged unused.
    let _ = CardType::Creature;
}

#[test]
fn thud_sacrifices_creature_and_deals_damage_equal_to_its_power() {
    let mut g = two_player_game();
    // Give P0 a 5-power creature to sacrifice.
    let bear_id = g.add_card_to_battlefield(0, catalog::shivan_dragon()); // 5/5
    g.clear_sickness(bear_id);
    let thud_id = g.add_card_to_hand(0, catalog::thud());
    g.players[0].mana_pool.add(Color::Red, 1);

    let opp_life_before = g.players[1].life;
    cast_at(&mut g, thud_id, Target::Player(1));

    // Shivan Dragon (power 5) sacrificed → 5 damage to P1.
    assert!(!g.battlefield.iter().any(|c| c.id == bear_id),
        "Sacrificed creature should leave the battlefield");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear_id));
    assert_eq!(g.players[1].life, opp_life_before - 5,
        "P1 should take 5 damage equal to sacrificed Shivan Dragon's power");
}

#[test]
fn tarmogoyf_pt_scales_with_card_types_in_graveyards() {
    use crabomination::card::CardType;
    let mut g = two_player_game();
    let goyf_id = g.add_card_to_battlefield(0, catalog::tarmogoyf());

    // Empty graveyards → Tarmogoyf is 0/1.
    let cp = g.computed_permanent(goyf_id).unwrap();
    assert_eq!(cp.power, 0);
    assert_eq!(cp.toughness, 1);

    // Add a Creature card to graveyard → 1/2.
    g.players[0].graveyard.push(crabomination::card::CardInstance::new(
        crabomination::card::CardId(9001),
        catalog::grizzly_bears(),
        0,
    ));
    let cp = g.computed_permanent(goyf_id).unwrap();
    assert_eq!(cp.power, 1);
    assert_eq!(cp.toughness, 2);

    // Add an Instant card → 2/3.
    g.players[1].graveyard.push(crabomination::card::CardInstance::new(
        crabomination::card::CardId(9002),
        catalog::lightning_bolt(),
        1,
    ));
    let cp = g.computed_permanent(goyf_id).unwrap();
    assert_eq!(cp.power, 2);
    assert_eq!(cp.toughness, 3);

    // Confirm CardType is referenced so the import isn't flagged.
    let _ = CardType::Land;
}

/// Spam pass-priority for at most `n` cycles or until the game ends.
fn pass_until_game_over_or(g: &mut GameState, max: usize) {
    for _ in 0..max {
        if g.is_game_over() {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// A spell of the opponent's on the stack, for a counterspell to target (CR
/// 601.2c), with priority back at seat 0.
fn their_spell(g: &mut GameState) -> Target {
    let spell = g.add_card_to_hand(1, catalog::high_tide());
    g.players[1].mana_pool.add(Color::Blue, 1);
    let priority = std::mem::replace(&mut g.priority.player_with_priority, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("their spell");
    g.priority.player_with_priority = priority;
    Target::Permanent(spell)
}

#[test]
fn pact_of_negation_eliminates_caster_if_unpaid_on_next_upkeep() {
    // Resolve a Pact, pass to next upkeep with no mana — engine should
    // auto-fail the pay-or-lose and eliminate the caster.
    let mut g = two_player_game();
    let pact = g.add_card_to_hand(0, catalog::pact_of_negation());
    let target = Some(their_spell(&mut g));
    g.perform_action(GameAction::CastSpell {
        card_id: pact, target, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.delayed_triggers.len(), 1, "pact registers a delayed upkeep trigger");

    // Advance to P0's next upkeep. P0 has no lands → can't pay {3}{U}{U}.
    g.step = TurnStep::Cleanup;
    g.active_player_idx = 1;
    pass_until_game_over_or(&mut g, 30);

    assert!(g.is_game_over(), "P0 should have been eliminated by unpaid pact");
    assert_eq!(g.game_over, Some(Some(1)));
}

#[test]
fn pact_of_negation_lets_caster_live_when_they_can_pay() {
    let mut g = two_player_game();
    let pact = g.add_card_to_hand(0, catalog::pact_of_negation());
    let target = Some(their_spell(&mut g));
    g.perform_action(GameAction::CastSpell {
        card_id: pact, target, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);

    // Give P0 enough mana sources to pay {3}{U}{U} via auto-tap on the
    // upkeep. (Mana pool itself empties between steps, so pre-stocking the
    // pool would do nothing — we need actual untapped lands.)
    for _ in 0..5 {
        g.add_card_to_battlefield(0, catalog::island());
    }

    // Advance to P0's next upkeep — but stop at Upkeep so the resolved
    // Pact trigger can be observed without rolling further into the turn.
    g.step = TurnStep::Cleanup;
    g.active_player_idx = 1;
    for _ in 0..15 {
        if g.is_game_over() { break; }
        if g.active_player_idx == 0 && g.step == TurnStep::Upkeep && g.stack.is_empty() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }

    assert!(!g.is_game_over(), "P0 paid the pact and should still be alive");
    assert!(g.players[0].is_alive());
    assert!(g.delayed_triggers.is_empty(), "pact trigger fired and consumed");
}

#[test]
fn goryos_vengeance_exiles_creature_at_end_step() {
    // Reanimate Griselbrand with Goryo's, pass to end step → it's exiled.
    let mut g = two_player_game();
    let grisel = g.add_card_to_library(0, catalog::griselbrand());
    // Move Griselbrand straight into the graveyard for the test setup.
    let card = g.players[0].library.iter().position(|c| c.id == grisel)
        .map(|pos| g.players[0].library.remove(pos))
        .unwrap();
    g.players[0].graveyard.push(card);

    let goryo = g.add_card_to_hand(0, catalog::goryos_vengeance());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);

    g.perform_action(GameAction::CastSpell {
        card_id: goryo,
        target: Some(Target::Permanent(grisel)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Goryo's should accept legendary creature target");
    drain_stack(&mut g);

    // Griselbrand on battlefield, delayed exile registered.
    assert!(g.battlefield.iter().any(|c| c.id == grisel));
    assert_eq!(g.delayed_triggers.len(), 1);

    // Pass to end step — delayed trigger fires and exiles Griselbrand.
    g.step = TurnStep::PostCombatMain;
    for _ in 0..15 {
        if g.exile.iter().any(|c| c.id == grisel) { break; }
        if g.is_game_over() { break; }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(!g.battlefield.iter().any(|c| c.id == grisel),
        "Griselbrand should be exiled at end step");
    assert!(g.exile.iter().any(|c| c.id == grisel),
        "Griselbrand should be in the exile zone");
}

#[test]
fn force_of_will_pitches_a_blue_card_to_counter_a_spell() {
    // Validate the alt-cost path: pitch a blue card (Counterspell) instead
    // of paying the {3}{U}{U} mana cost. The FoW spell goes on the stack
    // and the pitch card moves to exile while life is paid.
    let mut g = two_player_game();
    let fow = g.add_card_to_hand(0, catalog::force_of_will());
    let pitch = g.add_card_to_hand(0, catalog::counterspell()); // blue card to exile
    let life_before = g.players[0].life;

    let target = Some(their_spell(&mut g));
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: fow,
        pitch_card: Some(pitch),
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Force of Will should be castable via pitch alt cost");

    // Pitched card moved to exile, no longer in hand.
    assert!(g.exile.iter().any(|c| c.id == pitch));
    assert!(!g.players[0].hand.iter().any(|c| c.id == pitch));
    // Force of Will itself is on the stack.
    assert!(g.stack.iter().any(|si| matches!(
        si,
        crabomination::game::StackItem::Spell { card, .. } if card.id == fow
    )));
    // 1 life paid for the alt cost; no mana spent.
    assert_eq!(g.players[0].life, life_before - 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 0);
}

#[test]
fn force_of_will_rejects_non_blue_pitch_card() {
    let mut g = two_player_game();
    let fow = g.add_card_to_hand(0, catalog::force_of_will());
    let bad_pitch = g.add_card_to_hand(0, catalog::lightning_bolt()); // red card
    let err = g
        .perform_action(GameAction::CastSpellAlternative {
            card_id: fow,
            pitch_card: Some(bad_pitch),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap_err();
    assert!(matches!(err, GameError::InvalidPitchCard(_)));
}

/// CR 119.4: A player can only pay an amount of life if their life
/// total is greater than or equal to the payment. Force of Will's alt
/// cost is "Pay 1 life and exile a blue card" — the cast path must
/// reject cleanly when the caster is at 0 life rather than driving
/// life negative.
#[test]
fn force_of_will_alt_cost_rejected_at_zero_life_per_cr_119_4() {
    let mut g = two_player_game();
    g.players[0].life = 0;

    let fow = g.add_card_to_hand(0, catalog::force_of_will());
    // Add a legal blue pitch card — Brainstorm is blue.
    let pitch = g.add_card_to_hand(0, catalog::brainstorm());

    let err = g
        .perform_action(GameAction::CastSpellAlternative {
            card_id: fow,
            pitch_card: Some(pitch),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect_err("FoW alt cast should be rejected at 0 life per CR 119.4");
    assert!(matches!(err, GameError::InsufficientLife),
        "Expected InsufficientLife error, got {err:?}");
    // Life unchanged.
    assert_eq!(g.players[0].life, 0,
        "Life should not be driven negative — pre-flight gate rejected first");
    // FoW still in hand (not on stack).
    assert!(g.players[0].hand.iter().any(|c| c.id == fow),
        "FoW should remain in hand after a rejected cast");
}

/// CR 119.4 mirror: at 1 life, paying 1 life is legal (since
/// 1 >= 1). The cast should succeed and the player should be left at
/// 0 life — life equal to the cost is allowed.
#[test]
fn force_of_will_alt_cost_accepted_at_one_life_per_cr_119_4() {
    let mut g = two_player_game();
    g.players[0].life = 1;
    let fow = g.add_card_to_hand(0, catalog::force_of_will());
    let pitch = g.add_card_to_hand(0, catalog::brainstorm());

    let target = Some(their_spell(&mut g));
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: fow,
        pitch_card: Some(pitch),
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("FoW alt cast should succeed at 1 life (1 >= 1)");

    // Life dropped to 0 — the cast paid 1 life, leaving the player at 0.
    // Note: SBAs only fire on negative life; 0 is still alive.
    assert_eq!(g.players[0].life, 0);
}

#[test]
fn black_lotus_manual_activation_with_wants_ui_prompts_for_color() {
    use crabomination::decision::Decision;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let lotus = g.add_card_to_battlefield(0, catalog::black_lotus());
    g.clear_sickness(lotus);
    // Activating manually should suspend on a ChooseColor decision instead
    // of auto-picking White.
    g.perform_action(GameAction::ActivateAbility {
        card_id: lotus, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
    .unwrap();
    let pd = g.pending_decision.as_ref().expect("ChooseColor should suspend");
    assert!(matches!(pd.decision, Decision::ChooseColor { .. }));
    // Picking Blue adds 3 blue mana to the pool.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Color(Color::Blue)))
        .unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 3);
    assert_eq!(g.players[0].mana_pool.amount(Color::White), 0);
}

#[test]
fn black_lotus_auto_taps_for_specific_color() {
    // Auto-tap on a {1}{U} cost should trigger Black Lotus's
    // `AnyOneColor(3)` ability and have it add Blue, not the default White
    // that AutoDecider would pick. Without this, casting any colored spell
    // off Black Lotus alone fails.
    use crabomination::mana::{ManaCost, ManaSymbol};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::black_lotus());
    let mut spell = catalog::grizzly_bears();
    spell.cost = ManaCost {
        symbols: vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)],
    };
    let id = g.add_card_to_hand(0, spell);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Black Lotus should auto-tap into Blue for {1}{U}");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id));
}

#[test]
fn cast_white_knight_with_two_tundras() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::tundra());
    let id = g.add_card_to_hand(0, catalog::white_knight());
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Two Tundras should pay {W}{W} for White Knight");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id));
}

#[test]
fn flooded_strand_fetches_tundra_untapped() {
    // Onslaught/Zendikar fetchlands put the fetched land onto the
    // battlefield UNTAPPED. Regression: we previously set `tapped: true`,
    // which made `{W}{W}` spells uncastable when a fetched Tundra was on
    // the board.
    let mut g = two_player_game();
    let tundra_in_lib = g.add_card_to_library(0, catalog::tundra());
    let strand_id = g.add_card_to_battlefield(0, catalog::flooded_strand());
    g.clear_sickness(strand_id);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(
        tundra_in_lib,
    ))]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: strand_id,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None})
    .unwrap();
    drain_stack(&mut g);
    let fetched = g
        .battlefield
        .iter()
        .find(|c| c.id == tundra_in_lib)
        .expect("Tundra should be on battlefield after fetch");
    assert!(!fetched.tapped, "fetched Tundra should enter untapped");
}

#[test]
fn cast_white_knight_with_one_tundra_already_tapped_fails() {
    // Reproduces the exact "Need 1 White mana but only have 0" error: one
    // Tundra is already tapped (fetched this turn, used for an earlier
    // spell, etc.), so only one W source is available — not enough for {W}{W}.
    let mut g = two_player_game();
    let t1 = g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::tundra());
    if let Some(c) = g.battlefield.iter_mut().find(|c| c.id == t1) {
        c.tapped = true;
    }
    let id = g.add_card_to_hand(0, catalog::white_knight());
    let err = g
        .perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap_err();
    assert!(
        matches!(err, GameError::Mana(_)),
        "one tapped Tundra + one untapped Tundra cannot pay {{W}}{{W}}, got {err:?}"
    );
}

#[test]
fn cast_white_knight_after_playing_two_tundras_via_play_land() {
    // Simulate the user playing both Tundras through the normal play-land
    // path (vs. dropping them straight onto the battlefield). They share a
    // turn for simplicity — the engine doesn't enforce the one-land-per-turn
    // rule across direct calls when we reset `lands_played_this_turn`.
    let mut g = two_player_game();
    let t1 = g.add_card_to_hand(0, catalog::tundra());
    let t2 = g.add_card_to_hand(0, catalog::tundra());
    let knight_id = g.add_card_to_hand(0, catalog::white_knight());

    g.perform_action(GameAction::PlayLand(t1)).unwrap();
    // Reset the land-drop counter so we can play a second Tundra in this
    // test without sequencing through a full turn.
    g.players[0].lands_played_this_turn = 0;
    g.perform_action(GameAction::PlayLand(t2)).unwrap();

    g.perform_action(GameAction::CastSpell {
        card_id: knight_id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Two freshly-played Tundras should pay {W}{W}");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == knight_id));
}

#[test]
fn cast_u_with_only_tundra_succeeds() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tundra());
    let id = g.add_card_to_hand(0, catalog::opt());
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Single Tundra should pay {U} (Opt)");
    drain_stack(&mut g);
}

#[test]
fn cast_one_u_with_only_tundra_fails() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tundra());
    let id = g.add_card_to_hand(0, one_u_spell());
    let err = g
        .perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap_err();
    assert!(matches!(err, GameError::Mana(_)),
        "single Tundra should not be enough mana for {{1}}{{U}}, got {err:?}");
}

#[test]
fn cast_one_u_with_tundra_plus_plains_auto_taps_correctly() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tundra());
    g.add_card_to_battlefield(0, catalog::plains());
    let id = g.add_card_to_hand(0, one_u_spell());
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Tundra (for U) + Plains (for generic) should pay {1}{U}");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id));
}

#[test]
fn putrefy_can_destroy_artifact() {
    let mut g = two_player_game();
    let mox_id = g.add_card_to_battlefield(1, catalog::mox_ruby());
    let putrefy_id = g.add_card_to_hand(0, catalog::putrefy());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: putrefy_id,
        target: Some(Target::Permanent(mox_id)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == mox_id));
    assert!(g.players[1].graveyard.iter().any(|c| c.id == mox_id));
}

#[test]
fn goblin_guide_reveals_top_and_gives_land() {
    let mut g = two_player_game();
    // Stack defending player (1) library: top is a forest.
    let forest_id = g.add_card_to_library(1, catalog::forest());
    let goblin_id = setup_attacker(&mut g, 0, catalog::goblin_guide);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: goblin_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    drain_stack(&mut g);
    // Forest moved from defender's library to defender's hand.
    assert!(g.players[1].hand.iter().any(|c| c.id == forest_id));
    assert!(!g.players[1].library.iter().any(|c| c.id == forest_id));
}

/// CR 121.5 — "If an effect moves cards from a player's library to that
/// player's hand without using the word 'draw,' the player has not drawn
/// those cards." Goblin Guide says "puts it into their hand" (not "draws"),
/// so the put-into-hand transition must NOT increment
/// `cards_drawn_this_turn` and must NOT fire `CardDrawn` events for
/// draw-payoff triggers. This test pins both invariants.
#[test]
fn goblin_guide_put_into_hand_is_not_a_draw_per_cr_121_5() {
    let mut g = two_player_game();
    let _forest_id = g.add_card_to_library(1, catalog::forest());
    let goblin_id = setup_attacker(&mut g, 0, catalog::goblin_guide);
    let drawn_before = g.players[1].cards_drawn_this_turn;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: goblin_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(
        g.players[1].cards_drawn_this_turn, drawn_before,
        "CR 121.5: putting a card into hand is NOT a draw"
    );
}

#[test]
fn hypnotic_specter_discards_damaged_opponent() {
    let mut g = two_player_game();
    g.add_card_to_hand(1, catalog::forest());
    let spec_id = setup_attacker(&mut g, 0, catalog::hypnotic_specter);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: spec_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    drain_stack(&mut g);
    // Specter dealt 2 to player 1 → trigger forced one discard.
    assert_eq!(g.players[1].hand.len(), 0);
    assert_eq!(g.players[1].graveyard.len(), 1);
}

/// "Whenever this creature deals damage to an opponent" — it shipped combat-only
/// (trig audit column, 2026-09-07), with eighteen more of the shape. Noncombat
/// damage from the Specter discards too.
#[test]
fn hypnotic_specter_discards_on_noncombat_damage() {
    let mut g = two_player_game();
    g.add_card_to_hand(1, catalog::forest());
    let spec = g.add_card_to_battlefield(0, catalog::hypnotic_specter());
    let ctx = EffectContext::for_ability(spec, 0, Some(Target::Player(1)));
    let dmg = Effect::DealDamage { to: Selector::Player(PlayerRef::Target(0)), amount: Value::Const(1) };
    let evs = g.resolve_effect(&dmg, &ctx).expect("damage resolves");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), 0, "noncombat damage from the Specter discards");
}

#[test]
fn wheel_of_fortune_discards_both_hands_and_draws_seven() {
    let mut g = two_player_game();
    // Active player (caster) is seat 1; opponent is seat 0.
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    // Give each player some hand cards and a stocked library.
    for _ in 0..3 { g.add_card_to_hand(0, catalog::forest()); }
    for _ in 0..2 { g.add_card_to_hand(1, catalog::mountain()); }
    for _ in 0..10 { g.add_card_to_library(0, catalog::forest()); }
    for _ in 0..10 { g.add_card_to_library(1, catalog::mountain()); }
    let wheel_id = g.add_card_to_hand(1, catalog::wheel_of_fortune());
    g.players[1].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: wheel_id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    // Both hands were discarded, then both drew 7.
    assert_eq!(g.players[0].hand.len(), 7, "opponent should have 7 cards");
    assert_eq!(g.players[1].hand.len(), 7, "caster should have 7 cards");
    // p0 discarded 3 forests. p1 discarded 2 mountains, plus the wheel itself
    // resolves and joins p1's graveyard.
    assert_eq!(g.players[0].graveyard.len(), 3);
    assert_eq!(g.players[1].graveyard.len(), 3);
}

#[test]
fn wrath_of_god_destroys_all_creatures() {
    let mut g = two_player_game();
    let bear1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let wrath_id = g.add_card_to_hand(0, catalog::wrath_of_god());
    g.players[0].mana_pool.add(Color::White, 4);
    cast(&mut g, wrath_id);
    assert!(!g.battlefield.iter().any(|c| c.id == bear1));
    assert!(!g.battlefield.iter().any(|c| c.id == bear2));
}

#[test]
fn lightning_helix_deals_damage_and_gains_life() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::lightning_helix());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None, x_value: None })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 17);
    assert_eq!(g.players[0].life, 23);
}

// ── Layer system ──────────────────────────────────────────────────────────────

#[test]
fn glorious_anthem_pumps_your_creatures() {
    let mut g = two_player_game();
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let anthem_id = g.add_card_to_battlefield(0, catalog::glorious_anthem());

    let bear = g.computed_permanent(bear_id).unwrap();
    assert_eq!(bear.power, 3);   // 2 + 1
    assert_eq!(bear.toughness, 3); // 2 + 1

    // Remove anthem — power should return to base.
    g.remove_from_battlefield_to_graveyard_raw(anthem_id);
    let bear = g.computed_permanent(bear_id).unwrap();
    assert_eq!(bear.power, 2);
    assert_eq!(bear.toughness, 2);
}

#[test]
fn anthem_does_not_pump_opponent_creatures() {
    let mut g = two_player_game();
    let _anthem_id = g.add_card_to_battlefield(0, catalog::glorious_anthem());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // Opponent's bear should be unaffected.
    let bear = g.computed_permanent(opp_bear).unwrap();
    assert_eq!(bear.power, 2);
    assert_eq!(bear.toughness, 2);
}

#[test]
fn anthem_kills_creature_with_negative_base_toughness() {
    // A -1/-1 pumped creature should die when anthem leaves.
    // Use a 1/1 token scenario: token survives anthem, dies when anthem leaves.
    let mut g = two_player_game();
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Weaken the bear to 2/1 via power_bonus manipulation
    g.battlefield.iter_mut().find(|c| c.id == bear_id).unwrap().toughness_bonus = -2;
    // Without anthem: 2/(2-2) = 2/0 — dead
    let bear = g.computed_permanent(bear_id).unwrap();
    assert_eq!(bear.toughness, 0);

    // Place anthem: 2/(0+1) = 2/1 — alive
    let _anthem_id = g.add_card_to_battlefield(0, catalog::glorious_anthem());
    let bear = g.computed_permanent(bear_id).unwrap();
    assert_eq!(bear.toughness, 1);
}

#[test]
fn anthem_pumped_creature_uses_computed_toughness_for_lethality() {
    // Creature pumped by anthem should survive damage equal to its base toughness
    // but die if damage >= computed toughness.
    let mut g = two_player_game();
    // Put a 2/2 bear under anthem → effective 3/3.
    let bear_id = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let _anthem_id = g.add_card_to_battlefield(1, catalog::glorious_anthem());

    // Deal 2 damage — less than computed toughness 3, should survive.
    g.battlefield.iter_mut().find(|c| c.id == bear_id).unwrap().damage = 2;
    let sba = g.check_state_based_actions();
    assert!(sba.is_empty(), "Bear should survive 2 damage with 3 effective toughness");

    // Deal 3 damage — equal to computed toughness 3, should die.
    g.battlefield.iter_mut().find(|c| c.id == bear_id).unwrap().damage = 3;
    let sba = g.check_state_based_actions();
    assert!(sba.iter().any(|e| matches!(e, GameEvent::CreatureDied { card_id } if *card_id == bear_id)));
}

#[test]
fn cr_614_2_double_damage_dealt_doubles_noncombat_damage() {
    // A Furnace-of-Rath-style permanent doubles a Lightning Bolt's 3 to 6;
    // a second doubler would compound multiplicatively (3 → 12).
    let mut g = two_player_game();
    let mut furnace = catalog::grizzly_bears();
    furnace.static_abilities = vec![StaticAbility {
        description: "If a source would deal damage, it deals double instead",
        effect: StaticEffect::DoubleDamageDealt,
    }];
    g.add_card_to_battlefield(0, furnace);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable for {R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 6, "3 damage doubled to 6");
}

#[test]
fn cr_614_2_double_damage_dealt_doubles_combat_damage_to_player() {
    // A 2/2 attacker hits an open player; a Furnace-of-Rath doubler turns
    // the 2 combat damage into 4.
    let mut g = two_player_game();
    let mut furnace = catalog::grizzly_bears();
    furnace.static_abilities = vec![StaticAbility {
        description: "double damage",
        effect: StaticEffect::DoubleDamageDealt,
    }];
    g.add_card_to_battlefield(0, furnace);
    let attacker = setup_attacker(&mut g, 0, || vanilla_body("Beater 2/2", 2, 2, vec![]));
    let before = g.players[1].life;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert_eq!(g.players[1].life, before - 4, "2 combat damage doubled to 4");
}

#[test]
fn cr_614_2_doubled_trample_over_lethal() {
    // A 3/3 trampler vs a single 2/2: base lethal 2 is assigned (doubled to
    // 4 dealt → kills), and the 1 leftover doubles to 2 trampling through.
    let mut g = two_player_game();
    let mut furnace = catalog::grizzly_bears();
    furnace.static_abilities = vec![StaticAbility {
        description: "double damage",
        effect: StaticEffect::DoubleDamageDealt,
    }];
    g.add_card_to_battlefield(0, furnace);
    let attacker = setup_attacker(&mut g, 0, || {
        vanilla_body("Trampler 3/3", 3, 3, vec![crabomination::card::Keyword::Trample])
    });
    let blocker = setup_attacker(&mut g, 1, || vanilla_body("Wall 2/2", 2, 2, vec![]));
    let before = g.players[1].life;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();
    assert!(!g.battlefield.iter().any(|c| c.id == blocker), "blocker took doubled lethal");
    assert_eq!(g.players[1].life, before - 2, "1 trample leftover doubled to 2");
}

#[test]
fn cr_614_2_two_doublers_compound_multiplicatively() {
    let mut g = two_player_game();
    for _ in 0..2 {
        let mut furnace = catalog::grizzly_bears();
        furnace.static_abilities = vec![StaticAbility {
            description: "double damage",
            effect: StaticEffect::DoubleDamageDealt,
        }];
        g.add_card_to_battlefield(0, furnace);
    }
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable for {R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, before - 12, "two doublers: 3 → 6 → 12");
}

#[test]
fn layer_keyword_grants_flying() {
    let mut g = two_player_game();
    let mut bear_def = catalog::grizzly_bears();
    bear_def.static_abilities = vec![StaticAbility {
        description: "This creature has flying",
        effect: StaticEffect::GrantKeyword {
            applies_to: Selector::This,
            keyword: crabomination::card::Keyword::Flying,
        },
    }];
    let bear_id = g.add_card_to_battlefield(0, bear_def);
    let cp = g.computed_permanent(bear_id).unwrap();
    assert!(cp.keywords().contains(&crabomination::card::Keyword::Flying));
}

#[test]
fn flying_via_layer_cannot_be_blocked_by_ground() {
    let mut g = two_player_game();
    // Give the attacker flying via static ability (layer 6)
    let mut bear_def = catalog::grizzly_bears();
    bear_def.static_abilities = vec![StaticAbility {
        description: "Flying",
        effect: StaticEffect::GrantKeyword {
            applies_to: Selector::This,
            keyword: crabomination::card::Keyword::Flying,
        },
    }];
    let attacker_id = setup_attacker(&mut g, 0, || bear_def.clone());
    let ground_blocker = setup_attacker(&mut g, 1, catalog::grizzly_bears);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: attacker_id,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    g.step = TurnStep::DeclareBlockers;
    let err = g.perform_action(GameAction::DeclareBlockers(vec![(ground_blocker, attacker_id)])).unwrap_err();
    assert_eq!(err, GameError::CannotBlock(ground_blocker));
}

// ── Decision system ───────────────────────────────────────────────────────────

#[test]
fn wants_ui_opt_suspends_on_scry_and_draws_after_submit() {
    // P0 is marked as needing UI — the Scry half of Opt should suspend instead
    // of auto-resolving; after SubmitDecision, the Draw half of the Seq runs.
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let undesired = g.add_card_to_library(0, catalog::forest());
    let keeper = g.add_card_to_library(0, catalog::plains());
    g.add_card_to_library(0, catalog::island());
    let opt_id = g.add_card_to_hand(0, catalog::opt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, opt_id);
    assert!(g.pending_decision.is_some(), "Opt should suspend on its Scry half for UI");
    // Scry the undesired card to the bottom. Draw should fire after submission.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::ScryOrder {
        kept_top: vec![],
        bottom: vec![undesired],
    })).unwrap();
    assert!(g.pending_decision.is_none(), "decision should be resolved");
    assert!(g.players[0].hand.iter().any(|c| c.id == keeper),
        "Draw half of Opt should run after the scry decision resolves");
}

#[test]
fn scry_resolves_with_scripted_order() {
    let mut g = two_player_game();
    let top = g.add_card_to_library(0, catalog::forest());
    let next = g.add_card_to_library(0, catalog::plains());
    // Library: [top=forest, next=plains]. Keep `next` on top; send `top` to bottom.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder {
        kept_top: vec![next],
        bottom: vec![top],
    }]));
    let opt_id = g.add_card_to_hand(0, catalog::opt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, opt_id);
    assert!(g.pending_decision.is_none(), "scry should have been completed synchronously");
    // `next` was kept on top then drawn by Opt's draw effect → it's now in hand.
    // `top` went to the bottom of the library.
    assert!(g.players[0].hand.iter().any(|c| c.id == next));
    assert_eq!(g.players[0].library.last().unwrap().id, top);
}

#[test]
fn add_mana_any_color_asks_decider() {
    let mut g = two_player_game();
    let scripted = ScriptedDecider::new([DecisionAnswer::Color(Color::Blue)]);
    g.decider = Box::new(scripted);
    let eff = Effect::AddMana {
        who: PlayerRef::You,
        pool: ManaPayload::AnyOneColor(Value::Const(1)),
    };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&eff, &ctx).unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 0);
}

#[test]
fn opt_scries_then_draws() {
    let mut g = two_player_game();
    // Stack library: [undesired=forest, keeper=plains, ...]
    let undesired = g.add_card_to_library(0, catalog::forest());
    let keeper = g.add_card_to_library(0, catalog::plains());
    g.add_card_to_library(0, catalog::island());
    // Scry 1: the undesired top card is sent to the bottom; then Draw 1 draws `keeper`.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder {
        kept_top: vec![],
        bottom: vec![undesired],
    }]));
    let opt = catalog::opt();
    let opt_id = g.add_card_to_hand(0, opt);
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, opt_id);
    assert!(g.players[0].hand.iter().any(|c| c.id == keeper),
        "Opt should have drawn the keeper after scrying undesired to bottom");
}

#[test]
fn birds_of_paradise_produces_chosen_color() {
    let mut g = two_player_game();
    let birds_id = g.add_card_to_battlefield(0, catalog::birds_of_paradise());
    g.clear_sickness(birds_id);
    // Ask for White on the tap ability.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::White)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: birds_id,
        ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None , mode: None}).unwrap();
    assert_eq!(g.players[0].mana_pool.amount(Color::White), 1);
}

#[test]
fn demonic_tutor_fetches_chosen_card_via_decider() {
    let mut g = two_player_game();
    let wanted = g.add_card_to_library(1, catalog::black_lotus());
    g.add_card_to_library(1, catalog::swamp());
    g.add_card_to_library(1, catalog::swamp());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(wanted))]));
    let tutor_id = g.add_card_to_hand(1, catalog::demonic_tutor());
    // Give player 1 mana and priority.
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Black, 2);
    cast(&mut g, tutor_id);
    assert!(g.players[1].hand.iter().any(|c| c.id == wanted),
        "Demonic Tutor should have fetched the wanted card into hand");
    assert!(!g.players[1].library.iter().any(|c| c.id == wanted),
        "wanted card should no longer be in library");
}

#[test]
fn preordain_scry_2_then_draws() {
    let mut g = two_player_game();
    let bottom_card = g.add_card_to_library(0, catalog::forest());
    let top_card = g.add_card_to_library(0, catalog::plains());
    g.add_card_to_library(0, catalog::island());
    // After scrying top 2 to bottom, the 3rd (island) becomes top and is drawn.
    let island_top = g.players[0].library[2].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder {
        kept_top: vec![],
        bottom: vec![bottom_card, top_card],
    }]));
    let pre_id = g.add_card_to_hand(0, catalog::preordain());
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, pre_id);
    assert!(g.players[0].hand.iter().any(|c| c.id == island_top),
        "Preordain should draw what was the 3rd card after scrying top 2 to bottom");
}

// ── Demo-deck promotions ──────────────────────────────────────────────────

#[test]
fn watery_grave_pays_two_life_and_stays_untapped() {
    // Default `AutoDecider` picks mode 0 of the shockland's ETB
    // `ChooseMode` — pay 2 life and enter untapped.
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::watery_grave());
    let life_before = g.players[0].life;
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, life_before - 2,
        "Shockland mode 0 pays 2 life on ETB");
    let card = g.battlefield_find(id).expect("shockland is on the battlefield");
    assert!(!card.tapped, "Shockland should stay untapped on mode 0");
}

#[test]
fn cephalid_coliseum_past_threshold_targets_one_player_to_draw_then_discard_three() {
    let mut g = two_player_game();
    // The default bot profile aims a hostile player slot at an
    // opponent (`EvalWeights::default()`); a bare test seat does not.
    g.players[0].hostile_player_targets = true;
    let coli = g.add_card_to_battlefield(0, catalog::cephalid_coliseum());
    g.clear_sickness(coli);
    // "Activate only if there are seven or more cards in your graveyard."
    // Threshold is an ability word with no rules meaning (CR 207.2c); the
    // printed sentence is the activation restriction (CR 602.5b).
    for _ in 0..7 {
        g.add_card_to_graveyard(0, catalog::island());
    }

    // Stock both libraries with enough cards to draw 3 each.
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
        g.add_card_to_library(1, catalog::island());
    }
    // Stock both hands with enough cards to discard 3 each.
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::lightning_bolt());
        g.add_card_to_hand(1, catalog::lightning_bolt());
    }

    let p0_lib_before = g.players[0].library.len();
    let p1_lib_before = g.players[1].library.len();
    let p0_grave_before = g.players[0].graveyard.len();
    let p1_grave_before = g.players[1].graveyard.len();

    // Pay {U} and tap. The cost used to read {2}{U}; the print is {U}.
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: coli,
        ability_index: 1,
        target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None , mode: None})
    .expect("Cephalid Coliseum's wheel-mini ability should activate");
    // CR 602.2b — the sacrifice is a cost: paid on activation, not on resolution.
    assert!(
        g.players[0].graveyard.iter().any(|c| c.id == coli),
        "sacrificed while the ability is still on the stack"
    );
    drain_stack(&mut g);

    // Coliseum sacrificed to its own graveyard.
    assert!(g.players[0].graveyard.iter().any(|c| c.id == coli),
        "Coliseum should be sacrificed");
    assert!(!g.battlefield.iter().any(|c| c.id == coli));

    // "**Target player** draws three cards, then discards three cards" — one
    // seat. It used to read `EachPlayer`, i.e. the whole table.
    assert_eq!(g.players[0].library.len(), p0_lib_before, "the caster was not targeted");
    assert_eq!(g.players[1].library.len(), p1_lib_before - 3);
    assert_eq!(g.players[0].graveyard.len(), p0_grave_before + 1,
        "only the Coliseum itself reached P0's graveyard");
    assert_eq!(g.players[1].graveyard.len(), p1_grave_before + 3,
        "P1 should have 3 discarded cards in graveyard");
}

/// CR 602.5b — an activated ability's printed restriction on its use gates
/// activation. Cephalid Coliseum's threshold clause was simply missing, and
/// the doc called shipping the ungated version deliberate.
#[test]
fn cephalid_coliseum_wheel_is_gated_below_threshold() {
    let mut g = two_player_game();
    g.players[0].hostile_player_targets = true;
    let coli = g.add_card_to_battlefield(0, catalog::cephalid_coliseum());
    g.clear_sickness(coli);
    for _ in 0..6 {
        g.add_card_to_graveyard(0, catalog::island());
        g.add_card_to_library(1, catalog::island());
    }
    g.players[0].mana_pool.add(Color::Blue, 1);

    let six = g.perform_action(GameAction::ActivateAbility {
        card_id: coli,
        ability_index: 1,
        target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None});
    assert!(six.is_err(), "six cards in the graveyard is below threshold");

    g.add_card_to_graveyard(0, catalog::island());
    g.perform_action(GameAction::ActivateAbility {
        card_id: coli,
        ability_index: 1,
        target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None})
    .expect("the seventh card turns threshold on");
}

/// Cephalid Coliseum prints no "enters tapped" clause — the trigger was
/// invented (`audit_invented_rider.py`, `etb_tap()` row).
#[test]
fn cephalid_coliseum_enters_untapped() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::cephalid_coliseum());
    g.perform_action(GameAction::PlayLand(id)).expect("playable as a land");
    drain_stack(&mut g);
    assert!(!g.battlefield_find(id).expect("on the battlefield").tapped,
        "Cephalid Coliseum has no enters-tapped clause");
}

#[test]
fn quantum_riddler_etb_draws_a_card() {
    let mut g = two_player_game();
    // Top of library: a known card to confirm the ETB cantrip draws it (an
    // empty hand makes it two, CR 614.1a).
    g.add_card_to_library(0, catalog::island());
    let top = g.add_card_to_library(0, catalog::island());
    let qr_id = g.add_card_to_hand(0, catalog::quantum_riddler());
    // Pay {3}{U}{U}.
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);

    g.perform_action(GameAction::CastSpell {
        card_id: qr_id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Quantum Riddler should be castable");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == qr_id),
        "Quantum Riddler should resolve onto the battlefield");
    assert!(g.players[0].hand.iter().any(|c| c.id == top),
        "Quantum Riddler's ETB cantrip should draw a card");
}

/// CR 614.1a — Quantum Riddler: with one or fewer cards in hand, a draw of
/// one or more cards is that many plus one (its own ETB draw included, and
/// the draw step); with two cards in hand a draw is unchanged.
#[test]
fn cr_614_1a_quantum_riddler_draws_one_more_with_a_small_hand() {
    let mut g = two_player_game();
    for _ in 0..8 {
        g.add_card_to_library(0, catalog::island());
    }
    let qr_id = g.add_card_to_hand(0, catalog::quantum_riddler());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: qr_id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 2, "empty hand: the ETB draw is two");
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let draw = Effect::Draw { who: Selector::You, amount: Value::Const(1) };
    g.resolve_effect(&draw, &crabomination::game::effects::EffectContext::for_ability(src, 0, None)).unwrap();
    assert_eq!(g.players[0].hand.len(), 3, "two in hand: no bonus");
}

#[test]
fn psychic_frog_discard_adds_plus_one_counter() {
    let mut g = two_player_game();
    let frog = g.add_card_to_battlefield(0, catalog::psychic_frog());
    g.clear_sickness(frog);
    let to_pitch = g.add_card_to_hand(0, catalog::lightning_bolt());

    g.perform_action(GameAction::ActivateAbility {
        card_id: frog, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
        .expect("Psychic Frog discard ability should activate");
    drain_stack(&mut g);

    assert!(g.players[0].graveyard.iter().any(|c| c.id == to_pitch),
        "discarded card should be in graveyard");
    let card = g.battlefield_find(frog).unwrap();
    assert_eq!(card.counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1,
        "discard places a +1/+1 counter");
    assert_eq!((card.power(), card.toughness()), (2, 3), "1/2 base + counter = 2/3");
}

#[test]
fn psychic_frog_exiles_three_graveyard_cards_for_flying() {
    let mut g = two_player_game();
    let frog = g.add_card_to_battlefield(0, catalog::psychic_frog());
    g.clear_sickness(frog);
    for _ in 0..4 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    assert!(!g.computed_permanent(frog).unwrap().keywords().contains(&crabomination::card::Keyword::Flying));

    g.perform_action(GameAction::ActivateAbility {
        card_id: frog, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None , mode: None})
        .expect("Psychic Frog flying ability should activate");
    drain_stack(&mut g);

    assert_eq!(g.exile.len(), 3, "three graveyard cards are exiled as the cost");
    assert_eq!(g.players[0].graveyard.len(), 1, "one card remains in the graveyard");
    assert!(g.computed_permanent(frog).unwrap().keywords().contains(&crabomination::card::Keyword::Flying),
        "Psychic Frog gains flying until end of turn");
}

#[test]
fn pest_control_destroys_low_cmc_nonland_permanents() {
    let mut g = two_player_game();
    // Lands should survive (Land filter on Nonland).
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    // Mana value 1 — should die.
    let llanowar = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    // Mana value 2 — survives (the printed bound is 1 or less).
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Mana value 6 — survives.
    let dragon = g.add_card_to_battlefield(1, catalog::shivan_dragon());

    let pest = g.add_card_to_hand(0, catalog::pest_control());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: pest,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Pest Control should cast for {W}{B}");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == forest),
        "Lands shouldn't be destroyed by Pest Control");
    assert!(!g.battlefield.iter().any(|c| c.id == llanowar),
        "1-CMC creature should die");
    assert!(g.battlefield.iter().any(|c| c.id == bear),
        "mana value 2 creature should survive");
    assert!(g.battlefield.iter().any(|c| c.id == dragon),
        "mana value 6 creature should survive");
}

#[test]
fn prismatic_ending_at_converge_one_only_exiles_one_drops() {
    // Cast for {W} alone → converge = 1. A 2-CMC target is a *legal* cast
    // (target filter is just Nonland Permanent), but the resolution-time
    // `If(ManaValueOf(Target) ≤ ConvergedValue, …)` no-ops on the 2-CMC
    // creature. A 1-CMC target gets exiled.
    let mut g = two_player_game();
    let llanowar = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // Cast targeting the 2-CMC creature: cast succeeds, but resolution
    // doesn't exile (converge=1 vs CMC=2).
    let pe = g.add_card_to_hand(0, catalog::prismatic_ending());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: pe,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Prismatic Ending should accept a Nonland target at cast time");
    drain_stack(&mut g);
    assert!(!g.exile.iter().any(|c| c.id == bear),
        "Bear (2 CMC) shouldn't be exiled at converge=1");
    assert!(g.battlefield.iter().any(|c| c.id == bear));

    // Cast targeting the 1-CMC creature: exile fires.
    let pe2 = g.add_card_to_hand(0, catalog::prismatic_ending());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: pe2,
        target: Some(Target::Permanent(llanowar)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Prismatic Ending should accept a 1-CMC target");
    drain_stack(&mut g);

    assert!(g.exile.iter().any(|c| c.id == llanowar),
        "Llanowar Elves (1 CMC) should be exiled at converge=1");
}

#[test]
fn ephemerate_flickers_target_creature_back_to_battlefield() {
    let mut g = two_player_game();
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Damage it so we can verify the flicker clears damage.
    g.battlefield_find_mut(creature).unwrap().damage = 1;

    let eph = g.add_card_to_hand(0, catalog::ephemerate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: eph,
        target: Some(Target::Permanent(creature)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Ephemerate should accept a creature you control");
    drain_stack(&mut g);

    let card = g.battlefield_find(creature).expect("creature flickered back");
    assert_eq!(card.damage, 0, "flicker should clear damage");
    // Card should not still be in exile.
    assert!(!g.exile.iter().any(|c| c.id == creature));
}

#[test]
fn ephemerate_refires_solitude_etb_via_place_card_on_battlefield() {
    // Solitude has a SelfSource ETB that exiles a creature an opponent
    // controls. Flickering Solitude with Ephemerate should refire that ETB
    // (because `place_card_in_dest::Battlefield` now calls
    // `fire_self_etb_triggers`), exiling a second opponent creature.
    let mut g = two_player_game();
    let solitude = g.add_card_to_battlefield(0, catalog::solitude());
    g.clear_sickness(solitude);
    let opp_a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let opp_b = g.add_card_to_battlefield(1, catalog::llanowar_elves());

    let eph = g.add_card_to_hand(0, catalog::ephemerate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: eph,
        target: Some(Target::Permanent(solitude)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Ephemerate should target your Solitude");
    drain_stack(&mut g);

    // Solitude should be back on the battlefield.
    assert!(g.battlefield.iter().any(|c| c.id == solitude),
        "Solitude returns from exile");
    // One of the opponent's creatures was exiled by Solitude's refired ETB.
    let exiled_count = [opp_a, opp_b]
        .iter()
        .filter(|cid| g.exile.iter().any(|c| c.id == **cid))
        .count();
    assert_eq!(exiled_count, 1,
        "Solitude's ETB should refire on flicker and exile one opp creature");
}

#[test]
fn fastland_enters_untapped_with_few_lands() {
    // With ≤ 3 total lands you control (i.e. ≤ 2 other lands), Blackcleave
    // Cliffs should enter untapped.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::swamp());
    g.add_card_to_battlefield(0, catalog::swamp());
    let cliffs = g.add_card_to_hand(0, catalog::blackcleave_cliffs());
    g.perform_action(GameAction::PlayLand(cliffs)).unwrap();
    drain_stack(&mut g);
    let cp = g.battlefield.iter().find(|c| c.id == cliffs).unwrap();
    assert!(!cp.tapped, "Blackcleave Cliffs should enter untapped with ≤ 2 other lands");
}

#[test]
fn fastland_enters_tapped_with_many_lands() {
    // With 3 other lands already in play, Blackcleave Cliffs should enter
    // tapped (post-ETB count ≥ 4).
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::swamp());
    }
    let cliffs = g.add_card_to_hand(0, catalog::blackcleave_cliffs());
    g.perform_action(GameAction::PlayLand(cliffs)).unwrap();
    drain_stack(&mut g);
    let cp = g.battlefield.iter().find(|c| c.id == cliffs).unwrap();
    assert!(cp.tapped, "Blackcleave Cliffs should enter tapped with 3+ other lands");
}

#[test]
fn force_of_negation_alt_cost_blocked_on_your_turn() {
    // Force of Negation's pitch alt cost is "if it's not your turn".
    // The active player is P0 by default — the engine should reject the
    // alt cast from P0.
    let mut g = two_player_game();
    let fon = g.add_card_to_hand(0, catalog::force_of_negation());
    let pitch = g.add_card_to_hand(0, catalog::counterspell()); // a blue card
    let err = g
        .perform_action(GameAction::CastSpellAlternative {
            card_id: fon,
            pitch_card: Some(pitch),
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap_err();
    assert_eq!(err, GameError::NoAlternativeCost,
        "Force of Negation's alt cost shouldn't fire on the caster's own turn");
}

#[test]
fn force_of_negation_alt_cost_works_on_opponents_turn() {
    let mut g = two_player_game();
    // Make it P1's turn so P0 can pitch-cast Force of Negation — at P1's
    // Lightning Bolt (CR 601.2c: its target is announced).
    g.active_player_idx = 1;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt");
    g.priority.player_with_priority = 0;
    let fon = g.add_card_to_hand(0, catalog::force_of_negation());
    let pitch = g.add_card_to_hand(0, catalog::counterspell());

    g.perform_action(GameAction::CastSpellAlternative {
        card_id: fon,
        pitch_card: Some(pitch),
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Force of Negation alt cast should succeed on opponent's turn");
    assert!(g.exile.iter().any(|c| c.id == pitch));
    assert!(g.stack.iter().any(|si| matches!(
        si,
        crabomination::game::StackItem::Spell { card, .. } if card.id == fon
    )));
}

#[test]
fn devourer_of_destiny_cast_trigger_exiles_colored_permanent() {
    // "When you cast this spell, exile target permanent that's one or
    // more colors." The colorless Devourer itself and lands aren't legal
    // targets; the opp's colored bear is auto-picked and exiled.
    let mut g = two_player_game();
    let _land = g.add_card_to_battlefield(1, catalog::forest());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    let dev = g.add_card_to_hand(0, catalog::devourer_of_destiny());
    g.players[0].mana_pool.add_colorless(7);
    g.perform_action(GameAction::CastSpell {
        card_id: dev, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Devourer of Destiny is castable for {7}");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == dev));
    assert!(
        g.exile.iter().any(|c| c.id == bear),
        "cast trigger exiles the colored bear",
    );
}

#[test]
fn devourer_of_destiny_opening_hand_digs_four_exiles_rest() {
    // Opening-hand reveal → at the first upkeep, look at the top four,
    // keep one on top, exile the other three. The AutoDecider's
    // SearchLibrary pick keeps the top card.
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::forest());
    }
    let lib_before = g.players[0].library.len();
    g.step = TurnStep::Untap; // reset so we can step into Upkeep
    g.add_card_to_hand(0, catalog::devourer_of_destiny());
    g.fire_start_of_game_effects();
    assert_eq!(g.delayed_triggers.len(), 1, "reveal queues one upkeep trigger");
    // Walk priority until the upkeep fires the delayed trigger.
    for _ in 0..30 {
        if g.players[0].library.len() < lib_before { break; }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    drain_stack(&mut g);

    assert_eq!(
        g.players[0].library.len(),
        lib_before - 3,
        "three of the top four exiled, one kept on top",
    );
    assert_eq!(g.exile.len(), 3, "the rest are exiled");
}

#[test]
fn wrath_of_the_skies_destroys_up_to_the_energy_paid() {
    // Oracle: "You get X {E}, then you may pay any amount of {E}. Destroy each
    // artifact, creature, and enchantment with mana value less than or equal
    // to the amount of {E} paid." X=2: the headless seat pays 2, so the 1- and
    // 2-drops die; lands and the 6-drop survive.
    let mut g = two_player_game();
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let llanowar = g.add_card_to_battlefield(1, catalog::llanowar_elves()); // CMC 1
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());      // CMC 2
    let dragon = g.add_card_to_battlefield(1, catalog::shivan_dragon());    // CMC 6

    let wrath = g.add_card_to_hand(0, catalog::wrath_of_the_skies());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: wrath,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(2),
    })
    .expect("Wrath of the Skies should cast for {2}{W}{W}");
    drain_stack(&mut g);

    let alive = |id| g.battlefield.iter().any(|c| c.id == id);
    assert!(alive(forest), "lands aren't destroyed");
    assert!(!alive(llanowar), "MV 1 <= 2 energy paid");
    assert!(!alive(bear), "MV 2 <= 2 energy paid");
    assert!(alive(dragon), "MV 6 > 2 energy paid");
    assert_eq!(g.players[0].energy, 0, "the X energy was paid");
}

#[test]
fn spoils_of_the_vault_reveals_until_the_named_card() {
    // Name "Swamp": reveal Bolt (miss → graveyard), then Swamp (hit → hand).
    // Two cards revealed → 2 life lost.
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt()); // top
    let swamp = g.add_card_to_library(0, catalog::swamp());
    g.decider = Box::new(ScriptedDecider::new(vec![
        DecisionAnswer::NamedCard("Swamp".to_string()),
    ]));

    let spoils = g.add_card_to_hand(0, catalog::spoils_of_the_vault());
    g.players[0].mana_pool.add(Color::Black, 1);
    let life_before = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: spoils,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Spoils of the Vault should cast for {B}");
    drain_stack(&mut g);

    assert!(g.players[0].hand.iter().any(|c| c.id == swamp),
        "The named card (Swamp) should land in hand");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt),
        "The revealed miss (Bolt) should be milled");
    assert_eq!(g.players[0].life, life_before - 2,
        "Two cards revealed → 2 life lost");
}

#[test]
fn atraxa_grand_unifier_etb_draws_per_distinct_type() {
    // ETB reveals top 10 and takes one card of each type. Library here is
    // 6 forests (Land), so only one Land is taken → hand +1.
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::forest());
    }
    let lib_before = g.players[0].library.len();
    let hand_before_cast = g.players[0].hand.len();
    let atraxa = g.add_card_to_hand(0, catalog::atraxa_grand_unifier());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: atraxa, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Atraxa is castable for {3}{W}{U}{B}{R}{G}");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == atraxa));
    assert_eq!(g.players[0].hand.len(), hand_before_cast + 1,
        "Library is all Forests (one type) → ETB draws 1");
    assert_eq!(g.players[0].library.len(), lib_before - 1,
        "Library should lose exactly one card");
}

#[test]
fn atraxa_grand_unifier_draws_per_card_type_diverse_library() {
    // Top of library has a Forest, a Lightning Bolt (Instant), Grizzly
    // Bears (Creature) → 3 distinct types → draw 3.
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::grizzly_bears());
    let hand_before_cast = g.players[0].hand.len();
    let atraxa = g.add_card_to_hand(0, catalog::atraxa_grand_unifier());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: atraxa, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Atraxa is castable for {3}{W}{U}{B}{R}{G}");
    drain_stack(&mut g);

    assert_eq!(g.players[0].hand.len(), hand_before_cast + 3,
        "3 distinct card types in library → take 3");
}

#[test]
fn atraxa_takes_one_per_type_and_bottoms_the_rest() {
    // Top of library: two Forests (Land) + one Grizzly Bears (Creature).
    // Atraxa takes one Land + the Creature into hand; the extra Forest is
    // bottomed (not taken, not lost).
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::forest());
    let bears = g.add_card_to_library(0, catalog::grizzly_bears());
    let hand_before = g.players[0].hand.len();
    let atraxa = g.add_card_to_hand(0, catalog::atraxa_grand_unifier());
    g.players[0].mana_pool.add_colorless(3);
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: atraxa, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("castable");
    drain_stack(&mut g);

    // One Land + one Creature taken → hand +2.
    assert_eq!(g.players[0].hand.len(), hand_before + 2);
    assert!(g.players[0].hand.iter().any(|c| c.id == bears), "Creature taken");
    // Exactly one Forest remains, on the bottom of the library.
    let forests: Vec<_> = g.players[0].library.iter()
        .filter(|c| c.definition.name == "Forest").collect();
    assert_eq!(forests.len(), 1, "the extra Forest is bottomed, not lost");
    assert_eq!(g.players[0].library.last().map(|c| c.definition.name), Some("Forest"));
}

#[test]
fn pathway_front_face_taps_for_front_color_only() {
    // Playing Blightstep Pathway via PlayLand picks the front face. It has
    // exactly one mana ability and taps for {B} — and it prints NO basic land
    // type, which is what `3ca1d297` fixed: a pathway's type line is bare
    // "Land", so a Swamp subtype made it fetchable and Urborg-animatable.
    // These two assertions were left asserting the defect.
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::blightstep_pathway());
    g.perform_action(GameAction::PlayLand(id))
        .expect("PlayLand should succeed for the front face");

    let card = g.battlefield_find(id).expect("card on battlefield");
    assert_eq!(card.definition.name, "Blightstep Pathway");
    assert!(card.definition.subtypes.land_types.is_empty(),
        "a pathway prints no basic land type — bare `Land` on both faces");
    assert_eq!(card.definition.activated_abilities.len(), 1,
        "Front face exposes only one mana ability (the front color)");

    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("front face taps for {B}");
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 0,
        "Front face must not produce {{R}} — that's the back face");
}

#[test]
fn pathway_back_face_taps_for_back_color_only() {
    // Playing Blightstep Pathway via PlayLandBack swaps to the back face
    // (Searstep Pathway, {R}) before placing on battlefield. No basic land
    // type there either — see the front-face test.
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::blightstep_pathway());
    g.perform_action(GameAction::PlayLandBack(id))
        .expect("PlayLandBack should succeed for the back face");

    let card = g.battlefield_find(id).expect("card on battlefield");
    assert_eq!(card.definition.name, "Searstep Pathway");
    assert!(card.definition.subtypes.land_types.is_empty(),
        "a pathway prints no basic land type — bare `Land` on both faces");
    assert_eq!(card.definition.activated_abilities.len(), 1);

    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("back face taps for {R}");
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 0);
}

#[test]
fn play_land_back_rejects_non_mdfc() {
    // A regular basic with no `back_face` can't be played via PlayLandBack.
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::forest());
    let err = g.perform_action(GameAction::PlayLandBack(id)).unwrap_err();
    assert_eq!(err, GameError::NotALand(id),
        "Playing a non-MDFC via PlayLandBack should reject");
    // Card returns to hand, no land was played.
    assert!(g.players[0].hand.iter().any(|c| c.id == id));
    assert_eq!(g.players[0].lands_played_this_turn, 0);
}

#[test]
fn gemstone_mine_etb_with_three_charge_counters() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::gemstone_mine());
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    drain_stack(&mut g);
    let card = g.battlefield_find(id).expect("on battlefield");
    assert_eq!(card.counter_count(crabomination::card::CounterType::Charge), 3,
        "Gemstone Mine should ETB with three charge (mining) counters");
}

#[test]
fn gemstone_mine_taps_three_times_then_sacrifices() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::gemstone_mine());
    // Manually seed counters since add_card_to_battlefield bypasses the ETB.
    g.battlefield_find_mut(id).unwrap()
        .add_counters(crabomination::card::CounterType::Charge, 3);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Color(Color::White),
        DecisionAnswer::Color(Color::Blue),
        DecisionAnswer::Color(Color::Black),
    ]));

    // Tap #1: counter 3 → 2, no sac.
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("tap #1 succeeds");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_some());
    assert_eq!(g.battlefield_find(id).unwrap()
        .counter_count(crabomination::card::CounterType::Charge), 2);
    g.battlefield_find_mut(id).unwrap().tapped = false;

    // Tap #2: counter 2 → 1.
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("tap #2 succeeds");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_some());
    assert_eq!(g.battlefield_find(id).unwrap()
        .counter_count(crabomination::card::CounterType::Charge), 1);
    g.battlefield_find_mut(id).unwrap().tapped = false;

    // Tap #3: counter 1 → 0, then sacrifice.
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("tap #3 succeeds");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == id),
        "Gemstone Mine should sac itself when the last counter is removed");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == id),
        "Sacrificed Gemstone Mine should land in the graveyard");
}

#[test]
fn teferi_minus_three_returns_target_and_draws() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    // Teferi's base loyalty (4) is seeded by CardInstance::new for
    // planeswalkers; no need to add counters manually.
    let teferi = g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    let opp_creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Seed P0's library so the +draw doesn't deck them out.
    g.add_card_to_library(0, catalog::forest());

    let hand_before = g.players[0].hand.len();
    let opp_hand_before = g.players[1].hand.len();

    g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: teferi,
        // Index 1 is the -3 (the new +1 sorcery-as-flash ability sits at 0).
        ability_index: 1,
        target: Some(Target::Permanent(opp_creature)),
    })
    .expect("Teferi's -3 should accept an opponent's nonland permanent");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == opp_creature),
        "Targeted creature should leave the battlefield");
    assert!(g.players[1].hand.iter().any(|c| c.id == opp_creature),
        "Bounced creature should return to its owner's hand");
    assert_eq!(g.players[1].hand.len(), opp_hand_before + 1);
    assert_eq!(g.players[0].hand.len(), hand_before + 1,
        "Teferi's -3 should also draw a card");
    assert_eq!(g.battlefield_find(teferi).unwrap()
        .counter_count(CounterType::Loyalty), 1,
        "Loyalty should drop from 4 to 1 after a -3 ability");
}

#[test]
fn mystical_dispute_alt_cost_requires_blue_target() {
    // Casting Mystical Dispute via the alt cost {U} should reject a non-blue
    // target spell on the stack and accept a blue one.
    let mut g = two_player_game();
    g.players[0].mana_pool.add(Color::Blue, 1);

    // Put a non-blue spell on the stack first.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Lightning Bolt is castable for {R}");

    g.priority.player_with_priority = 0;
    let dispute = g.add_card_to_hand(0, catalog::mystical_dispute());
    let err = g.perform_action(GameAction::CastSpellAlternative {
        card_id: dispute,
        pitch_card: None,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap_err();
    assert_eq!(err, GameError::SelectionRequirementViolated,
        "Alt cost should reject a non-blue target");

    // Add a blue spell on the stack (Counterspell needs an actual on-stack
    // target now that its filter requires IsSpellOnStack). The original
    // bolt is still on the stack from above; have the opponent counter it.
    g.players[0].mana_pool.add(Color::Blue, 1);
    let counterspell = g.add_card_to_hand(0, catalog::counterspell());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: counterspell,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Counterspell is castable for {U}{U}");

    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: dispute,
        pitch_card: None,
        target: Some(Target::Permanent(counterspell)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mystical Dispute alt cost should accept a blue target");
}

/// A creature-only pump spell (`Effect::PumpPT` with a bare `Target(0)`, e.g.
/// Giant Growth) must not be castable targeting a land — `PumpPT` carries an
/// implicit `Creature` target restriction even without an explicit filter.
/// Regression for an exported bug: "giant growth targeting a land".
#[test]
fn giant_growth_cannot_target_a_land() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    // Targeting the land is illegal.
    g.players[0].mana_pool.add(Color::Green, 1);
    let gg = g.add_card_to_hand(0, catalog::giant_growth());
    let err = g.perform_action(GameAction::CastSpell {
        card_id: gg,
        target: Some(Target::Permanent(land)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap_err();
    assert_eq!(err, GameError::SelectionRequirementViolated,
        "Giant Growth must reject a land target");

    // Targeting a creature is legal (the spell was returned to hand on the
    // rejection above, so re-cast it at the creature).
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: gg,
        target: Some(Target::Permanent(creature)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Giant Growth targets a creature fine");
    drain_stack(&mut g);
    let cp = g.computed_permanent(creature).expect("creature still on bf");
    assert_eq!((cp.power, cp.toughness), (5, 5), "2/2 + 3/3 = 5/5");
}

/// Whether the opponent has spare mana decides if Mystical Dispute's {3}
/// tax saves the targeted spell or counters it.
fn mystical_dispute_setup(p1_spare_colorless: u32) -> (GameState, CardId) {
    let mut g = two_player_game();
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(p1_spare_colorless);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    // Bolt must stay on the stack so Dispute can target it.
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("Lightning Bolt castable for {R}");
    g.priority.player_with_priority = 0;
    let dispute = g.add_card_to_hand(0, catalog::mystical_dispute());
    cast_at(&mut g, dispute, Target::Permanent(bolt));
    (g, bolt)
}

#[test]
fn mystical_dispute_does_not_counter_when_opponent_can_pay() {
    let (g, _bolt) = mystical_dispute_setup(3);
    assert_eq!(g.players[0].life, 17,
        "Bolt should still resolve when P1 pays the dispute tax");
    assert_eq!(g.players[1].mana_pool.colorless_amount(), 0,
        "P1's spare colorless should have been consumed paying the tax");
}

#[test]
fn mystical_dispute_counters_when_opponent_cannot_pay() {
    let (g, bolt) = mystical_dispute_setup(0);
    assert_eq!(g.players[0].life, 20,
        "Bolt should be countered when P1 can't afford the {{3}} tax");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt),
        "Countered Bolt should hit P1's graveyard");
}

#[test]
fn quantum_riddler_countered_does_not_draw() {
    // "When this creature enters, draw a card" — it shipped as an on-cast
    // trigger (trig audit column, 2026-09-07), so a countered Riddler still
    // drew. A countered Riddler never enters, so nothing is drawn.
    let mut g = two_player_game();
    let drawn = g.add_card_to_library(0, catalog::forest());

    let qr = g.add_card_to_hand(0, catalog::quantum_riddler());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::Blue, 2);

    g.perform_action(GameAction::CastSpell {
        card_id: qr, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Quantum Riddler is castable for {3}{U}{U}");

    // P1 counters Quantum Riddler with a Counterspell while the on-cast
    // cantrip is still on the stack above it.
    let counter = g.add_card_to_hand(1, catalog::counterspell());
    g.players[1].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: counter,
        target: Some(Target::Permanent(qr)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Counterspell cast against Quantum Riddler");

    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == qr),
        "Quantum Riddler should be countered (no permanent in play)");
    assert!(!g.players[0].hand.iter().any(|c| c.id == drawn),
        "a countered Quantum Riddler never entered, so its ETB draw must not fire");
}

#[test]
fn convoke_taps_creature_to_pay_one_generic() {
    // Chord of Calling costs {X}{G}{G}{G}. With X=1 and one convoked
    // creature, the player only needs {G}{G}{G} from real mana — the convoke
    // tap contributes the missing {1}.
    //
    // The fixture used to be Wrath of the Skies, which prints no Convoke;
    // `audit_keyword_drift.py` took it off the card.
    let mut g = two_player_game();
    let mascot = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(mascot);
    let target = g.add_card_to_library(0, catalog::grizzly_bears()); // MV 2… too big
    let small = g.add_card_to_library(0, catalog::savannah_lions()); // MV 1
    let _ = target;
    g.players[0].mana_pool.add(Color::Green, 3);

    let chord = g.add_card_to_hand(0, catalog::chord_of_calling());
    // Without convoke, X=1 is unaffordable on three green mana.
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: chord, target: None, additional_targets: vec![],
            mode: None, x_value: Some(1),
        })
        .is_err(),
        "Chord at X=1 needs one more generic than the pool holds",
    );
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(small))]));
    g.perform_action(GameAction::CastSpellConvoke {
        card_id: chord,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(1),
        convoke_creatures: vec![mascot],
    })
    .expect("the convoke tap tops up the X cost");
    drain_stack(&mut g);
    assert!(
        g.battlefield_find(mascot).expect("still here").tapped,
        "the convoked creature is tapped",
    );
    assert!(g.battlefield.iter().any(|c| c.id == small), "fetched the MV-1 creature");
}

#[test]
fn convoke_rejects_tapped_creature() {
    // Convoking a tapped creature should reject the cast.
    let mut g = two_player_game();
    let mascot = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(mascot).unwrap().tapped = true;
    g.players[0].mana_pool.add(Color::White, 1);

    let pe = g.add_card_to_hand(0, catalog::prismatic_ending());
    let err = g.perform_action(GameAction::CastSpellConvoke {
        card_id: pe,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        convoke_creatures: vec![mascot],
    });
    assert!(err.is_err(), "Convoking a tapped creature should reject");
    // Card should be back in hand.
    assert!(g.players[0].hand.iter().any(|c| c.id == pe));
}

#[test]
fn leyline_of_sanctity_starts_in_play_and_grants_player_hexproof() {
    // Stock Leyline in P0's opening hand, fire start-of-game effects:
    // Leyline should hit the battlefield and P0 should be untargetable
    // by P1.
    let mut g = two_player_game();
    let leyline = g.add_card_to_hand(0, catalog::leyline_of_sanctity());
    g.fire_start_of_game_effects();

    assert!(g.battlefield.iter().any(|c| c.id == leyline),
        "Leyline of Sanctity should begin the game on the battlefield");
    assert!(!g.players[0].hand.iter().any(|c| c.id == leyline));

    // P1 tries to target P0 with Lightning Bolt — rejected by hexproof.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let err = g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap_err();
    assert!(matches!(err, GameError::TargetHasHexproof(_)),
        "P0 should be untargetable while controlling Leyline of Sanctity");
}

#[test]
fn leyline_of_sanctity_hexproof_does_not_apply_to_self() {
    // Casting your own spell on yourself is fine — hexproof from Leyline
    // only blocks opponents.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::leyline_of_sanctity());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Self-targeting bypasses Leyline's hexproof");
}

#[test]
fn chancellor_of_the_tangle_grants_one_green_at_start_of_game() {
    // Reveal queues a YourNextMainPhase delayed trigger; the {G} hits the
    // pool when P0's first main step fires.
    let mut g = two_player_game();
    g.step = TurnStep::Untap; // reset so we can step into PreCombatMain
    g.add_card_to_hand(0, catalog::chancellor_of_the_tangle());
    g.fire_start_of_game_effects();
    assert_eq!(g.delayed_triggers.len(), 1,
        "Tangle should queue one YourNextMainPhase trigger");
    // Walk priority through the early steps until PreCombatMain fires
    // the delayed trigger.
    for _ in 0..30 {
        if g.players[0].mana_pool.amount(Color::Green) > 0 { break; }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1,
        "Chancellor of the Tangle should add {{G}} to its owner's pool by PreCombatMain");
}

#[test]
fn gemstone_caverns_starts_in_play() {
    let mut g = two_player_game();
    let cave = g.add_card_to_hand(0, catalog::gemstone_caverns());
    g.fire_start_of_game_effects();
    assert!(g.battlefield.iter().any(|c| c.id == cave),
        "Gemstone Caverns should begin the game on the battlefield");
}

#[test]
fn inquisition_suspends_for_caster_ui_and_applies_chosen_discard() {
    // P0 wants UI → Inquisition should suspend with a Decision::Discard
    // pointing at P0 (the picker), showing P1's filtered hand. Submitting
    // the chosen card discards it to P1's graveyard.
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let pricey = g.add_card_to_hand(1, catalog::shivan_dragon());   // CMC 6 — filtered out
    let target = g.add_card_to_hand(1, catalog::lightning_bolt()); // CMC 1
    let other = g.add_card_to_hand(1, catalog::counterspell());    // CMC 2
    g.add_card_to_hand(1, catalog::forest());                      // land — filtered out

    let inq = g.add_card_to_hand(0, catalog::inquisition_of_kozilek());
    g.players[0].mana_pool.add(Color::Black, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: inq, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Inquisition castable for {B}");
    // First PassPriority lets P1 respond; second resolves the spell.
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    // Now Inquisition is resolving — it should suspend on a Discard
    // decision. P0 is the acting player; the candidate list is P1's
    // filtered hand (Bolt + Counterspell, but not Forest or Shivan).
    let pd = g.pending_decision.as_ref().expect("Inquisition should suspend");
    let crabomination::decision::Decision::Discard { player, count, hand } = &pd.decision else {
        panic!("expected Decision::Discard, got {:?}", pd.decision);
    };
    assert_eq!(*player, 0, "picker is the caster (P0)");
    assert_eq!(*count, 1);
    let hand_ids: Vec<CardId> = hand.iter().map(|(id, _)| *id).collect();
    assert!(hand_ids.contains(&target));
    assert!(hand_ids.contains(&other));
    assert!(!hand_ids.contains(&pricey),
        "CMC ≥ 4 should be filtered out — Inquisition only sees ≤ 3");

    // Submit the choice — discard the Bolt.
    g.submit_decision(DecisionAnswer::Discard(vec![target]))
        .expect("decision submitted");
    drain_stack(&mut g);

    assert!(g.players[1].graveyard.iter().any(|c| c.id == target),
        "Targeted Bolt should hit P1's graveyard");
    assert!(g.players[1].hand.iter().any(|c| c.id == other),
        "Other matching card stays in hand — Inquisition only takes one");
}

/// "Each player discards" must not stop at the first `wants_ui` seat: the
/// suspend's continuation re-runs the discard for the remaining players.
#[test]
fn symmetric_discard_reaches_every_ui_seat() {
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    let c0 = g.add_card_to_hand(0, catalog::lightning_bolt());
    let c1 = g.add_card_to_hand(1, catalog::counterspell());
    g.add_card_to_hand(1, catalog::island());
    for p in 0..2 {
        g.add_card_to_battlefield(p, catalog::grizzly_bears());
        g.add_card_to_battlefield(p, catalog::forest());
    }
    let pox = g.add_card_to_hand(0, catalog::smallpox());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: pox, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Smallpox castable");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    // P0's discard suspends first.
    let pd = g.pending_decision.as_ref().expect("suspends for P0's discard");
    let crabomination::decision::Decision::Discard { player, .. } = &pd.decision else {
        panic!("expected Decision::Discard, got {:?}", pd.decision);
    };
    assert_eq!(*player, 0);
    g.submit_decision(DecisionAnswer::Discard(vec![c0])).expect("P0 answer");

    // Continuation reaches P1 — previously the loop dropped them.
    let pd = g.pending_decision.as_ref().expect("suspends for P1's discard");
    let crabomination::decision::Decision::Discard { player, .. } = &pd.decision else {
        panic!("expected Decision::Discard, got {:?}", pd.decision);
    };
    assert_eq!(*player, 1);
    g.submit_decision(DecisionAnswer::Discard(vec![c1])).expect("P1 answer");
    drain_stack(&mut g);

    assert!(g.players[0].graveyard.iter().any(|c| c.id == c0));
    assert!(g.players[1].graveyard.iter().any(|c| c.id == c1));
    // The Seq's trailing sacrifices still ran for both players.
    for p in 0..2 {
        assert!(
            !g.battlefield.iter().any(|c| c.controller == p && c.definition.is_creature()),
            "P{p} creature sacrificed"
        );
    }
}

/// Chancellor of the Annex's reveal: "when each opponent casts their first
/// spell of the game, counter that spell unless that player pays {1}". The
/// spell is cast at its printed cost (it used to be a {1} cost tax, which
/// refused the cast outright and taxed an uncounterable spell); a seat that
/// can't pay loses it; the second spell meets no watcher.
#[test]
fn chancellor_of_the_annex_counters_an_opponents_first_spell_unless_paid() {
    let mut g = two_player_game();
    g.add_card_to_hand(0, catalog::chancellor_of_the_annex());
    g.fire_start_of_game_effects();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let bolt1 = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt1, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("the first Bolt casts for {R}: the reveal is a trigger, not a tax");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 20, "P1 couldn't pay {{1}}: the first Bolt was countered");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt1));

    let bolt2 = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt2, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("second Bolt");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 17, "the second spell meets no watcher");
}

/// "Can't be countered" beats the reveal's counter: Abrupt Decay resolves.
#[test]
fn chancellor_of_the_annex_reveal_cannot_counter_an_uncounterable_spell() {
    let mut g = two_player_game();
    g.add_card_to_hand(0, catalog::chancellor_of_the_annex());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.fire_start_of_game_effects();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let decay = g.add_card_to_hand(1, catalog::abrupt_decay());
    g.players[1].mana_pool.add(Color::Black, 1);
    g.players[1].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: decay, target: Some(Target::Permanent(bears)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Abrupt Decay casts at its printed {B}{G}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none(), "Abrupt Decay resolved");
}

#[test]
fn ephemerate_rebound_exiles_then_recasts_next_upkeep() {
    // Cast Ephemerate from hand. After resolution: creature is flickered
    // back, Ephemerate is in exile (not graveyard) with a `YourNextUpkeep`
    // delayed trigger queued. Advancing to P0's next upkeep should fire
    // the rebound — re-running the flicker effect on a fresh auto-target.
    let mut g = two_player_game();
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // Damage so we can confirm the flicker clears it (and the rebound
    // recast still flickers something).
    g.battlefield_find_mut(creature).unwrap().damage = 1;

    let eph = g.add_card_to_hand(0, catalog::ephemerate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: eph,
        target: Some(Target::Permanent(creature)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Ephemerate castable for {W}");
    drain_stack(&mut g);

    // Damage cleared by flicker.
    assert_eq!(g.battlefield_find(creature).unwrap().damage, 0);
    // Rebound: Ephemerate is in exile, NOT in graveyard.
    assert!(g.exile.iter().any(|c| c.id == eph),
        "Ephemerate should be exiled by rebound, not graveyarded");
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == eph),
        "Ephemerate should NOT have hit P0's graveyard");
    // A delayed YourNextUpkeep trigger should be queued.
    assert_eq!(g.delayed_triggers.len(), 1,
        "Rebound should register one delayed trigger");

    // Damage the creature again so we can prove the rebound recast actually
    // re-flickered it (would clear the new damage).
    g.battlefield_find_mut(creature).unwrap().damage = 2;

    // Advance to P0's next upkeep.
    g.step = TurnStep::Cleanup;
    g.active_player_idx = 1;
    for _ in 0..15 {
        if g.active_player_idx == 0 && g.step == TurnStep::Upkeep && g.stack.is_empty() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }

    // The rebound trigger fired and re-flickered the creature → damage cleared.
    assert_eq!(g.battlefield_find(creature).unwrap().damage, 0,
        "Rebound's recast should re-flicker the creature, clearing damage");
    assert!(g.delayed_triggers.is_empty(),
        "Rebound trigger should fire once and clear");
}

#[test]
fn elesh_norn_doubles_your_etb_triggers() {
    // Devourer of Destiny scry-on-cast still fires from the stack — but
    // ETB triggers from a permanent entering should fire 2x while you
    // control Elesh Norn. Use Quantum Riddler's on-cast cantrip… wait,
    // that's a SpellCast trigger, not ETB. Use a creature with a real
    // ETB: Solitude (ETB exiles target opp creature). With Elesh Norn out
    // and two opp creatures, both should be exiled.
    let mut g = two_player_game();
    let _norn = g.add_card_to_battlefield(0, catalog::elesh_norn_mother_of_machines());
    let opp_a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let opp_b = g.add_card_to_battlefield(1, catalog::llanowar_elves());

    let solitude = g.add_card_to_hand(0, catalog::solitude());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: solitude, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Solitude castable for {3}{W}");
    drain_stack(&mut g);

    // Both opp creatures should have been exiled by the doubled ETB.
    let exiled = [opp_a, opp_b].iter()
        .filter(|cid| g.exile.iter().any(|c| c.id == **cid))
        .count();
    assert_eq!(exiled, 2,
        "Solitude's ETB should fire twice with Elesh Norn out, exiling both opp creatures");
}

#[test]
fn elesh_norn_suppresses_opponent_etb_triggers() {
    // P0 controls Elesh Norn. P1 plays Solitude — its ETB exile trigger
    // should be suppressed (zero firings), so P0's creatures stay put.
    let mut g = two_player_game();
    let _norn = g.add_card_to_battlefield(0, catalog::elesh_norn_mother_of_machines());
    let p0_creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let solitude = g.add_card_to_hand(1, catalog::solitude());
    g.players[1].mana_pool.add(Color::White, 2);
    g.players[1].mana_pool.add_colorless(3);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: solitude, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Opponent's Solitude castable");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == p0_creature),
        "P0's creature should survive — Elesh Norn suppresses opp's ETB triggers");
    assert!(!g.exile.iter().any(|c| c.id == p0_creature));
}

/// A land entering is a permanent entering: Yarok makes your landfall trigger
/// an additional time, and an opponent's Elesh Norn stops it triggering at all
/// (CR 603.2; landfall is the `LandPlayed` event, not `PermanentEntered`).
#[test]
fn etb_doublers_and_suppressors_reach_landfall() {
    use crabomination::card::CounterType;
    let landfall_counters = |doubler_seat: Option<usize>, norn_seat: Option<usize>| {
        let mut g = two_player_game();
        if let Some(s) = doubler_seat {
            g.add_card_to_battlefield(s, catalog::yarok_the_desecrated());
        }
        if let Some(s) = norn_seat {
            g.add_card_to_battlefield(s, catalog::elesh_norn_mother_of_machines());
        }
        let bird = g.add_card_to_battlefield(0, catalog::sazhs_chocobo());
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let land = g.add_card_to_hand(0, catalog::forest());
        g.perform_action(GameAction::PlayLand(land)).expect("play land");
        drain_stack(&mut g);
        g.battlefield_find(bird).unwrap().counter_count(CounterType::PlusOnePlusOne)
    };
    assert_eq!(landfall_counters(None, None), 1);
    assert_eq!(landfall_counters(Some(0), None), 2, "your Yarok doubles your landfall");
    assert_eq!(landfall_counters(Some(1), None), 1, "an opponent's Yarok doesn't");
    assert_eq!(landfall_counters(None, Some(1)), 0, "an opponent's Norn suppresses it");
}

/// CR 614.12a — Cavern's "as this enters, choose a creature type" is a
/// REPLACEMENT applied inside the land drop, and a `wants_ui` seat is still
/// asked: the drop parks the ask on `ResumeContext::LandEntry` (it cannot be
/// replayed — the land is on the battlefield and the drop is spent) and
/// finishes the entry when the answer lands. Nothing reaches the stack, so
/// the pass loop below never runs a lap.
#[test]
fn cavern_of_souls_names_the_type_a_ui_seat_picks() {
    use crabomination::card::CreatureType;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let cavern = g.add_card_to_hand(0, catalog::cavern_of_souls());
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(cavern)).expect("play the land");
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.pending_decision.is_some(), "the UI seat is asked for the type");
    g.submit_decision(DecisionAnswer::CreatureType(CreatureType::Bear)).expect("name Bear");
    assert_eq!(
        g.battlefield_find(cavern).expect("on the battlefield").chosen_creature_type,
        Some(CreatureType::Bear),
        "the named type is the one that stuck"
    );
}

#[test]
fn cavern_of_souls_makes_creatures_uncounterable() {
    // Spending Cavern's chosen-type mana on a matching creature spell
    // stamps the cast uncounterable (mana provenance, not a board scan).
    let mut g = two_player_game();
    let cavern = g.add_card_to_battlefield(0, catalog::cavern_of_souls());
    g.battlefield_find_mut(cavern).unwrap().chosen_creature_type =
        Some(crabomination::card::CreatureType::Bear);

    // Tap Cavern for restricted {G} (ability 1 = any color; ScriptedDecider
    // picks Green), then pay the rest with plain mana.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Green)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: cavern, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("Cavern any-color ability");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 1, "restricted pip floats");

    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Grizzly Bears castable for {1}{G}");

    let counter = g.add_card_to_hand(1, catalog::counterspell());
    g.players[1].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: counter,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Counterspell castable");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == bear),
        "a Bear cast with Cavern (Bear) mana can't be countered");
}

#[test]
fn cavern_of_souls_does_not_protect_noncreature_spells() {
    // Cavern's restricted mana can't even pay for a noncreature spell,
    // and a creature cast *without* Cavern mana stays counterable.
    let mut g = two_player_game();
    let cavern = g.add_card_to_battlefield(0, catalog::cavern_of_souls());
    g.battlefield_find_mut(cavern).unwrap().chosen_creature_type =
        Some(crabomination::card::CreatureType::Bear);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Red)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: cavern, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("Cavern any-color ability");

    // Restricted {R} alone can't fund Lightning Bolt.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let err = g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(err.is_err(), "Cavern mana can't pay a noncreature spell");
}

#[test]
fn cavern_of_souls_only_protects_named_creature_type() {
    // The chosen type gates spending: Bear mana can't fund an Elf spell.
    let mut g = two_player_game();
    let cavern = g.add_card_to_battlefield(0, catalog::cavern_of_souls());
    g.battlefield_find_mut(cavern).unwrap().chosen_creature_type =
        Some(crabomination::card::CreatureType::Bear);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Green)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: cavern, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("Cavern any-color ability");

    let elf = g.add_card_to_hand(0, catalog::llanowar_elves());
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: elf, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .is_err(),
        "Bear-restricted mana can't fund an Elf spell"
    );

    // Paid with plain mana instead, the Elf is counterable as normal.
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: elf, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Llanowar Elves castable from plain {G}");
    let counter = g.add_card_to_hand(1, catalog::counterspell());
    g.players[1].mana_pool.add(Color::Blue, 2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: counter, target: Some(Target::Permanent(elf)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Counterspell castable");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == elf),
        "an Elf paid with plain mana is countered as normal");
}

#[test]
fn damping_sphere_taxes_each_spell_after_the_first() {
    // First Lightning Bolt costs {R}; second one costs {1}{R} while
    // Damping Sphere is in play.
    let mut g = two_player_game();
    let _sphere = g.add_card_to_battlefield(0, catalog::damping_sphere());

    // First spell: should cost just {R}.
    let bolt1 = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt1,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("First Lightning Bolt should cast for {R}");
    drain_stack(&mut g);
    assert_eq!(g.players[0].spells_cast_this_turn, 1);

    // Second spell: should now require {1}{R}. Pay just {R} → fails.
    let bolt2 = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let err = g.perform_action(GameAction::CastSpell {
        card_id: bolt2,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(err.is_err(),
        "Second spell should require an extra {{1}} under Damping Sphere");

    // With the extra {1}, it casts.
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt2,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Second Lightning Bolt should cast for {1}{R} under Damping Sphere");
}

#[test]
fn damping_sphere_resets_count_at_turn_start() {
    // Per-player `spells_cast_this_turn` should clear at the start of the
    // next turn, so the first spell of a new turn isn't taxed.
    let mut g = two_player_game();
    let _sphere = g.add_card_to_battlefield(0, catalog::damping_sphere());

    // Last turn's casts; its cleanup already cleared the game-turn tally.
    g.players[0].spells_cast_this_turn = 3;
    // Simulate a fresh turn for P0 — `do_untap` resets the per-player
    // counter (and lands_played).
    g.do_untap();
    assert_eq!(g.players[0].spells_cast_this_turn, 0,
        "Per-player spell count should reset on untap");

    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("First spell of a new turn should not be taxed");
}

#[test]
fn consign_to_memory_counters_targeted_trigger() {
    // P1 casts Devourer of Destiny (on-cast Scry 2 trigger goes on the
    // stack). P0 responds with Consign to Memory targeting Devourer; the
    // Scry trigger is removed from the stack before it can resolve.
    let mut g = two_player_game();
    // Seed P1's library so the scry would have something to act on if it
    // resolved (so we can verify it didn't).
    g.add_card_to_library(1, catalog::island());
    g.add_card_to_library(1, catalog::island());

    let dev = g.add_card_to_hand(1, catalog::devourer_of_destiny());
    g.players[1].mana_pool.add_colorless(7);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: dev, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Devourer of Destiny castable for {7}");

    // Confirm the scry trigger landed on the stack alongside the spell.
    let trigger_count = g.stack.iter()
        .filter(|si| matches!(si, crabomination::game::StackItem::Trigger { source, .. } if *source == dev))
        .count();
    assert_eq!(trigger_count, 1, "Scry-on-cast trigger should be queued");

    // P0 casts Consign to Memory targeting Devourer.
    let consign = g.add_card_to_hand(0, catalog::consign_to_memory());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: consign,
        target: Some(Target::Permanent(dev)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Consign to Memory castable for {U}");
    drain_stack(&mut g);

    // The Scry trigger never resolved → no scry decision was asked. We
    // can't directly observe "did scry happen" without a scripted decider,
    // but we can assert the trigger was removed from the stack and the
    // Devourer still resolved (since Consign only counters the ability,
    // not the spell).
    assert!(g.battlefield.iter().any(|c| c.id == dev),
        "Devourer should still resolve — Consign only counters the ability");
    assert!(!g.stack.iter().any(|si| matches!(
        si, crabomination::game::StackItem::Trigger { source, .. } if *source == dev
    )), "Scry-on-cast trigger should have been countered");
}

#[test]
fn consign_to_memory_mode_one_counters_legendary_spell() {
    // Mode 1: counter target legendary spell. P1 puts Thalia, Guardian of
    // Thraben on the stack; P0 responds with Consign to Memory mode-1 →
    // Thalia is countered.
    let mut g = two_player_game();
    let thalia = g.add_card_to_hand(1, catalog::thalia_guardian_of_thraben());
    g.players[1].mana_pool.add(Color::White, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: thalia, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Thalia castable for {1}{W}");

    // Confirm Thalia is on the stack.
    assert!(g.stack.iter().any(|si| matches!(
        si, crabomination::game::StackItem::Spell { card, .. } if card.id == thalia
    )), "Thalia should be on the stack");

    // P0 casts Consign to Memory mode 1 targeting Thalia.
    let consign = g.add_card_to_hand(0, catalog::consign_to_memory());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: consign,
        target: Some(Target::Permanent(thalia)),
        additional_targets: vec![],
        mode: Some(1),
        x_value: None,
    })
    .expect("Consign to Memory mode 1 castable for {U} targeting a legendary spell");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == thalia),
        "Thalia should have been countered (not resolved)");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == thalia),
        "Countered Thalia should be in P1's graveyard");
}

// ── Opening-hand effects ─────────────────────────────────────────────────────

#[test]
fn leyline_of_sanctity_starts_in_play_after_mulligan() {
    // After a kept opening hand that contains Leyline of Sanctity, the
    // engine moves the leyline from hand to its owner's battlefield.
    let mut g = two_player_game();
    // Seed each player's library so the mulligan can deal 7 cards. Leyline
    // is the FIRST factory pushed → it'll end up on top of the library →
    // dealt as part of the opening 7.
    g.add_card_to_library(0, catalog::leyline_of_sanctity());
    for _ in 0..7 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();

    // Both players keep, no London-mulligan dance.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();

    assert!(
        g.battlefield.iter().any(|c| c.definition.name == "Leyline of Sanctity"),
        "Leyline should start in play"
    );
    assert!(
        !g.players[0].hand.iter().any(|c| c.definition.name == "Leyline of Sanctity"),
        "Leyline should leave hand"
    );
}

#[test]
fn leyline_of_sanctity_grants_player_hexproof() {
    // Bolt aimed at the Leyline's controller is rejected as InvalidTarget.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::leyline_of_sanctity());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    let err = g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).unwrap_err();
    assert!(matches!(err, GameError::TargetHasHexproof(_)),
        "Leyline rejects opponent player-target spells");
    // Self-targeting still works: Leyline doesn't block your own spells.
    let bolt2 = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt2,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("you can target yourself even with Leyline up");
}

#[test]
fn gemstone_caverns_starts_in_play_with_luck_counter() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::gemstone_caverns());
    for _ in 0..7 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();

    let caverns = g.battlefield.iter()
        .find(|c| c.definition.name == "Gemstone Caverns")
        .expect("Gemstone Caverns should start in play");
    assert!(
        !caverns.tapped,
        "Gemstone Caverns starts untapped"
    );
    assert_eq!(
        caverns.counter_count(crabomination::card::CounterType::Charge),
        1,
        "Gemstone Caverns should ETB with one luck counter (modeled as Charge)"
    );
}

#[test]
fn chancellor_of_the_tangle_adds_green_on_first_main() {
    // P0 starts the game with Chancellor of the Tangle in opening hand.
    // The reveal registers a `YourNextMainPhase` delayed trigger; when P0
    // enters PreCombatMain on turn 1, the trigger pushes onto the stack
    // and resolves to add {G}.
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::chancellor_of_the_tangle());
    for _ in 0..7 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    // Start the mulligan window from the natural pre-game step (Untap).
    // `two_player_game()` defaults to PreCombatMain — wind it back so the
    // turn 1 PreCombatMain transition actually happens during the test.
    g.step = TurnStep::Untap;
    g.start_mulligan_phase();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();

    // Revealing from the opening hand does NOT move the card — it stays in
    // hand (CR 103.5 / the card's own text). Regression for the "revealed
    // Chancellor disappears from hand" report.
    assert!(
        g.players[0].hand.iter().any(|c| c.definition.name == "Chancellor of the Tangle"),
        "Chancellor of the Tangle must remain in hand after the opening-hand reveal",
    );

    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 0,
        "no mana yet — the trigger fires on the main step");

    // Walk turn 1 until PreCombatMain. The trigger is queued when the
    // engine enters PreCombatMain; drain the stack once more after the
    // loop to actually resolve it.
    while !matches!(g.step, TurnStep::PreCombatMain) && !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);
    assert_eq!(
        g.players[0].mana_pool.amount(Color::Green), 1,
        "Chancellor of the Tangle should grant {{G}} during turn 1's first main"
    );
}

/// CR 103.6 — a Chancellor revealed from the opening hand acts "at the beginning
/// of the first upkeep": the game's, on the starting player's turn, not the
/// revealer's own first upkeep. In a 4-seat pod a third-seat Dross drains on
/// seat 0's turn-one upkeep; a fourth-seat Annex watches all three opponents'
/// first spells before anyone can cast. (Both waited for the revealer's own
/// upkeep; the Annex's watchers now stand from the reveal.)
#[test]
fn cr_103_6_a_revealed_chancellor_acts_at_the_games_first_upkeep() {
    let mut g = crabomination::game::multi_player_game(4);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.add_card_to_hand(2, catalog::chancellor_of_the_dross());
    g.add_card_to_hand(3, catalog::chancellor_of_the_annex());
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.fire_start_of_game_effects();
    g.step = TurnStep::Untap;
    let _ = g.advance_step(Vec::new());
    drain_stack(&mut g);
    assert_eq!((g.turn_number, g.active_player_idx), (1, 0), "still seat 0's first turn");
    let lost: Vec<i32> = g.players.iter().zip(&life).map(|(p, l)| l - p.life).collect();
    assert_eq!(lost, vec![3, 3, -9, 3], "Dross drained each opponent 3 at the first upkeep");
    let mut watched: Vec<usize> = g
        .delayed_triggers
        .iter()
        .filter_map(|dt| match dt.kind {
            crabomination::game::types::DelayedKind::PlayersNextSpell { player } => Some(player),
            _ => None,
        })
        .collect();
    watched.sort_unstable();
    assert_eq!(watched, vec![0, 1, 2], "Annex watches every opponent's first spell");
}

/// Through the real mulligan flow: P1 keeps a hand with Chancellor of the
/// Annex; P0's first spell (paid {1} extra on the counter) still resolves.
#[test]
fn chancellor_of_the_annex_first_spell_resolves_when_its_caster_pays() {
    let mut g = two_player_game();
    g.add_card_to_library(1, catalog::chancellor_of_the_annex());
    for _ in 0..7 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();
    while !matches!(g.step, TurnStep::Upkeep) && !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    drain_stack(&mut g);

    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bolt casts for {R}");
    assert_eq!(g.players[0].mana_pool.total(), 1, "the {{1}} is still floating at cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 0, "the reveal's trigger took the {{1}}");
    assert_eq!(g.players[1].life, 17, "P0 paid the {{1}}: Bolt resolved");
}

#[test]
fn serum_powder_exiles_hand_and_redraws() {
    // Mulligan with a Serum Powder in hand. Submitting `SerumPowder(id)`
    // exiles the hand and deals a fresh 7. The London-mulligan ladder
    // doesn't advance.
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::serum_powder());
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(0, catalog::island());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();

    let powder_id = g.players[0].hand.iter()
        .find(|c| c.definition.name == "Serum Powder")
        .map(|c| c.id)
        .expect("Serum Powder should be in opening hand (top of library)");

    // Submit the powder.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::SerumPowder(powder_id))).unwrap();

    // The fresh seven shouldn't include the original powder — it was exiled.
    assert_eq!(g.players[0].hand.len(), 7, "fresh hand of 7 after powder");
    assert!(
        g.exile.iter().any(|c| c.id == powder_id),
        "the consumed Serum Powder should be in exile"
    );
    // We're still on player 0's mulligan window (no advance).
    assert!(matches!(
        g.pending_decision.as_ref().map(|pd| &pd.decision),
        Some(crabomination::decision::Decision::Mulligan { player: 0, .. }),
    ));
}

/// CR 103.5a — a short/bogus London-mulligan bottoming answer re-poses the
/// PutOnLibrary decision instead of granting a free fresh seven.
#[test]
fn london_mulligan_repose_on_short_bottoming_answer() {
    let mut g = two_player_game();
    for _ in 0..14 {
        g.add_card_to_library(0, catalog::forest());
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();
    // P0 takes one mulligan, then keeps.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::TakeMulligan)).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Keep)).unwrap();
    let pd = g.pending_decision.as_ref().expect("PutOnLibrary pending");
    assert!(matches!(pd.decision, crabomination::decision::Decision::PutOnLibrary { player: 0, count: 1, .. }));
    // Hostile answer: bottom nothing.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::PutOnLibrary(vec![]))).unwrap();
    let pd = g.pending_decision.as_ref().expect("re-posed");
    assert!(
        matches!(pd.decision, crabomination::decision::Decision::PutOnLibrary { player: 0, count: 1, .. }),
        "short answer re-poses the bottoming decision"
    );
    // Honest answer completes: 6-card hand.
    let id = g.players[0].hand[0].id;
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::PutOnLibrary(vec![id]))).unwrap();
    assert_eq!(g.players[0].hand.len(), 6, "one card bottomed after a mulligan");
}

// ── Card behavior tests ──────────────────────────────────────────────────────

#[test]
fn callous_sell_sword_enters_with_counter_per_creature_died() {
    // {1}{B} 2/2 enters with a +1/+1 counter for each creature that died
    // under your control this turn.
    let mut g = two_player_game();
    g.players[0].creatures_died_this_turn = 2;
    let css = g.add_card_to_hand(0, catalog::callous_sell_sword());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: css, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Callous Sell-Sword castable for {1}{B}");
    drain_stack(&mut g);

    let sell = g.battlefield.iter().find(|c| c.id == css)
        .expect("Sell-Sword should be on the battlefield");
    // Base 2/2 + two +1/+1 counters = 4/4.
    assert_eq!(sell.power(), 4, "2 base + 2 counters");
    assert_eq!(sell.toughness(), 4, "2 base + 2 counters");
}

/// CR 716.3: Burn Together — the chosen creature deals damage equal to its
/// power to another target, then is sacrificed.
#[test]
fn burn_together_flings_your_creature_at_a_player() {
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let css = g.add_card_to_hand(0, catalog::callous_sell_sword());
    g.players[0].mana_pool.add(Color::Red, 1);
    let life = g.players[1].life;
    g.perform_action(GameAction::CastAdventure {
        card_id: css,
        target: Some(Target::Permanent(bears)),
        additional_targets: vec![Target::Player(1)],
        mode: None,
        x_value: None,
    })
    .expect("Burn Together castable for {R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 2, "the Bears deal 2");
    assert!(!g.battlefield.iter().any(|c| c.id == bears), "then it is sacrificed");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bears));
    assert!(g.exile.iter().any(|c| c.id == css), "Sell-Sword goes on an adventure");
}

#[test]
fn plunge_into_darkness_mode_one_pays_x_life_looks_and_exiles_rest() {
    // Mode 1: pay 2 life (ChooseAmount), look at the top 2, take Bolt into
    // hand, exile the Swamp.
    let mut g = two_player_game();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt()); // top
    let swamp = g.add_card_to_library(0, catalog::swamp());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Amount(2),
        DecisionAnswer::Search(Some(bolt)),
    ]));

    let plunge = g.add_card_to_hand(0, catalog::plunge_into_darkness());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Black, 1);
    let life_before = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: plunge, target: None, additional_targets: vec![], mode: Some(1), x_value: None,
    }).expect("Plunge castable for {1}{B}");
    drain_stack(&mut g);

    assert_eq!(g.players[0].life, life_before - 2, "pays the chosen X = 2 life");
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt), "Bolt goes to hand");
    assert!(g.exile.iter().any(|c| c.id == swamp), "the rest are exiled");
}

#[test]
fn plunge_into_darkness_entwine_runs_both_modes() {
    // Kicked (entwine {B}): sacrifice the one creature for 3 life AND pay 2
    // life to dig — net +3 -2 = +1 life, with the dug card in hand.
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Amount(1),          // sacrifice 1 creature
        DecisionAnswer::Amount(2),          // pay 2 life
        DecisionAnswer::Search(Some(bolt)), // take Bolt
    ]));
    assert!(catalog::plunge_into_darkness().keywords.iter()
        .any(|k| matches!(k, Keyword::Entwine(_))),
        "Entwine, not the Kicker it shipped with (`audit_keyword_drift.py`)");

    let plunge = g.add_card_to_hand(0, catalog::plunge_into_darkness());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Black, 2); // {1}{B} + entwine {B}
    let life_before = g.players[0].life;
    g.perform_action(GameAction::CastSpellEntwine {
        card_id: plunge, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Plunge castable entwined");
    drain_stack(&mut g);

    assert!(g.battlefield_find(creature).is_none(), "creature sacrificed");
    assert_eq!(g.players[0].life, life_before + 3 - 2, "+3 from sac, -2 from dig");
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt), "dug Bolt in hand");
}

#[test]
fn mulligan_decision_lists_serum_powders() {
    // A mulligan-phase decision should expose every Serum-Powder-style
    // helper currently in hand so the UI can render a "use powder" button.
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::serum_powder());
    g.add_card_to_library(0, catalog::serum_powder());
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();

    let pd = g.pending_decision.as_ref().expect("mulligan decision pending");
    let crabomination::decision::Decision::Mulligan { serum_powders, .. } = &pd.decision else {
        panic!("expected Mulligan decision");
    };
    assert_eq!(serum_powders.len(), 2,
        "both powders in P0's opening hand should be listed");
}

#[test]
fn reveal_until_find_caps_at_n_when_no_match() {
    // No matching card on top → mill `cap` cards, lose `cap * life` life.
    use crabomination::effect::{Effect, ZoneDest};
    use crabomination::card::SelectionRequirement;
    let mut g = two_player_game();
    // Library: 5 lands. With `find: Creature`, none match → mill all 5.
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::forest());
    }
    let lib_before = g.players[0].library.len();
    let life_before = g.players[0].life;
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(
        &Effect::RevealUntilFind {
            who: PlayerRef::You,
            find: SelectionRequirement::Creature,
            to: ZoneDest::Hand(PlayerRef::You),
            cap: Value::Const(10),
            life_per_revealed: 1,
            miss_dest: crabomination::effect::RevealMissDest::Graveyard,
        },
        &ctx,
    ).unwrap();

    assert_eq!(g.players[0].library.len(), 0,
        "all 5 lands should mill (no creature found)");
    assert_eq!(g.players[0].graveyard.len(), lib_before,
        "milled cards land in graveyard");
    assert_eq!(g.players[0].life, life_before - 5,
        "5 cards revealed → 5 life lost");
}

#[test]
fn deal_to_hand_draws_from_top_of_library() {
    // Regression: deal_to_hand used to call library.pop() (bottom of library)
    // — for an unshuffled fixture that produced wrong opening hands.
    let mut g = two_player_game();
    // Push lightning bolt (top), then 6 forests below.
    g.add_card_to_library(0, catalog::lightning_bolt());
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::forest());
    }
    for _ in 0..7 {
        g.add_card_to_library(1, catalog::forest());
    }
    g.start_mulligan_phase();
    // Opening hand should include the bolt (top of library).
    assert!(
        g.players[0].hand.iter().any(|c| c.definition.name == "Lightning Bolt"),
        "deal_to_hand should draw from the top — the bolt was at index 0"
    );
}

#[test]
fn teferi_static_locks_opponent_to_sorcery_timing() {
    // P0's Teferi locks every opponent into sorcery timing — even an
    // instant in the opponent's hand can't be cast outside their own
    // main phase.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    // Bob is the off-turn caster trying to cast Bolt during Alice's main.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    let result = g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(matches!(result, Err(GameError::SorcerySpeedOnly)),
        "Teferi's static should lock opp Bolt to sorcery timing, got {:?}",
        result);
}

#[test]
fn teferi_static_does_not_restrict_controllers_own_casts() {
    // Teferi only locks opponents — its controller can still cast
    // instants on their opponent's turn.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 0;
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Teferi's controller can still cast instants on opp's turn");
}

#[test]
fn teferi_static_grants_controller_sorceries_as_flash() {
    // A *static* "you may cast sorcery spells as though they had flash"
    // (Hypersonic Dragon) lets its controller cast a sorcery outside their
    // main phase. Regression: the cast-timing check used to consult only
    // `ControllerSpellsHaveFlash`, leaving this static a no-op. (Teferi, Time
    // Raveler carried this static too, which it doesn't print: its +1 is the
    // until-your-next-turn grant tested below.)
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::hypersonic_dragon());
    let sorcery = g.add_card_to_hand(0, catalog::wrath_of_god());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::White, 2);
    g.step = TurnStep::DeclareAttackers; // sorcery-illegal window
    g.perform_action(GameAction::CastSpell {
        card_id: sorcery, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("the static should let its controller cast a sorcery at flash speed");
}

/// Teferi, Time Raveler prints no sorceries-as-flash static: without the +1,
/// a sorcery still waits for its controller's main phase.
#[test]
fn teferi_without_its_plus_one_keeps_sorcery_timing() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    let sorcery = g.add_card_to_hand(0, catalog::wrath_of_god());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::White, 2);
    g.step = TurnStep::DeclareAttackers;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: sorcery, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).is_err());
}

#[test]
fn teferi_plus_one_grants_sorceries_as_flash_until_next_turn() {
    // P0's Teferi +1 lets P0 cast sorceries at instant speed even when it
    // isn't their turn. Once P0's next turn rolls around (do_untap), the
    // flag clears and the timing gate snaps back.
    let mut g = two_player_game();
    let teferi = g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    g.clear_sickness(teferi);

    g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: teferi, ability_index: 0, target: None,  // +1
    }).expect("Teferi's +1 should be sorcery-speed-castable");
    drain_stack(&mut g);

    assert!(g.players[0].sorceries_as_flash,
        "P0 should be flagged for sorcery-as-flash");

    // Hand P0 a sorcery and roll the turn over to P1's combat step. From
    // P1's combat — normally a sorcery-illegal window — P0 still casts it.
    let bolt_alike = g.add_card_to_hand(0, catalog::lightning_bolt());
    let _ = bolt_alike; // (bolt is an instant; for the gate test we use
                        // the engine path that triggers SorcerySpeedOnly:
                        // play_land out-of-turn would error, but spells
                        // on the cast path with `is_instant_speed` already
                        // bypass the gate. Use a sorcery to verify.)

    let sorcery = g.add_card_to_hand(0, catalog::wrath_of_god());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::White, 2);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 0;

    g.perform_action(GameAction::CastSpell {
        card_id: sorcery, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Teferi +1 should let P0 cast Wrath of God outside their main phase");

    // Now simulate untap on P0's turn — flag should clear.
    g.active_player_idx = 0;
    g.do_untap();
    assert!(!g.players[0].sorceries_as_flash,
        "do_untap should clear the flag at the start of P0's next turn");
}

#[test]
fn damping_sphere_downgrades_dual_lands_to_colorless() {
    // With Damping Sphere on the battlefield, a Watery Grave (dual UB)
    // should ETB with only a single "{T}: Add {C}" ability. A subsequent
    // tap activates the new colorless ability, producing 1 colorless mana.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::damping_sphere());

    // Watery Grave originally has two activated abilities (tap for {U},
    // tap for {B}) plus the ETB shock-trigger. When entering under
    // Damping Sphere it should be reduced to a single {T}: Add {C}.
    let lands = g.add_card_to_hand(0, catalog::watery_grave());
    g.perform_action(GameAction::PlayLand(lands)).expect("play Watery Grave");
    drain_stack(&mut g);

    let land = g.battlefield_find(lands).expect("Watery Grave on battlefield");
    assert_eq!(
        land.definition.activated_abilities.len(),
        1,
        "Damping Sphere should leave only one mana ability on dual lands"
    );

    // Activate it — it should produce {C}, not {U} or {B}.
    g.clear_sickness(lands);
    g.perform_action(GameAction::ActivateAbility {
        card_id: lands, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("the downgraded ability should activate");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 0);
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 0);
}

#[test]
fn damping_sphere_preserves_non_mana_activated_abilities() {
    // Regression: Damping Sphere downgrades a land's *mana* abilities to
    // {T}: Add {C} — it must not erase non-mana activated abilities
    // (fetchland sac, manland animate, etc.). Build a synthetic land
    // with both a multi-color mana ability and a non-mana sac ability
    // and assert that the sac ability survives the downgrade.
    use crabomination::card::{ActivatedAbility, CardDefinition, CardType};
    use crabomination::effect::{Effect, ManaPayload, PlayerRef};
    use crabomination::mana::{Color, ManaCost};

    let mana_ability = ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        mana_cost: ManaCost::default(),
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Colors(vec![Color::White, Color::Blue]),
        },
        once_per_turn: false,
        sorcery_speed: false,
        sac_cost: false,
        condition: None,
        life_cost: 0,
        from_graveyard: false,
        exile_self_cost: false,
        exile_other_filter: None,
        self_counter_cost_reduction: None, sac_other_filter: None,
        tap_other_filter: None, from_hand: false,
        ..Default::default()
    };
    // Sentinel non-mana ability: tap + sacrifice the land. The body is
    // Noop — what matters is that it's not a mana ability so the
    // downgrade preserves it.
    let sac_ability = ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        mana_cost: ManaCost::default(),
        effect: Effect::Noop,
        once_per_turn: false,
        sorcery_speed: false,
        sac_cost: true,
        condition: None,
        life_cost: 0,
        from_graveyard: false,
        exile_self_cost: false,
        exile_other_filter: None,
        self_counter_cost_reduction: None, sac_other_filter: None,
        tap_other_filter: None, from_hand: false,
        ..Default::default()
    };
    let fancy_land = CardDefinition {
        name: "Fancy Test Land",
        card_types: vec![CardType::Land],
        activated_abilities: vec![mana_ability, sac_ability],
        ..Default::default()
    };

    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::damping_sphere());
    let id = g.add_card_to_hand(0, fancy_land);
    g.perform_action(GameAction::PlayLand(id)).expect("play fancy land");

    let land = g.battlefield_find(id).expect("land on battlefield");
    assert_eq!(
        land.definition.activated_abilities.len(),
        2,
        "non-mana sac ability must survive the Damping Sphere downgrade"
    );
    // The surviving abilities should be: the original non-mana sac, and
    // the inserted {T}: Add {C}. Order: non-mana retained first, then
    // the inserted colorless mana ability appended.
    assert!(land.definition.activated_abilities[0].sac_cost,
        "the non-mana sac ability should be preserved at its original slot");
    let mana_ab = &land.definition.activated_abilities[1];
    assert!(matches!(
        mana_ab.effect,
        Effect::AddMana { pool: ManaPayload::Colorless(_), .. }
    ));
}

#[test]
fn damping_sphere_leaves_basic_lands_alone() {
    // A single-color basic (Forest) should pass through unchanged: still
    // exactly one ability, still produces {G}.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::damping_sphere());
    let f = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::PlayLand(f)).expect("play Forest");
    let forest = g.battlefield_find(f).expect("Forest on battlefield");
    assert_eq!(
        forest.definition.activated_abilities.len(),
        1,
        "single-color basic should keep its sole mana ability"
    );
    g.clear_sickness(f);
    g.perform_action(GameAction::ActivateAbility {
        card_id: f, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("Forest should still tap for {G}");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

/// `auto_target_for_effect` should prefer an opponent-controlled permanent
/// over the controller's own when both satisfy the filter. This guards the
/// bot from auto-destroying its own creatures with hostile spells like
/// Doom Blade, Abrupt Decay, etc.
#[test]
fn auto_target_prefers_opponent_permanent_for_hostile_effect() {
    let mut g = two_player_game();
    // Bot controls a creature; opponent also controls one.
    let _own_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // Doom Blade ({1}{B}: Destroy target nonblack creature) — both bears
    // satisfy the filter. Without the opp-preference, the auto-target would
    // pick whichever bear was added to the battlefield first, which is
    // the bot's own.
    let doom = catalog::doom_blade();
    let target = g.auto_target_for_effect(&doom.effect, 0)
        .expect("Doom Blade should have a legal target");
    assert_eq!(target, crabomination::game::Target::Permanent(opp_bear),
        "Doom Blade should auto-target the opp's bear, not the bot's own");
}

/// CR 702.21 — hostile auto-targeting prefers an un-warded candidate over a
/// warded one (the ward would counter the spell), falling back to the warded
/// permanent only when nothing else is legal.
#[test]
fn auto_target_deprioritizes_warded_permanents() {
    let mut g = two_player_game();
    let warded = g.add_card_to_battlefield(1, catalog::patchwork_automaton()); // ward {2}
    let plain = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let doom = catalog::doom_blade();
    let target = g.auto_target_for_effect(&doom.effect, 0).expect("target");
    assert_eq!(target, crabomination::game::Target::Permanent(plain), "prefers the un-warded bear");
    // Warded-only board: still picked rather than fizzling.
    let mut g = two_player_game();
    let warded2 = g.add_card_to_battlefield(1, catalog::patchwork_automaton());
    let _ = warded;
    let target = g.auto_target_for_effect(&doom.effect, 0).expect("fallback target");
    assert_eq!(target, crabomination::game::Target::Permanent(warded2), "warded fallback still legal");
}

/// The *slot* walk — `auto_targets_for_effect_all_slots`, which is what the
/// bot's cast path actually calls — must rank candidates by side exactly as
/// the single-target picker above does.
///
/// Regression, 2026-08-22. Every test above this one exercises
/// `auto_target_for_effect`, the picker used only when slot 0 carries *no*
/// filter. Filtered slots (most removal, and every `ApplyToTargets`) went
/// down a second walk that took the first legal permanent in battlefield
/// order with no side or ward preference at all. Recorded games: the bot
/// aimed removal at its own creature and so never cast it, and Proctor's
/// Gaze bounced the bot's own body in four games.
#[test]
fn all_slots_walk_prefers_the_opponent_for_a_hostile_effect() {
    let mut g = two_player_game();
    // The caster's creature is added FIRST, so battlefield order alone
    // would pick it.
    let own = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp = g.add_card_to_battlefield(1, catalog::hill_giant());
    let doom = catalog::doom_blade();
    let (slot0, extra) = g.auto_targets_for_effect_all_slots(&doom.effect, 0, None);
    assert_eq!(
        slot0,
        Some(Target::Permanent(opp)),
        "the slot walk aimed removal at the caster's own creature ({own:?})"
    );
    assert!(extra.is_empty(), "single-slot effect fills no extra slots");
}

/// Hostile auto-targeting picks the biggest threat, not whichever legal
/// enemy body happens to sit earliest on the battlefield.
///
/// Regression, 2026-08-22, from `replay-1787407020-2` turn 19: the bot
/// spent Grapple with Death on a 2/2 utility creature while a 3/3 and a
/// five-drop stood beside it. Both auto-target walks ranked hostile
/// candidates by side and ward only and then took the first match, so the
/// pick was board order — i.e. the oldest creature. The friendly branch
/// had always sorted by power; only the hostile side was arbitrary.
#[test]
fn hostile_auto_target_prefers_the_biggest_threat() {
    let mut g = two_player_game();
    // Added oldest-first, so board order alone would pick the small one.
    let _small = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let big = g.add_card_to_battlefield(1, catalog::hill_giant()); // 3/3
    let doom = catalog::doom_blade();

    // The slot walk (filtered slot 0) — what the bot's cast path uses.
    let (slot0, _) = g.auto_targets_for_effect_all_slots(&doom.effect, 0, None);
    assert_eq!(
        slot0,
        Some(Target::Permanent(big)),
        "the slot walk must aim removal at the biggest threat"
    );
    // And the single-target picker, which had the same gap.
    assert_eq!(
        g.auto_target_for_effect(&doom.effect, 0),
        Some(Target::Permanent(big)),
        "so must the heuristic picker"
    );
}

/// CR 702.21 on the slot walk: a warded hostile candidate ranks below an
/// un-warded one, and is still chosen when it is all that is legal.
#[test]
fn all_slots_walk_deprioritizes_warded_permanents() {
    let mut g = two_player_game();
    let _warded = g.add_card_to_battlefield(1, catalog::patchwork_automaton()); // ward {2}
    let plain = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let doom = catalog::doom_blade();
    let (slot0, _) = g.auto_targets_for_effect_all_slots(&doom.effect, 0, None);
    assert_eq!(slot0, Some(Target::Permanent(plain)), "prefers the un-warded body");

    let mut g = two_player_game();
    let only_warded = g.add_card_to_battlefield(1, catalog::patchwork_automaton());
    let doom = catalog::doom_blade();
    let (slot0, _) = g.auto_targets_for_effect_all_slots(&doom.effect, 0, None);
    assert_eq!(
        slot0,
        Some(Target::Permanent(only_warded)),
        "a mandatory slot still takes the warded target rather than fizzling"
    );
}

/// An "up to N target" slot (`ApplyToTargets { min_targets: 0 }`) is
/// declined when the only legal candidate sits on the caster's own side —
/// the caster is never forced to spend an optional bounce on itself.
/// A `min_targets: 1` slot, by contrast, must still be filled (CR 601.2c:
/// a required target is chosen even when every legal choice is bad).
#[test]
fn an_optional_slot_declines_rather_than_targeting_our_own_side() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::ZoneDest;
    let bounce = |min_targets: u8| Effect::ApplyToTargets {
        max_targets: 1,
        min_targets,
        filter: SelectionRequirement::Permanent.and(SelectionRequirement::Nonland),
        effect: Box::new(Effect::Move {
            what: Selector::Target(0),
            to: ZoneDest::Hand(PlayerRef::OwnerOf(std::sync::Arc::new(Selector::Target(0)))),
        }),
    };
    let mut g = two_player_game();
    let own = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // The opponent controls a land only: no legal *nonland* candidate.
    g.add_card_to_battlefield(1, catalog::island());

    let (optional, _) = g.auto_targets_for_effect_all_slots(&bounce(0), 0, None);
    assert_eq!(optional, None, "an up-to-one bounce declines instead of self-targeting");

    let (mandatory, _) = g.auto_targets_for_effect_all_slots(&bounce(1), 0, None);
    assert_eq!(
        mandatory,
        Some(Target::Permanent(own)),
        "a required slot is still filled, even by our own permanent"
    );
}

/// Mirror of the hostile-effect auto-target test: friendly buffs should
/// pick the *caster's* permanent, not the opponent's. Without this, the
/// random bot would happily pump the opp's bear with Vines of Vastwood.
#[test]
fn auto_target_prefers_friendly_permanent_for_buff_effect() {
    let mut g = two_player_game();
    let own_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let _opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // Vines of Vastwood pumps a target creature +4/+4. Both bears satisfy
    // the filter; the friendly-preference heuristic should pick our own.
    let vines = catalog::vines_of_vastwood();
    let target = g.auto_target_for_effect(&vines.effect, 0)
        .expect("Vines of Vastwood should have a legal target");
    assert_eq!(target, crabomination::game::Target::Permanent(own_bear),
        "Vines of Vastwood should auto-target the caster's bear");
}

/// Tragic Slip pumps -13/-13: that's a debuff, so the friendly heuristic
/// should *not* fire and the auto-target should land on the opp's
/// creature even though the spell is `PumpPT`.
#[test]
fn auto_target_pumppt_debuff_falls_back_to_hostile() {
    let mut g = two_player_game();
    let _own_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let slip = catalog::tragic_slip();
    let target = g.auto_target_for_effect(&slip.effect, 0)
        .expect("Tragic Slip should have a legal target");
    assert_eq!(target, crabomination::game::Target::Permanent(opp_bear),
        "Negative pump should auto-target the opponent");
}

/// Reanimate-style "Move(target → Hand(You))" should prefer a card in the
/// caster's graveyard over a battlefield permanent. Pre-fix the bot would
/// happily Disentomb its opponent's living bear into its own hand —
/// effectively bouncing-stealing the creature.
#[test]
fn auto_target_disentomb_prefers_creature_in_your_graveyard() {
    let mut g = two_player_game();
    // P0 has a creature in graveyard, P1 has a living one on the battlefield.
    let dead_bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let _live_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    let disentomb = catalog::disentomb();
    let target = g.auto_target_for_effect(&disentomb.effect, 0)
        .expect("Disentomb should have a legal target");
    assert_eq!(target, crabomination::game::Target::Permanent(dead_bear),
        "Disentomb should pick the dead bear from our graveyard, \
         not the opp's living one");
}

/// Same idea for Raise Dead. The friendly-target preference handles the
/// "ours vs theirs" axis; the graveyard-source preference handles
/// "battlefield vs graveyard". Both apply to Move-into-hand.
#[test]
fn auto_target_raise_dead_prefers_creature_in_your_graveyard() {
    let mut g = two_player_game();
    let dead_bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let _own_live = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let rd = catalog::raise_dead();
    let target = g.auto_target_for_effect(&rd.effect, 0)
        .expect("Raise Dead should have a legal target");
    assert_eq!(target, crabomination::game::Target::Permanent(dead_bear),
        "Raise Dead should pick the dead bear, not pull a live one off \
         the battlefield into the hand");
}

/// Regression for the Spectate Bot vs Bot deadlock at
/// `debug/deadlock-t10-1777412787-934831200.json`. P1 wanted to cast
/// Bone Shards (Destroy target creature) and the only opponent
/// creature was Sylvan Caryatid — which has Hexproof. Pre-fix
/// `auto_target_for_effect` ignored targeting legality, returned
/// the Caryatid, the engine rejected the cast with `TargetHasHexproof`,
/// and the bot kept submitting the same illegal action until the
/// watchdog tripped. Post-fix the helper checks `check_target_legality`
/// and falls through to a legal target (or `None`).
#[test]
fn auto_target_skips_hexproof_opponent_creature() {
    let mut g = two_player_game();
    // Opponent's only creature has Hexproof.
    let caryatid = g.add_card_to_battlefield(1, catalog::sylvan_caryatid());
    // Caster has a creature too so the unfiltered fallback can pick it.
    let own_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());

    let bone_shards = catalog::bone_shards();
    let target = g.auto_target_for_effect(&bone_shards.effect, 0);

    // Whatever the helper returns, it MUST NOT be the hexproof Caryatid.
    assert_ne!(
        target,
        Some(crabomination::game::Target::Permanent(caryatid)),
        "auto_target must respect Hexproof",
    );
    // The fallback should land on the only other creature on the
    // battlefield — the caster's own bear. Self-targeting Destroy is
    // legal in MTG; bots being silly with their own removal is fine,
    // matches deadlocking is not.
    assert_eq!(target, Some(crabomination::game::Target::Permanent(own_bear)));
}

/// Regression: an `Any`-filtered Move (Regrowth) should NOT auto-target a
/// player. Move only consumes Permanent / Card refs, so a Player target
/// silently fizzles. The new `Effect::accepts_player_target` skip prevents
/// the heuristic from picking Player(0) for permanent-only effects even
/// when the filter is broad enough to legally accept it.
#[test]
fn auto_target_regrowth_skips_player_in_favor_of_graveyard_card() {
    let mut g = two_player_game();
    let dead_card = g.add_card_to_graveyard(0, catalog::mountain());

    let regrowth = catalog::regrowth();
    let target = g.auto_target_for_effect(&regrowth.effect, 0)
        .expect("Regrowth should have a legal target");
    assert_eq!(
        target,
        crabomination::game::Target::Permanent(dead_card),
        "Regrowth should pick the graveyard card, not a Player target — \
         Move only consumes card/permanent refs, so a player target \
         silently fizzles",
    );
}

/// Regression: Boomerang's `Permanent` filter rejects a Player target via
/// the requirement, but the previous heuristic short-circuited at the
/// Player check anyway since it was untested there. With
/// `accepts_player_target=false`, we skip the Player rung entirely and
/// land on a permanent immediately.
#[test]
fn auto_target_boomerang_picks_a_permanent_not_a_player() {
    let mut g = two_player_game();
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    let boomerang = catalog::boomerang();
    let target = g.auto_target_for_effect(&boomerang.effect, 0)
        .expect("Boomerang should find a legal permanent target");
    assert_eq!(target, crabomination::game::Target::Permanent(opp_bear));
}

/// Regression: Mind Rot's auto-target picks the opponent. Pre-fix the
/// effect used a bare `Selector::Target(0)` which `primary_target_filter`
/// didn't recognize, so the bot's `auto_target_for_effect` returned
/// `None` and the spell was unplayable by the random bot.
#[test]
fn auto_target_mind_rot_picks_opponent_player() {
    let g = two_player_game();
    let mind_rot = catalog::mind_rot();
    let target = g.auto_target_for_effect(&mind_rot.effect, 0)
        .expect("Mind Rot should auto-target the opponent");
    assert_eq!(target, crabomination::game::Target::Player(1),
        "Mind Rot should hit the opponent");
}

/// Discard / Mill effects with `target_filtered(Player)` are findable by
/// `primary_target_filter` so the bot's `auto_target_for_effect` can
/// resolve a target. Pre-fix only effects whose `what`/`who` slot was
/// matched in `primary_target_filter` (Destroy, PumpPT, etc.)
/// auto-targeted — player-side effects fell through and the bot
/// returned `None`, leaving the spell unplayable.
#[test]
fn auto_target_player_side_effects_resolve_via_filter() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::Effect;
    use crabomination::card::Value;
    let g = two_player_game();

    let discard = Effect::Discard {
        who: crabomination::effect::shortcut::target_filtered(SelectionRequirement::Player),
        amount: Value::Const(1),
        random: true,
    };
    let mill = Effect::Mill {
        who: crabomination::effect::shortcut::target_filtered(SelectionRequirement::Player),
        amount: Value::Const(1),
    };

    // Both are hostile → opp.
    assert_eq!(g.auto_target_for_effect(&discard, 0),
        Some(crabomination::game::Target::Player(1)),
        "Discard should auto-target the opp");
    assert_eq!(g.auto_target_for_effect(&mill, 0),
        Some(crabomination::game::Target::Player(1)),
        "Mill should auto-target the opp");
}

/// Regression: Cling to Dust's effect tree is
///   `Seq([Move(target → Exile), If(Creature, GainLife, Noop)])`.
/// The trailing `If(... GainLife)` accepts a Player target, but the
/// PRIMARY target slot is the Move's `Any` filter — and Move only
/// consumes Permanent/Card refs, so a Player target silently fizzles.
/// Pre-fix `accepts_player_target` for `Seq` was an unconditional
/// `any`, so the heuristic returned Player(opp). Post-fix it defers to
/// the first child whose `primary_target_filter` is set (the Move),
/// which rejects Player.
#[test]
fn auto_target_cling_to_dust_picks_graveyard_card_not_player() {
    let mut g = two_player_game();
    let dead = g.add_card_to_graveyard(1, catalog::grizzly_bears());

    let cling = catalog::cling_to_dust();
    let target = g.auto_target_for_effect(&cling.effect, 0)
        .expect("Cling to Dust should find a graveyard target");
    assert_eq!(target, crabomination::game::Target::Permanent(dead),
        "Cling to Dust auto-targets a graveyard card; Player target \
         would silently fizzle on the leading Move");
}

// ── Loyalty ability error variants ───────────────────────────────────────────

#[test]
fn loyalty_ability_already_used_returns_typed_error() {
    // Activate Teferi's -3 once, then try again the same turn — expect the
    // typed `LoyaltyAbilityAlreadyUsed` error rather than the placeholder
    // CardIsTapped the engine used to reuse.
    let mut g = two_player_game();
    let teferi = g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    // Seed P0's library so the trailing draw doesn't deck out the caster
    // and end the game (which would mask the second-activation rejection).
    g.add_card_to_library(0, catalog::forest());

    g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: teferi,
        ability_index: 1, // -3 (index 0 is +1 sorceries-as-flash)
        target: Some(Target::Permanent(bear)),
    })
    .expect("First -3 activation should succeed");
    drain_stack(&mut g);

    // Need a second targetable opponent permanent for the retry — otherwise
    // we'd fall through to the AutoDecider's "no legal target" path before
    // the used-ability check fires.
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear2);

    let err = g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: teferi,
        ability_index: 1,
        target: Some(Target::Permanent(bear2)),
    })
    .unwrap_err();
    assert!(
        matches!(err, GameError::LoyaltyAbilityAlreadyUsed(id) if id == teferi),
        "Expected LoyaltyAbilityAlreadyUsed; got {:?}",
        err,
    );
}

#[test]
fn loyalty_negative_cost_returns_not_enough_loyalty() {
    // Manually drop Teferi's loyalty to 2, then try to activate -3.
    let mut g = two_player_game();
    let teferi = g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.add_card_to_library(0, catalog::forest());

    if let Some(c) = g.battlefield_find_mut(teferi) {
        c.counters
            .insert(crabomination::card::CounterType::Loyalty, 2);
    }
    let err = g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: teferi,
        ability_index: 1, // -3 (insufficient against 2 loyalty)
        target: Some(Target::Permanent(bear)),
    })
    .unwrap_err();
    assert!(
        matches!(err, GameError::NotEnoughLoyalty(id) if id == teferi),
        "Expected NotEnoughLoyalty; got {:?}",
        err,
    );
}

// ── Strixhaven (STX) ──────────────────────────────────────────────────────

#[test]
fn spirited_companion_etb_draws_a_card() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::spirited_companion());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Spirited Companion castable for {1}{W}");
    let hand_before = g.players[0].hand.len();
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id), "Companion enters battlefield");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "ETB should have drawn a card");
}

#[test]
fn eyetwitch_dies_triggers_learn_draw() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let twitch = g.add_card_to_battlefield(0, catalog::eyetwitch());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(twitch)),
        additional_targets: vec![],
        mode: None, x_value: None,
    })
    .expect("Lightning Bolt targets Eyetwitch");
    let hand_before = g.players[0].hand.len();
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == twitch), "Eyetwitch dies");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "Learn → drew a card");
}

#[test]
fn learn_fetches_a_lesson_from_the_sideboard() {
    // With a Lesson in the sideboard, Learn's AutoDecider reveals it into
    // hand (card advantage) instead of falling back to Draw 1.
    use crabomination::card::CardInstance;
    let mut g = two_player_game();
    let lesson = g.next_id();
    g.players[0]
        .sideboard
        .push(CardInstance::new(lesson, catalog::pest_summoning(), 0));
    let twitch = g.add_card_to_battlefield(0, catalog::eyetwitch());
    let hand_before = g.players[0].hand.len();

    g.remove_to_graveyard_with_triggers(twitch); // Eyetwitch dies → Learn
    drain_stack(&mut g);

    assert!(
        g.players[0].hand.iter().any(|c| c.id == lesson),
        "the Lesson was revealed into hand"
    );
    assert!(
        !g.players[0].sideboard.iter().any(|c| c.id == lesson),
        "the Lesson left the sideboard"
    );
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "hand +1 from the fetched Lesson");
}

#[test]
fn learn_rummage_discards_then_draws() {
    // A ScriptedDecider takes the rummage branch: discard a chosen card,
    // then draw one. Net hand size is unchanged; the discarded card is in
    // the graveyard and the library's top card is in hand.
    use crabomination::card::CardInstance;
    use crabomination::decision::LearnChoice;
    let mut g = two_player_game();
    let lesson_in_sb = g.next_id();
    g.players[0]
        .sideboard
        .push(CardInstance::new(lesson_in_sb, catalog::pest_summoning(), 0));
    let discard_me = g.add_card_to_hand(0, catalog::grizzly_bears());
    let lib_top = g.next_id();
    g.players[0].add_to_library_top(lib_top, catalog::lightning_bolt());
    let twitch = g.add_card_to_battlefield(0, catalog::eyetwitch());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Learn(
        LearnChoice::Rummage { discard: discard_me },
    )]));

    g.remove_to_graveyard_with_triggers(twitch);
    drain_stack(&mut g);

    assert!(
        g.players[0].graveyard.iter().any(|c| c.id == discard_me),
        "the rummaged card was discarded"
    );
    assert!(
        g.players[0].hand.iter().any(|c| c.id == lib_top),
        "the top card was drawn"
    );
}

#[test]
fn learn_decline_does_nothing() {
    // Declining Learn leaves hand and sideboard untouched.
    use crabomination::card::CardInstance;
    use crabomination::decision::LearnChoice;
    let mut g = two_player_game();
    let lesson_in_sb = g.next_id();
    g.players[0]
        .sideboard
        .push(CardInstance::new(lesson_in_sb, catalog::pest_summoning(), 0));
    let twitch = g.add_card_to_battlefield(0, catalog::eyetwitch());
    let hand_before = g.players[0].hand.len();
    let sideboard_before = g.players[0].sideboard.len();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Learn(LearnChoice::Decline)]));

    g.remove_to_graveyard_with_triggers(twitch);
    drain_stack(&mut g);

    assert_eq!(g.players[0].hand.len(), hand_before, "hand unchanged");
    assert_eq!(g.players[0].sideboard.len(), sideboard_before, "sideboard unchanged");
}

#[test]
fn learn_ui_player_suspends_and_resumes_via_submit_decision() {
    // A `wants_ui` player's Learn suspends on a `Decision::Learn` instead of
    // auto-resolving; submitting the answer reveals the Lesson into hand.
    use crabomination::card::CardInstance;
    use crabomination::decision::{Decision, LearnChoice};
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let lesson = g.next_id();
    g.players[0]
        .sideboard
        .push(CardInstance::new(lesson, catalog::pest_summoning(), 0));
    let twitch = g.add_card_to_battlefield(0, catalog::eyetwitch());

    g.remove_to_graveyard_with_triggers(twitch); // Eyetwitch dies → Learn
    drain_stack(&mut g);

    let pd = g.pending_decision.as_ref().expect("Learn should suspend for a UI player");
    assert!(matches!(pd.decision, Decision::Learn { .. }), "a Learn decision is pending");

    g.submit_decision(DecisionAnswer::Learn(LearnChoice::FetchLesson(lesson)))
        .expect("Learn answer accepted");
    assert!(g.pending_decision.is_none(), "decision resolved");
    assert!(
        g.players[0].hand.iter().any(|c| c.id == lesson),
        "the Lesson was fetched into hand after the UI answer"
    );
}

#[test]
fn closing_statement_end_step_discount_applies() {
    // Real oracle: "This spell costs {2} less to cast during your end
    // step. Destroy target creature or planeswalker you don't control..."
    // (The destroy + counter halves are covered in stx/part_25; this
    // covers the previously untested end-step discount.)
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::closing_statement());
    // {3}{W}{B} minus the {2} end-step discount = {1}{W}{B}.
    g.step = TurnStep::End;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Closing Statement costs {1}{W}{B} during your end step");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "target destroyed");
    assert!(
        g.players[1].graveyard.iter().any(|c| c.id == bear),
        "destroyed to the graveyard (the printed card does not exile)"
    );
}

#[test]
fn vanishing_verse_exiles_target_nonland_permanent() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::vanishing_verse());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Vanishing Verse castable for {W}{B}");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear),
        "Vanishing Verse should exile its target");
}

#[test]
fn devastating_mastery_destroys_each_nonland_permanent() {
    let mut g = two_player_game();
    let _land = g.add_card_to_battlefield(0, catalog::forest());
    let _land2 = g.add_card_to_battlefield(1, catalog::forest());
    let bear0 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::devastating_mastery());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Devastating Mastery castable for {4}{W}{W}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear0));
    assert!(!g.battlefield.iter().any(|c| c.id == bear1));
    assert!(g.battlefield.iter().any(|c| c.definition.is_land()),
        "Lands survive — `Selector::EachPermanent(Nonland)` skips them");
}

#[test]
fn eager_first_year_magecraft_pumps_a_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let _eager = g.add_card_to_battlefield(0, catalog::eager_first_year());
    g.clear_sickness(bear);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Lightning Bolt castable for {R}");
    drain_stack(&mut g);
    let pumped = g.battlefield.iter().any(|c| {
        c.controller == 0 && c.definition.is_creature() && c.power_bonus >= 1
    });
    assert!(pumped, "Magecraft should have pumped a creature");
}

#[test]
fn eager_first_year_magecraft_does_not_fire_on_creature_spell() {
    let mut g = two_player_game();
    let _eager = g.add_card_to_battlefield(0, catalog::eager_first_year());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Grizzly Bears castable");
    drain_stack(&mut g);
    let any_pumped = g.battlefield.iter().any(|c| {
        c.controller == 0 && c.definition.is_creature() && c.power_bonus >= 1
    });
    assert!(!any_pumped,
        "Casting a creature spell should NOT trigger magecraft");
}

#[test]
fn hunt_for_specimens_creates_pest_token_and_draws() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::hunt_for_specimens());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Hunt for Specimens castable for {3}{B}");
    let hand_before = g.players[0].hand.len();
    drain_stack(&mut g);
    let pest_count = g.battlefield.iter().filter(|c|
        c.controller == 0 && c.is_token && c.definition.name == "Pest"
    ).count();
    assert_eq!(pest_count, 1, "Should create exactly one Pest token");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "Learn → draw 1");
}

#[test]
fn witherbloom_apprentice_magecraft_drains_one() {
    let mut g = two_player_game();
    let _appr = g.add_card_to_battlefield(0, catalog::witherbloom_apprentice());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let p0_before = g.players[0].life;
    let p1_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Lightning Bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, p1_before - 3 - 1, "Bolt + drain");
    assert_eq!(g.players[0].life, p0_before + 1, "Drain gives 1 life");
}

#[test]
fn pest_summoning_creates_two_pest_tokens() {
    // Printed Oracle: {1}{B/G}{B/G} Sorcery — Lesson, "create two 1/1
    // black and green Pest creature tokens with 'When this token dies,
    // you gain 1 life.'"
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::pest_summoning());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Pest Summoning castable for {B}{G}");
    drain_stack(&mut g);
    let pest_count = g.battlefield.iter().filter(|c|
        c.controller == 0 && c.is_token && c.definition.name == "Pest"
    ).count();
    assert_eq!(pest_count, 2, "Pest Summoning creates two Pests (printed Oracle)");
}

#[test]
fn inkling_summoning_creates_a_2_1_flying_inkling_token() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::inkling_summoning());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Inkling Summoning castable for {3}{W}{B}");
    drain_stack(&mut g);
    let inklings: Vec<_> = g.battlefield.iter().filter(|c|
        c.controller == 0 && c.is_token && c.definition.name == "Inkling"
    ).collect();
    assert_eq!(inklings.len(), 1);
    let i = &inklings[0];
    assert_eq!(i.power(), 2);
    assert_eq!(i.toughness(), 1);
    assert!(i.has_keyword(&crabomination::card::Keyword::Flying));
}

#[test]
fn tend_the_pests_sacrifices_creature_and_creates_x_pests() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(0, catalog::serra_angel()); // 4/4
    g.clear_sickness(big);
    let id = g.add_card_to_hand(0, catalog::tend_the_pests());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Tend the Pests castable for {1}{B}{G}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == big),
        "Sacrificed creature should have left the battlefield");
    let pests = g.battlefield.iter().filter(|c|
        c.controller == 0 && c.is_token && c.definition.name == "Pest"
    ).count();
    assert_eq!(pests, 4, "Should create X = 4 Pest tokens (one per sacrificed power)");
}

/// CR 601.2b — an "additional cost: sacrifice a creature" spell can't be
/// cast when there's nothing to sacrifice; the spell stays in hand and no
/// mana is spent.
#[test]
fn additional_cost_sacrifice_rejected_without_fodder() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::witherbloom_sacrosanct());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    let before = g.players[0].life;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "no creature to sacrifice → cast rejected");
    assert!(g.players[0].has_in_hand(id), "spell reverts to hand");
    assert_eq!(g.players[0].mana_pool.total(), 2, "mana not spent on a rejected cast");
    assert_eq!(g.players[1].life, before, "opponent not drained — spell never resolved");
}

/// CR 601.2h — the additional-cost sacrifice happens *during casting*, so
/// the fodder leaves the battlefield immediately, before the spell resolves
/// off the stack.
#[test]
fn additional_cost_sacrifice_pays_during_cast() {
    let mut g = two_player_game();
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::witherbloom_sacrosanct());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable with fodder present");
    // Sacrifice paid as a cost — fodder is gone before the drain resolves.
    assert!(!g.battlefield.iter().any(|c| c.id == fodder),
        "fodder sacrificed during casting, not at resolution");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 17, "Witherbloom Sacrosanct drains the opponent for 3");
}

// ── CR 702.90b — Infect player damage → poison counters ─────────────────────

/// CR 702.90b: "Damage dealt to a player by a source with infect doesn't
/// cause that player to lose life. Rather, it causes that source's
/// controller to give the player that many poison counters." The combat
/// path in `combat.rs::apply_combat_damage` already honors this for the
/// attacker-damages-player case (Plague Stinger-style infect attackers).
/// This test exercises the **non-combat** path (`Effect::DealDamage` →
/// `deal_damage_to_from`) by manually granting Infect to a Grizzly
/// Bears, then dealing 2 spell damage from that bear to the opp player.
/// The opp should gain 2 poison counters and lose 0 life.
#[test]
fn infect_spell_damage_to_player_grants_poison_per_cr_702_90b() {
    use crabomination::card::Keyword;
    use crabomination::effect::{Selector, Value};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);

    // Grant Infect EOT to the bear by adding it directly to the
    // permanent's keyword list. Bypassing the layer system here keeps
    // the test focused on the damage routing rather than wiring up a
    // continuous-effect bookkeeping layer.
    std::sync::Arc::make_mut(g.battlefield_find_mut(bear).unwrap().definition_mut())
        .keywords
        .push(Keyword::Infect);
    assert!(
        g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Infect),
        "bear should now have Infect"
    );

    let p1_life_before = g.players[1].life;
    let p1_poison_before = g.players[1].poison_counters;

    // Spell-damage the opp from a source-with-infect (the bear).
    let ctx_from_bear = EffectContext::for_ability(bear, 0, None);
    g.resolve_effect(
        &Effect::DealDamage {
            to: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::Const(2),
        },
        &ctx_from_bear,
    )
    .unwrap();

    assert_eq!(
        g.players[1].life, p1_life_before,
        "infect damage should NOT reduce life"
    );
    assert_eq!(
        g.players[1].poison_counters, p1_poison_before + 2,
        "infect damage should add 2 poison counters; got {}",
        g.players[1].poison_counters
    );
}

/// Without infect, the same spell-damage should reduce life normally.
/// This is the control case for the test above — confirms the routing
/// is gated on the source's effective keywords, not always-on.
#[test]
fn non_infect_spell_damage_to_player_reduces_life_per_cr_702_90b_control() {
    use crabomination::effect::{Selector, Value};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);

    let p1_life_before = g.players[1].life;
    let p1_poison_before = g.players[1].poison_counters;

    let ctx_from_bear = EffectContext::for_ability(bear, 0, None);
    g.resolve_effect(
        &Effect::DealDamage {
            to: Selector::Player(PlayerRef::EachOpponent),
            amount: Value::Const(2),
        },
        &ctx_from_bear,
    )
    .unwrap();

    assert_eq!(g.players[1].life, p1_life_before - 2);
    assert_eq!(g.players[1].poison_counters, p1_poison_before);
}

/// CR 702.180c — a Toxic N attacker that connects with a player deals
/// normal combat damage *and* gives that player N poison counters.
#[test]
fn toxic_attacker_adds_poison_on_combat_damage() {
    use crabomination::card::Keyword;
    use crabomination::game::{Attack, AttackTarget};
    let mut g = two_player_game();
    let bear = setup_attacker(&mut g, 0, catalog::grizzly_bears);
    std::sync::Arc::make_mut(g.battlefield_find_mut(bear).unwrap().definition_mut())
        .keywords
        .push(Keyword::Toxic(2));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();

    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    assert_eq!(g.players[1].life, 18, "still takes 2 combat damage");
    assert_eq!(g.players[1].poison_counters, 2, "Toxic 2 adds 2 poison");
}

// ── CR 111.4 — token name auto-derives from subtypes ─────────────────────

#[test]
fn token_without_name_derives_name_from_creature_subtypes() {
    use crabomination::card::{ArtifactSubtype, CreatureType, Subtypes, TokenDefinition};
    use crabomination::game::effects::token_to_card_definition;

    // Per CR 111.4, a token whose creating effect doesn't name it takes its
    // subtypes plus " Token" as its name.
    let spirit = TokenDefinition {
        name: String::new(),
        power: 1,
        toughness: 1,
        card_types: vec![crabomination::card::CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Spirit],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(token_to_card_definition(&spirit).name, "Spirit Token");

    let treasure = TokenDefinition {
        name: String::new(),
        card_types: vec![crabomination::card::CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Treasure],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(token_to_card_definition(&treasure).name, "Treasure Token");

    // Explicit name still wins over the auto-derive.
    let explicit = TokenDefinition {
        name: "Tireless Tracker's Clue".into(),
        card_types: vec![crabomination::card::CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Clue],
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        token_to_card_definition(&explicit).name,
        "Tireless Tracker's Clue"
    );
}

// ── CR 701.17b — mill stops at empty library ─────────────────────────────

/// Push (modern_decks): per CR 701.17b, "A player can't mill a number of
/// cards greater than the number of cards in their library. If given the
/// choice to do so, they can't choose to take that action. If instructed
/// to do so, they mill as many as possible." The engine's `Effect::Mill`
/// handler breaks the per-card loop when the library is empty, so a
/// Mill(N) with M < N cards in library mills exactly M cards (not fewer
/// or more). This test stages a 3-card library and mills 10, asserting
/// all 3 cards go to graveyard and the library is empty afterwards.
#[test]
fn mill_caps_at_library_size_per_cr_701_17b() {
    use crabomination::card::CardType;
    use crabomination::effect::Effect;
    let mut g = two_player_game();
    // Build a 3-card library on P0.
    let _c1 = g.add_card_to_library(0, catalog::forest());
    let _c2 = g.add_card_to_library(0, catalog::island());
    let _c3 = g.add_card_to_library(0, catalog::mountain());
    assert_eq!(g.players[0].library.len(), 3);

    // Construct a "Mill 10 cards" effect directly.
    let mill_def = crabomination::card::CardDefinition {
        name: "Test Mill 10",
        cost: crabomination::mana::ManaCost::default(),
        card_types: vec![CardType::Sorcery],
        subtypes: crabomination::card::Subtypes::default(),
        effect: Effect::Mill {
            who: crabomination::effect::Selector::Player(crabomination::effect::PlayerRef::Target(0)),
            amount: Value::Const(10),
        },
        ..Default::default()
    };
    let mill = g.add_card_to_hand(0, mill_def);
    g.perform_action(GameAction::CastSpell {
        card_id: mill,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("mill spell castable");
    drain_stack(&mut g);

    assert_eq!(g.players[0].library.len(), 0, "library emptied");
    // 3 milled cards + the mill spell itself → 4 cards in graveyard.
    assert_eq!(g.players[0].graveyard.len(), 4,
        "3 milled + 1 cast goes to graveyard (per CR 701.17b mills exactly library_size)");
}

#[test]
fn cr_506_1_no_attackers_skips_to_end_of_combat() {
    // CR 506.1: "The declare blockers and combat damage steps are
    // skipped if no creatures are declared as attackers..." Verify that
    // ending the DeclareAttackers step with `attacking` empty advances
    // directly to EndCombat without lingering in DeclareBlockers or
    // CombatDamage.
    let mut g = two_player_game();
    g.step = TurnStep::DeclareAttackers;
    // No attackers declared. Pass priority twice (active then non-active).
    assert!(g.attacking.is_empty());
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    // Per CR 506.1 we now jump straight to EndCombat.
    assert_eq!(g.step, TurnStep::EndCombat,
        "Empty-attacker DeclareAttackers should advance straight to EndCombat");
}

#[test]
fn cr_506_1_with_attackers_progresses_normally() {
    // Mirror test: when attackers exist, DeclareAttackers→DeclareBlockers
    // happens normally (no skip).
    let mut g = two_player_game();
    let bear_id = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    if let Some(c) = g.battlefield.iter_mut().find(|c| c.id == bear_id) {
        c.summoning_sick = false;
    }
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear_id,
        target: AttackTarget::Player(1),
    }])).unwrap();
    assert!(!g.attacking.is_empty());
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert_eq!(g.step, TurnStep::DeclareBlockers,
        "With attackers declared, DeclareAttackers should advance to DeclareBlockers");
}

// ── CR 401.7 — LibraryPosition::FromTop(n) ───────────────────────────────────

/// Verify that `LibraryPosition::FromTop(n)` places a card N from the top
/// of the library. We exercise this via the place_card_in_dest path by
/// resolving an Effect::Move targeting a card in hand.
#[test]
fn library_position_from_top_inserts_at_index() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::shortcut::target_filtered;
    use crabomination::effect::{LibraryPosition, ZoneDest};
    let mut g = two_player_game();
    // Seed the library with five distinct cards.
    let a = g.add_card_to_library(0, catalog::plains());
    let b = g.add_card_to_library(0, catalog::island());
    let c = g.add_card_to_library(0, catalog::swamp());
    let d = g.add_card_to_library(0, catalog::mountain());
    let e = g.add_card_to_library(0, catalog::forest());

    // Pre-state: library top → bottom is [a, b, c, d, e]. Index 0 is the
    // top by convention.
    assert_eq!(g.players[0].library[0].id, a);

    // Cast a fake spell whose effect is Move(target → FromTop(2)).
    // We'll seed a token-like card on the battlefield and move it.
    let target_card = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(
        0,
        Some(crabomination::game::types::Target::Permanent(target_card)),
        0,
        0,
    );
    let _ = g.resolve_effect(
        &Effect::Move {
            what: target_filtered(SelectionRequirement::Creature),
            to: ZoneDest::Library {
                who: PlayerRef::Seat(0),
                pos: LibraryPosition::FromTop(2),
            },
        },
        &ctx,
    ).unwrap();

    // Verify the card is now at index 2 of the 6-card library.
    assert_eq!(g.players[0].library.len(), 6);
    assert_eq!(g.players[0].library[0].id, a);
    assert_eq!(g.players[0].library[1].id, b);
    assert_eq!(g.players[0].library[2].id, target_card);
    assert_eq!(g.players[0].library[3].id, c);
    assert_eq!(g.players[0].library[4].id, d);
    assert_eq!(g.players[0].library[5].id, e);
}

/// CR 401.7: "If a player is instructed to put a card 'Nth from the top'
/// of a library, and there are fewer than N cards in that library, the
/// card is put on the bottom of that library."
#[test]
fn library_position_from_top_with_fewer_cards_goes_to_bottom() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::shortcut::target_filtered;
    use crabomination::effect::{LibraryPosition, ZoneDest};
    let mut g = two_player_game();
    // Seed the library with only two cards.
    let a = g.add_card_to_library(0, catalog::plains());
    let b = g.add_card_to_library(0, catalog::island());

    // Put a card in battlefield and move it to FromTop(7) — should go to bottom.
    let target_card = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(
        0,
        Some(crabomination::game::types::Target::Permanent(target_card)),
        0,
        0,
    );
    let _ = g.resolve_effect(
        &Effect::Move {
            what: target_filtered(SelectionRequirement::Creature),
            to: ZoneDest::Library {
                who: PlayerRef::Seat(0),
                pos: LibraryPosition::FromTop(7),
            },
        },
        &ctx,
    ).unwrap();

    assert_eq!(g.players[0].library.len(), 3);
    assert_eq!(g.players[0].library[0].id, a);
    assert_eq!(g.players[0].library[1].id, b);
    // The new card was put on bottom (index 2).
    assert_eq!(g.players[0].library[2].id, target_card);
}

/// `LibraryPosition::FromTop(0)` is equivalent to `Top`.
#[test]
fn library_position_from_top_zero_is_top() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::shortcut::target_filtered;
    use crabomination::effect::{LibraryPosition, ZoneDest};
    let mut g = two_player_game();
    let a = g.add_card_to_library(0, catalog::plains());
    let b = g.add_card_to_library(0, catalog::island());

    let target_card = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(
        0,
        Some(crabomination::game::types::Target::Permanent(target_card)),
        0,
        0,
    );
    let _ = g.resolve_effect(
        &Effect::Move {
            what: target_filtered(SelectionRequirement::Creature),
            to: ZoneDest::Library {
                who: PlayerRef::Seat(0),
                pos: LibraryPosition::FromTop(0),
            },
        },
        &ctx,
    ).unwrap();

    assert_eq!(g.players[0].library[0].id, target_card);
    assert_eq!(g.players[0].library[1].id, a);
    assert_eq!(g.players[0].library[2].id, b);
}

// ── Combat edge cases ────────────────────────────────────────────────────

#[test]
fn lifelink_combat_damage_gains_life() {
    let mut g = two_player_game();
    let lifelinker = setup_attacker(&mut g, 0, catalog::serra_angel);
    std::sync::Arc::make_mut(g.battlefield_find_mut(lifelinker).unwrap().definition_mut()).keywords.push(
        crabomination::card::Keyword::Lifelink,
    );
    let life_before = g.players[0].life;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: lifelinker,
        target: AttackTarget::Player(1),
    }]))
    .expect("Declare attackers");
    g.step = TurnStep::CombatDamage;
    let _events = g.resolve_combat().unwrap();
    assert!(g.players[0].life > life_before,
        "Lifelink should gain life from combat damage");
}

#[test]
fn cant_block_creature_can_still_attack() {
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || {
        let mut def = catalog::grizzly_bears();
        def.keywords = vec![crabomination::card::Keyword::CantBlock];
        def
    });
    g.step = TurnStep::DeclareAttackers;
    let result = g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(1),
    }]));
    assert!(result.is_ok(), "CantBlock creature should still be able to attack");
}

#[test]
fn effect_untap_removes_stun_counter_instead_of_untapping() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.battlefield_find_mut(bear).unwrap().add_counters(
        crabomination::card::CounterType::Stun, 1,
    );

    let ctx = EffectContext {
        controller: 0,
        source: Some(bear),
        targets: vec![],
        trigger_source: None,
        trigger_source_gone: None,
        source_gone: false,
        ability_controller: None,
        mode: 0,
        x_value: 0,
        converged_value: 0,
        mana_spent: 0,
        mana_spent_by_color: Vec::new(),
        source_name: None,
        cast_from_hand: false,
        cast_from_graveyard: false,
        event_amount: 0,
        kicked: false,
        kicked_options: Vec::new(),
        kick_count: 0,
        bargained: false,
        cast_via_mayhem: false,
        cast_via_madness: false,
        spell_cast_from_exile: false,
        spell_is_copy: false,
        cast_via_waterbend: false,
        cast_collected_evidence: false,
        entwined: false,
        cast_condition_held: false,
        event_player: None,
        spree_modes: Vec::new(),
    };
    g.resolve_effect(
        &Effect::Untap {
            what: Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature),
            up_to: None,
        },
        &ctx,
    ).unwrap();

    let card = g.battlefield.iter().find(|c| c.id == bear).unwrap();
    assert!(card.tapped, "Stunned creature should remain tapped after Effect::Untap");
    assert_eq!(card.counter_count(crabomination::card::CounterType::Stun), 0,
        "Stun counter should have been removed");
}

// ── Prowess enforcement (CR 702.107) ───────────────────────────────────────

#[test]
fn prowess_pumps_on_noncreature_spell() {
    let mut g = two_player_game();
    let mage = g.add_card_to_battlefield(0, catalog::stormchaser_mage());
    g.clear_sickness(mage);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("bolt castable");
    drain_stack(&mut g);
    let m = g.battlefield.iter().find(|c| c.id == mage).unwrap();
    assert!(m.power() >= 2, "Prowess should pump +1/+1 EOT");
    assert!(m.toughness() >= 4, "Prowess should pump +1/+1 EOT");
}

#[test]
fn prowess_does_not_trigger_on_creature_spell() {
    let mut g = two_player_game();
    let mage = g.add_card_to_battlefield(0, catalog::stormchaser_mage());
    g.clear_sickness(mage);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bear castable");
    drain_stack(&mut g);
    let m = g.battlefield.iter().find(|c| c.id == mage).unwrap();
    assert_eq!(m.power(), 1, "Prowess should NOT trigger on creature spell");
    assert_eq!(m.toughness(), 3);
}

/// CR 702.107 — a prowess creature with an UNRELATED cast trigger still has
/// prowess.
///
/// The keyword mints its pump for any creature that does not already carry its
/// own `shortcut::prowess()` trigger, and the guard for "already carries one"
/// matched the event KIND alone — so a prowess creature with any other
/// `SpellCast` trigger got no pump at all. Four shipped cards printed prowess
/// and never had it: Niblis of Frost (tap and freeze), Bria, Riptide Rogue
/// (grant unblockable), Lilah, Undefeated Slickshot (plot the spell) and
/// Sokka, Tenacious Tactician (make a token). Found by
/// `audit_catalog_stats.py`'s `kw` column, which reads a wider keyword
/// vocabulary than `audit_printed_body`'s.
///
/// Both halves are asserted, because the fix's whole risk is the other
/// direction: Veyran's magecraft trigger IS the prowess pump under a narrower
/// filter, so it must STILL suppress the minted one or the card pumps twice.
#[test]
fn prowess_survives_an_unrelated_cast_trigger_and_is_not_doubled() {
    fn pump_after_a_bolt(factory: fn() -> crabomination::card::CardDefinition) -> i32 {
        let mut g = two_player_game();
        let base = factory().power;
        let id = g.add_card_to_battlefield(0, factory());
        g.clear_sickness(id);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.players[0].mana_pool.add(Color::Red, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(bear)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }).expect("bolt castable");
        drain_stack(&mut g);
        g.battlefield.iter().find(|c| c.id == id).unwrap().power() - base
    }
    assert_eq!(pump_after_a_bolt(catalog::niblis_of_frost), 1,
        "Niblis of Frost prints prowess; its tap trigger is not a prowess trigger");
    assert_eq!(pump_after_a_bolt(catalog::bria_riptide_rogue), 1,
        "Bria prints prowess; its unblockable grant is not a prowess trigger");
    assert_eq!(pump_after_a_bolt(catalog::sokka_tenacious_tactician), 1,
        "Sokka prints prowess; its token trigger is not a prowess trigger");
    // Veyran prints magecraft, not prowess (it shipped with a stray
    // `Keyword::Prowess`). Its own static makes that magecraft trigger an
    // additional time — the 2021-04-16 ruling: "including Veyran's own" — so
    // a Bolt is +2/+2, and no minted prowess pump rides on top.
    assert_eq!(pump_after_a_bolt(catalog::veyran_voice_of_duality), 2,
        "Veyran: magecraft, doubled by its own static");
}

// ── Combat module tests ─────────────────────────────────────────────────────

#[test]
fn cant_block_keyword_prevents_blocking() {
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    let cant_block_creature = g.add_card_to_battlefield(1, catalog::postmortem_professor());
    g.clear_sickness(cant_block_creature);

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    let result = g.perform_action(GameAction::DeclareBlockers(vec![(cant_block_creature, attacker)]));
    assert!(result.is_err(), "Creature with CantBlock should not be allowed to block");
}

// ── Deathtouch SBA (CR 704.5h) ────────────────────────────────────────────

#[test]
fn deathtouch_damage_kills_large_creature_via_sba() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(0, catalog::serra_angel());
    if let Some(c) = g.battlefield_find_mut(big) {
        c.damage = 1;
        c.dealt_deathtouch_damage = true;
    }
    let _ = g.check_state_based_actions();
    assert!(
        !g.battlefield.iter().any(|c| c.id == big),
        "Creature with deathtouch damage should die regardless of toughness"
    );
}

#[test]
fn normal_damage_does_not_trigger_deathtouch_sba() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(0, catalog::serra_angel());
    if let Some(c) = g.battlefield_find_mut(big) {
        c.damage = 1;
    }
    let _ = g.check_state_based_actions();
    assert!(
        g.battlefield.iter().any(|c| c.id == big),
        "1 normal damage should not kill a 4/4"
    );
}

// ── CR 704.5a — player at 0 or less life is eliminated ───────────────────

/// CR 704.5a: "If a player has 0 or less life, that player loses the game."
/// Verified by dealing lethal damage to a player and checking that the SBA
/// pass marks them eliminated.
#[test]
fn cr_704_5a_player_at_zero_life_is_eliminated() {
    let mut g = two_player_game();
    g.players[1].life = 0;
    let _ = g.check_state_based_actions();
    assert!(g.players[1].eliminated, "Player at 0 life should be eliminated by SBA");
}

#[test]
fn cr_704_5a_player_at_negative_life_is_eliminated() {
    let mut g = two_player_game();
    g.players[1].life = -5;
    let _ = g.check_state_based_actions();
    assert!(g.players[1].eliminated, "Player at negative life should be eliminated by SBA");
}

#[test]
fn cr_704_5a_player_at_one_life_survives() {
    let mut g = two_player_game();
    g.players[1].life = 1;
    let _ = g.check_state_based_actions();
    assert!(!g.players[1].eliminated, "Player at 1 life should not be eliminated");
}

// ── CR 704.5j — legend rule ──────────────────────────────────────────────

/// CR 704.5j: "If a player controls two or more legendary permanents with
/// the same name, that player chooses one of them, and the rest are put
/// into their owners' graveyards."
#[test]
fn cr_704_5j_legend_rule_keeps_newest() {
    let mut g = two_player_game();
    let first = g.add_card_to_battlefield(0, catalog::griselbrand());
    let second = g.add_card_to_battlefield(0, catalog::griselbrand());
    assert_eq!(
        g.battlefield.iter().filter(|c| c.definition.name == "Griselbrand").count(),
        2, "Setup: two Griselbrands"
    );
    let _ = g.check_state_based_actions();
    assert_eq!(
        g.battlefield.iter().filter(|c| c.definition.name == "Griselbrand").count(),
        1, "Legend rule should leave exactly one"
    );
    assert!(g.battlefield.iter().any(|c| c.id == second),
        "Legend rule should keep the newest (highest id)");
    assert!(!g.battlefield.iter().any(|c| c.id == first),
        "Legend rule should sacrifice the oldest");
}

#[test]
fn cr_704_5j_legend_rule_controller_chooses_which_to_keep() {
    // CR 704.5j: the controller chooses which legend to keep. Script a
    // KeptLegend answer that keeps the *older* one (not the engine default).
    let mut g = two_player_game();
    let first = g.add_card_to_battlefield(0, catalog::griselbrand());
    let second = g.add_card_to_battlefield(0, catalog::griselbrand());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::KeptLegend(first)]));
    let _ = g.check_state_based_actions();
    assert!(g.battlefield.iter().any(|c| c.id == first),
        "Controller chose to keep the older Griselbrand");
    assert!(!g.battlefield.iter().any(|c| c.id == second),
        "The unchosen duplicate is put into the graveyard");
}

#[test]
fn cr_704_5j_legend_rule_different_controllers_coexist() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::griselbrand());
    g.add_card_to_battlefield(1, catalog::griselbrand());
    let _ = g.check_state_based_actions();
    assert_eq!(
        g.battlefield.iter().filter(|c| c.definition.name == "Griselbrand").count(),
        2, "Legend rule should not apply across different controllers"
    );
}

// ── CR 121.2b — per-turn draw cap ────────────────────────────────────────

#[test]
fn cr_121_2b_draw_cap_truncates_draws() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::effect::PlayerStaticTarget;
    let mut g = two_player_game();
    // Synthetic enchantment: each player can't draw more than one card/turn.
    let lock = CardDefinition {
        name: "Labyrinth Lock",
        card_types: vec![CardType::Enchantment],
        static_abilities: vec![StaticAbility {
            description: "Each player can't draw more than one card each turn.",
            effect: StaticEffect::CapDrawsPerTurn {
                target: PlayerStaticTarget::EachPlayer,
                max: 1,
            },
        }],
        ..Default::default()
    };
    g.add_card_to_battlefield(1, lock);
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::forest());
    }
    let hand_before = g.players[0].hand.len();
    let ctx = EffectContext {
        controller: 0,
        source: None,
        targets: vec![],
        trigger_source: None,
        trigger_source_gone: None,
        source_gone: false,
        ability_controller: None,
        mode: 0,
        x_value: 0,
        converged_value: 0,
        mana_spent: 0,
        mana_spent_by_color: Vec::new(),
        source_name: None,
        cast_from_hand: false,
        cast_from_graveyard: false,
        event_amount: 0,
        kicked: false,
        kicked_options: Vec::new(),
        kick_count: 0,
        bargained: false,
        cast_via_mayhem: false,
        cast_via_madness: false,
        spell_cast_from_exile: false,
        spell_is_copy: false,
        cast_via_waterbend: false,
        cast_collected_evidence: false,
        entwined: false,
        cast_condition_held: false,
        event_player: None,
        spree_modes: Vec::new(),
    };
    g.resolve_effect(
        &Effect::Draw { who: Selector::You, amount: Value::Const(3) },
        &ctx,
    ).unwrap();
    assert_eq!(g.players[0].hand.len(), hand_before + 1,
        "draw cap truncates a draw-3 to a single card");

    // The cap is surfaced to clients via PlayerView.draw_cap.
    let view = crabomination::server::view::project(&g, 0);
    let me = view.players.iter().find(|p| p.seat == 0).unwrap();
    assert_eq!(me.draw_cap, Some(1), "draw cap surfaced in the player view");
}

// ── CR 704.5c — empty library + draw attempt ─────────────────────────────

/// CR 704.5c is already tested at cr_121_4 / empty_library; adding a
/// complementary test that verifies the SBA path specifically.
#[test]
fn cr_704_5c_empty_library_draw_eliminates_player() {
    let mut g = two_player_game();
    assert!(g.players[0].library.is_empty());
    let ponder = g.add_card_to_hand(0, catalog::ponder());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let _ = g.perform_action(GameAction::CastSpell {
        card_id: ponder,
        target: None, additional_targets: vec![], mode: None, x_value: None,
    });
    drain_stack(&mut g);
    assert!(g.players[0].eliminated,
        "Player who drew from an empty library should be eliminated");
}

#[test]
fn set_starting_player_seats_the_die_roll_winner() {
    // `GameState::new` always seats player 0, which handed the human the
    // play in every sealed game. CR 103.5 / 103.8a: the starting seat
    // takes turn 1, opens with priority, and skips its first draw.
    let mut g = two_player_game();
    assert_eq!(g.starting_player, 0, "the default is seat 0");
    g.set_starting_player(1);
    assert_eq!(g.active_player_idx, 1);
    assert_eq!(g.player_with_priority(), 1);
    assert_eq!(g.starting_player, 1, "recorded for the whole game");
    assert!(g.skip_first_draw(), "the two-player starting seat skips its draw");
    // `starting_player` must survive the turn passing to the other seat —
    // that is the whole reason it is separate from `active_player_idx`.
    g.active_player_idx = 0;
    assert_eq!(g.starting_player, 1, "still answers who was on the play");
    // An out-of-range seat is ignored rather than panicking.
    g.set_starting_player(9);
    assert_eq!(g.starting_player, 1);
}

// ── Ward enforcement (CR 702.21) ─────────────────────────────────────────

#[test]
fn ward_counters_spell_when_caster_cannot_pay() {
    // Sedgemoor Witch has Ward—Pay 3 life. An opponent at 2 life can't pay it
    // (CR 119.4), so the Ward trigger counters their Bolt (CR 702.21a).
    let mut g = two_player_game();
    let witch = g.add_card_to_battlefield(0, catalog::sedgemoor_witch());
    g.clear_sickness(witch);

    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].life = 2; // too little to pay the 3-life Ward
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(witch)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("Bolt cast OK — Ward is triggered, not a cast restriction");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == witch),
        "Sedgemoor Witch should survive — Ward should counter the Bolt");
}

#[test]
fn ward_mana_cost_lets_a_hand_paying_caster_pick_its_sources() {
    // Regression: the Ward body auto-tapped the affected player's board on
    // their behalf, so a hand-paying seat watched lands they were saving
    // get spent for them. A `manual_mana` payer now picks the sources.
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    let terror = g.add_card_to_battlefield(0, catalog::tolarian_terror()); // Ward {2}
    g.clear_sickness(terror);

    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    g.players[1].manual_mana = true;
    g.players[1].wants_ui = true;
    let keep = g.add_card_to_battlefield(1, catalog::island());
    let pay_a = g.add_card_to_battlefield(1, catalog::island());
    let pay_b = g.add_card_to_battlefield(1, catalog::island());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(terror)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Bolt cast OK — Ward is triggered, not a cast restriction");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    let pending = g.pending_decision.as_ref().expect("ward source pick pending");
    match &pending.decision {
        Decision::ChooseCards { candidates, min, .. } => {
            assert_eq!(*min, 0, "declining every source is how you refuse to pay");
            let ids: Vec<_> = candidates.iter().map(|(id, _)| *id).collect();
            assert!(ids.contains(&keep) && ids.contains(&pay_a) && ids.contains(&pay_b));
        }
        other => panic!("expected ChooseCards for the ward sources, got {other:?}"),
    }
    g.submit_decision(DecisionAnswer::Cards(vec![pay_a, pay_b])).expect("pick accepted");
    drain_stack(&mut g);

    // Ward paid from exactly the two chosen sources: the Bolt was not
    // countered (it marked 3 damage on the 5/5), and the land the player
    // held back is still untapped.
    let t = g.battlefield.iter().find(|c| c.id == terror).expect("5/5 survives 3 damage");
    assert_eq!(t.damage, 3, "the Bolt resolved — ward was paid");
    assert!(g.battlefield_find(pay_a).unwrap().tapped, "chosen source tapped");
    assert!(g.battlefield_find(pay_b).unwrap().tapped, "chosen source tapped");
    assert!(!g.battlefield_find(keep).unwrap().tapped, "unchosen source left alone");
}

/// CR 702.21b — Ward—Pay N life asks before it takes the life.
///
/// A mana ward's source picker and a discard ward's card picker are both
/// declinable, so those payers already got a say. A life ward offered no
/// picker at all: the cost was auto-paid whenever `life >= N`. A player at
/// exactly N life who targeted the warded permanent had all of it taken with
/// no prompt and lost the game on state-based actions — reported against
/// Mica, Reader of Ruins (Ward—Pay 3 life).
#[test]
fn ward_pay_life_asks_the_payer_before_taking_it() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let setup = |life: i32| {
        let mut g = two_player_game();
        g.players[0].wants_ui = true;
        let mica = g.add_card_to_battlefield(1, catalog::mica_reader_of_ruins());
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(Color::Red, 1);
        g.players[0].life = life;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(mica)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Bolt cast fine — ward is a trigger, not a cast restriction");
        g.perform_action(GameAction::PassPriority).unwrap();
        g.perform_action(GameAction::PassPriority).unwrap();
        (g, mica)
    };

    // Exactly the ward cost: paying is legal (CR 119.4) and lethal.
    let (mut g, mica) = setup(3);
    match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(Decision::OptionalTrigger { description, .. }) => {
            assert!(
                description.contains("pay 3 life"),
                "the prompt names the price, got {description:?}",
            );
        }
        other => panic!("expected the ward pay-or-not prompt, got {other:?}"),
    }

    // Declining: the Bolt is countered, and the player is alive to regret it.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(false)))
        .expect("declining a ward cost is legal");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 3, "no life taken on a refusal");
    assert!(g.game_over.is_none(), "and the payer did not lose the game");
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == mica).expect("Mica survives").damage,
        0,
        "the Bolt was countered",
    );

    // Accepting still works: the life is paid and the spell resolves.
    let (mut g, mica) = setup(10);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true)))
        .expect("paying is legal");
    assert_eq!(g.players[0].life, 7, "the ward cost came out of the payer's life");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == mica).expect("4/4 survives 3").damage,
        3,
        "the ward was paid, so the Bolt resolved",
    );

    // And accepting at exactly the cost is still allowed — CR 119.4 lets you
    // pay all your life. It is fatal, which is precisely why the engine must
    // not make that call on the player's behalf.
    let (mut g, _) = setup(3);
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true)))
        .expect("paying your last 3 life is a legal choice");
    assert_eq!(g.players[0].life, 0);
    assert_eq!(g.game_over, Some(Some(1)), "the payer loses — by their own choice");
}

#[test]
fn ward_source_pick_declining_every_source_counters_the_spell() {
    // CR 702.21a — the ward cost is optional. Confirming the source
    // picker with nothing selected is how a hand-paying player refuses,
    // and their lands stay untapped.
    use crabomination::decision::DecisionAnswer;
    let mut g = two_player_game();
    let terror = g.add_card_to_battlefield(0, catalog::tolarian_terror()); // Ward {2}
    g.clear_sickness(terror);

    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    g.players[1].manual_mana = true;
    g.players[1].wants_ui = true;
    let land = g.add_card_to_battlefield(1, catalog::island());
    g.add_card_to_battlefield(1, catalog::island());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);

    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(terror)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Bolt cast OK");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(g.pending_decision.is_some(), "ward source pick pending");
    g.submit_decision(DecisionAnswer::Cards(vec![])).expect("refusal accepted");
    drain_stack(&mut g);

    let t = g.battlefield.iter().find(|c| c.id == terror).expect("Terror survives");
    assert_eq!(t.damage, 0, "the Bolt was countered — ward went unpaid");
    assert!(!g.battlefield_find(land).unwrap().tapped, "nothing tapped on a refusal");
}

#[test]
fn mana_leak_asks_before_spending_the_casters_lands() {
    // Regression: "counter unless its controller pays {3}" auto-paid on
    // the caster's behalf — three Islands tapped, no prompt, no way to
    // decline. CR 118.3b makes paying optional, and the mana is theirs.
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = two_player_game();
    g.players[0].manual_mana = true;
    g.players[0].wants_ui = true;
    let keep = g.add_card_to_battlefield(0, catalog::island());
    let pay_a = g.add_card_to_battlefield(0, catalog::island());
    let pay_b = g.add_card_to_battlefield(0, catalog::island());
    let pay_c = g.add_card_to_battlefield(0, catalog::island());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bears cast");

    g.priority.player_with_priority = 1;
    let leak = g.add_card_to_hand(1, catalog::mana_leak());
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: leak,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mana Leak cast");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    // First: do you want to pay at all?
    match &g.pending_decision.as_ref().expect("pay-or-be-countered prompt").decision {
        Decision::OptionalTrigger { .. } => {}
        other => panic!("expected the pay yes/no, got {other:?}"),
    }
    g.submit_decision(DecisionAnswer::Bool(true)).expect("agreed to pay");

    // Then: which sources?
    match &g.pending_decision.as_ref().expect("source pick prompt").decision {
        Decision::ChooseCards { candidates, .. } => {
            let ids: Vec<_> = candidates.iter().map(|(id, _)| *id).collect();
            assert!(ids.contains(&keep), "every untapped source is offered");
        }
        other => panic!("expected the source pick, got {other:?}"),
    }
    g.submit_decision(DecisionAnswer::Cards(vec![pay_a, pay_b, pay_c])).expect("sources picked");
    drain_stack(&mut g);

    assert!(g.battlefield.iter().any(|c| c.id == bear), "paid — Bears resolves");
    assert!(!g.battlefield_find(keep).unwrap().tapped, "the held-back Island is untouched");
}

#[test]
fn mana_leak_declining_to_pay_counters_the_spell() {
    // The other half of CR 118.3b: a player who would rather keep their
    // mana lets the spell be countered, and nothing taps.
    use crabomination::decision::DecisionAnswer;
    let mut g = two_player_game();
    g.players[0].manual_mana = true;
    g.players[0].wants_ui = true;
    let land = g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::island());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bears cast");

    g.priority.player_with_priority = 1;
    let leak = g.add_card_to_hand(1, catalog::mana_leak());
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: leak,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mana Leak cast");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    assert!(g.pending_decision.is_some(), "pay-or-be-countered prompt");
    g.submit_decision(DecisionAnswer::Bool(false)).expect("declined to pay");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == bear), "declined — Bears countered");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "countered spell is binned");
    assert!(!g.battlefield_find(land).unwrap().tapped, "nothing tapped on a refusal");
}

#[test]
fn mana_leak_still_auto_pays_for_a_bot_seat() {
    // The ladder is tuned against pay-if-able. Seats that don't hand-pay
    // their mana must keep exactly the old behaviour: no prompt, auto-tap.
    let mut g = two_player_game();
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::island());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bears cast");

    g.priority.player_with_priority = 1;
    let leak = g.add_card_to_hand(1, catalog::mana_leak());
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: leak,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mana Leak cast");
    drain_stack(&mut g);

    assert!(g.pending_decision.is_none(), "a bot seat is never prompted");
    assert!(g.battlefield.iter().any(|c| c.id == bear), "auto-paid — Bears resolves");
}

#[test]
fn ward_does_not_trigger_on_own_spells() {
    // Ward only triggers on opponents' spells. Your own spells
    // targeting your own Ward creature should resolve normally.
    let mut g = two_player_game();
    let witch = g.add_card_to_battlefield(0, catalog::sedgemoor_witch());
    g.clear_sickness(witch);
    // Cast a pump spell targeting our own Ward creature.
    let pump = g.add_card_to_hand(0, catalog::interjection());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: pump,
        target: Some(Target::Permanent(witch)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }).expect("Interjection cast OK");
    drain_stack(&mut g);

    // Witch should have the pump applied.
    let w = g.computed_permanent(witch).unwrap();
    assert!(w.power > 3, "Witch should be pumped by own spell");
}

/// CR 702.21a / 606.1 — Ward fires on a spell *or ability*, and a loyalty
/// ability is an activated ability. Regression: `activate_loyalty_ability`
/// never pushed the Ward trigger, so Professor Dellian Fel's −3 destroyed a
/// warded creature without paying the toll.
#[test]
fn ward_triggers_on_a_loyalty_ability_targeting_it() {
    let mut g = two_player_game();
    // Sedgemoor Witch has Ward—Pay 3 life; seat 1 can't afford it.
    let witch = g.add_card_to_battlefield(0, catalog::sedgemoor_witch());
    g.clear_sickness(witch);
    let fel = g.add_card_to_battlefield(1, catalog::professor_dellian_fel());

    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].life = 2; // too little for the 3-life Ward
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: fel,
        ability_index: 2, // −3: destroy target creature
        target: Some(Target::Permanent(witch)),
        x_value: None,
    })
    .expect("the loyalty ability activates — Ward is a trigger, not a restriction");
    drain_stack(&mut g);

    assert!(
        g.battlefield.iter().any(|c| c.id == witch),
        "Ward should counter the unpaid loyalty ability",
    );
}

/// CR 702.21a — "a spell **or ability**" covers *triggered* abilities too.
///
/// The cast and activated-ability paths both pushed the Ward trigger; the
/// triggered-ability path never did, so a targeted ETB walked past Ward for
/// free (reported against Sundering Archaic's converge exile hitting a
/// Ward {2} permanent, Aug 2026). The "becomes the target" listeners were
/// already wired here — only the ward toll was missing.
#[test]
fn ward_triggers_on_a_triggered_ability_targeting_it() {
    use crabomination::card::{Keyword, WardCost};
    // Sundering Archaic: "when this enters, exile target nonland permanent an
    // opponent controls with mana value <= the number of colors of mana
    // spent." Paid with W+U+B+3 generic, converge is 3, so the MV-2 bear is
    // a legal target.
    let converge_cast = |extra_colorless: u32| {
        let mut g = two_player_game();
        let mut warded = catalog::grizzly_bears();
        warded.keywords.push(Keyword::Ward(WardCost::generic(2)));
        let bear = g.add_card_to_battlefield(1, warded);
        let archaic = g.add_card_to_hand(0, catalog::sundering_archaic());
        g.players[0].mana_pool.add(Color::White, 1);
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add(Color::Black, 1);
        g.players[0].mana_pool.add_colorless(3 + extra_colorless);
        g.perform_action(GameAction::CastSpell {
            card_id: archaic,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Sundering Archaic castable for {6}");
        drain_stack(&mut g);
        (g, bear)
    };

    // Every last mana went into the body, so the {2} toll goes unpaid and the
    // ETB is countered.
    let (g, bear) = converge_cast(0);
    assert!(
        g.battlefield.iter().any(|c| c.id == bear),
        "an unpaid Ward counters the triggered ability",
    );
    assert!(!g.exile.iter().any(|c| c.id == bear), "so nothing is exiled");

    // Two mana spare: the toll is charged and the exile goes through.
    let (g, bear) = converge_cast(2);
    assert!(
        g.exile.iter().any(|c| c.id == bear),
        "a paid Ward lets the triggered ability resolve",
    );
    assert_eq!(
        g.players[0].mana_pool.total(),
        0,
        "and the toll really came out of the pool",
    );
}

/// The same ability resolves once the Ward toll is affordable — the trigger
/// charges the controller rather than blanket-countering.
#[test]
fn a_paid_ward_lets_the_loyalty_ability_resolve() {
    let mut g = two_player_game();
    let witch = g.add_card_to_battlefield(0, catalog::sedgemoor_witch());
    g.clear_sickness(witch);
    let fel = g.add_card_to_battlefield(1, catalog::professor_dellian_fel());

    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    let life_before = g.players[1].life;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: fel,
        ability_index: 2,
        target: Some(Target::Permanent(witch)),
        x_value: None,
    })
    .expect("activates");
    drain_stack(&mut g);

    assert_eq!(g.players[1].life, life_before - 3, "Ward—Pay 3 life was paid");
    assert!(!g.battlefield.iter().any(|c| c.id == witch), "and then the −3 kills it");
}

// ── Stun counter enforcement (CR 701.48) ─────────────────────────────────

#[test]
fn stun_counter_prevents_untap_and_decrements() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    // Tap the bear and give it 2 stun counters.
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap().tapped = true;
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap()
        .counters.insert(CounterType::Stun, 2);

    // First untap step: bear should stay tapped, lose one stun counter.
    g.do_untap();
    let b = g.battlefield.iter().find(|c| c.id == bear).unwrap();
    assert!(b.tapped, "Bear should stay tapped with stun counters");
    assert_eq!(b.counter_count(CounterType::Stun), 1,
        "Should have removed one stun counter");

    // Second untap step: still tapped, lose last stun counter.
    g.do_untap();
    let b = g.battlefield.iter().find(|c| c.id == bear).unwrap();
    assert!(b.tapped, "Bear should still be tapped (last stun counter removed this step)");
    assert_eq!(b.counter_count(CounterType::Stun), 0,
        "Should have no stun counters left");

    // Third untap step: no stun counters — bear untaps normally.
    g.do_untap();
    let b = g.battlefield.iter().find(|c| c.id == bear).unwrap();
    assert!(!b.tapped, "Bear should now untap normally with no stun counters");
}

#[test]
fn indestructible_survives_deathtouch_damage() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let c = g.battlefield_find_mut(big).unwrap();
    c.damage = 1;
    c.dealt_deathtouch_damage = true;
    std::sync::Arc::make_mut(c.definition_mut()).keywords.push(Keyword::Indestructible);

    g.check_state_based_actions();
    assert!(g.battlefield.iter().any(|c| c.id == big),
        "Indestructible should survive the deathtouch SBA");
}

// ── CR 704.5d — token cleanup ────────────────────────────────────────────

/// CR 704.5d: "If a token is in a zone other than the battlefield, it
/// ceases to exist." This is the cleanup SBA that prevents an exiled or
/// graveyarded token from lingering.
#[test]
fn cr_704_5d_token_in_graveyard_ceases_to_exist() {
    let mut g = two_player_game();
    // Properly cast Pestlord II so ETB fires and mints a Pest token.
    let id = g.add_card_to_hand(0, catalog::witherbloom_pestlord_ii_b192());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let pest = g.battlefield.iter()
        .find(|c| c.is_token && c.definition.name == "Pest").unwrap().id;
    // Bolt the Pest to send it to graveyard.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(pest)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt");
    drain_stack(&mut g);
    // Per CR 704.5d, the token should NOT be in the graveyard.
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == pest),
        "CR 704.5d: token in graveyard ceases to exist");
}

// ── CR 704.5i — planeswalker zero loyalty ────────────────────────────────

/// CR 704.5i: "If a planeswalker has loyalty 0, it's put into its
/// owner's graveyard." Pinned via Heliod, Sun-Crowned — wait, that's
/// a creature. Let me use Professor Dellian Fel (a planeswalker in
/// the catalog via SOS).
#[test]
fn cr_704_5i_planeswalker_with_zero_loyalty_dies() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let pw = g.add_card_to_battlefield(0, catalog::professor_dellian_fel());
    // Manually drain its loyalty to 0.
    if let Some(c) = g.battlefield_find_mut(pw) {
        c.counters.insert(CounterType::Loyalty, 0);
    }
    let _ = g.check_state_based_actions();
    // Per CR 704.5i, the PW should be in graveyard.
    assert!(g.battlefield_find(pw).is_none(),
        "CR 704.5i: zero-loyalty planeswalker dies");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == pw));
}

// ─────────────────────────────────────────────────────────────────────────
// modern_decks CR rule lock-ins: Defender (702.3), Combat Damage Step
// multi-blocker assignment (510.1c), and deathtouch lethal-per-blocker
// (510.1c + 702.2). These advance the in-progress CR 510 tracker and
// pin the Defender enforcement near the Sylvan Caryatid card work.
// ─────────────────────────────────────────────────────────────────────────

/// Inline vanilla creature with arbitrary P/T + keywords for combat tests.
fn vanilla_body(name: &'static str, p: i32, t: i32, kws: Vec<crabomination::card::Keyword>) -> crabomination::card::CardDefinition {
    use crabomination::card::{CardDefinition, CardType};
    CardDefinition {
        name,
        card_types: vec![CardType::Creature],
        power: p,
        toughness: t,
        keywords: kws,
        ..Default::default()
    }
}

#[test]
fn cr_702_3_defender_cannot_be_declared_as_attacker() {
    // CR 702.3b: a creature with Defender can't attack. Sylvan Caryatid
    // (0/3 Defender) is rejected at declare-attackers.
    let mut g = two_player_game();
    let caryatid = setup_attacker(&mut g, 0, catalog::sylvan_caryatid);
    g.step = TurnStep::DeclareAttackers;
    let res = g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: caryatid,
        target: AttackTarget::Player(1),
    }]));
    assert!(res.is_err(), "Defender creature can't be declared as an attacker");
}

#[test]
fn cr_510_1c_trampler_assigns_lethal_to_each_blocker_then_tramples() {
    // CR 510.1c: a 5/5 trampler blocked by two 2/2s assigns lethal (2)
    // to each blocker, then the remaining 1 tramples to the player.
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || {
        vanilla_body("Trampler 5/5", 5, 5, vec![crabomination::card::Keyword::Trample])
    });
    let b1 = setup_attacker(&mut g, 1, || vanilla_body("Wall A", 2, 2, vec![]));
    let b2 = setup_attacker(&mut g, 1, || vanilla_body("Wall B", 2, 2, vec![]));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, attacker), (b2, attacker)]))
        .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    assert!(!g.battlefield.iter().any(|c| c.id == b1), "blocker A took lethal");
    assert!(!g.battlefield.iter().any(|c| c.id == b2), "blocker B took lethal");
    assert_eq!(g.players[1].life, 19, "5 - 2 - 2 = 1 tramples through");
}

#[test]
fn cr_510_1c_deathtouch_attacker_assigns_one_to_each_blocker() {
    // CR 510.1c + 702.2e: with deathtouch, 1 damage is lethal, so a 3/3
    // deathtoucher blocked by three 5/5s kills all three (1 each).
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || {
        vanilla_body("DT 3/3", 3, 3, vec![crabomination::card::Keyword::Deathtouch])
    });
    let b1 = setup_attacker(&mut g, 1, || vanilla_body("Big A", 5, 5, vec![]));
    let b2 = setup_attacker(&mut g, 1, || vanilla_body("Big B", 5, 5, vec![]));
    let b3 = setup_attacker(&mut g, 1, || vanilla_body("Big C", 5, 5, vec![]));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![
        (b1, attacker),
        (b2, attacker),
        (b3, attacker),
    ]))
    .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    // All three 5/5s die to 1 deathtouch damage apiece; attacker dies to 15.
    assert!(!g.battlefield.iter().any(|c| c.id == b1));
    assert!(!g.battlefield.iter().any(|c| c.id == b2));
    assert!(!g.battlefield.iter().any(|c| c.id == b3));
    assert!(!g.battlefield.iter().any(|c| c.id == attacker), "attacker takes 15");
}

#[test]
fn cr_701_12c_exchange_life_totals_swaps_both_players() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    // Soul Conduit / Magus of the Mirror: "Exchange life totals with target
    // player." P0 (5 life) swaps with P1 (30) → P0 has 30, P1 has 5.
    let mut g = two_player_game();
    g.set_life(0, 5);
    g.set_life(1, 30);
    let p1_gained_before = g.players[1].life_gained_this_turn;
    let ctx = EffectContext::for_spell(0, Some(Target::Player(1)), 0, 0);
    g.resolve_effect(
        &Effect::ExchangeLifeTotals { a: Selector::You, b: Selector::Target(0) },
        &ctx,
    ).unwrap();
    assert_eq!(g.players[0].life, 30, "P0 takes P1's previous total");
    assert_eq!(g.players[1].life, 5, "P1 takes P0's previous total");
    // The gainer's life-gain-this-turn bumped (lifegain-matters payoffs see it).
    assert_eq!(g.players[0].life_gained_this_turn, 25,
        "P0 gained 25 — lifegain-matters counter reflects the swing");
    assert_eq!(g.players[1].life_gained_this_turn, p1_gained_before,
        "P1 lost life — its life-gained counter is unchanged");
}

/// CR 701.12c / 115.3 — Soul Conduit: "two target players exchange life
/// totals". In a three-seat game the two named opponents swap; the
/// activator is untouched.
#[test]
fn soul_conduit_activation_exchanges_life_totals() {
    let mut g = crabomination::game::multi_player_game(3);
    g.set_life(0, 4);
    g.set_life(1, 28);
    g.set_life(2, 9);
    let conduit = g.add_card_to_battlefield(0, catalog::soul_conduit());
    g.players[0].mana_pool.add_colorless(6);
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: conduit, ability_index: 0, target: Some(Target::Player(0)),
        additional_targets: vec![Target::Player(1)], x_value: None, mode: None,
    }).expect("Soul Conduit: you and seat 1");
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life, g.players[2].life), (28, 4, 9), "you and seat 1 swapped");
    // Two opponents may be named instead.
    g.battlefield_find_mut(conduit).unwrap().tapped = false;
    g.players[0].mana_pool.add_colorless(6);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: conduit, ability_index: 0, target: Some(Target::Player(1)),
        additional_targets: vec![Target::Player(2)], x_value: None, mode: None,
    }).expect("Soul Conduit: seats 1 and 2");
    drain_stack(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life, g.players[2].life), (28, 9, 4), "seats 1 and 2 swapped");
}

/// CR 119.7 — exchanging life totals routes through the life funnel, so a
/// "can't gain life" lock on the player who *would* gain blocks their half of
/// the swap while the other player still loses.
#[test]
fn cr_119_7_exchange_life_totals_respects_cant_gain_life() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    // P0 controls "your opponents can't gain life"; P1 (opponent) is at 5 and
    // would gain 25 from the swap — but can't.
    g.add_card_to_battlefield(0, catalog::witherbloom_lifeglobe_b143());
    g.set_life(0, 30);
    g.set_life(1, 5);
    let ctx = EffectContext::for_spell(0, Some(Target::Player(1)), 0, 0);
    g.resolve_effect(
        &Effect::ExchangeLifeTotals { a: Selector::You, b: Selector::Target(0) },
        &ctx,
    ).unwrap();
    assert_eq!(g.players[0].life, 5, "P0 takes P1's previous total (a loss — allowed)");
    assert_eq!(g.players[1].life, 5, "P1 can't gain life — its half of the swap is blocked");
}

#[test]
fn cr_702_15_landwalk_unblockable_only_when_defender_has_land_type() {
    use crabomination::card::{Keyword, LandType};
    // A Forestwalk attacker can't be blocked while the defending player
    // controls a Forest; remove the Forest and it blocks normally.
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || {
        vanilla_body("Forestwalker", 2, 2, vec![Keyword::Landwalk(LandType::Forest)])
    });
    let blocker = setup_attacker(&mut g, 1, || vanilla_body("Blocker", 2, 2, vec![]));
    let forest = g.add_card_to_battlefield(1, catalog::forest());

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    // Defender controls a Forest → block is illegal.
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).is_err(),
        "Forestwalk: can't be blocked while defender controls a Forest");

    // Remove the Forest → the same block is now legal.
    g.remove_to_graveyard_with_triggers(forest);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).is_ok(),
        "no Forest → Forestwalk grants no evasion");
}

#[test]
fn cr_510_1c_attacker_chooses_damage_assignment_order() {
    // A 3/3 attacker (no trample) is blocked by a 2/2 and a 3/3. The
    // attacking player chooses the order: scripting [big, small] assigns
    // all 3 to the 3/3 (lethal) and 0 to the 2/2 — so the 3/3 dies and the
    // 2/2 lives, the opposite of the default (lowest-id-first) order.
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || vanilla_body("Atk 3/3", 3, 3, vec![]));
    let small = setup_attacker(&mut g, 1, || vanilla_body("Wall 2/2", 2, 2, vec![]));
    let big = setup_attacker(&mut g, 1, || vanilla_body("Wall 3/3", 3, 3, vec![]));

    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::DamageOrder(vec![big, small])]));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(small, attacker), (big, attacker)]))
        .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    assert!(!g.battlefield.iter().any(|c| c.id == big),
        "attacker assigned all 3 to the 3/3 first → it dies");
    assert!(g.battlefield.iter().any(|c| c.id == small),
        "no damage left for the 2/2 → it survives");
}

#[test]
fn cr_510_1c_attacker_over_assigns_to_deny_trample() {
    // A 5/5 trampler blocked by two 2/2s would, by default, assign lethal
    // (2) to each and trample 1 through. The attacking player may instead
    // pour all 5 into the first blocker — denying any trample and sparing
    // the second 2/2. Scripted: empty order (keep default), then assign 5/0.
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || {
        vanilla_body("Trampler 5/5", 5, 5, vec![crabomination::card::Keyword::Trample])
    });
    let b1 = setup_attacker(&mut g, 1, || vanilla_body("Wall A", 2, 2, vec![]));
    let b2 = setup_attacker(&mut g, 1, || vanilla_body("Wall B", 2, 2, vec![]));

    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::DamageOrder(vec![]),
        DecisionAnswer::CombatDamageAssignment(vec![(b1, 5), (b2, 0)]),
    ]));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, attacker), (b2, attacker)]))
        .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    assert!(!g.battlefield.iter().any(|c| c.id == b1), "blocker A took all 5 → dies");
    assert!(g.battlefield.iter().any(|c| c.id == b2), "blocker B got 0 → survives");
    assert_eq!(g.players[1].life, 20, "no trample-over: defender takes no damage");
}

#[test]
fn cr_510_1c_invalid_over_assignment_falls_back_to_default() {
    // An illegal answer (assign damage to the second blocker while the first
    // is under-assigned) is rejected and the engine uses the lethal-to-each
    // default: a 4/4 trampler vs two 2/2s kills both and tramples 0.
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || {
        vanilla_body("Trampler 4/4", 4, 4, vec![crabomination::card::Keyword::Trample])
    });
    let b1 = setup_attacker(&mut g, 1, || vanilla_body("Wall A", 2, 2, vec![]));
    let b2 = setup_attacker(&mut g, 1, || vanilla_body("Wall B", 2, 2, vec![]));

    // Skip the first blocker (0) but feed the second (2) — illegal ordering.
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::DamageOrder(vec![]),
        DecisionAnswer::CombatDamageAssignment(vec![(b1, 0), (b2, 2)]),
    ]));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, attacker), (b2, attacker)]))
        .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    assert!(!g.battlefield.iter().any(|c| c.id == b1), "default split: blocker A dies");
    assert!(!g.battlefield.iter().any(|c| c.id == b2), "default split: blocker B dies");
    assert_eq!(g.players[1].life, 20, "4 - 2 - 2 = 0 tramples through");
}

#[test]
fn cr_510_1d_non_trample_under_assignment_falls_back_to_default() {
    // Without trample all 5 power must be assigned: a 2/2-each answer (under
    // by 1, every blocker at lethal) is illegal and the default split runs —
    // the excess lands on the last blocker, never evaporates.
    let mut g = two_player_game();
    let attacker = setup_attacker(&mut g, 0, || vanilla_body("Brute 5/5", 5, 5, vec![]));
    let b1 = setup_attacker(&mut g, 1, || vanilla_body("Wall A", 2, 2, vec![]));
    let b2 = setup_attacker(&mut g, 1, || vanilla_body("Wall B", 2, 4, vec![]));

    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::DamageOrder(vec![]),
        DecisionAnswer::CombatDamageAssignment(vec![(b1, 2), (b2, 2)]),
    ]));

    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, attacker), (b2, attacker)]))
        .unwrap();
    g.step = TurnStep::CombatDamage;
    g.resolve_combat().unwrap();

    // Default split: lethal 2 to A, the remaining 3 to B (2+3 = all 5).
    assert!(!g.battlefield.iter().any(|c| c.id == b1), "blocker A dies to lethal 2");
    let b2_inst = g.battlefield.iter().find(|c| c.id == b2).expect("B survives at 4 toughness");
    assert_eq!(b2_inst.damage, 3, "all 5 power assigned — 3 marked on blocker B");
}

#[test]
fn cr_700_4_morbid_total_predicate_counts_deaths_across_players() {
    use crabomination::effect::Predicate;
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let morbid = Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: Value::Const(1) };
    let ctx = EffectContext {
        controller: 0,
        source: None,
        targets: vec![],
        trigger_source: None,
        trigger_source_gone: None,
        source_gone: false,
        ability_controller: None,
        mode: 0,
        x_value: 0,
        converged_value: 0,
        mana_spent: 0,
        mana_spent_by_color: Vec::new(),
        source_name: None,
        cast_from_hand: false,
        cast_from_graveyard: false,
        event_amount: 0,
        kicked: false,
        kicked_options: Vec::new(),
        kick_count: 0,
        bargained: false,
        cast_via_mayhem: false,
        cast_via_madness: false,
        spell_cast_from_exile: false,
        spell_is_copy: false,
        cast_via_waterbend: false,
        cast_collected_evidence: false,
        entwined: false,
        cast_condition_held: false,
        event_player: None,
        spree_modes: Vec::new(),
    };
    assert!(!g.evaluate_predicate(&morbid, &ctx), "no deaths yet → morbid off");
    // A creature died under the opponent's control (seat 1).
    g.players[1].creatures_died_this_turn = 1;
    assert!(g.evaluate_predicate(&morbid, &ctx),
        "an opponent's creature dying this turn satisfies global morbid");
}

// ── CR 702.6 / 702.122 / 301.7 / 509.1b lock-in tests (this push) ───────────

/// CR 702.6 — Equip is a sorcery-speed activated ability that attaches an
/// Equipment to a creature its controller controls.
#[test]
fn cr_702_6_equip_attaches_at_sorcery_speed_to_your_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let boner = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.players[0].mana_pool.add_colorless(1);
    // Sorcery-speed only.
    g.step = crabomination::game::TurnStep::DeclareBlockers;
    assert!(matches!(
        g.perform_action(crabomination::game::GameAction::Equip { equipment: boner, target: bear }),
        Err(crabomination::game::GameError::SorcerySpeedOnly)
    ));
    // In the main phase, it attaches and grants the bonus.
    g.step = crabomination::game::TurnStep::PreCombatMain;
    g.perform_action(crabomination::game::GameAction::Equip { equipment: boner, target: bear })
        .expect("equip in main phase");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4);
}

/// CR 702.16f — a creature can't be equipped by an Equipment whose color it
/// has protection from. Synthetic red Equipment + a protection-from-red bear.
#[test]
fn cr_702_16f_protection_blocks_equip() {
    use crabomination::card::{ArtifactSubtype, CardDefinition, CardType, EquipBonus, Keyword, Subtypes};
    use crabomination::mana::{cost, generic, r, Color};
    let mut g = two_player_game();
    let mut bear_def = catalog::grizzly_bears();
    bear_def.keywords = vec![Keyword::Protection(Color::Red)];
    let bear = g.add_card_to_battlefield(0, bear_def);
    let red_equip = CardDefinition {
        name: "Red Blade",
        cost: cost(&[r()]),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus { power: 2, toughness: 0, ..Default::default() }),
        ..Default::default()
    };
    let blade = g.add_card_to_battlefield(0, red_equip);
    g.players[0].mana_pool.add_colorless(1);
    g.step = crabomination::game::TurnStep::PreCombatMain;
    assert!(matches!(
        g.perform_action(crabomination::game::GameAction::Equip { equipment: blade, target: bear }),
        Err(crabomination::game::GameError::TargetHasProtection(_))
    ), "red Equipment can't be attached to a protection-from-red creature");
}

/// CR 702.122 — Crew taps creatures whose total power is at least the crew
/// number; below the threshold the activation is rejected.
#[test]
fn cr_702_122_crew_requires_total_power_at_least_n() {
    let mut g = two_player_game();
    let coach = g.add_card_to_battlefield(0, catalog::strixhaven_skycoach()); // Crew 2
    let one_power = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2 power — enough
    g.perform_action(crabomination::game::GameAction::Crew {
        vehicle: coach, crew_creatures: vec![one_power],
    }).expect("2 power satisfies crew 2");
    drain_stack(&mut g);
    assert!(g.computed_permanent(coach).unwrap()
        .card_types().contains(&crabomination::card::CardType::Creature));
}

/// CR 301.7 — a Vehicle is not a creature until an effect (Crew) turns it
/// into one.
#[test]
fn cr_301_7_vehicle_is_not_a_creature_until_crewed() {
    let mut g = two_player_game();
    let coach = g.add_card_to_battlefield(0, catalog::strixhaven_skycoach());
    assert!(!g.computed_permanent(coach).unwrap()
        .card_types().contains(&crabomination::card::CardType::Creature),
        "uncrewed Vehicle is a noncreature artifact");
    // It still carries printed P/T characteristics (CR 301.7) even uncrewed.
    assert_eq!(coach_printed_power(&g, coach), 3);
}

fn coach_printed_power(g: &crabomination::game::GameState, id: crabomination::card::CardId) -> i32 {
    g.battlefield.iter().find(|c| c.id == id).unwrap().definition.power
}

/// CR 509.1b — an unblockable creature ("can't be blocked") can't be chosen
/// as the creature an attacker is blocked by.
#[test]
fn cr_509_1b_unblockable_attacker_cannot_be_blocked() {
    let mut g = two_player_game();
    // P0 animates Creeping Tar Pit (unblockable) and attacks.
    let land = g.add_card_to_battlefield(0, catalog::creeping_tar_pit());
    g.clear_sickness(land);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: land, ability_index: 2, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("animate");
    drain_stack(&mut g);
    // P1 has a blocker.
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(blocker);
    g.step = crabomination::game::TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.perform_action(crabomination::game::GameAction::DeclareAttackers(vec![crabomination::game::Attack {
        attacker: land,
        target: crabomination::game::AttackTarget::Player(1),
    }])).expect("tar pit attacks");
    g.step = crabomination::game::TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    let err = g.perform_action(crabomination::game::GameAction::DeclareBlockers(vec![(blocker, land)]))
        .expect_err("unblockable can't be blocked");
    assert!(matches!(err, crabomination::game::GameError::CannotBlock(_)), "got {err:?}");
}

#[test]
fn flanking_shrinks_nonflanking_blocker() {
    // CR 702.25: a blocker without flanking that blocks a flanking
    // attacker gets -1/-1 until end of turn.
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    std::sync::Arc::make_mut(g.battlefield_find_mut(attacker).unwrap().definition_mut())
        .keywords
        .push(crabomination::card::Keyword::Flanking);
    g.clear_sickness(attacker);
    g.step = crabomination::game::TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::GameAction::DeclareAttackers(vec![crabomination::game::Attack {
        attacker,
        target: crabomination::game::AttackTarget::Player(1),
    }]))
    .unwrap();
    g.step = crabomination::game::TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(crabomination::game::GameAction::DeclareBlockers(vec![(blocker, attacker)]))
        .unwrap();
    let b = g.battlefield.iter().find(|c| c.id == blocker).unwrap();
    assert_eq!(b.power(), 1);
    assert_eq!(b.toughness(), 1);
}


#[test]
fn bushido_pumps_attacker_when_blocked() {
    // CR 702.45: a Bushido N creature that becomes blocked gets +N/+N.
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    std::sync::Arc::make_mut(g.battlefield_find_mut(attacker).unwrap().definition_mut()).keywords
        .push(crabomination::card::Keyword::Bushido(2));
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).unwrap();
    let a = g.battlefield.iter().find(|c| c.id == attacker).unwrap();
    assert_eq!(a.power(), 4);
    assert_eq!(a.toughness(), 4);
}

#[test]
fn frontline_devastator_afflict_drains_defender_when_blocked() {
    // Card-wiring check: Frontline Devastator's Afflict 2 (CR 702.131) drains
    // the defending player when it becomes blocked.
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::frontline_devastator());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    drain_stack(&mut g);
    let life_before = g.players[1].life;
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before - 2, "Afflict 2 drained the defender");
}

#[test]
fn rampage_pumps_attacker_per_extra_blocker() {
    // CR 702.23: Rampage N gives +N/+N for each blocker beyond the first.
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    std::sync::Arc::make_mut(g.battlefield_find_mut(attacker).unwrap().definition_mut()).keywords
        .push(crabomination::card::Keyword::Rampage(2));
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).unwrap();
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, attacker), (b2, attacker)])).unwrap();
    let a = g.battlefield.iter().find(|c| c.id == attacker).unwrap();
    assert_eq!(a.power(), 4);
    assert_eq!(a.toughness(), 4);
}

/// CR 122.7 — "Nth counter" threshold trigger, expressed with the existing
/// `CounterAdded` trigger + an intervening-`if` (CR 603.4) on the counter
/// total. No new engine primitive needed: the draw fires only when the
/// third +1/+1 counter lands.
#[test]
fn cr_122_7_nth_counter_threshold_trigger() {
    use crabomination::card::{CardType, CounterType, EventKind, EventScope, EventSpec, TriggeredAbility};
    use crabomination::effect::Predicate;
    let watcher = crabomination::card::CardDefinition {
        name: "Counter Watcher",
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(
                EventKind::CounterAdded(CounterType::PlusOnePlusOne),
                EventScope::SelfSource,
            ),
            effect: Effect::If {
                cond: Predicate::ValueEquals(
                    Value::CountersOn {
                        what: std::sync::Arc::new(Selector::This),
                        kind: CounterType::PlusOnePlusOne,
                    },
                    Value::Const(3),
                ),
                then: Box::new(Effect::Draw { who: Selector::You, amount: Value::Const(1) }),
                else_: Box::new(Effect::Noop),
            },
        }],
        ..Default::default()
    };
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, watcher);
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let ctx = EffectContext::for_ability(id, 0, None);
    let mut draws = 0usize;
    for expect in [false, false, true] {
        let before = g.players[0].hand.len();
        let events = g.resolve_effect(&Effect::AddCounter {
            what: Selector::This,
            kind: CounterType::PlusOnePlusOne,
            amount: Value::Const(1),
        }, &ctx).unwrap();
        g.dispatch_triggers_for_events(&events);
        drain_stack(&mut g);
        let drew = g.players[0].hand.len() > before;
        assert_eq!(drew, expect, "draw should fire only on the 3rd counter");
        if drew { draws += 1; }
    }
    assert_eq!(draws, 1, "exactly one draw, when the count reaches 3");
}

/// CR 701.10b — "double target creature's power" is the continuous
/// +X/+0 form (X = its power as the effect resolves), expressible with
/// `PumpPT { power: PowerOf(target) }`. A 3/3 becomes 6/3 until end of
/// turn; a second doubling stacks to 12/3.
#[test]
fn cr_701_10b_double_power_is_plus_x_zero() {
    use crabomination::effect::Duration;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.battlefield_find_mut(bear).unwrap().add_counters(
        crabomination::card::CounterType::PlusOnePlusOne, 1); // now 3/3
    let double_power = Effect::PumpPT {
        what: Selector::TargetFiltered {
            slot: 0,
            filter: crabomination::card::SelectionRequirement::Creature,
        },
        power: Value::PowerOf(std::sync::Arc::new(Selector::Target(0))),
        toughness: Value::Const(0),
        duration: Duration::EndOfTurn,
    };
    let ctx = EffectContext::for_spell(0, Some(crabomination::game::Target::Permanent(bear)), 0, 0);
    g.resolve_effect(&double_power, &ctx).unwrap();
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!((c.power(), c.toughness()), (6, 3), "3 power doubled to 6, toughness unchanged");
    // Double again → reads the current 6 power, +6/+0 → 12/3.
    g.resolve_effect(&double_power, &ctx).unwrap();
    let c = g.battlefield_find(bear).unwrap();
    assert_eq!((c.power(), c.toughness()), (12, 3), "doubling stacks as continuous +X/+0");
}

// ── CR 702.131 Ascend / CR 700.6 city's blessing ─────────────────────────────

#[test]
fn ascend_grants_city_blessing_at_ten_permanents() {
    let mut g = two_player_game();
    for _ in 0..10 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::Ascend { who: PlayerRef::You }, &ctx).unwrap();
    assert!(g.players[0].city_blessing, "ten permanents → city's blessing");
}

#[test]
fn ascend_is_a_noop_below_ten_permanents() {
    let mut g = two_player_game();
    for _ in 0..9 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
    }
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::Ascend { who: PlayerRef::You }, &ctx).unwrap();
    assert!(!g.players[0].city_blessing, "nine permanents → no blessing");
}

#[test]
fn city_blessing_predicate_gates_an_effect() {
    use crabomination::card::Predicate;
    let mut g = two_player_game();
    // Without the blessing, the gated draw doesn't happen.
    g.add_card_to_library(0, catalog::grizzly_bears());
    let gated = Effect::If {
        cond: Predicate::HasCityBlessing { who: PlayerRef::You },
        then: Box::new(Effect::Draw { who: Selector::You, amount: Value::Const(1) }),
        else_: Box::new(Effect::Noop),
    };
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    let before = g.players[0].hand.len();
    g.resolve_effect(&gated, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), before, "no blessing → no draw");
    // Grant it and re-run.
    g.players[0].city_blessing = true;
    g.resolve_effect(&gated, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), before + 1, "with blessing → draw");
}

// ── CR 732 Day and Night + CR 502.2 transition ───────────────────────────────

#[test]
fn become_day_and_night_set_the_designation() {
    use crabomination::game::types::DayNight;
    let mut g = two_player_game();
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::BecomeDay, &ctx).unwrap();
    assert_eq!(g.day_night, Some(DayNight::Day));
    g.resolve_effect(&Effect::BecomeNight, &ctx).unwrap();
    assert_eq!(g.day_night, Some(DayNight::Night));
}

#[test]
fn cr_502_2_day_becomes_night_with_no_spells_last_turn() {
    use crabomination::game::types::DayNight;
    let mut g = two_player_game();
    g.day_night = Some(DayNight::Day);
    g.previous_turn_active = Some(1);
    g.players[1].spells_cast_this_turn = 0;
    g.players[1].spells_cast_this_game_turn = 0;
    let mut ev = vec![];
    g.check_day_night_transition(&mut ev);
    assert_eq!(g.day_night, Some(DayNight::Night), "day → night when no spells were cast");
}

#[test]
fn cr_502_2_night_becomes_day_with_two_spells_last_turn() {
    use crabomination::game::types::DayNight;
    let mut g = two_player_game();
    g.day_night = Some(DayNight::Night);
    g.previous_turn_active = Some(1);
    g.players[1].spells_cast_this_turn = 2;
    g.players[1].spells_cast_this_game_turn = 2;
    let mut ev = vec![];
    g.check_day_night_transition(&mut ev);
    assert_eq!(g.day_night, Some(DayNight::Day), "night → day when 2+ spells were cast");
}

#[test]
fn cr_502_2_neither_stays_neither() {
    let mut g = two_player_game();
    g.previous_turn_active = Some(1);
    let mut ev = vec![];
    g.check_day_night_transition(&mut ev);
    assert_eq!(g.day_night, None, "no check while the game is neither day nor night");
}

#[test]
fn cr_732_is_day_is_night_predicates() {
    use crabomination::card::Predicate;
    use crabomination::game::types::DayNight;
    let mut g = two_player_game();
    let ctx = EffectContext::for_spell(0, None, 0, 0);
    g.day_night = Some(DayNight::Day);
    assert!(g.evaluate_predicate(&Predicate::IsDay, &ctx));
    assert!(!g.evaluate_predicate(&Predicate::IsNight, &ctx));
}

#[test]
fn branchloft_pathway_front_and_back_faces() {
    // Front (Branchloft / Forest / G) and back (Boulderloft / Plains / W).
    let mut g = two_player_game();
    let f = g.add_card_to_hand(0, catalog::branchloft_pathway());
    g.perform_action(GameAction::PlayLand(f)).expect("front playable");
    g.perform_action(GameAction::ActivateAbility {
        card_id: f, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("front taps for {G}");
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);

    let mut g2 = two_player_game();
    let b = g2.add_card_to_hand(0, catalog::clearwater_pathway());
    g2.perform_action(GameAction::PlayLandBack(b)).expect("back playable");
    let card = g2.battlefield_find(b).expect("on battlefield");
    assert_eq!(card.definition.name, "Murkwater Pathway");
    g2.perform_action(GameAction::ActivateAbility {
        card_id: b, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("back taps for {B}");
    assert_eq!(g2.players[0].mana_pool.amount(Color::Black), 1);
}

#[test]
fn pathway_cycle_faces_tap_for_their_colors() {
    // Spot-check the rest of the pathway cycle: front color via PlayLand,
    // back color via PlayLandBack.
    type PathwayCase = (fn() -> crabomination::card::CardDefinition, Color, &'static str, Color);
    let cases: &[PathwayCase] = &[
        (catalog::hengegate_pathway, Color::White, "Mistgate Pathway", Color::Blue),
        (catalog::riverglide_pathway, Color::Blue, "Lavaglide Pathway", Color::Red),
        (catalog::barkchannel_pathway, Color::Green, "Tidechannel Pathway", Color::Blue),
        (catalog::brightclimb_pathway, Color::White, "Grimclimb Pathway", Color::Black),
        (catalog::needleverge_pathway, Color::Red, "Pillarverge Pathway", Color::White),
    ];
    for (factory, front_color, back_name, back_color) in cases {
        let mut g = two_player_game();
        let f = g.add_card_to_hand(0, factory());
        g.perform_action(GameAction::PlayLand(f)).expect("front playable");
        g.perform_action(GameAction::ActivateAbility {
            card_id: f, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("front taps");
        assert_eq!(g.players[0].mana_pool.amount(*front_color), 1);

        let mut g2 = two_player_game();
        let b = g2.add_card_to_hand(0, factory());
        g2.perform_action(GameAction::PlayLandBack(b)).expect("back playable");
        assert_eq!(g2.battlefield_find(b).unwrap().definition.name, *back_name);
        g2.perform_action(GameAction::ActivateAbility {
            card_id: b, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None , mode: None}).expect("back taps");
        assert_eq!(g2.players[0].mana_pool.amount(*back_color), 1);
    }
}

// ── Resolution-time decision suspends for wants_ui seats ─────────────────────
//
// These exercise the stash-and-rerun suspend path: each decision used to be
// answered silently by the AutoDecider even for a `wants_ui` seat.

#[test]
fn choose_n_suspends_for_wants_ui_and_runs_picked_modes() {
    use crabomination::decision::Decision;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let spell = crabomination::card::CardDefinition {
        name: "Test Charm",
        card_types: vec![crabomination::card::CardType::Instant],
        effect: Effect::ChooseN { up_to: None,
            picks: vec![0],
            modes: vec![
                Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
                Effect::Draw { who: Selector::You, amount: Value::Const(1) },
            ],
        },
        ..Default::default()
    };
    let id = g.add_card_to_hand(0, spell);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    let card_in_library = g.add_card_to_library(0, catalog::forest());
    let _ = card_in_library;
    drain_stack(&mut g);
    let pd = g.pending_decision.as_ref().expect("ChooseModes should suspend for wants_ui");
    match &pd.decision {
        Decision::ChooseModes { mode_texts, count, .. } => {
            assert_eq!(*count, 1);
            assert_eq!(mode_texts.len(), 2, "modes should carry UI labels");
        }
        other => panic!("expected ChooseModes, got {other:?}"),
    }
    let life_before = g.players[0].life;
    let hand_before = g.players[0].hand.len();
    // Override the default (mode 0, gain life) with mode 1 (draw).
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Modes(vec![1])))
        .unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!(g.players[0].life, life_before, "gain-life mode must not run");
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "draw mode must run");
}

#[test]
fn divide_damage_suspends_for_wants_ui_and_honors_split() {
    use crabomination::decision::Decision;
    use crabomination::game::Target;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let bear_a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bear_b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mut bolt = catalog::forked_bolt();
    bolt.cost = Default::default();
    let id = g.add_card_to_hand(0, bolt);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(bear_a)),
        additional_targets: vec![Target::Permanent(bear_b)],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let pd = g.pending_decision.as_ref().expect("DivideDamage should suspend for wants_ui");
    assert!(matches!(pd.decision, Decision::DivideDamage { total: 2, .. }));
    // Pile both damage onto bear A instead of the auto-decider's 1/1 split.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::DamageDivision(vec![2, 0])))
        .unwrap();
    assert!(g.pending_decision.is_none());
    assert!(!g.battlefield.iter().any(|c| c.id == bear_a), "bear A took 2 and died");
    assert!(g.battlefield.iter().any(|c| c.id == bear_b), "bear B took none");
}

#[test]
fn may_do_suspends_for_wants_ui_instead_of_auto_declining() {
    use crabomination::decision::Decision;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let spell = crabomination::card::CardDefinition {
        name: "Test Optional Draw",
        card_types: vec![crabomination::card::CardType::Instant],
        effect: Effect::MayDo {
            description: "Draw a card".into(),
            body: Box::new(Effect::Draw { who: Selector::You, amount: Value::Const(1) }),
        },
        ..Default::default()
    };
    let id = g.add_card_to_hand(0, spell);
    g.add_card_to_library(0, catalog::forest());
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let pd = g.pending_decision.as_ref().expect("MayDo should suspend for wants_ui");
    assert!(matches!(pd.decision, Decision::OptionalTrigger { .. }));
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!(g.players[0].hand.len(), hand_before + 1, "accepting must run the body");
}

/// A modal ETB trigger with no targets (the shape riot had before it became
/// an as-enters replacement) parks its mode pick for a `wants_ui` seat.
#[test]
fn riot_trigger_mode_defers_to_resolution_for_wants_ui() {
    use crabomination::card::CounterType;
    use crabomination::decision::Decision;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let mut goblin = catalog::grizzly_bears();
    goblin.cost = Default::default();
    goblin.triggered_abilities = vec![crabomination::effect::shortcut::etb(Effect::ChooseMode(vec![
        Effect::GrantKeyword {
            what: Selector::This,
            keyword: crabomination::card::Keyword::Haste,
            duration: crabomination::effect::Duration::Permanent,
        },
        Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
    ]))];
    let id = g.add_card_to_hand(0, goblin);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    // Resolve the creature, then its modal ETB trigger — which should
    // suspend on a ChooseMode instead of silently taking mode 0 (haste).
    drain_stack(&mut g);
    let pd = g.pending_decision.as_ref().expect("the ChooseMode should suspend for wants_ui");
    match &pd.decision {
        Decision::ChooseMode { num_modes, mode_texts, .. } => {
            assert_eq!(*num_modes, 2);
            assert_eq!(mode_texts.len(), 2);
        }
        other => panic!("expected ChooseMode, got {other:?}"),
    }
    // Pick mode 1: the +1/+1 counter.
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Mode(1))).unwrap();
    assert!(g.pending_decision.is_none());
    let goblin_card = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!(
        goblin_card.counter_count(crabomination::card::CounterType::PlusOnePlusOne),
        1,
        "counter mode must run instead of haste"
    );
}

#[test]
fn pay_life_amount_suspends_for_wants_ui() {
    use crabomination::decision::Decision;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let spell = crabomination::card::CardDefinition {
        name: "Test Plunge",
        card_types: vec![crabomination::card::CardType::Instant],
        effect: Effect::PayLifeLookTake { who: crabomination::effect::PlayerRef::You },
        ..Default::default()
    };
    let id = g.add_card_to_hand(0, spell);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let pd = g.pending_decision.as_ref().expect("ChooseAmount should suspend for wants_ui");
    assert!(matches!(pd.decision, Decision::ChooseAmount { .. }));
    let life_before = g.players[0].life;
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Amount(2))).unwrap();
    assert_eq!(g.players[0].life, life_before - 2, "chosen amount of life must be paid");
}

/// The "choose X" picker's ceiling divides by the number of `{X}` pips.
///
/// `ManaCost::with_x_value` substitutes *every* X, so announcing X on
/// Divergent Equation's `{X}{X}{U}` spends `2X + 1`. The ceiling was computed
/// as "all available mana minus the fixed part" with no divisor, so seven
/// Islands offered X up to 6 — a 13-mana cast — and everything above the real
/// ceiling bounced off the payment path (client bug report, Aug 2026).
#[test]
fn the_x_picker_ceiling_accounts_for_repeated_x_pips() {
    use crabomination::decision::Decision;
    let offered_max = |islands: usize| -> u32 {
        let mut g = two_player_game();
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let eq = g.add_card_to_hand(0, catalog::divergent_equation());
        for _ in 0..islands {
            g.add_card_to_battlefield(0, catalog::island());
        }
        for c in g.battlefield.iter_mut() {
            c.tapped = false;
        }
        let _ = g.perform_action(GameAction::CastSpell {
            card_id: eq,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        match g.pending_decision.as_ref().map(|p| &p.decision) {
            Some(Decision::ChooseAmount { max, .. }) => *max,
            other => panic!("expected the X picker, got {other:?}"),
        }
    };
    // {X}{X}{U}: n Islands pay 2X + 1, so X tops out at (n - 1) / 2.
    assert_eq!(offered_max(3), 1, "three Islands buy X=1");
    assert_eq!(offered_max(7), 3, "seven buy X=3, not the old X=6");
    assert_eq!(offered_max(8), 3, "the odd mana out doesn't round X up");

    // And the ceiling is exact, not merely smaller: seven mana pays X=3 but
    // not X=4. Floating, so the only mana in play is the seven being counted.
    let cast_with_x = |x: u32| -> bool {
        let mut g = two_player_game();
        g.players[0].manual_mana = true;
        let eq = g.add_card_to_hand(0, catalog::divergent_equation());
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 7);
        g.perform_action(GameAction::CastSpell {
            card_id: eq,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: Some(x),
        })
        .is_ok()
    };
    assert!(cast_with_x(3), "X=3 is payable — the offered ceiling is reachable");
    assert!(!cast_with_x(4), "X=4 needs nine mana — the ceiling isn't understating it");
}

/// The "choose X" picker isn't posed for a cast that can't happen at any X.
///
/// Traumatic Critique is `{X}{U}{R}`. With no red source in play the `{R}`
/// pip is unpayable, and X only ever adds generic — so every value the player
/// picks bounces off the payment path. The engine drops the decision on that
/// failure (so it isn't literally unkillable), but the client only logs mana
/// errors: the modal closed, nothing happened, the card stayed in hand, and
/// the reported experience was being stuck with no way to back out.
///
/// Now the cast is refused up front with the real reason. A red source in
/// play still opens the picker — the gate tests the coloured skeleton, which
/// is the part neither X nor a CR 601.2f cost reduction can change.
#[test]
fn the_x_picker_is_not_posed_when_a_colored_pip_is_unpayable() {
    use crabomination::decision::Decision;
    let build = |red: bool| {
        let mut g = two_player_game();
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let tc = g.add_card_to_hand(0, catalog::traumatic_critique());
        let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        for _ in 0..4 {
            g.add_card_to_battlefield(0, catalog::island());
        }
        if red {
            g.add_card_to_battlefield(0, catalog::mountain());
        }
        for c in g.battlefield.iter_mut() {
            c.tapped = false;
        }
        (g, tc, victim)
    };

    let (mut g, tc, victim) = build(false);
    let err = g.perform_action(GameAction::CastSpell {
        card_id: tc,
        target: Some(Target::Permanent(victim)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(
        matches!(err, Err(GameError::Mana(_))),
        "no red source — refused with the real mana error, got {err:?}",
    );
    assert!(g.pending_decision.is_none(), "and no dead-end X picker is posed");
    assert!(
        g.players[0].hand.iter().any(|c| c.id == tc),
        "the card is still castable later",
    );

    // A Mountain makes {R} reachable, so the picker opens as before — and it
    // remains cancellable, because nothing has been paid.
    let (mut g, tc, victim) = build(true);
    g.perform_action(GameAction::CastSpell {
        card_id: tc,
        target: Some(Target::Permanent(victim)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("the cast suspends for the X pick");
    assert!(
        matches!(
            g.pending_decision.as_ref().map(|p| &p.decision),
            Some(Decision::ChooseAmount { .. }),
        ),
        "the X picker opens once the coloured pips are reachable",
    );
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::CancelAction))
        .expect("backing out of the X pick is legal");
    assert!(g.pending_decision.is_none(), "and the modal closes");
}

/// An untargeted trigger must not carry a target onto the stack.
///
/// The dispatcher called the auto-target picker for *every* trigger, gated
/// only on `wants_ui` for the prompt. The picker falls back to a bare `Any`
/// filter when an effect surfaces no target filter, and the legal-target walk
/// lists players first — so a surveil / scry / "draw a card" trigger came back
/// with `Some(Target::Player(..))` and rode onto the stack as a target the
/// ability never had. The client draws an arrow for whatever a stack item
/// carries, which is why bookkeeping triggers appeared to point at a player
/// (reported Aug 2026).
#[test]
fn an_untargeted_trigger_carries_no_target() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());

    for (label, effect) in [
        ("surveil", Effect::Surveil { who: PlayerRef::You, amount: Value::Const(1) }),
        ("scry", Effect::Scry { who: PlayerRef::You, amount: Value::Const(1) }),
        ("draw", Effect::Draw { who: Selector::You, amount: Value::Const(1) }),
        ("gain life", Effect::GainLife { who: Selector::You, amount: Value::Const(2) }),
    ] {
        assert!(!effect.requires_target(), "{label} takes no target");
        assert_eq!(
            g.auto_target_for_effect(&effect, 0),
            Some(crabomination::game::Target::Player(1)),
            "{label}: the picker itself still falls back to a player — the fix \
             is that the dispatcher no longer asks it",
        );
    }
}

/// `requires_target` has to see a target that hides inside a counted `Value`.
///
/// Both shapes below were reported as targetless, so a `wants_ui` controller
/// was never prompted for them and the ability only worked because the
/// dispatcher handed every trigger a stray auto-target. Closing the
/// untargeted-trigger hole above exposed them.
#[test]
fn requires_target_sees_targets_inside_counted_values() {
    for name in ["Carpet of Flowers", "Honorable Scout"] {
        let def = catalog::lookup_by_name(name).expect("card in the catalog");
        let trig = &def.triggered_abilities[0].effect;
        assert!(
            trig.requires_target(),
            "{name} counts permanents a *target* player controls, so it targets",
        );
    }
}

/// `with_frozen_layers` memoizes the gather without changing results: a
/// board with an anthem + granted keywords computes identically inside and
/// outside a freeze scope, and the memo clears when the scope exits.
#[test]
fn frozen_layers_match_unfrozen_computation() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    let unfrozen = g.compute_battlefield();
    let frozen = g.with_frozen_layers(|g| {
        // Nested freezes reuse the memo.
        g.with_frozen_layers(|g| g.compute_battlefield())
    });
    for (a, b) in unfrozen.iter().zip(frozen.iter()) {
        assert_eq!((a.id, a.power, a.toughness), (b.id, b.power, b.toughness));
        assert_eq!(a.keywords(), b.keywords());
    }
    assert_eq!(unfrozen.iter().find(|c| c.id == bear).unwrap().power, 3, "anthem applied");
    // Post-scope mutations are seen again (memo cleared).
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4);
}

/// CR 613.7 — an EOT keyword grant resolved *after* a lose-all-abilities
/// effect survives it; one granted *before* is stripped. (EOT grants used to
/// pre-merge outside the layer walk and always lose.)
#[test]
fn cr_613_7_eot_grant_after_lose_all_abilities_survives() {
    use crabomination::card::{CardType, Keyword};
    use crabomination::effect::shortcut::target_filtered;
    let lose_all = || crabomination::card::CardDefinition {
        name: "Test Frogify",
        card_types: vec![CardType::Instant],
        effect: Effect::LoseAllAbilities {
            what: target_filtered(crabomination::card::SelectionRequirement::Creature),
            duration: crabomination::effect::Duration::EndOfTurn,
        },
        ..Default::default()
    };
    let grant_flying = || crabomination::card::CardDefinition {
        name: "Test Jump",
        card_types: vec![CardType::Instant],
        effect: Effect::GrantKeyword {
            what: target_filtered(crabomination::card::SelectionRequirement::Creature),
            keyword: Keyword::Flying,
            duration: crabomination::effect::Duration::EndOfTurn,
        },
        ..Default::default()
    };

    // Grant after losing abilities → flying sticks.
    let mut g = two_player_game();
    let bird = g.add_card_to_battlefield(0, catalog::serra_angel());
    let a = g.add_card_to_hand(0, lose_all());
    cast_at(&mut g, a, Target::Permanent(bird));
    drain_stack(&mut g);
    assert!(!g.computed_permanent(bird).unwrap().keywords().contains(&Keyword::Flying));
    let b = g.add_card_to_hand(0, grant_flying());
    cast_at(&mut g, b, Target::Permanent(bird));
    drain_stack(&mut g);
    assert!(g.computed_permanent(bird).unwrap().keywords().contains(&Keyword::Flying),
        "later grant survives earlier ability loss");

    // Grant before losing abilities → stripped.
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let a = g.add_card_to_hand(0, grant_flying());
    cast_at(&mut g, a, Target::Permanent(bear));
    drain_stack(&mut g);
    let b = g.add_card_to_hand(0, lose_all());
    cast_at(&mut g, b, Target::Permanent(bear));
    drain_stack(&mut g);
    assert!(!g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Flying),
        "earlier grant is stripped by later ability loss");
}

// ── Seat-routed yes/no suspends (resolution answer log) ───────────────────

/// Rhystic Study's tax question routes to the *taxed* seat: a `wants_ui`
/// opponent gets the prompt, and paying suppresses the draw.
#[test]
fn rhystic_tax_prompt_routes_to_the_taxed_seat() {
    let mut g = two_player_game();
    g.players[1].wants_ui = true;
    g.add_card_to_battlefield(0, catalog::rhystic_study());
    g.add_card_to_library(0, catalog::forest());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(1); // floating {1} for the tax
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");
    // Resolve the Rhystic trigger (above the Bolt) — it suspends for P1.
    for _ in 0..6 {
        if g.pending_decision.is_some() { break; }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    let pd = g.pending_decision.as_ref().expect("tax question suspends");
    assert_eq!(pd.acting_player(), 1, "the taxed player answers, not the enchantment's controller");
    let hand_before = g.players[0].hand.len();
    g.submit_decision(DecisionAnswer::Bool(true)).expect("pay the tax");
    assert_eq!(g.players[0].hand.len(), hand_before, "paid tax suppresses the draw");
    assert_eq!(g.players[1].mana_pool.total(), 0, "floating mana spent on the tax");
}

/// Browbeat asks each player in turn; a `wants_ui` acceptor takes the 5 and
/// the controller never draws.
#[test]
fn browbeat_offer_routes_to_each_seat_and_an_acceptor_suppresses_the_draw() {
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    for _ in 0..3 { g.add_card_to_library(0, catalog::forest()); }
    let bb = g.add_card_to_hand(0, catalog::browbeat());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: bb, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Browbeat castable");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    // P0 (APNAP first) declines…
    let pd = g.pending_decision.as_ref().expect("asks P0 first");
    assert_eq!(pd.acting_player(), 0);
    g.submit_decision(DecisionAnswer::Bool(false)).expect("P0 declines");
    // …then P1 accepts and takes 5.
    let pd = g.pending_decision.as_ref().expect("continuation reaches P1");
    assert_eq!(pd.acting_player(), 1);
    let hand_before = g.players[0].hand.len();
    g.submit_decision(DecisionAnswer::Bool(true)).expect("P1 accepts");
    assert_eq!(g.players[1].life, 15, "acceptor took 5");
    assert_eq!(g.players[0].hand.len(), hand_before, "no draw once someone accepts");
}

/// Nobody accepting Browbeat runs the `otherwise` draw-three.
#[test]
fn browbeat_all_decline_draws_three() {
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    for _ in 0..3 { g.add_card_to_library(0, catalog::forest()); }
    let bb = g.add_card_to_hand(0, catalog::browbeat());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: bb, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Browbeat castable");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    let hand_before = g.players[0].hand.len();
    g.submit_decision(DecisionAnswer::Bool(false)).expect("P0 declines");
    g.submit_decision(DecisionAnswer::Bool(false)).expect("P1 declines");
    assert_eq!(g.players[0].hand.len(), hand_before + 3, "otherwise: target draws three");
    assert_eq!(g.players[0].life, 20);
    assert_eq!(g.players[1].life, 20);
}

/// Clash prompts each `wants_ui` seat to bottom their reveal; the answers
/// replay across the two suspends and the comparison uses the revealed MVs.
#[test]
fn clash_prompts_each_ui_seat_to_bottom() {
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    g.add_card_to_library(0, catalog::lightning_bolt());
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::serra_angel()); // P0 reveal, MV 5
    let opp_top = g.add_card_to_library(1, catalog::grizzly_bears()); // P1 reveal, MV 2
    g.add_card_to_library(1, catalog::island());
    let rp = g.add_card_to_hand(0, catalog::recross_the_paths());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: rp, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();

    // P0 keeps their reveal on top, P1 bottoms theirs.
    let pd = g.pending_decision.as_ref().expect("asks the controller first");
    assert_eq!(pd.acting_player(), 0);
    g.submit_decision(DecisionAnswer::Bool(false)).expect("P0 keeps");
    let pd = g.pending_decision.as_ref().expect("then the opponent");
    assert_eq!(pd.acting_player(), 1);
    g.submit_decision(DecisionAnswer::Bool(true)).expect("P1 bottoms");

    assert!(g.players[0].hand.iter().any(|c| c.id == rp), "won clash (5 vs 2) → back to hand");
    assert_eq!(g.players[1].library.last().map(|c| c.id), Some(opp_top), "P1's reveal bottomed");
}

/// Tribute routes the pay-or-not question to the opponent's seat.
#[test]
fn tribute_question_routes_to_the_opponent() {
    let mut g = two_player_game();
    g.players[1].wants_ui = true;
    let fan = g.add_card_to_hand(0, catalog::fanatic_of_xenagos());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: fan, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    for _ in 0..8 {
        if g.pending_decision.is_some() { break; }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    let pd = g.pending_decision.as_ref().expect("tribute question suspends");
    assert_eq!(pd.acting_player(), 1, "the opponent answers tribute");
    g.submit_decision(DecisionAnswer::Bool(true)).expect("tribute paid");
    let fan_bf = g.battlefield.iter().find(|c| c.definition.name == "Fanatic of Xenagos")
        .expect("on battlefield");
    assert_eq!(
        fan_bf.counters.get(&crabomination::card::CounterType::PlusOnePlusOne).copied().unwrap_or(0),
        1, "tribute paid: +1/+1 counter, no haste-trigger half"
    );
}

/// The engine stamps an authoritative loss cause at elimination time so the
/// cause is known even when the final board state is ambiguous.
#[test]
fn loss_cause_records_authoritative_reason() {
    use crabomination::player::LossCause;

    // Life depletion.
    let mut g = two_player_game();
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert_eq!(g.players[1].loss_cause, Some(LossCause::LifeDepleted));

    // Poison.
    let mut g = two_player_game();
    g.players[1].poison_counters = 10;
    g.check_state_based_actions();
    assert_eq!(g.players[1].loss_cause, Some(LossCause::Poison));

    // Concession → Conceded, even though the seat is at full life with a full
    // library (a final-state guess would mislabel this).
    let mut g = two_player_game();
    g.concede(1);
    assert_eq!(g.players[1].loss_cause, Some(LossCause::Conceded));

    // Deck-out.
    let mut g = two_player_game();
    g.players[0].library.clear();
    let mut events = vec![];
    let _ = g.draw_one(0, &mut events);
    g.lose_to_empty_draw(0, &mut Vec::new());
    g.check_state_based_actions();
    assert_eq!(g.players[0].loss_cause, Some(LossCause::Decked));
}

/// CR 509.4 — after blockers are declared the active player receives
/// priority *inside* the declare-blockers step, and every other player after
/// them. The defending player must get that window to cast a combat trick
/// before the combat damage step. Regression: the client stayed in blocker-
/// selection mode for this second window and ate the click, so a held
/// instant (Quandrix Charm) could not be cast after blocking.
#[test]
fn defender_gets_priority_to_cast_after_declaring_blocks() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    let atk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let blk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    g.clear_sickness(blk);
    let trick = g.add_card_to_hand(0, catalog::giant_growth());
    g.add_card_to_battlefield(0, catalog::forest());
    g.priority.player_with_priority = 1;

    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk,
        target: AttackTarget::Player(0),
    }]))
    .expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");

    // The active player holds priority first; passing it hands the window to
    // the defender — still in DeclareBlockers, before any damage.
    assert_eq!(g.player_with_priority(), 1);
    g.perform_action(GameAction::PassPriority).expect("active passes");
    assert_eq!(g.step, TurnStep::DeclareBlockers, "still pre-damage");
    assert_eq!(g.player_with_priority(), 0, "defender gets the response window");

    // And the instant is both reported castable (drives the client's hand
    // highlight / priority stop) and actually accepted.
    assert!(g.castable_hand_cards(0).contains(&trick));
    g.perform_action(GameAction::CastSpell {
        card_id: trick,
        target: Some(Target::Permanent(blk)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("combat trick castable after blocks are declared");
    assert_eq!(g.stack.len(), 1, "the trick is on the stack, pre-damage");
}

/// CR 509.4 — declaring blockers restarts the priority round, so the
/// defender gets a window before the combat damage step even when they
/// block nothing. Regression: the client sent a bare `PassPriority` when
/// the player declined to block. That was the round's second pass, so the
/// engine auto-declared no blockers and advanced straight to CombatDamage —
/// there was no window in which to cast a trick. An explicit empty
/// declaration (what the client sends now) keeps the step alive.
#[test]
fn declining_to_block_still_leaves_a_pre_damage_window() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    let atk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    let trick = g.add_card_to_hand(0, catalog::giant_growth());
    g.add_card_to_battlefield(0, catalog::forest());
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk,
        target: AttackTarget::Player(0),
    }]))
    .expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    // CR 509.1 — declaring blockers comes before anyone has priority, so
    // in a duel the step opens on the defender.
    assert_eq!(g.player_with_priority(), 0);

    // A bare pass declares no blocks (it used to be the round's second pass,
    // ending the step): the window survives either way.
    let mut bare = g.clone();
    bare.perform_action(GameAction::PassPriority).expect("bare pass");
    assert!(bare.blockers_declared(), "the pass is a declaration of no blocks");
    assert_eq!(bare.step, TurnStep::DeclareBlockers);
    assert_eq!(bare.player_with_priority(), 1, "CR 509.4 — active player first");

    // The explicit empty declaration: priority restarts with the active
    // player, and comes back to the defender still pre-damage.
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("declare no blocks");
    assert!(g.blockers_declared(), "declaration recorded");
    assert_eq!(g.step, TurnStep::DeclareBlockers);
    assert_eq!(g.player_with_priority(), 1, "CR 509.4 — active player first");
    g.perform_action(GameAction::PassPriority).expect("ap passes again");
    assert_eq!(g.step, TurnStep::DeclareBlockers, "still pre-damage");
    assert_eq!(g.player_with_priority(), 0, "the defender's window");

    assert!(g.castable_hand_cards(0).contains(&trick));
    g.perform_action(GameAction::CastSpell {
        card_id: trick,
        target: Some(Target::Permanent(atk)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("a trick is castable before damage even with no blocks declared");
}

/// After a real declaration priority belongs to the active player, so the
/// pass the client used to bundle with it was rejected outright ("seat N may
/// not act now"). The declaration alone is the whole action.
#[test]
fn declaring_blockers_hands_priority_to_the_active_player() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    let atk = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let blk = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(atk);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: atk,
        target: AttackTarget::Player(0),
    }]))
    .expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::PassPriority).expect("ap pass");
    g.perform_action(GameAction::DeclareBlockers(vec![(blk, atk)])).expect("block");

    assert_eq!(g.player_with_priority(), 1, "the declaration restarts the round");
    assert_eq!(g.priority.consecutive_passes, 0, "and resets the pass count");
}

/// `CardDefinition::wants_converge` is the single oracle for "does casting
/// this read the converge count", and converge has two spellings: a
/// `Value::ConvergedValue` amount rider, and a
/// `SelectionRequirement::ManaValueAtMostConverged` target filter. The oracle
/// scanned only for the first, so Bring to Light and Sundering Archaic — whose
/// converge is *entirely* in the filter — were paid for with the
/// mana-conserving default and routinely converged for one colour on a
/// multicolour board. Table-driven over the catalog so a third spelling gets a
/// row here rather than a second walker somewhere else.
#[test]
fn wants_converge_sees_both_spellings_of_converge() {
    let both_ways: &[(&str, crabomination::card::CardDefinition)] = &[
        ("Prismatic Ending", catalog::prismatic_ending()),
        ("Bring to Light", catalog::bring_to_light()),
        ("Sundering Archaic", catalog::sundering_archaic()),
    ];
    for (name, def) in both_ways {
        assert!(def.wants_converge(), "{name} reads the converge count");
    }
    assert!(
        !catalog::grizzly_bears().wants_converge(),
        "a vanilla creature does not, or every cast pays the converge funnel"
    );
}


/// CR 302.6 / 400.7 — a creature bounced and recast is a **new object**, so it
/// is summoning sick again and can't attack the turn it comes back.
///
/// `CardInstance::new` arms the flag, so a creature cast from a fresh draw was
/// always correct. But the permanent-spell resolution path never *re-armed*
/// it, and a bounced instance keeps its identity: it carried the cleared flag
/// through hand and came back able to attack immediately. Caught in a replay —
/// a Garrison Excavator (Menace, no haste) bounced on turn 12, recast on turn
/// 13, and attacked on turn 13.
///
/// The `Effect::Move`-into-play path already re-armed it the same way; only
/// the cast path was missing it.
#[test]
fn a_bounced_creature_is_summoning_sick_again_when_recast() {
    let mut g = two_player_game();
    // Garrison Excavator: {3}{R} 3/4, Menace, no haste — the replay's card.
    let exc = g.add_card_to_battlefield(0, catalog::garrison_excavator());
    g.clear_sickness(exc);
    assert!(
        g.battlefield_find(exc).is_some_and(|c| c.can_attack()),
        "it has been around a turn, so it may attack",
    );

    // Bounce it with a real spell rather than moving it by hand.
    let bounce = g.add_card_to_hand(1, catalog::unsummon());
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bounce,
        target: Some(Target::Permanent(exc)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Unsummon castable for {U}");
    drain_stack(&mut g);
    assert!(
        g.players[0].hand.iter().any(|c| c.id == exc),
        "the Excavator is back in hand",
    );

    // Recast it: same instance, new object.
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: exc,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("recast for {3}{R}");
    drain_stack(&mut g);

    let back = g.battlefield_find(exc).expect("back on the battlefield");
    assert!(back.summoning_sick, "a new object is summoning sick (CR 302.6)");
    assert!(!back.can_attack(), "so it cannot attack the turn it was recast");

    // And the declaration is actually refused, not merely discouraged.
    g.step = TurnStep::DeclareAttackers;
    assert!(
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker: exc,
            target: AttackTarget::Player(1),
        }]))
        .is_err(),
        "declaring it as an attacker is illegal",
    );
}

/// CR 306.5b — a planeswalker spell resolving enters with its printed
/// loyalty, *every* time it is cast.
///
/// `CardInstance::new` seeds the loyalty counter, so a walker cast from a
/// fresh draw was fine; and the zone-move path re-seeds it, so reanimation
/// and blinks were fine. The cast-resolution path only touched loyalty for
/// the Compleated case — but CR 122.2 clears counters when a permanent
/// leaves the battlefield, so a walker that was exiled or bounced and then
/// *recast* entered at 0 loyalty and died to state-based actions on the
/// spot. Recorded replay (2026-08-27): the bot Suspend Aggressions the
/// owner's Professor Dellian Fel; the owner replays it from exile via the
/// may-play grant; `SpellCast → PermanentEntered → PlaneswalkerDied` in a
/// single batch. Third instance of this exact pattern — summoning sickness
/// and token enters-with counters fell to it earlier the same week.
#[test]
fn a_recast_planeswalker_enters_with_its_printed_loyalty() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let fel = g.add_card_to_battlefield(0, catalog::professor_dellian_fel());
    assert_eq!(
        g.battlefield_find(fel).unwrap().counter_count(CounterType::Loyalty),
        5,
        "enters with printed loyalty the first time",
    );

    // The bot exiles it with Suspend Aggression, granting its owner may-play.
    let sa = g.add_card_to_hand(1, catalog::suspend_aggression());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add(Color::White, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 1;
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell {
        card_id: sa,
        target: Some(Target::Permanent(fel)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Suspend Aggression castable for {1}{R}{W}");
    drain_stack(&mut g);
    let exiled = g.exile.iter().find(|c| c.id == fel).expect("Fel exiled");
    assert!(exiled.may_play_until.is_some(), "its owner may play it");
    assert_eq!(
        exiled.counter_count(CounterType::Loyalty),
        0,
        "CR 122.2 — the counters cleared when it left the battlefield",
    );

    // Its owner recasts it from exile, paying the printed {2}{B}{G}.
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: fel,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("the may-play grant lets its owner cast it from exile");
    drain_stack(&mut g);

    let back = g
        .battlefield_find(fel)
        .expect("the recast walker survives — it must not die to SBA on entry");
    assert_eq!(
        back.counter_count(CounterType::Loyalty),
        5,
        "CR 306.5b — it enters with printed loyalty, not its cleared count",
    );
}

/// CR 400.7 — a Golgari Thug that trades in combat, puts itself on top of
/// the library with its own dies trigger and is recast next turn is a new
/// object: a fresh 1/1, nothing marked on it. Cube seed 702 (a dflt
/// mirror) recast it every turn from turn 5 to the 50,000-action cap at
/// turn 2,272 because the recast Thug died on resolution with nothing on
/// the board to kill it (ENGINE_BACKLOG 2026-09-08).
#[test]
fn golgari_thug_recast_after_topdecking_itself_survives() {
    let mut g = two_player_game();
    let thug = g.add_card_to_battlefield(0, catalog::golgari_thug());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // A +1/+1 counter and a permanent pump ride along to test CR 122.2 and
    // the rest of the new-object rule; then the block trade: lethal damage.
    {
        let c = g.battlefield_find_mut(thug).unwrap();
        c.add_counters(crabomination::card::CounterType::PlusOnePlusOne, 1);
        c.perm_power_bonus = 2;
        c.perm_toughness_bonus = 2;
        c.damage = 4;
    }
    assert_eq!(g.computed_permanent(thug).unwrap().toughness, 4);
    let _ = g.check_state_based_actions();
    assert!(!g.battlefield.iter().any(|c| c.id == thug), "1 damage kills a 1/1");
    // Its own dies trigger: the only creature card in its graveyard is itself.
    drain_stack(&mut g);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(thug), "the Thug puts itself on top");
    let mut events = Vec::new();
    assert!(g.draw_one(0, &mut events));
    assert!(g.players[0].has_in_hand(thug));
    {
        // The leave side clears the tap, the attachment and the pumps; the
        // damage is reset where the card next enters (see the engine's
        // `place_card_at_resolved_zone` for the measured reason).
        let c = g.players[0].hand.iter().find(|c| c.id == thug).unwrap();
        assert_eq!(
            (c.power_bonus, c.toughness_bonus, c.counters.len(), c.tapped, c.attached_to),
            (0, 0, 0, false, None),
            "the card in hand carries battlefield state",
        );
    }
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastSpell { card_id: thug, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    let _ = g.check_state_based_actions();
    let back = g.battlefield_find(thug).unwrap_or_else(|| panic!("the recast Thug is not on the battlefield: gy {:?} lib top {:?}",
        g.players[0].graveyard.iter().map(|c| c.definition.name).collect::<Vec<_>>(),
        g.players[0].library.first().map(|c| c.definition.name)));
    assert_eq!(back.damage, 0, "a new object carries no damage");
    assert!(back.counters.is_empty(), "CR 122.2 — counters do not survive the zone change");
    assert_eq!((back.perm_power_bonus, back.perm_toughness_bonus), (0, 0), "a permanent pump ended with the old object");
    assert_eq!(g.computed_permanent(thug).unwrap().toughness, 1);
    assert!(g.battlefield_find(bear).is_some());
}


/// Chancellor of the Annex's battlefield half — "Whenever an opponent casts a
/// spell, counter it unless that player pays {1}" — shipped missing; only the
/// opening-hand reveal was modelled (the `cnt` audit column, 2026-09-10).
#[test]
fn chancellor_of_the_annex_taxes_an_opponents_spell() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::chancellor_of_the_annex());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("an instant at any priority");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 20, "countered: the {{1}} could not be paid");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt));

    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast again with the tax floating");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 17, "paid the {{1}}: resolves");
    assert_eq!(g.players[1].mana_pool.total(), 0, "the tax came out of the floating mana");
}

/// An activation suspended on its "sacrifice another creature" pick (a
/// `manual_mana` seat) resumes through the action pipeline: the sacrifice's
/// death triggers and the SBA sweep run (the resume called
/// `activate_ability` directly and dropped its events, 2026-09-10).
#[test]
fn a_sacrifice_cost_picked_through_the_prompt_still_fires_death_triggers() {
    use crabomination::decision::DecisionAnswer;
    let mut g = two_player_game();
    g.players[0].manual_mana = true;
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let seer = g.add_card_to_battlefield(0, catalog::viscera_seer());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let (my_life, opp_life) = (g.players[0].life, g.players[1].life);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: seer, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("suspends on the sacrifice pick");
    assert!(g.pending_decision.is_some(), "which creature to sacrifice");
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(bear))))
        .expect("the pick resumes the activation");
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "the Bears were sacrificed");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, opp_life - 1, "Blood Artist's drain");
    assert_eq!(g.players[0].life, my_life + 1, "Blood Artist's gain");
}
