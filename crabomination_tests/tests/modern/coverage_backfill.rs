use crabomination::card::{CardType, CounterType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::*;
use crabomination::TurnStep;
use crabomination::game::{drain_stack, two_player_game};
use crabomination::mana::Color;

// ── Coverage backfill: previously-untested real cards (decks / mod_set) ──────

#[test]
fn naturalize_destroys_target_artifact() {
    let mut g = two_player_game();
    let rock = g.add_card_to_battlefield(1, catalog::pithing_needle()); // a {1} artifact
    let nat = g.add_card_to_hand(0, catalog::naturalize());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: nat, target: Some(Target::Permanent(rock)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Naturalize castable for {1}{G}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == rock), "artifact destroyed");
}

#[test]
fn chalice_of_the_void_counters_matching_mana_value_spell() {
    // Chalice for X=1 → 1 charge counter; a MV-1 spell is countered on cast
    // (CR 614.12 + the SpellCast/MV-match trigger). Chalice counters *any*
    // player's matching spell, including its own controller's.
    let mut g = two_player_game();
    let chalice = g.add_card_to_hand(0, catalog::chalice_of_the_void());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: chalice, target: None, additional_targets: vec![],
        mode: None, x_value: Some(1),
    }).expect("Chalice castable for {X}{X} at X=1");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield.iter().find(|c| c.id == chalice)
            .map(|c| c.counter_count(crabomination::card::CounterType::Charge)),
        Some(1), "Chalice enters with 1 charge counter");

    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let life_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before, "Chalice counters the MV-1 bolt");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "bolt countered to graveyard");
}

/// CR 601.2c — "{X}, {T}: Untap / Tap X target lands" (Candelabra of Tawnos,
/// Mishra's Helix): X real slots on any seat's lands, and X = 2 with one
/// target is rejected.
#[test]
fn candelabra_and_helix_take_exactly_x_target_lands() {
    for (def, start_tapped) in [
        (catalog::candelabra_of_tawnos as fn() -> _, true),
        (catalog::mishras_helix as fn() -> _, false),
    ] {
        let mut g = two_player_game();
        let src = g.add_card_to_battlefield(0, def());
        g.clear_sickness(src);
        let mine = g.add_card_to_battlefield(0, catalog::forest());
        let theirs = g.add_card_to_battlefield(1, catalog::island());
        for id in [mine, theirs] {
            g.battlefield_find_mut(id).unwrap().tapped = start_tapped;
        }
        g.players[0].mana_pool.add_colorless(2);
        let act = |target, additional_targets| GameAction::ActivateAbility {
            card_id: src, ability_index: 0, target, additional_targets, x_value: Some(2), mode: None,
        };
        assert!(
            g.perform_action(act(Some(Target::Permanent(mine)), vec![])).is_err(),
            "X = 2 needs two targets",
        );
        g.perform_action(act(Some(Target::Permanent(mine)), vec![Target::Permanent(theirs)]))
            .expect("two target lands, one an opponent's");
        drain_stack(&mut g);
        for id in [mine, theirs] {
            assert_eq!(g.battlefield_find(id).unwrap().tapped, !start_tapped);
        }
    }
}

/// Basking Broodscale is a printed 2/2 with no ETB at all: it adapts for
/// `{1}{G}`, and the Eldrazi Spawn rides the *counter* trigger, not an enters
/// trigger. The body it replaced (0/1 entering with two counters and minting
/// two Spawn on ETB) was a different card wearing this one's name.
#[test]
fn basking_broodscale_adapts_and_the_counter_mints_a_spawn() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::basking_broodscale());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Basking Broodscale castable for {1}{G}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Spawn").count(), 0,
        "no ETB — the printed card mints nothing on entry");
    let view = g.compute_battlefield();
    let bs = view.iter().find(|c| c.id == id).unwrap();
    assert_eq!((bs.power, bs.toughness), (2, 2), "printed 2/2");

    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    // The Spawn is a "you may", so the scripted yes is what the printed
    // optional wants; the AutoDecider answers no.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(),
        x_value: None, mode: None,
    }).expect("adapt 1 activatable");
    drain_stack(&mut g);
    let view = g.compute_battlefield();
    let bs = view.iter().find(|c| c.id == id).unwrap();
    assert_eq!((bs.power, bs.toughness), (3, 3), "2/2 + one +1/+1 counter");
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Spawn").count(), 1,
        "the counter trigger mints one Spawn");
}

/// Ursine Monstrosity's printed begin-combat trigger: mill one, then it gains
/// indestructible and +1/+1 for each card type among cards in your graveyard
/// until end of turn. Nothing before 2026-09-01 fired here — the body was a
/// 0/0 with five enter counters and an ETB draw, which is a different card.
#[test]
fn ursine_monstrosity_begin_combat_mills_and_pumps_per_graveyard_type() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::ursine_monstrosity());
    // Two card types already in the graveyard, plus the creature the mill puts
    // there: Instant, Creature and Land are three.
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::forest());
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.fire_step_triggers(TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), 2, "milled one card");
    let view = g.compute_battlefield();
    let u = view.iter().find(|c| c.id == id).unwrap();
    // Instant (Bolt) + Creature (the milled Bears) = 2 types, on a printed 3/3.
    assert_eq!((u.power, u.toughness), (5, 5), "3/3 +1/+1 per graveyard card type");
    assert!(u.keywords().contains(&crabomination::card::Keyword::Indestructible));
    assert!(u.keywords().contains(&crabomination::card::Keyword::MustAttackChosenPlayer));
}

/// ⚠ The trigger is **"when you cast this spell"**, not enters-the-
/// battlefield: it shipped as an ETB, and the card's second cast trigger — the
/// kicked one — did not ship at all. Renamed off `..._etb_...` for that
/// reason; `..._kicked_...` below covers the half that was missing.
#[test]
fn sowing_mycospawn_cast_searches_a_land_to_battlefield() {
    let mut g = two_player_game();
    let forest = g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(forest))]));
    let id = g.add_card_to_hand(0, catalog::sowing_mycospawn());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(4);
    let lands_before = g.battlefield.iter().filter(|c| c.controller == 0
        && c.definition.is_land()).count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Sowing Mycospawn castable for {4}{G}");
    drain_stack(&mut g);
    let lands_after = g.battlefield.iter().filter(|c| c.controller == 0
        && c.definition.is_land()).count();
    assert_eq!(lands_after, lands_before + 1, "the cast trigger tutors a land onto the battlefield");
    // ⚠ **Untapped.** The oracle is "put it onto the battlefield" with no
    // "tapped", and this shipped tapped — a strict nerf that no ratchet
    // catches, because none of them compares a value inside an effect.
    assert!(
        !g.battlefield_find(forest).expect("the Forest arrived").tapped,
        "the tutored land enters untapped",
    );
}

/// **Kicker {1}{C}: "when you cast this spell, if it was kicked, exile target
/// land"** — the half that shipped missing, along with the kicker itself.
#[test]
fn sowing_mycospawn_kicked_exiles_a_land() {
    let mut g = two_player_game();
    let forest = g.add_card_to_library(0, catalog::forest());
    let victim = g.add_card_to_battlefield(1, catalog::island());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(forest))]));
    let id = g.add_card_to_hand(0, catalog::sowing_mycospawn());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(6); // {4}{G} + kicker {1}{C}
    g.perform_action(GameAction::CastSpellKicked {
        card_id: id, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("kicked for {4}{G} + {1}{C}");
    // ⚠ Two triggers go on the stack above the spell, and the exile's target
    // is AUTO-picked — scripting a `Target` answer is a
    // `DecisionAnswerMismatch`, not a help.
    assert_eq!(g.stack.len(), 3, "the spell plus both cast triggers");
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_none(), "kicked, it exiles target land");
}

/// Archdruid's Charm (mode 1) — a +1/+1 counter on your creature, which then
/// deals damage equal to its power to a creature you don't control (it
/// shipped with two counters and no bite).
#[test]
fn archdruids_charm_mode_one_counters_then_bites() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let foe = g.add_card_to_battlefield(1, catalog::hill_giant());
    let id = g.add_card_to_hand(0, catalog::archdruids_charm());
    g.players[0].mana_pool.add(Color::Green, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bears)),
        additional_targets: vec![Target::Permanent(foe)], mode: Some(1), x_value: None,
    }).expect("Archdruid's Charm castable for {G}{G}{G}");
    drain_stack(&mut g);
    let view = g.compute_battlefield();
    let b = view.iter().find(|c| c.id == bears).unwrap();
    assert_eq!((b.power, b.toughness), (3, 3), "one counter");
    assert!(g.battlefield_find(foe).is_none(), "3 damage to the 3/3");
}

/// Archdruid's Charm (mode 0) — a land found goes onto the battlefield tapped.
#[test]
fn archdruids_charm_mode_zero_puts_a_land_in_tapped() {
    let mut g = two_player_game();
    let forest = g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(forest))]));
    let id = g.add_card_to_hand(0, catalog::archdruids_charm());
    g.players[0].mana_pool.add(Color::Green, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: Some(0), x_value: None,
    }).expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(forest).is_some_and(|c| c.tapped));
}

/// Awaken the Honored Dead is a `{B}{G}{U}` Saga: I destroys a nonland
/// permanent, II mills three. It shipped as a `{5}{W}{B}` Sorcery that
/// reanimated every creature in your graveyard — a different card.
fn cast_awaken(g: &mut GameState) -> crabomination::card::CardId {
    let id = g.add_card_to_hand(0, catalog::awaken_the_honored_dead());
    for c in [Color::Black, Color::Green, Color::Blue] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Awaken the Honored Dead castable for BGU");
    drain_stack(g);
    id
}

#[test]
fn awaken_the_honored_dead_chapter_one_destroys_then_two_mills() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::lightning_bolt());
    }
    let saga = cast_awaken(&mut g);
    assert_eq!(
        g.battlefield_find(saga).unwrap().counter_count(CounterType::Lore),
        1,
        "entered on chapter I",
    );
    assert!(g.battlefield_find(bear).is_none(), "chapter I destroyed the bear");
    let gy = g.players[0].graveyard.len();
    g.saga_advance(saga);
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), gy + 3, "chapter II milled three");
}

#[test]
fn awaken_the_honored_dead_chapter_three_discard_is_optional() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::grizzly_bears()); // chapter I's target
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::lightning_bolt());
    }
    let back = g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let saga = cast_awaken(&mut g);
    g.add_card_to_hand(0, catalog::grizzly_bears()); // the discard
    g.saga_advance(saga);
    g.saga_advance(saga);
    drain_stack(&mut g);
    // AutoDecider declines a "may": nothing leaves the hand, nothing returns.
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"), "kept the card");
    assert!(g.battlefield_find(back).is_none() && g.players[0].hand.iter().all(|c| c.id != back));
}

#[test]
fn awaken_the_honored_dead_chapter_three_returns_when_taken() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::lightning_bolt());
    }
    let back = g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let saga = cast_awaken(&mut g);
    g.add_card_to_hand(0, catalog::pithing_needle()); // the discard
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.saga_advance(saga);
    g.saga_advance(saga);
    drain_stack(&mut g);
    assert!(
        g.players[0].hand.iter().any(|c| c.id == back),
        "chapter III returned the Elves to hand",
    );
    assert!(
        g.players[0].hand.iter().all(|c| c.definition.name != "Grizzly Bears"),
        "and not the bear out of the opponent's graveyard — the return is \"from *your* graveyard\"",
    );
}

#[test]
fn summoners_pact_searches_a_green_creature_to_hand() {
    let mut g = two_player_game();
    let elf = g.add_card_to_library(0, catalog::llanowar_elves());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(elf))]));
    let id = g.add_card_to_hand(0, catalog::summoners_pact());
    // Free to cast ({0}).
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Summoner's Pact is free to cast");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == elf),
        "a green creature is tutored to hand");
}

#[test]
fn finale_of_devastation_searches_creature_to_battlefield() {
    let mut g = two_player_game();
    let elf = g.add_card_to_library(0, catalog::llanowar_elves());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(elf))]));
    let id = g.add_card_to_hand(0, catalog::finale_of_devastation());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(2); // X = 2
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(2),
    }).expect("Finale castable at X=2");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == elf),
        "the tutored creature enters the battlefield");
}

#[test]
fn dakkon_enters_with_loyalty_equal_to_lands() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(0, catalog::swamp());
    let dakkon = g.add_card_to_hand(0, catalog::dakkon_shadow_slayer());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    cast(&mut g, dakkon);
    assert_eq!(
        g.battlefield_find(dakkon).unwrap().counter_count(crabomination::card::CounterType::Loyalty),
        3, "loyalty = lands you control",
    );
}

#[test]
fn dakkon_shadow_slayer_minus_three_exiles_a_creature() {
    let mut g = two_player_game();
    let dakkon = g.add_card_to_battlefield(0, catalog::dakkon_shadow_slayer());
    g.battlefield_find_mut(dakkon).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 4);
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: dakkon, ability_index: 1, target: Some(Target::Permanent(victim)),
    }).expect("Dakkon -3 activates");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == victim), "target creature exiled");
}

#[test]
fn dakkon_minus_six_puts_an_artifact_from_graveyard_onto_battlefield() {
    let mut g = two_player_game();
    let pw = g.add_card_to_battlefield(0, catalog::dakkon_shadow_slayer());
    g.battlefield_find_mut(pw).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 7);
    let stone = g.add_card_to_graveyard(0, catalog::mind_stone());
    g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: pw, ability_index: 2, target: None,
    }).expect("Dakkon -6 castable at 7 loyalty");
    drain_stack(&mut g);
    assert!(g.battlefield_find(stone).is_some(), "artifact entered from the graveyard");
}

#[test]
fn saheeli_rai_minus_seven_fetches_three_artifacts() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let saheeli = g.add_card_to_battlefield(0, catalog::saheeli_rai());
    g.battlefield_find_mut(saheeli).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 7);
    let a = g.add_card_to_library(0, catalog::mind_stone());
    let b = g.add_card_to_library(0, catalog::pithing_needle());
    let c = g.add_card_to_library(0, catalog::shuko());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(a)),
        DecisionAnswer::Search(Some(b)),
        DecisionAnswer::Search(Some(c)),
    ]));
    g.perform_action(GameAction::ActivateLoyaltyAbility {
            x_value: None,
        card_id: saheeli, ability_index: 2, target: None,
    }).expect("Saheeli -7 castable at 10 loyalty");
    drain_stack(&mut g);
    for id in [a, b, c] {
        assert!(g.battlefield_find(id).is_some(), "searched artifact on battlefield");
    }
}

/// Saheeli -7 "with different names": a second copy of an already-fetched
/// name isn't a legal pick.
#[test]
fn saheeli_rai_minus_seven_rejects_duplicate_names() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let saheeli = g.add_card_to_battlefield(0, catalog::saheeli_rai());
    g.battlefield_find_mut(saheeli).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 7);
    let a = g.add_card_to_library(0, catalog::mind_stone());
    let dup = g.add_card_to_library(0, catalog::mind_stone());
    let c = g.add_card_to_library(0, catalog::shuko());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(a)),
        DecisionAnswer::Search(Some(dup)),
        DecisionAnswer::Search(Some(c)),
    ]));
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        x_value: None,
        card_id: saheeli, ability_index: 2, target: None,
    }).expect("Saheeli -7 activatable");
    drain_stack(&mut g);
    assert!(g.battlefield_find(a).is_some());
    assert!(g.battlefield_find(dup).is_none(), "duplicate name stays in the library");
    assert!(g.battlefield_find(c).is_some());
}

/// Containment Priest exiles a reanimated (non-cast) nontoken creature
/// instead of letting it enter the battlefield.
#[test]
fn containment_priest_exiles_reanimated_creature() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::containment_priest());

    let atraxa = g.add_card_to_library(0, catalog::atraxa_grand_unifier());
    let pos = g.players[0].library.iter().position(|c| c.id == atraxa).unwrap();
    let card = g.players[0].library.remove(pos);
    g.players[0].graveyard.push(card);

    let id = g.add_card_to_hand(0, catalog::reanimate());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(atraxa)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Reanimate castable for {B}");
    drain_stack(&mut g);

    assert!(!g.battlefield.iter().any(|c| c.id == atraxa),
        "reanimated creature should not reach the battlefield");
    assert!(g.exile.iter().any(|c| c.id == atraxa),
        "Containment Priest exiles the non-cast creature instead");
}

/// Containment Priest does not interfere with a normally-cast creature
/// spell (it was cast, so the replacement doesn't apply).
#[test]
fn containment_priest_allows_cast_creatures() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::containment_priest());
    let id = g.add_card_to_hand(0, catalog::grizzly_bears()); // {1}{G}
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Grizzly Bears castable");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id),
        "a cast creature still enters normally under Containment Priest");
}

/// `legal_attackers` lists only untapped, non-sick creatures during the
/// viewer's Declare Attackers step; `legal_blockers` lists creatures that
/// can block a declared attacker during Declare Blockers.
#[test]
fn client_view_legal_attacker_and_blocker_hints() {
    let mut g = two_player_game();
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let ready = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(ready);
    let tapped = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(tapped);
    if let Some(c) = g.battlefield.iter_mut().find(|c| c.id == tapped) { c.tapped = true; }

    let atk = g.legal_attackers(0);
    assert!(atk.contains(&ready), "untapped non-sick creature is a legal attacker");
    assert!(!atk.contains(&tapped), "tapped creature is not a legal attacker");
    // Off-step / wrong seat yields nothing.
    assert!(g.legal_attackers(1).is_empty(), "non-active seat has no legal attackers");

    // Declare an attack, move to blockers, check the defender's blocker hint.
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: ready, target: AttackTarget::Player(1),
    }])).expect("declare attackers");
    g.step = TurnStep::DeclareBlockers;
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(blocker);
    let blk = g.legal_blockers(1);
    assert!(blk.contains(&blocker), "untapped creature can block the declared attacker");
}

#[test]
fn legal_attackers_honors_defender_board_restriction() {
    let mut g = two_player_game();
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(0, catalog::island()); // your Island doesn't count
    let dd = g.add_card_to_battlefield(0, catalog::dandan());
    g.clear_sickness(dd);
    assert!(!g.legal_attackers(0).contains(&dd),
        "Dandân isn't a legal attacker while no opponent controls an Island");
    g.add_card_to_battlefield(1, catalog::island());
    assert!(g.legal_attackers(0).contains(&dd),
        "Dandân becomes a legal attacker once an opponent controls an Island");
}

/// Reverberate copies a spell and the copy can be repointed at a new
/// target (CR 115.7). Bolt hits bear1; the copy is steered onto bear2.
#[test]
fn reverberate_copies_spell_with_new_target() {
    let mut g = two_player_game();
    let bear1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // P0 casts Lightning Bolt at bear1.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(bear1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");

    // Reverberate the bolt; the copy chooses bear2 as its new target.
    g.decider = Box::new(ScriptedDecider::new(vec![
        DecisionAnswer::Target(Target::Permanent(bear2)),
    ]));
    let rev = g.add_card_to_hand(0, catalog::reverberate());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: rev, target: Some(Target::Permanent(bolt)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Reverberate castable");
    drain_stack(&mut g);

    // Both bears die — bear1 to the original bolt, bear2 to the repointed copy.
    assert!(g.battlefield_find(bear1).is_none(), "bear1 killed by original bolt");
    assert!(g.battlefield_find(bear2).is_none(), "bear2 killed by repointed copy");
}

/// Redirect repoints a spell's target (CR 115.7). Bolt aimed at my bear
/// is redirected back onto the opponent's bear.
#[test]
fn redirect_changes_a_spells_target() {
    let mut g = two_player_game();
    let my_bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let opp_bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    // P0 casts Lightning Bolt at its own bear (the spell to be redirected).
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(my_bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Bolt castable");

    // P0 redirects the bolt onto opp_bear.
    g.decider = Box::new(ScriptedDecider::new(vec![
        DecisionAnswer::Target(Target::Permanent(opp_bear)),
    ]));
    let redir = g.add_card_to_hand(0, catalog::redirect());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: redir, target: Some(Target::Permanent(bolt)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Redirect castable");
    drain_stack(&mut g);

    assert!(g.battlefield_find(my_bear).is_some(), "my bear survives the redirect");
    assert!(g.battlefield_find(opp_bear).is_none(), "opponent's bear takes the bolt");
}

/// Fork is a {R}{R} copy-with-new-targets instant.
#[test]
fn fork_is_a_red_copy_spell() {
    let d = catalog::fork();
    assert!(matches!(d.effect, crabomination::effect::Effect::CopySpellMayChooseTargets { .. }));
    assert_eq!(d.cost.cmc(), 2);
}

/// Simian Spirit Guide: "Exile this from your hand: Add {R}." pitches for
/// a red mana and exiles itself.
#[test]
fn simian_spirit_guide_pitches_from_hand_for_red() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::simian_spirit_guide());
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pitch ability activates from hand");
    assert_eq!(g.players[0].mana_pool.amount(Color::Red), 1, "added one red");
    assert!(g.exile.iter().any(|c| c.id == id), "pitched card is exiled");
}

#[test]
fn clone_enters_as_a_copy_of_a_creature() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4 Flying Vigilance
    let id = g.add_card_to_hand(0, catalog::clone_card());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Clone castable for {3}{U}");
    drain_stack(&mut g);
    let clone = g.battlefield.iter().find(|c| c.id == id).expect("Clone on battlefield");
    assert_eq!(clone.definition.name, "Serra Angel");
    assert_eq!((clone.definition.power, clone.definition.toughness), (4, 4));
    assert!(clone.definition.keywords.contains(&Keyword::Flying));
}

/// Phyrexian Metamorph copies a creature and is an artifact in addition to
/// the copied types (the `extra_card_types` rider).
#[test]
fn phyrexian_metamorph_copies_creature_and_stays_artifact() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4 Flying Vigilance
    let id = g.add_card_to_hand(0, catalog::phyrexian_metamorph());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Metamorph castable for {3}{U/P}");
    drain_stack(&mut g);
    let m = g.battlefield.iter().find(|c| c.id == id).expect("Metamorph on battlefield");
    assert_eq!(m.definition.name, "Serra Angel");
    assert_eq!((m.definition.power, m.definition.toughness), (4, 4));
    assert!(m.definition.card_types.contains(&CardType::Artifact),
        "an artifact in addition to its copied types");
    assert!(m.definition.card_types.contains(&CardType::Creature));
}

/// Phyrexian Metamorph can copy a noncreature artifact too (and the copy is
/// still an artifact, naturally).
#[test]
fn phyrexian_metamorph_can_copy_an_artifact() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::sol_ring());
    let id = g.add_card_to_hand(0, catalog::phyrexian_metamorph());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let m = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!(m.definition.name, "Sol Ring");
    assert!(m.definition.card_types.contains(&CardType::Artifact));
}

/// Force of Vigor destroys two artifact/enchantment targets when hard-cast.
#[test]
fn force_of_vigor_destroys_two_targets() {
    let mut g = two_player_game();
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let arena = g.add_card_to_battlefield(1, catalog::phyrexian_arena());
    let id = g.add_card_to_hand(0, catalog::force_of_vigor());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(Target::Permanent(ring)),
        additional_targets: vec![Target::Permanent(arena)],
        mode: None, x_value: None,
    }).expect("hard-castable for {2}{G}{G}");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ring).is_none(), "Sol Ring destroyed");
    assert!(g.battlefield_find(arena).is_none(), "Phyrexian Arena destroyed");
}

/// Force of Vigor's pitch alt-cost works on the opponent's turn (exile a
/// green card from hand instead of paying mana).
#[test]
fn force_of_vigor_pitch_cast_on_opponents_turn() {
    let mut g = two_player_game();
    g.active_player_idx = 1; // opponent's turn
    g.priority.player_with_priority = 0;
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let id = g.add_card_to_hand(0, catalog::force_of_vigor());
    let pitch = g.add_card_to_hand(0, catalog::grizzly_bears()); // a green card
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: Some(pitch),
        target: Some(Target::Permanent(ring)),
        additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("pitch-castable on opponent's turn");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == pitch), "green card exiled to pitch");
    assert!(g.battlefield_find(ring).is_none(), "Sol Ring destroyed");
}

#[test]
fn clone_with_no_creature_to_copy_dies_as_zero_zero() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::clone_card());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == id),
        "a 0/0 Clone with nothing to copy dies to SBA");
}

#[test]
fn steady_progress_proliferates_then_draws() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::steady_progress());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {2}{U}");
    drain_stack(&mut g);
    let n = g.battlefield.iter().find(|c| c.id == bear).unwrap()
        .counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0);
    assert_eq!(n, 2, "proliferate grew the +1/+1 counter");
    // -1 cast from hand, +1 drawn.
    assert_eq!(g.players[0].hand.len(), hand_before, "Steady Progress drew a card");
}

/// CR 701.34 / 606 — Proliferate adds a loyalty counter to a planeswalker
/// you control (loyalty counters are counters).
#[test]
fn cr_701_34_proliferate_adds_loyalty_counter() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let pw = g.add_card_to_battlefield(0, catalog::karn_scion_of_urza());
    let before = g.battlefield_find(pw).unwrap().counter_count(CounterType::Loyalty);
    let id = g.add_card_to_hand(0, catalog::steady_progress());
    g.add_card_to_library(0, catalog::island());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(pw).unwrap().counter_count(CounterType::Loyalty),
        before + 1,
        "proliferate added one loyalty counter to your planeswalker",
    );
}

#[test]
fn volt_charge_burns_then_proliferates() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == mine).unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    let id = g.add_card_to_hand(0, catalog::volt_charge());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(1);
    let life_before = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable for {2}{R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life_before - 3, "3 damage to the opponent");
    let n = g.battlefield.iter().find(|c| c.id == mine).unwrap()
        .counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0);
    assert_eq!(n, 2, "proliferate grew your +1/+1 counter");
}

#[test]
fn contagion_clasp_etb_shrinks_a_creature() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let id = g.add_card_to_hand(0, catalog::contagion_clasp());
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable for {4}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap()
        .counter_count(CounterType::MinusOneMinusOne), 1, "ETB -1/-1 counter");
}

#[test]
fn inexorable_tide_proliferates_on_your_spell() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::inexorable_tide());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    // Cast any cheap spell; the cast trigger proliferates.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("Bolt castable");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2, "Inexorable Tide proliferated on cast");
}

#[test]
fn spike_feeder_enters_with_two_counters_and_trades_one_for_life() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::spike_feeder());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {2}{G}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2, "enters with two +1/+1 counters");
    let life_before = g.players[0].life;
    // Ability 1 is the free "remove a counter: gain 2 life"; ability 0 is
    // the printed "{2}, remove a counter: +1/+1 counter on target creature".
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("ability activates");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life_before + 2, "gained 2 life");
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 1, "spent a counter");
}

#[test]
fn journey_to_nowhere_exiles_and_returns_on_leave() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let jtn = g.add_card_to_hand(0, catalog::journey_to_nowhere());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: jtn, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "creature exiled");
    // Journey leaving returns the creature.
    g.remove_to_graveyard_with_triggers(jtn);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == bear), "creature returned when Journey left");
}

#[test]
fn banishing_light_exiles_a_nonland_permanent() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bl = g.add_card_to_hand(0, catalog::banishing_light());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: bl, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "permanent exiled");
}

#[test]
fn seal_of_cleansing_sacrifices_to_destroy_an_artifact() {
    let mut g = two_player_game();
    let seal = g.add_card_to_battlefield(0, catalog::seal_of_cleansing());
    let rock = g.add_card_to_battlefield(1, catalog::mind_stone());
    g.players[0].mana_pool.add_colorless(0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: seal, ability_index: 0, target: Some(Target::Permanent(rock)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac ability");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == seal), "Seal sacrificed");
    assert!(!g.battlefield.iter().any(|c| c.id == rock), "artifact destroyed");
}

#[test]
fn dissolve_counters_a_spell_and_scrys() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_library(0, catalog::island()); }
    // Opponent casts a creature; we counter it.
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 1;
    g.active_player_idx = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opp bear cast");
    let dissolve = g.add_card_to_hand(0, catalog::dissolve());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    // Player 0 gets priority to respond to the bear on the stack.
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: dissolve, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("Dissolve cast");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "the bear spell was countered");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "countered spell to graveyard");
}

#[test]
fn soul_warden_gains_life_when_another_creature_enters() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bear castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 1, "Soul Warden gained 1 when the bear entered");
}

/// Helper: cast a Grizzly Bears for P0 and resolve only the bear (two
/// priority passes), leaving any ETB triggers sitting on the stack.
#[cfg(test)]
fn cast_bear_and_resolve_only_it(g: &mut GameState) {
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bear castable");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
}

fn stack_trigger_sources(g: &GameState) -> Vec<crabomination::card::CardId> {
    g.stack.iter().filter_map(|si| match si {
        crabomination::game::types::StackItem::Trigger { source, .. } => Some(*source),
        _ => None,
    }).collect()
}

#[test]
fn same_controller_triggers_keep_default_order_for_bots() {
    // Two Soul Wardens (P0). A bot/AutoDecider controller doesn't get a
    // CR 603.3b ordering prompt, so the triggers push in battlefield order.
    let mut g = two_player_game();
    let w1 = g.add_card_to_battlefield(0, catalog::soul_warden());
    let w2 = g.add_card_to_battlefield(0, catalog::soul_warden());
    cast_bear_and_resolve_only_it(&mut g);
    assert_eq!(stack_trigger_sources(&g), vec![w1, w2],
        "default same-controller order is battlefield order");
}

#[test]
fn wants_ui_controller_orders_own_simultaneous_triggers() {
    // CR 603.3b — a wants_ui controller chooses the stack-push order of
    // their two simultaneous Soul Warden triggers via Decision::OrderTriggers.
    let mut g = two_player_game();
    let w1 = g.add_card_to_battlefield(0, catalog::soul_warden());
    let w2 = g.add_card_to_battlefield(0, catalog::soul_warden());
    g.players[0].wants_ui = true;
    cast_bear_and_resolve_only_it(&mut g);
    // The dispatch suspends on Decision::OrderTriggers for the networked seat.
    assert!(matches!(
        g.pending_decision.as_ref().map(|pd| &pd.decision),
        Some(crabomination::decision::Decision::OrderTriggers { .. })
    ), "suspends for the ordering pick");
    g.submit_decision(DecisionAnswer::TriggerOrder(vec![w2, w1])).expect("order applied");
    assert_eq!(stack_trigger_sources(&g), vec![w2, w1],
        "controller's chosen push order is applied (w1 on top → resolves first)");
}

/// Cloudfin Raptor evolves (CR 702.100) when a creature with greater
/// power or toughness enters under your control.
#[test]
fn cloudfin_raptor_evolves_when_bigger_creature_enters() {
    let mut g = two_player_game();
    let raptor = g.add_card_to_battlefield(0, catalog::cloudfin_raptor());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears()); // 2/2 > 0/1
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bear castable");
    drain_stack(&mut g);
    let view = g.compute_battlefield();
    let r = view.iter().find(|c| c.id == raptor).unwrap();
    assert_eq!((r.power, r.toughness), (1, 2), "evolve added a +1/+1 counter");
}

/// Evolve does not trigger for a creature that isn't bigger (CR 702.100b).
#[test]
fn experiment_one_does_not_evolve_for_equal_creature() {
    let mut g = two_player_game();
    let exp = g.add_card_to_battlefield(0, catalog::experiment_one()); // 1/1
    // A second 1/1 is not greater in power or toughness → no evolve.
    let other = g.add_card_to_hand(0, catalog::experiment_one());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: other, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("second Experiment One castable");
    drain_stack(&mut g);
    let view = g.compute_battlefield();
    let e = view.iter().find(|c| c.id == exp).unwrap();
    assert_eq!((e.power, e.toughness), (1, 1), "no evolve trigger for an equal creature");
}

/// Fathom Mage draws a card when it evolves (its CounterAdded trigger).
#[test]
fn fathom_mage_draws_when_it_evolves() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::fathom_mage()); // 1/1
    g.add_card_to_library(0, catalog::island());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears()); // 2/2 > 1/1
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    let hand_before = g.players[0].hand.len();
    // The printed "you may": taken here so the assert below still
    // reads the draw.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bear castable");
    drain_stack(&mut g);
    // Bear left hand (-1); evolve→counter→draw refilled it (+1) → net even.
    assert_eq!(g.players[0].hand.len(), hand_before, "evolve counter drew a card");
}

/// Fathom Mage ruling: "If multiple +1/+1 counters are put on Fathom Mage at
/// once, its last ability triggers that many times" — two counters, two draws.
#[test]
fn fathom_mage_draws_once_per_counter() {
    use crabomination::card::CounterType;
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let mage = g.add_card_to_battlefield(0, catalog::fathom_mage());
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    let two = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::Const(2) };
    let events = g.resolve_effect(&two, &EffectContext::for_ability(mage, 0, None)).expect("counters");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 2);
}

/// Phyrexian Rager ETB: draw a card and lose 1 life.
#[test]
fn phyrexian_rager_etb_draws_and_loses_one() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::phyrexian_rager());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    let life = g.players[0].life;
    let hand = g.players[0].hand.len();
    cast(&mut g, id);
    assert_eq!(g.players[0].life, life - 1, "lost 1 life");
    // Rager left hand (-1), drew a card (+1) → net even.
    assert_eq!(g.players[0].hand.len(), hand);
}

/// Carven Caryatid is a 2/5 Defender that draws on ETB.
#[test]
fn carven_caryatid_etb_draws() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::carven_caryatid());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(1);
    let hand = g.players[0].hand.len();
    cast(&mut g, id);
    assert_eq!(g.players[0].hand.len(), hand, "ETB draw refilled the cast");
    let c = g.battlefield.iter().find(|c| c.definition.name == "Carven Caryatid").unwrap();
    assert!(c.has_keyword(&crabomination::card::Keyword::Defender));
    assert_eq!((c.definition.power, c.definition.toughness), (2, 5), "printed 2/5");
}

/// Doomed Traveler leaves a 1/1 flying Spirit when it dies.
#[test]
fn doomed_traveler_dies_into_a_spirit() {
    let mut g = two_player_game();
    let trav = g.add_card_to_battlefield(0, catalog::doomed_traveler());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    cast_at(&mut g, bolt, Target::Permanent(trav));
    assert!(!g.battlefield.iter().any(|c| c.id == trav), "traveler died");
    let spirit = g.battlefield.iter().find(|c| c.definition.name == "Spirit").unwrap();
    assert!(spirit.definition.keywords.contains(&crabomination::card::Keyword::Flying));
}

/// Festering Goblin shrinks a creature when it dies.
#[test]
fn festering_goblin_dies_gives_minus_one() {
    let mut g = two_player_game();
    let gob = g.add_card_to_battlefield(0, catalog::festering_goblin());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    cast_at(&mut g, bolt, Target::Permanent(gob));
    drain_stack(&mut g);
    let view = g.compute_battlefield();
    let b = view.iter().find(|c| c.id == bear).unwrap();
    assert_eq!((b.power, b.toughness), (1, 1), "bear got -1/-1 from the death trigger");
}

/// Spore Frog sacrifices itself to fog the turn.
#[test]
fn spore_frog_sacrifices_to_fog() {
    let mut g = two_player_game();
    let frog = g.add_card_to_battlefield(0, catalog::spore_frog());
    g.perform_action(GameAction::ActivateAbility {
        card_id: frog, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("Spore Frog sac ability activatable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == frog), "frog sacrificed");
    assert!(g.prevent_combat_damage_this_turn, "combat damage prevented this turn");
}

/// Aven Fisher draws a card when it dies (opting in to the may-draw).
#[test]
fn aven_fisher_dies_draws_a_card() {
    let mut g = two_player_game();
    // Opt into the optional death-draw.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let fisher = g.add_card_to_battlefield(0, catalog::aven_fisher());
    g.add_card_to_library(0, catalog::island());
    let hand = g.players[0].hand.len();
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    cast_at(&mut g, bolt, Target::Permanent(fisher));
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == fisher), "fisher died");
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew a card on death");
}

/// Prodigal Pyromancer taps to ping any target for 1.
#[test]
fn prodigal_pyromancer_pings_for_one() {
    let mut g = two_player_game();
    let tim = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.clear_sickness(tim);
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: tim, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("Tim ability activatable");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "pinged for 1");
}

/// Gravedigger returns a creature card from your graveyard on ETB.
#[test]
fn gravedigger_returns_creature_from_graveyard() {
    // "You MAY return": declining (the AutoDecider's no) leaves the card.
    for take in [true, false] {
        let mut g = two_player_game();
        let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::gravedigger());
        g.players[0].mana_pool.add(Color::Black, 1);
        g.players[0].mana_pool.add_colorless(3);
        if take {
            g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
        }
        cast(&mut g, id);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == dead), take);
    }
}

#[test]
fn essence_warden_is_a_green_soul_warden() {
    let d = catalog::essence_warden();
    assert_eq!(d.cost.cmc(), 1);
    assert!(d.triggered_abilities.iter().any(|t|
        t.event.kind == crabomination::card::EventKind::EntersBattlefield));
}

#[test]
fn suture_priest_drains_opponent_on_their_creature_etb() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::suture_priest());
    // "you may have that player lose 1 life" — accepted.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 1;
    g.active_player_idx = 1;
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("opp bear castable");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "opponent lost 1 from their creature entering");
}

#[test]
fn llanowar_visionary_draws_and_taps_for_green() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::llanowar_visionary());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand, "ETB drew a card (cast -1, draw +1)");
    g.clear_sickness(id);
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("mana ability");
    assert!(g.players[0].mana_pool.amount(Color::Green) >= 1, "tapped for green");
}

#[test]
fn augur_of_bolas_digs_into_hand() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::lightning_bolt()); }
    let id = g.add_card_to_hand(0, catalog::augur_of_bolas());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand, "ETB pulled a card (cast -1, dig +1)");
}

/// Augur only grabs an instant/sorcery; the rest go to the bottom of the library.
#[test]
fn augur_of_bolas_filters_to_spells_and_bottoms_rest() {
    let mut g = two_player_game();
    // Top of library: a creature (not grabbable), then an instant, then a land.
    g.add_card_to_library(0, catalog::forest());          // ends up bottom-most pushed last
    g.add_card_to_library(0, catalog::lightning_bolt());  // the only eligible pick
    g.add_card_to_library(0, catalog::grizzly_bears());   // top, not eligible
    let id = g.add_card_to_hand(0, catalog::augur_of_bolas());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Lightning Bolt"),
        "grabbed the instant");
    assert!(!g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"),
        "the creature was not eligible to grab");
    // The two non-picked cards are now at the bottom of the library.
    let bottom2: Vec<&str> = g.players[0].library.iter().rev().take(2)
        .map(|c| c.definition.name).collect();
    assert!(bottom2.contains(&"Grizzly Bears") && bottom2.contains(&"Forest"),
        "the rest went to the bottom, got {bottom2:?}");
}

/// "you may tap **or untap** target permanent" — an untapped target taps, a
/// tapped one untaps, and Pestermite prints no skip-untap rider at all.
#[test]
fn pestermite_taps_or_untaps_a_permanent_on_etb() {
    for start_tapped in [false, true] {
        let mut g = two_player_game();
        // A headless seat won't untap an opponent's.
        let land = g.add_card_to_battlefield(usize::from(!start_tapped), catalog::island());
        if start_tapped {
            g.battlefield_find_mut(land).unwrap().tapped = true;
        }
        let id = g.add_card_to_hand(0, catalog::pestermite());
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(2);
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: Some(Target::Permanent(land)), additional_targets: vec![],
            mode: None, x_value: None,
        }).expect("castable");
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
            crabomination::decision::DecisionAnswer::Bool(true),
        ]));
        drain_stack(&mut g);
        let tgt = g.battlefield.iter().find(|c| c.id == land).unwrap();
        assert_eq!(tgt.tapped, !start_tapped, "the mode flips (start_tapped {start_tapped})");
        assert!(!tgt.skip_next_untap, "Pestermite prints no skip-untap rider");
    }
}

/// …and the printed "you may" can be declined.
#[test]
fn pestermite_etb_is_optional() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(1, catalog::island());
    let id = g.add_card_to_hand(0, catalog::pestermite());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(land)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable");
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(false),
    ]));
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().find(|c| c.id == land).unwrap().tapped, "declined");
}

#[test]
fn knight_of_autumn_mode_zero_gains_four_life() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::knight_of_autumn());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 4, "default mode gains 4 life");
}

#[test]
fn flame_javelin_deals_four_to_a_player() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::flame_javelin());
    g.players[0].mana_pool.add(Color::Red, 3); // pay the {2/R} pips with red
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable with three red");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 4);
}

#[test]
fn pongify_destroys_and_gives_owner_an_ape() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::pongify());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable for {U}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "creature destroyed");
    let ape = g.battlefield.iter().find(|c| c.definition.name == "Ape").expect("Ape made");
    assert_eq!(ape.controller, 1, "the Ape goes to the destroyed creature's controller");
}

#[test]
fn arc_trail_splits_two_and_one_damage() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let id = g.add_card_to_hand(0, catalog::arc_trail());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)),
        additional_targets: vec![Target::Permanent(bear)], mode: None, x_value: None,
    }).expect("castable for {1}{R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 2, "2 damage to the player");
    // 1 damage marked on the 2-toughness bear (survives).
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap().damage, 1);
}

#[test]
fn history_of_benalia_saga_chapters_and_sacrifice() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::history_of_benalia());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {1}{W}{W}");
    drain_stack(&mut g);
    // Chapter I fired on ETB: 1 lore counter, 1 Knight.
    let saga = g.battlefield.iter().find(|c| c.id == id).unwrap();
    assert_eq!(saga.counter_count(CounterType::Lore), 1);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Knight").count(), 1);
    // Chapter II (next precombat main): a second Knight.
    g.saga_advance(id);
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Knight").count(), 2);
    // Chapter III: +2/+1 to Knights, then the Saga is sacrificed by SBA.
    g.saga_advance(id);
    drain_stack(&mut g);
    g.check_state_based_actions();
    assert!(!g.battlefield.iter().any(|c| c.id == id), "saga sacrificed after final chapter");
    let knight = g.battlefield.iter().find(|c| c.definition.name == "Knight").unwrap();
    assert_eq!(knight.power(), 4, "Knights got +2/+1 from chapter III");
}

#[test]
fn grapple_with_the_past_mills_then_returns_a_creature() {
    let mut g = two_player_game();
    // A creature in the graveyard for the return half.
    let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
    for _ in 0..3 { g.add_card_to_library(0, catalog::plains()); }
    let id = g.add_card_to_hand(0, catalog::grapple_with_the_past());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    // The return is a resolution-time "you may", not a cast-time target: the
    // printed clause mills first and chooses from the graveyard afterwards.
    let _ = angel;
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(
        std::iter::repeat_with(|| crabomination::decision::DecisionAnswer::Bool(true)).take(4),
    ));
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None,
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Serra Angel"), "returned to hand");
    assert!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Plains").count() >= 3,
        "milled three cards");
}

#[test]
fn fumigate_destroys_creatures_and_gains_life_per_creature() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::serra_angel());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::fumigate());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.definition.is_creature()), "all creatures destroyed");
    assert_eq!(g.players[0].life, life + 3, "gained 1 per destroyed creature (3)");
}

/// CR 701.8 — the mass-destroy path honours a regeneration shield too.
/// Fumigate prints "Destroy all creatures. You gain 1 life for each creature
/// destroyed this way" and no regeneration clause, and it shipped as
/// `DestroyNoRegen` like seven other sweepers; found by
/// `scripts/audit_invented_rider.py`. ⚠ The lifegain still counts the
/// regenerated creature: Fumigate counts what it destroys *this way*, and the
/// engine reads the count before the destroy (see the factory's comment).
#[test]
fn fumigate_does_not_blank_a_regeneration_shield() {
    let mut g = two_player_game();
    let shielded = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(shielded).unwrap().regeneration_shields = 1;
    let doomed = g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::fumigate());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.battlefield_find(shielded).is_some(), "the shielded bear regenerates");
    assert_eq!(g.battlefield_find(shielded).unwrap().regeneration_shields, 0, "shield spent");
    assert!(g.battlefield_find(doomed).is_none(), "the unshielded angel still dies");
}

#[test]
fn gerrards_wisdom_gains_two_life_per_card_in_hand() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::gerrards_wisdom());
    g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::plains()); // hand = 3 incl. the spell
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    // After casting, the spell left hand → 2 cards remain → gain 4.
    assert_eq!(g.players[0].life, life + 4, "2 life per remaining hand card");
}

#[test]
fn planar_cleansing_destroys_nonland_permanents_only() {
    let mut g = two_player_game();
    let creature = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ench = g.add_card_to_battlefield(1, catalog::ghostly_prison());
    let land = g.add_card_to_battlefield(1, catalog::plains());
    let id = g.add_card_to_hand(0, catalog::planar_cleansing());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == creature), "creature destroyed");
    assert!(!g.battlefield.iter().any(|c| c.id == ench), "enchantment destroyed");
    assert!(g.battlefield.iter().any(|c| c.id == land), "land survives");
}

#[test]
fn final_judgment_exiles_all_creatures() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::final_judgment());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == mine || c.id == theirs), "all creatures gone");
    // Exiled, not in graveyard.
    assert!(g.exile.iter().any(|c| c.id == mine), "exiled, not destroyed");
}

#[test]
fn mind_spring_draws_x_cards() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::grizzly_bears()); }
    let id = g.add_card_to_hand(0, catalog::mind_spring());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3); // X=3
    let hand0 = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(3),
    }).expect("castable X=3");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand0 - 1 + 3, "drew X=3 (spent the spell)");
}

#[test]
fn fireball_deals_x_damage_to_target() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::fireball());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(4); // X=4
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)), additional_targets: vec![],
        mode: None, x_value: Some(4),
    }).expect("castable for X=4");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 4, "X=4 damage");
}

/// "Except for creatures you control with flying": your flyer is spared, an
/// opponent's flyer and every ground creature take 2.
#[test]
fn flame_sweep_spares_only_your_fliers() {
    let mut g = two_player_game();
    let ground = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::serra_angel());
    let mine = g.add_card_to_battlefield(0, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::flame_sweep());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ground).is_none(), "non-flier took 2 and died");
    assert_eq!(g.battlefield_find(theirs).unwrap().damage, 2, "an opponent's flyer is hit");
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0, "your flyer is spared");
}

#[test]
fn lead_the_stampede_puts_creatures_from_top_five_into_hand() {
    let mut g = two_player_game();
    // Top of library: 2 creatures + a land among the top five.
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::plains());
    g.add_card_to_library(0, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::lead_the_stampede());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    let creatures_before = g.players[0].hand.iter()
        .filter(|c| c.definition.is_creature()).count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let creatures_after = g.players[0].hand.iter()
        .filter(|c| c.definition.is_creature()).count();
    assert_eq!(creatures_after, creatures_before + 2, "both creatures went to hand, land did not");
}

#[test]
fn reclaim_returns_graveyard_card_to_top_of_library() {
    let mut g = two_player_game();
    let card = g.add_card_to_graveyard(0, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::reclaim());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(card)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.players[0].library.last().is_some_and(|c| c.definition.name == "Serra Angel"),
        "card on top of library");
}

#[test]
fn ajanis_welcome_gains_life_on_your_creature_etb() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::ajanis_welcome());
    let life0 = g.players[0].life;
    // Your creature entering (cast so ETB fires) triggers +1 life.
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("bear castable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 + 1, "gained 1 on your creature ETB");
}

#[test]
fn zombify_reanimates_from_your_graveyard() {
    let mut g = two_player_game();
    let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::zombify());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(angel)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Serra Angel" && c.controller == 0),
        "reanimated under your control");
}

#[test]
fn pressure_point_taps_a_creature_and_cantrips() {
    let mut g = two_player_game();
    let target = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::pressure_point());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    let hand0 = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(target)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().find(|c| c.id == target).unwrap().tapped, "target tapped");
    assert_eq!(g.players[0].hand.len(), hand0, "net hand unchanged: spent the spell, drew one");
}

#[test]
fn seal_of_strength_sacrifices_to_pump() {
    let mut g = two_player_game();
    let seal = g.add_card_to_battlefield(0, catalog::seal_of_strength());
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.perform_action(GameAction::ActivateAbility {
        card_id: seal, ability_index: 0, target: Some(Target::Permanent(creature)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac to pump");
    drain_stack(&mut g);
    let c = g.battlefield.iter().find(|c| c.id == creature).unwrap();
    assert_eq!((c.power(), c.toughness()), (5, 5), "+3/+3");
    assert!(!g.battlefield.iter().any(|c| c.id == seal), "Seal sacrificed");
}

#[test]
fn dark_prophecy_draws_and_loses_life_when_your_creature_dies() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::dark_prophecy());
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::grizzly_bears()); // something to draw
    let hand0 = g.players[0].hand.len();
    let life0 = g.players[0].life;
    // Kill the creature with a burn spell so the death event dispatches the
    // "another creature you control dies" watcher.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(creature)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == creature), "bear died");
    assert_eq!(g.players[0].hand.len(), hand0 + 1, "drew a card on death");
    assert_eq!(g.players[0].life, life0 - 1, "lost 1 life on death");
}

#[test]
fn seal_of_doom_sacrifices_to_destroy_nonblack_creature() {
    let mut g = two_player_game();
    let seal = g.add_card_to_battlefield(0, catalog::seal_of_doom());
    let victim = g.add_card_to_battlefield(1, catalog::serra_angel()); // white 4/4
    g.perform_action(GameAction::ActivateAbility {
        card_id: seal, ability_index: 0, target: Some(Target::Permanent(victim)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac to destroy");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == victim), "nonblack creature destroyed");
    assert!(!g.battlefield.iter().any(|c| c.id == seal), "Seal sacrificed as cost");
}

#[test]
fn felidar_sovereign_wins_at_forty_life() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::felidar_sovereign());
    // Below 40: upkeep trigger's intervening-if fails, nothing happens.
    g.players[0].life = 39;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(!g.is_game_over(), "no win below 40 life");
    // At 40: the intervening-if win-con fires.
    g.players[0].life = 40;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.is_game_over(), "win at 40 life");
}

#[test]
fn the_birth_of_meletis_chapters_tutor_wall_and_gain_life() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    // Seed a basic Plains in the library so chapter I can find it.
    let plains = g.add_card_to_library(0, catalog::plains());
    // Pick the Plains when chapter I's search prompts.
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Search(Some(plains))]));
    let id = g.add_card_to_hand(0, catalog::the_birth_of_meletis());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    // Chapter I: a Plains is now in hand.
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Plains"), "tutored a Plains");
    // Chapter II: a 0/4 Wall token.
    g.saga_advance(id);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Wall"), "made a Wall");
    // Chapter III: gain 2 life.
    let life = g.players[0].life;
    g.saga_advance(id);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 2, "gained 2 life");
}

#[test]
fn triumph_of_gerrard_pumps_then_buffs_greatest_power() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(0, catalog::serra_angel()); // 4/4, greatest power
    let _small = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let id = g.add_card_to_hand(0, catalog::triumph_of_gerrard());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {1}{W}");
    drain_stack(&mut g);
    // Chapter I put a +1/+1 counter on the greatest-power creature (Serra).
    assert_eq!(g.battlefield.iter().find(|c| c.id == big).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 1);
    // Chapter III: grants flying/first strike/lifelink to the greatest.
    g.saga_advance(id); // II
    drain_stack(&mut g);
    g.saga_advance(id); // III
    drain_stack(&mut g);
    let serra = g.battlefield.iter().find(|c| c.id == big).unwrap();
    assert!(serra.has_keyword(&crabomination::card::Keyword::Lifelink), "chapter III grants lifelink");
}

/// CR 613 — `Selector::GreatestPowerYouControl` ranks the **computed** power.
/// A 2/2 under two Rancors is a 6/2 and outranks a printed 4/4, so Triumph of
/// Gerrard's chapter I counter lands on the bear, not the angel. Six P/T
/// selector arms read the raw instance until 2026-09-17; the control
/// assertion is the same board without the Aura.
#[test]
fn triumph_of_gerrard_ranks_the_computed_power_not_the_printed_one() {
    use crabomination::card::CounterType;
    let board = |auras: usize| {
        let mut g = two_player_game();
        let angel = g.add_card_to_battlefield(0, catalog::serra_angel()); // 4/4
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
        for _ in 0..auras {
            let rancor = g.add_card_to_battlefield(0, catalog::rancor());
            g.battlefield_find_mut(rancor).expect("on the battlefield").attached_to = Some(bear);
        }
        // Strictly greater, never a tie: `max_by_key` breaks ties by position
        // and a test that leaned on that would pass for the wrong reason.
        let view = g.compute_battlefield();
        let pw = |id| view.iter().find(|c| c.id == id).expect("present").power;
        assert_eq!((pw(angel), pw(bear)), if auras == 0 { (4, 2) } else { (4, 6) });
        let saga = g.add_card_to_battlefield(0, catalog::triumph_of_gerrard());
        g.saga_advance(saga);
        drain_stack(&mut g);
        let counters = |id| {
            g.battlefield.iter().find(|c| c.id == id).expect("present")
                .counter_count(CounterType::PlusOnePlusOne)
        };
        (counters(angel), counters(bear))
    };
    // Control: the printed 4/4 is the greatest power.
    assert_eq!(board(0), (1, 0), "no Aura — the angel is the greatest power");
    // Two Rancors make the bear a 6/2, strictly above the angel's 4.
    assert_eq!(board(2), (0, 1), "the +4/+0 bear is the greatest power");
}

#[test]
fn the_eldest_reborn_chapter_three_reanimates_from_graveyard() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::the_eldest_reborn());
    g.add_card_to_graveyard(0, catalog::serra_angel());
    g.saga_advance(id); drain_stack(&mut g); // I
    g.saga_advance(id); drain_stack(&mut g); // II
    g.saga_advance(id); drain_stack(&mut g); // III — reanimate target
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Serra Angel" && c.controller == 0),
        "chapter III reanimated the creature under your control");
}

#[test]
fn the_eldest_reborn_chapter_one_forces_opponent_sacrifice() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::the_eldest_reborn());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {4}{B}");
    drain_stack(&mut g);
    // Chapter I: opponent's only creature is sacrificed.
    assert!(!g.battlefield.iter().any(|c| c.id == victim), "opponent sacrificed its creature");
}

#[test]
fn cone_of_flame_splits_one_two_three_across_three_targets() {
    let mut g = two_player_game();
    let big = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let id = g.add_card_to_hand(0, catalog::cone_of_flame());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(3);
    let life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)),
        additional_targets: vec![Target::Permanent(bear), Target::Permanent(big)],
        mode: None, x_value: None,
    }).expect("castable for {3}{R}{R}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "1 damage to the player (slot 0)");
    // bear (slot 1) took 2 → dies; big (slot 2) took 3 → marked, survives.
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "2 damage kills the 2/2");
    assert_eq!(g.battlefield.iter().find(|c| c.id == big).unwrap().damage, 3, "3 damage on the 4/4");
}

#[test]
fn prey_upon_makes_two_creatures_fight() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::serra_angel()); // 4/4
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let id = g.add_card_to_hand(0, catalog::prey_upon());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(theirs)], mode: None, x_value: None,
    }).expect("castable for {G}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == theirs), "the 2/2 died to the 4/4");
    // The 4/4 took 2 and survives.
    assert_eq!(g.battlefield.iter().find(|c| c.id == mine).unwrap().damage, 2);
}

#[test]
fn hedron_archive_taps_for_two_and_sacs_to_draw() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::hedron_archive());
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    // Mana ability.
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("mana ability");
    assert_eq!(g.players[0].mana_pool.total(), 2, "added two colorless");
    // Untap so the sac-to-draw ability (also a tap cost) is legal.
    g.battlefield.iter_mut().find(|c| c.id == id).unwrap().tapped = false;
    // Sac-to-draw.
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac-draw ability");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == id), "sacrificed");
    assert_eq!(g.players[0].hand.len(), hand + 2, "drew two");
}

#[test]
fn spark_double_copies_with_an_extra_counter() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2 you control
    let id = g.add_card_to_hand(0, catalog::spark_double());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let dbl = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!(dbl.definition.name, "Grizzly Bears");
    assert_eq!(dbl.counter_count(CounterType::PlusOnePlusOne), 1,
        "Spark Double enters with the extra +1/+1 counter (via CR 707.5 copied trigger)");
    assert_eq!(dbl.counter_count(CounterType::Loyalty), 0, "and not a loyalty counter");
}

/// CR 707.9b — "a creature **or planeswalker** you control … an additional
/// loyalty counter on it if it's a planeswalker, and it isn't legendary". All
/// three halves had shipped missing: the filter was creature-only, so a
/// planeswalker was not even offered.
#[test]
fn spark_double_copies_a_planeswalker_with_a_loyalty_counter() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let walker = g.add_card_to_battlefield(0, catalog::jace_arcane_strategist());
    let base = g.battlefield_find(walker).unwrap().counter_count(CounterType::Loyalty);
    let id = g.add_card_to_hand(0, catalog::spark_double());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let dbl = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!(dbl.definition.name, g.battlefield_find(walker).unwrap().definition.name);
    assert_eq!(
        dbl.counter_count(CounterType::Loyalty),
        base + 1,
        "a planeswalker copy enters with one loyalty counter more than printed",
    );
    assert_eq!(dbl.counter_count(CounterType::PlusOnePlusOne), 0, "and no +1/+1 counter");
    // CR 707.9b — not legendary, so the legend rule does not eat one of them.
    assert!(
        !dbl.definition.supertypes.contains(&crabomination::card::Supertype::Legendary),
        "the copy isn't legendary",
    );
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_planeswalker()).count(),
        2,
        "both survive",
    );
}

#[test]
fn reflector_mage_bounces_an_opponent_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::reflector_mage());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear), "opp creature bounced");
    assert!(g.players[1].hand.iter().any(|c| c.id == bear), "returned to owner's hand");
}

#[test]
fn reflector_mage_locks_the_bounced_creatures_name_until_your_next_turn() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::reflector_mage());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);

    // The bounced creature's name is locked against its owner.
    assert!(
        g.players[0].seats_cant_cast_named.iter().any(|(p, n)| *p == 1 && n == "Grizzly Bears"),
        "Reflector Mage records the recast lock",
    );

    // Enforcement: on P1's turn, P1 can't recast the bounced Grizzly Bears.
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    g.players[1].mana_pool.add(Color::Green, 1);
    g.players[1].mana_pool.add_colorless(1);
    let recast = g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    });
    assert!(
        matches!(recast, Err(crabomination::game::types::GameError::SpellNameLocked)),
        "the owner can't recast the locked name (got {recast:?})",
    );

    // The lock clears as the controller's (P0's) next turn begins.
    g.active_player_idx = 0;
    g.do_untap();
    assert!(
        g.players[0].opponents_cant_cast_named.is_empty(),
        "the lock expires at your next turn",
    );
}

#[test]
fn man_o_war_bounces_a_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::man_o_war());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == bear));
}

#[test]
fn siege_gang_commander_makes_three_goblins_and_pings() {
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::siege_gang_commander());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {3}{R}{R}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Goblin").count(), 3);
    // Sac a Goblin to ping the opponent for 2.
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sac-goblin ping");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 2, "ping dealt 2");
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Goblin").count(), 2,
        "one Goblin sacrificed as cost");
}

#[test]
fn walking_ballista_enters_with_x_counters_and_pings() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::walking_ballista());
    g.players[0].mana_pool.add_colorless(4); // X=2 → {X}{X} = 4 generic
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(2),
    }).expect("castable for X=2");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2, "enters with X=2 counters");
    // Remove a counter to ping the opponent.
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("ping ability");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "ping dealt 1 damage");
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 1, "spent a counter");
}

#[test]
fn walking_ballista_counter_is_a_real_cost_not_overactivatable() {
    // CR 602.5b: the +1/+1 counter is paid when the ability is announced,
    // so a 1-counter Ballista can only announce one ping — not three off
    // the stack (the old in-effect RemoveCounter bug).
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::walking_ballista());
    g.players[0].mana_pool.add_colorless(2); // X=1 → one counter
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(1),
    }).expect("castable for X=1");
    drain_stack(&mut g);
    // First ping spends the only counter — and CR 704.3/704.5f then kill the
    // Ballista, because a 0/0 with no counters is a 0-toughness creature and
    // state-based actions are checked as soon as the ability is on the stack.
    // That death is a *stronger* proof of CR 602.5b than the old counter read:
    // the cost could not have been paid at resolution, because the source is
    // gone before anything resolves.
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("first ping");
    assert!(
        g.battlefield.iter().all(|c| c.id != id),
        "a 0/0 that paid its last +1/+1 counter as a cost dies to CR 704.5f",
    );
    assert_eq!(
        g.players[0].graveyard.iter().filter(|c| c.id == id).count(),
        1,
        "and it goes to its owner's graveyard",
    );
    // Second activation must fail — the source is gone, and there was never a
    // second counter to pay with.
    assert!(g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).is_err(), "can't activate without a counter to remove");
    // CR 608.2 — the ping on the stack resolves anyway; it stopped existing
    // as an ability of the Ballista the moment it was announced.
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "the announced ping still resolves");
    let _ = CounterType::PlusOnePlusOne;
}

#[test]
fn triskelion_enters_with_three_counters() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::triskelion());
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {6}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 3);
}

#[test]
fn hangarback_walker_makes_thopters_when_it_dies() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let id = g.add_card_to_hand(0, catalog::hangarback_walker());
    g.players[0].mana_pool.add_colorless(4); // X=2
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(2),
    }).expect("castable");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2);
    // Kill it; the dies trigger makes one Thopter per +1/+1 counter.
    g.remove_to_graveyard_with_triggers(id);
    drain_stack(&mut g);
    let thopters = g.battlefield.iter().filter(|c| c.definition.name == "Thopter").count();
    assert_eq!(thopters, 2, "two +1/+1 counters → two Thopters on death");
}

#[test]
fn frogmite_affinity_reduces_cost_per_artifact() {
    let mut g = two_player_game();
    // Three artifacts → Frogmite costs {4} - 3 = {1}.
    for _ in 0..3 { g.add_card_to_battlefield(0, catalog::ornithopter()); }
    let id = g.add_card_to_hand(0, catalog::frogmite());
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, id);
    assert!(g.battlefield.iter().any(|c| c.id == id), "Frogmite cast for {{1}} via Affinity");
}

#[test]
fn chief_of_the_foundry_buffs_other_artifact_creatures() {
    let mut g = two_player_game();
    let chief = g.add_card_to_battlefield(0, catalog::chief_of_the_foundry());
    let myr = g.add_card_to_battlefield(0, catalog::ornithopter()); // 0/2 artifact creature
    let cp = g.compute_battlefield();
    assert_eq!(cp.iter().find(|c| c.id == myr).map(|c| (c.power, c.toughness)), Some((1, 3)),
        "other artifact creature gets +1/+1");
    // The Chief doesn't buff itself.
    assert_eq!(cp.iter().find(|c| c.id == chief).map(|c| (c.power, c.toughness)), Some((2, 3)));
}

#[test]
fn court_homunculus_grows_with_another_artifact() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::court_homunculus());
    // Alone: 1/1.
    assert_eq!(g.compute_battlefield().iter().find(|c| c.id == id).map(|c| (c.power, c.toughness)), Some((1, 1)));
    g.add_card_to_battlefield(0, catalog::ornithopter());
    assert_eq!(g.compute_battlefield().iter().find(|c| c.id == id).map(|c| (c.power, c.toughness)), Some((2, 2)),
        "+1/+1 with another artifact");
}

#[test]
fn cathodion_adds_three_colorless_when_it_dies() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::cathodion());
    g.remove_to_graveyard_with_triggers(id);
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 3, "dies → add {{C}}{{C}}{{C}}");
}

#[test]
fn bottle_gnomes_sacrifices_for_three_life() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::bottle_gnomes());
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("sacrifice for life");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 3, "gained 3 life");
    assert!(g.battlefield_find(id).is_none(), "sacrificed");
}

#[test]
fn universal_automaton_is_every_creature_type() {
    let mut g = two_player_game();
    let id = g.add_card_to_battlefield(0, catalog::universal_automaton());
    let cp = g.compute_battlefield();
    let c = cp.iter().find(|c| c.id == id).unwrap();
    assert!(c.keywords().contains(&crabomination::card::Keyword::Changeling), "Changeling");
}

#[test]
fn sea_gate_oracle_etb_draws_into_hand() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let id = g.add_card_to_hand(0, catalog::sea_gate_oracle());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    // Cast removed the card from hand (-1) but ETB put one of top two into hand (+1).
    assert_eq!(g.players[0].hand.len(), hand_before, "ETB pulled a card into hand");
    // The unpicked card of the top two is on the bottom (CR — not left on top).
    let lib = g.players[0].library.len();
    assert!(lib >= 1, "library still has the bottomed card");
    assert_eq!(g.players[0].library[lib - 1].definition.name, "Island",
        "the unchosen card was put on the bottom");
}

#[test]
fn fertilid_trades_a_counter_to_fetch_a_basic() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let forest_in_lib = g.add_card_to_library(0, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::fertilid());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Fertilid castable for {2}{G}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Search(Some(forest_in_lib)),
    ]));
    // CR 115.1 — "target player searches their library": the engine's own
    // slot fill names the controller for this friendly ramp.
    let effect = catalog::fertilid().activated_abilities[0].effect.clone();
    assert_eq!(g.auto_targets_for_effect_all_slots(&effect, 0, None).0, Some(Target::Player(0)));
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Player(0)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("ability activates");
    drain_stack(&mut g);
    assert!(g.battlefield_find(forest_in_lib).is_some(),
        "fetched a basic onto the battlefield");
    assert_eq!(g.battlefield_find(forest_in_lib).unwrap().controller, 0);
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 1, "spent a +1/+1 counter");
}

/// CR 115.1 — Fertilid can ramp a targeted OPPONENT: their library is
/// searched and the land enters under their control.
#[test]
fn fertilid_can_target_another_player() {
    let mut g = two_player_game();
    let theirs = g.add_card_to_library(1, catalog::forest());
    let id = g.add_card_to_battlefield(0, catalog::fertilid());
    g.battlefield_find_mut(id).unwrap().add_counters(crabomination::card::CounterType::PlusOnePlusOne, 2);
    g.clear_sickness(id);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(theirs))]));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("target the opponent");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(theirs).map(|c| c.controller), Some(1), "their own basic, their side");
}

#[test]
fn grim_affliction_puts_a_minus_counter() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::grim_affliction());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable for {2}{B}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap()
        .counter_count(CounterType::MinusOneMinusOne), 1);
}

/// "{T}, Sacrifice an artifact: Proliferate." — the Throne feeds another
/// artifact to the cost (until 2026-09-07 it always sacrificed itself).
#[test]
fn throne_of_geth_sacrifices_an_artifact_to_proliferate() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let throne = g.add_card_to_battlefield(0, catalog::throne_of_geth());
    let ring = g.add_card_to_battlefield(0, catalog::sol_ring());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: throne, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activates");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == throne), "the Throne stays");
    assert!(!g.battlefield.iter().any(|c| c.id == ring), "the Ring was sacrificed to the cost");
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2, "proliferated the +1/+1 counter");
}

#[test]
fn thrummingbird_proliferates_on_combat_damage() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bird = g.add_card_to_battlefield(0, catalog::thrummingbird());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    // Fire the combat-damage trigger directly (full combat resolution is
    // covered by the combat suite); we exercise the proliferate payload.
    let trig = catalog::thrummingbird().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_trigger(bird, 0, None, 0);
    let _ = g.resolve_effect(&trig, &ctx);
    assert_eq!(g.battlefield.iter().find(|c| c.id == bear).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 2,
        "combat damage to player proliferated your +1/+1 counter");
}

#[test]
fn karns_bastion_has_a_proliferate_ability() {
    let d = catalog::karns_bastion();
    assert!(d.card_types.contains(&CardType::Land));
    assert!(d.activated_abilities.iter().any(|a|
        matches!(a.effect, crabomination::effect::Effect::Proliferate)),
        "Karn's Bastion has a Proliferate activated ability");
}

#[test]
fn cr_702_135_mentor_counters_lesser_power_attacker() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let stalwart = g.add_card_to_battlefield(0, catalog::sunhome_stalwart()); // 2/1 Mentor
    let small = g.add_card_to_battlefield(0, catalog::elvish_visionary()); // 1/1
    g.clear_sickness(stalwart);
    g.clear_sickness(small);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.active_player_idx = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: stalwart, target: AttackTarget::Player(1) },
        Attack { attacker: small, target: AttackTarget::Player(1) },
    ])).unwrap();
    drain_stack(&mut g);
    let n = g.battlefield.iter().find(|c| c.id == small).unwrap()
        .counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(n, 1, "Mentor put a +1/+1 counter on the lesser-power attacker");
    // The mentor itself isn't a legal target (OtherThanSource + not lesser).
    assert_eq!(g.battlefield.iter().find(|c| c.id == stalwart).unwrap()
        .counter_count(CounterType::PlusOnePlusOne), 0);
}

#[test]
fn cr_707_5_clone_fires_copied_etb_trigger() {
    // Clone copying Elvish Visionary (ETB: draw a card) should itself draw.
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::elvish_visionary()); // 1/1, ETB draw 1
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::clone_card());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    // Clone left hand (-1) and the copied ETB drew a card (+1): net even,
    // and the copy is a Visionary on the battlefield.
    assert_eq!(g.players[0].hand.len(), hand_before,
        "copied Elvish Visionary ETB drew a card (CR 707.5)");
    assert_eq!(g.battlefield.iter().find(|c| c.id == id).unwrap().definition.name,
        "Elvish Visionary");
}

#[test]
fn cr_707_2_clone_copies_printed_pt_not_counters() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2 base
    // A +1/+1 counter on the original makes it a 3/3, but copiable values
    // (CR 707.2) are the printed characteristics — counters aren't copied.
    g.battlefield.iter_mut().find(|c| c.id == bear).unwrap()
        .add_counters(CounterType::PlusOnePlusOne, 1);
    let id = g.add_card_to_hand(0, catalog::clone_card());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let clone = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!((clone.definition.power, clone.definition.toughness), (2, 2),
        "copiable P/T excludes the original's +1/+1 counter");
    assert_eq!(clone.counters.get(&CounterType::PlusOnePlusOne).copied().unwrap_or(0), 0,
        "counters are not part of copiable values (CR 707.2)");
}

#[test]
fn mirror_image_copies_only_your_own_creature() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::serra_angel()); // opponent's — not copyable
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2 yours
    let _ = mine;
    let id = g.add_card_to_hand(0, catalog::mirror_image());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Mirror Image castable for {1}{U}");
    drain_stack(&mut g);
    let img = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    // Copies the controller's Grizzly Bears, never the opponent's Serra Angel.
    assert_eq!(img.definition.name, "Grizzly Bears");
}

/// CR 707.9b names the copy exceptions a card must print; Mirror Image prints
/// none ("enter as a copy of a creature you control"), so a copied legend is
/// legendary and the legend rule (CR 704.5j) keeps one. This test used to pin
/// a "not legendary" rider the card doesn't have (rulings pass 2051-2250).
#[test]
fn mirror_image_copy_of_a_legend_is_legendary() {
    let mut g = two_player_game();
    let legend = g.add_card_to_battlefield(0, catalog::thalia_guardian_of_thraben());
    let id = g.add_card_to_hand(0, catalog::mirror_image());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let thalias = [legend, id].iter().filter(|c| g.battlefield_find(**c).is_some()).count();
    assert_eq!(thalias, 1, "the legend rule keeps one Thalia");
}

#[test]
fn stunt_double_keeps_flash_after_copying() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2 vanilla, no Flash
    let id = g.add_card_to_hand(0, catalog::stunt_double());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    let dbl = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!(dbl.definition.name, "Grizzly Bears");
    assert!(dbl.definition.keywords.contains(&Keyword::Flash),
        "Stunt Double keeps Flash on the copy");
}

#[test]
fn cackling_counterpart_makes_a_token_copy() {
    let mut g = two_player_game();
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel()); // 4/4 you control
    let id = g.add_card_to_hand(0, catalog::cackling_counterpart());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(1);
    let before = g.battlefield.iter().filter(|c| c.definition.name == "Serra Angel").count();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(angel)), additional_targets: vec![],
        mode: None, x_value: None,
    }).expect("castable for {1}{U}{U}");
    drain_stack(&mut g);
    let after = g.battlefield.iter().filter(|c| c.definition.name == "Serra Angel").count();
    assert_eq!(after, before + 1, "a token copy of Serra Angel was created");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Serra Angel" && c.is_token));
}

#[test]
fn phantasmal_image_copies_and_keeps_illusion_plus_sacrifice_rider() {
    use crabomination::card::{CreatureType, EventKind};
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::phantasmal_image());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Phantasmal Image castable for {U}");
    drain_stack(&mut g);
    let img = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
    assert_eq!(img.definition.name, "Serra Angel");
    assert_eq!((img.definition.power, img.definition.toughness), (4, 4));
    assert!(img.definition.subtypes.creature_types.contains(&CreatureType::Illusion),
        "Illusion in addition to copied types");
    assert!(img.definition.triggered_abilities.iter()
        .any(|t| t.event.kind == EventKind::BecameTarget),
        "gained 'when targeted, sacrifice it' rider");
}

#[test]
fn phantasmal_image_sacrifices_itself_when_targeted() {
    // The copy's "when this becomes the target of a spell or ability,
    // sacrifice it" rider now actually fires (BecameTarget SelfSource).
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::phantasmal_image());
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    // Opponent bolts the Image — targeting it sacrifices it.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.cast_spell(bolt, Some(Target::Permanent(id)), vec![], None, None)
        .expect("Bolt targets the Image");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == id),
        "Phantasmal Image sacrificed on becoming a target");
}

#[test]
fn phantasmal_image_refires_copied_etb_trigger() {
    // Copying Elvish Visionary (ETB: draw a card) re-fires the ETB per
    // CR 707.5 — the controller draws when the Image enters.
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::elvish_visionary());
    g.add_card_to_library(0, catalog::forest());
    let id = g.add_card_to_hand(0, catalog::phantasmal_image());
    let hand_before = g.players[0].hand.len();
    for _c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] { g.players[0].mana_pool.add(_c, 20); }
    g.players[0].mana_pool.add_colorless(20);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable for {U}");
    drain_stack(&mut g);
    // Cast the Image (−1 from hand) then drew 1 from the copied ETB → net 0.
    assert_eq!(g.players[0].hand.len(), hand_before,
        "copied Elvish Visionary ETB draw re-fires (cast −1, draw +1)");
}

/// Mockingbird (current Oracle): "a copy of any creature on the battlefield
/// with mana value less than or equal to the amount of mana spent to cast
/// this creature, except it's a Bird … and it has flying" — an opponent's
/// Serra Angel for X=4 ({4}{U}: five mana), not for X=1. No name retention.
#[test]
fn mockingbird_copies_any_creature_up_to_the_mana_spent() {
    for (x, copies) in [(1u32, false), (4, true)] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(1, catalog::serra_angel());
        let id = g.add_card_to_hand(0, catalog::mockingbird());
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(x);
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(x),
        }).expect("Mockingbird");
        drain_stack(&mut g);
        let mb = g.battlefield.iter().find(|c| c.id == id).expect("on battlefield");
        assert_eq!(mb.definition.name == "Serra Angel", copies, "X={x}");
        assert!(mb.definition.keywords.contains(&Keyword::Flying));
        assert!(mb.definition.subtypes.creature_types.contains(&crabomination::card::CreatureType::Bird), "X={x}");
    }
}

#[test]
fn culling_ritual_destroys_small_nonland_permanents() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // MV 2
    let id = g.add_card_to_hand(0, catalog::culling_ritual());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Culling Ritual castable for {2}{B}{G}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear),
        "MV-2 nonland creature destroyed by Culling Ritual");
}

#[test]
fn culling_ritual_adds_mana_per_permanent_destroyed() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::grizzly_bears()); // MV 2
    g.add_card_to_battlefield(1, catalog::llanowar_elves()); // MV 1
    let id = g.add_card_to_hand(0, catalog::culling_ritual());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("castable");
    drain_stack(&mut g);
    // Cost was fully paid, so the pool now holds only the rider's mana:
    // one B/G per destroyed permanent (two destroyed → two mana).
    assert_eq!(g.players[0].mana_pool.total(), 2,
        "two permanents destroyed → two B/G mana added");
}

#[test]
fn rushed_rebirth_fetches_creature_to_battlefield_when_target_dies() {
    let mut g = two_player_game();
    let elf = g.add_card_to_library(0, catalog::llanowar_elves());
    // The creature we target — a 2/2 that will die to a follow-up.
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(elf))]));
    let id = g.add_card_to_hand(0, catalog::rushed_rebirth());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Rushed Rebirth castable for {B}{G}");
    drain_stack(&mut g);
    // No fetch yet — the watched creature is still alive.
    assert!(!g.battlefield.iter().any(|c| c.id == elf), "no fetch before the target dies");

    // Bolt the bear; its death fires Rushed Rebirth's watch.
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt castable");
    drain_stack(&mut g);
    let fetched = g.battlefield.iter().find(|c| c.id == elf);
    assert!(fetched.is_some(), "creature fetched onto the battlefield on death");
    assert!(fetched.unwrap().tapped, "fetched creature enters tapped");
}

#[test]
fn rushed_rebirth_lesser_mana_value_filter_blocks_costlier_creature() {
    let mut g = two_player_game();
    // Only fetch candidate is Grizzly Bears (MV 2); the watched creature is
    // a 1-drop, so "lesser mana value" leaves nothing to fetch.
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(bear))]));
    let id = g.add_card_to_hand(0, catalog::rushed_rebirth());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(elf)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Rushed Rebirth castable");
    drain_stack(&mut g);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(elf)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("bolt castable");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.id == bear),
        "MV-2 Grizzly Bears can't be fetched when the MV-1 watched creature dies");
}

#[test]
fn callous_bloodmage_etb_makes_a_pest_token() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(0)]));
    let id = g.add_card_to_hand(0, catalog::callous_bloodmage());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: Some(0), x_value: None,
    }).expect("Callous Bloodmage castable for {2}{B}");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Pest"),
        "ETB mode 0 mints a Pest token");
}

/// "Whenever a permanent becomes untapped, that permanent's controller mills a
/// card" — it shipped as an upkeep mill-3 approximation (trig audit column,
/// 2026-09-07). One mill per permanent the untap step untaps, the
/// non-active player's tapped permanents untouched.
#[test]
fn mesmeric_orb_mills_one_per_permanent_untapped() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::mesmeric_orb());
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
        g.add_card_to_library(1, catalog::island());
    }
    for (seat, def) in [(0, catalog::grizzly_bears()), (0, catalog::island()), (1, catalog::grizzly_bears())] {
        let id = g.add_card_to_battlefield(seat, def);
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    let gy0 = g.players[0].graveyard.len();
    let gy1 = g.players[1].graveyard.len();
    g.active_player_idx = 0;
    g.do_untap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), gy0 + 2, "P0 mills one per permanent untapped");
    assert_eq!(g.players[1].graveyard.len(), gy1, "P1's permanent stayed tapped: no mill");
}

#[test]
fn swords_to_plowshares_exiles_target_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::swords_to_plowshares());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Swords castable for {W}");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bear), "creature exiled by Swords");
}

#[test]
fn hymn_to_tourach_discards_two_at_random() {
    let mut g = two_player_game();
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::grizzly_bears());
    }
    let id = g.add_card_to_hand(0, catalog::hymn_to_tourach());
    g.players[0].mana_pool.add(Color::Black, 2);
    let opp_hand_before = g.players[1].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Hymn castable for {B}{B}");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), opp_hand_before - 2, "target discards two cards");
}

#[test]
fn baleful_strix_etb_draws_a_card() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    let id = g.add_card_to_hand(0, catalog::baleful_strix());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Baleful Strix castable for {U}{B}");
    drain_stack(&mut g);
    // Cast (-1 from hand) + ETB draw (+1) = net unchanged; body on battlefield.
    assert_eq!(g.players[0].hand.len(), hand_before, "ETB draw offsets the cast");
    assert!(g.battlefield.iter().any(|c| c.id == id), "Strix entered the battlefield");
}

#[test]
fn armageddon_destroys_all_lands() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(1, catalog::island());
    let id = g.add_card_to_hand(0, catalog::armageddon());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Armageddon castable for {2}{W}{W}");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.definition.is_land()), "all lands destroyed");
}

#[test]
fn mox_sapphire_taps_for_blue() {
    let mut g = two_player_game();
    let mox = g.add_card_to_battlefield(0, catalog::mox_sapphire());
    g.clear_sickness(mox);
    g.perform_action(GameAction::ActivateAbility {
        card_id: mox, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("Mox Sapphire mana ability activates");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 1, "Mox Sapphire adds blue mana");
}

/// Planar Nexus taps for {C} free and for any colour with {1} — it shipped
/// as an ETB-tapped land whose only ability was a *free* any-colour tap.
#[test]
fn planar_nexus_taps_for_colorless_free_and_any_color_for_one() {
    let mut g = two_player_game();
    let nexus = g.add_card_to_hand(0, catalog::planar_nexus());
    g.perform_action(GameAction::PlayLand(nexus)).unwrap();
    drain_stack(&mut g);
    assert!(!g.battlefield_find(nexus).unwrap().tapped, "it does not enter tapped");
    g.perform_action(GameAction::ActivateAbility {
        card_id: nexus, ability_index: 0, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("the free colorless mana ability");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1, "the free ability makes colorless");
    g.battlefield.iter_mut().find(|c| c.id == nexus).unwrap().tapped = false;
    g.perform_action(GameAction::ActivateAbility {
        card_id: nexus, ability_index: 1, target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("the any-colour ability for one");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 1, "the colorless paid for the any-colour ability");
}

#[test]
fn trinisphere_floors_cheap_spells_at_three() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::island()); }
    g.add_card_to_battlefield(0, catalog::trinisphere());
    let id = g.add_card_to_hand(0, catalog::ponder());
    // {U} alone is short of the {3} floor.
    g.players[0].mana_pool.add(Color::Blue, 1);
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "Ponder can't be paid for under Trinisphere with only {{U}}");
    // Top up to three total; now it pays.
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("Ponder castable once three mana are available");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 0, "all three mana consumed");
}

#[test]
fn trinisphere_does_not_tax_when_tapped() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(0, catalog::island()); }
    let tri = g.add_card_to_battlefield(0, catalog::trinisphere());
    g.battlefield.iter_mut().find(|c| c.id == tri).unwrap().tapped = true;
    let id = g.add_card_to_hand(0, catalog::ponder());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("tapped Trinisphere imposes no floor");
    drain_stack(&mut g);
}

#[test]
fn ravens_crime_retrace_recasts_from_graveyard_for_a_land() {
    let mut g = two_player_game();
    // Opponent has two cards to discard.
    g.add_card_to_hand(1, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::grizzly_bears());
    // Put Raven's Crime in the graveyard and a land in hand for the cost.
    let crime = g.add_card_to_graveyard(0, catalog::ravens_crime());
    g.add_card_to_hand(0, catalog::forest());
    g.players[0].mana_pool.add(Color::Black, 1);
    let opp_hand_before = g.players[1].hand.len();

    g.perform_action(GameAction::CastRetrace {
        card_id: crime, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("Raven's Crime retraces by discarding a land");
    drain_stack(&mut g);

    assert_eq!(g.players[1].hand.len(), opp_hand_before - 1, "opponent discarded a card");
    assert!(!g.players[0].hand.iter().any(|c| c.definition.is_land()), "land discarded as cost");
    // Retrace returns the spell to the graveyard (not exile) — recastable.
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Raven's Crime"),
        "Raven's Crime back in graveyard for another retrace");
}

#[test]
fn ravens_crime_retrace_requires_a_land_in_hand() {
    let mut g = two_player_game();
    let crime = g.add_card_to_graveyard(0, catalog::ravens_crime());
    g.players[0].mana_pool.add(Color::Black, 1);
    // No land in hand → retrace rejected, mana untouched.
    assert!(g.perform_action(GameAction::CastRetrace {
        card_id: crime, target: Some(Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "retrace needs a land to discard");
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 1, "mana not spent on failed retrace");
}


/// `legal_block_targets` refines `legal_blockers` per attacker: a creature
/// that can block *something* still can't be dropped on an attacker its own
/// restriction bars, and `ClientView::block_is_legal` reads that map.
#[test]
fn client_view_legal_block_targets_are_per_attacker() {
    let mut g = two_player_game();
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let black = g.add_card_to_battlefield(0, catalog::cadaverous_knight());
    g.clear_sickness(black);
    let white = g.add_card_to_battlefield(0, catalog::femeref_scouts());
    g.clear_sickness(white);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: black, target: AttackTarget::Player(1) },
        Attack { attacker: white, target: AttackTarget::Player(1) },
    ]))
    .expect("declare attackers");
    g.step = TurnStep::DeclareBlockers;
    let hyenas = g.add_card_to_battlefield(1, catalog::gibbering_hyenas());
    g.clear_sickness(hyenas);

    assert!(g.legal_blockers(1).contains(&hyenas), "it can still block something");
    let map = g.legal_block_targets(1);
    let targets = &map.iter().find(|(b, _)| *b == hyenas).expect("listed").1;
    assert!(targets.contains(&white));
    assert!(!targets.contains(&black), "can't block black creatures");

    let view = crabomination::server::view::project(&g, 1);
    assert!(view.block_is_legal(hyenas, white));
    assert!(!view.block_is_legal(hyenas, black));
}
