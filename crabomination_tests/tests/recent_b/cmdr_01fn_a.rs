//! Commander: the 2026-10-20 (`01FnAVVR`) closers (`decks::cmdr_01fn_*`).

use crabomination::card::CardId;
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase(seats: usize) -> GameState {
    let mut g = if seats == 2 { two_player_game() } else { multi_player_game(seats) };
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 20);
    }
    g.players[seat].mana_pool.add_colorless(20);
}

fn cast_as(g: &mut GameState, seat: usize, id: CardId, target: Option<Target>) -> Result<(), String> {
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

fn cast_granted(g: &mut GameState, id: CardId, target: Target) -> Result<(), String> {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: id,
        target: Some(target),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .map_err(|e| format!("{e:?}"))?;
    drain_stack(g);
    Ok(())
}

/// Seat 1 bolts seat 0 (who holds an Immortal Coil).
fn bolt_seat_zero(g: &mut GameState) {
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    flood(g, 1);
    cast_as(g, 1, bolt, Some(Target::Player(0))).expect("bolt");
}

/// CR 615 / ruling 2008-10-01 — Immortal Coil prevents ALL the damage and
/// exiles a graveyard card per point, as many as there are.
#[test]
fn cr_615_immortal_coil_prevents_and_exiles_per_point() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::immortal_coil());
    for _ in 0..5 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    let life = g.players[0].life;
    bolt_seat_zero(&mut g);
    assert_eq!(g.players[0].life, life, "prevented");
    assert_eq!(g.players[0].graveyard.len(), 2, "three of five exiled");
    assert!(g.players[0].is_alive());
}

/// CR 603.8 — with fewer cards than damage, the Coil still prevents it all,
/// then its state trigger sees the empty graveyard and its controller loses.
#[test]
fn cr_603_8_immortal_coil_empty_graveyard_loses() {
    let mut g = main_phase(3);
    g.add_card_to_battlefield(0, catalog::immortal_coil());
    g.add_card_to_graveyard(0, catalog::island());
    let life = g.players[0].life;
    bolt_seat_zero(&mut g);
    assert_eq!(g.players[0].life, life, "all 3 prevented with one card to exile");
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(!g.players[0].is_alive(), "no cards in the graveyard: lose the game");
}

/// CR 121.2a — Forbidden Crypt turns a draw into returning a graveyard card,
/// and your cards bound for the graveyard are exiled (CR 614.6). An empty
/// graveyard at a draw loses the game (ruling 2004-10-04).
#[test]
fn cr_121_2a_forbidden_crypt_draws_from_the_graveyard() {
    let mut g = main_phase(3);
    stock_libraries(&mut g, 5);
    g.add_card_to_battlefield(0, catalog::forbidden_crypt());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let library = g.players[0].library.len();
    let mut ev = Vec::new();
    assert!(g.draw_one(0, &mut ev));
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "the Bear came back");
    assert_eq!(g.players[0].library.len(), library, "no card drawn");

    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    flood(&mut g, 0);
    cast_as(&mut g, 0, bolt, Some(Target::Player(1))).expect("bolt");
    assert!(g.players[0].graveyard.is_empty(), "the Bolt was exiled, not binned");
    assert!(g.exile.iter().any(|c| c.id == bolt));

    let mut ev = Vec::new();
    g.draw_one(0, &mut ev);
    g.check_state_based_actions();
    assert!(!g.players[0].is_alive(), "nothing to return: lose the game");
    assert!(g.players[1].is_alive() && g.players[2].is_alive(), "the pod plays on");
}

/// Colfenor's Plans: its seven exiled cards are playable while it stays, and
/// its controller — only — can't cast more than one spell each turn.
#[test]
fn colfenors_plans_plays_its_exile_one_spell_a_turn() {
    let mut g = main_phase(2);
    for _ in 0..7 {
        g.add_card_to_library(0, catalog::lightning_bolt());
    }
    let plans = g.add_card_to_hand(0, catalog::colfenors_plans());
    flood(&mut g, 0);
    cast_as(&mut g, 0, plans, None).expect("cast the Plans");
    assert!(g.players[0].library.is_empty(), "seven exiled");
    let exiled: Vec<CardId> = g.exile.iter().filter(|c| c.face_down && c.may_play_until.is_some()).map(|c| c.id).collect();
    assert_eq!(exiled.len(), 7);
    let err = cast_granted(&mut g, exiled[0], Target::Player(1));
    assert!(err.is_err_and(|e| e.contains("SpellLimit")), "the Plans was this turn's spell");

    // A new turn's one spell may come from among the exiled cards.
    g.players[0].spells_cast_this_game_turn = 0;
    flood(&mut g, 0);
    let life = g.players[1].life;
    cast_granted(&mut g, exiled[0], Target::Player(1)).expect("cast from the Plans' exile");
    assert_eq!(g.players[1].life, life - 3);
    flood(&mut g, 0);
    assert!(cast_granted(&mut g, exiled[1], Target::Player(1)).is_err(), "one spell each turn");

    // The lock binds its controller, not the table.
    let other = g.add_card_to_hand(1, catalog::lightning_bolt());
    let second = g.add_card_to_hand(1, catalog::lightning_bolt());
    flood(&mut g, 1);
    cast_as(&mut g, 1, other, Some(Target::Player(0))).expect("opponent's first");
    cast_as(&mut g, 1, second, Some(Target::Player(0))).expect("opponent's second");
}

fn declare(g: &mut GameState, attackers: &[CardId]) -> Result<(), GameError> {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(
        attackers
            .iter()
            .map(|&attacker| crabomination::game::types::Attack {
                attacker,
                target: crabomination::game::types::AttackTarget::Player(1),
            })
            .collect(),
    ))
    .map(|_| ())
}

/// CR 508.1g — Flooded Woodlands: one land sacrificed per attacking green
/// creature, paid as attackers are declared; nongreen attackers pay nothing,
/// and a short pool rejects the declaration.
#[test]
fn cr_508_1g_flooded_woodlands_charges_a_land_per_green_attacker() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(1, catalog::flooded_woodlands());
    let bears: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    let knight = g.add_card_to_battlefield(0, catalog::northern_paladin());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    for id in bears.iter().chain([&knight]) {
        g.clear_sickness(*id);
    }
    assert!(declare(&mut g.clone(), &bears).is_err(), "two green attackers, one land");
    declare(&mut g, &[bears[0], knight]).expect("one green attacker, one land");
    assert!(g.battlefield_find(land).is_none(), "the Forest paid for the Bears");
}

fn cast_x(g: &mut GameState, id: CardId, x: u32) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(x) })
        .expect("cast");
    drain_stack(g);
}

/// The Celestial Toymaker counts each spell that grouped cards into piles
/// this turn; at the end step every opponent loses 2 per spell.
#[test]
fn celestial_toymaker_drains_per_pile_spell_at_each_end_step() {
    let mut g = main_phase(3);
    stock_libraries(&mut g, 12);
    g.add_card_to_battlefield(0, catalog::the_celestial_toymaker());
    let epiphany = g.add_card_to_hand(0, catalog::epiphany_at_the_drownyard());
    let truth = g.add_card_to_hand(0, catalog::truth_or_tale());
    flood(&mut g, 0);
    cast_x(&mut g, epiphany, 1);
    cast_x(&mut g, truth, 0);
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    while g.step != TurnStep::End {
        let _ = g.advance_step(Vec::new());
    }
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, lives[0], "opponents only");
    assert_eq!(g.players[1].life, lives[1] - 4, "two pile spells: 2 x 2");
    assert_eq!(g.players[2].life, lives[2] - 4);
}

/// Truth or Tale: one card of the five reaches the hand, the other four go
/// to the bottom — none stays on top (ruling 2006-09-25).
#[test]
fn truth_or_tale_keeps_one_and_bottoms_four() {
    let mut g = main_phase(2);
    stock_libraries(&mut g, 8);
    let top5: Vec<CardId> = g.players[0].library.iter().take(5).map(|c| c.id).collect();
    let truth = g.add_card_to_hand(0, catalog::truth_or_tale());
    flood(&mut g, 0);
    cast_x(&mut g, truth, 0);
    let in_hand = top5.iter().filter(|id| g.players[0].hand.iter().any(|c| c.id == **id)).count();
    assert_eq!(in_hand, 1);
    let lib: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).collect();
    assert_eq!(lib.len(), 7);
    assert!(lib[..3].iter().all(|id| !top5.contains(id)), "the untouched three are now on top");
}

/// Phyrexian Portal: ten or more cards — one pile exiled, one card tutored,
/// the rest shuffled back; nine cards — nothing happens.
#[test]
fn phyrexian_portal_needs_ten_cards() {
    let mut g = main_phase(2);
    let portal = g.add_card_to_battlefield(0, catalog::phyrexian_portal());
    for _ in 0..9 {
        g.add_card_to_library(0, catalog::island());
    }
    let activate = |g: &mut GameState| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: portal,
            ability_index: 0,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("activate");
        drain_stack(g);
    };
    let hand = g.players[0].hand.len();
    activate(&mut g);
    assert_eq!((g.players[0].hand.len(), g.players[0].library.len()), (hand, 9), "nine: no split");
    g.add_card_to_library(0, catalog::island());
    activate(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "one card tutored");
    let exiled = g.exile.len();
    assert_eq!(g.players[0].library.len() + exiled, 9, "one pile exiled, the rest shuffled back");
}

/// Bug fix (pod seed 9273): Death or Glory's "pile of an opponent's choice"
/// is ONE opponent — its `EachOpponent` chooser tripped `resolve_player`'s
/// fan-out assert at three seats (CR 800 multiplayer wording).
#[test]
fn death_or_glory_one_opponent_chooses_at_three_seats() {
    let mut g = main_phase(3);
    let bears: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())).collect();
    let spell = g.add_card_to_hand(0, catalog::death_or_glory());
    flood(&mut g, 0);
    cast_as(&mut g, 0, spell, None).expect("cast");
    let back = bears.iter().filter(|id| g.battlefield_find(**id).is_some()).count();
    let exiled = bears.iter().filter(|id| g.exile.iter().any(|c| c.id == **id)).count();
    assert_eq!(back + exiled, 3, "every creature card went to one pile or the other");
}

/// Bug fix: "an opponent's choice" — the caster chooses WHICH opponent
/// (`ChooseOpponentLedBy`); the engine used to name its hostile seat unasked.
#[test]
fn death_or_glory_caster_chooses_the_opponent() {
    let mut g = main_phase(3);
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let spell = g.add_card_to_hand(0, catalog::death_or_glory());
    flood(&mut g, 0);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([]));
    cast_as(&mut g, 0, spell, None).expect("cast");
    let crabomination::decision::DeciderKind::Scripted { asked, .. } = g.decider.kind() else { panic!("scripted") };
    assert!(asked.iter().any(|d| format!("{d:?}").contains("Choose an opponent")), "the ballot was posed");
}

fn attack_one(g: &mut GameState, attacker: CardId) {
    g.clear_sickness(attacker);
    declare(g, &[attacker]).expect("attack");
    drain_stack(g);
}

/// Velukan Dragon's attack roll: +X/+0 with X the d6 result minus 1, so its
/// power lands in 5..=10.
#[test]
fn velukan_dragon_rolls_for_power() {
    let mut g = main_phase(2);
    let dragon = g.add_card_to_battlefield(0, catalog::velukan_dragon());
    attack_one(&mut g, dragon);
    let power = g.computed_permanent(dragon).expect("on the battlefield").power;
    assert!((5..=10).contains(&power), "power {power}");
}

/// Mardu Blazebringer is sacrificed at end of combat after it attacks.
#[test]
fn mardu_blazebringer_burns_out_after_combat() {
    let mut g = main_phase(2);
    let ogre = g.add_card_to_battlefield(0, catalog::mardu_blazebringer());
    attack_one(&mut g, ogre);
    assert!(g.battlefield_find(ogre).is_some(), "still attacking");
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass");
        drain_stack(&mut g);
    }
    assert!(g.battlefield_find(ogre).is_none(), "sacrificed at end of combat");
}

/// So Tiny: -2/-0, or -6/-0 once the enchanted creature's CONTROLLER (not the
/// Aura's) has seven or more cards in their graveyard.
#[test]
fn so_tiny_reads_the_enchanted_controllers_graveyard() {
    let mut g = main_phase(2);
    let dragon = g.add_card_to_battlefield(1, catalog::velukan_dragon());
    let aura = g.add_card_to_hand(0, catalog::so_tiny());
    flood(&mut g, 0);
    cast_as(&mut g, 0, aura, Some(Target::Permanent(dragon))).expect("cast");
    let power = |g: &GameState| g.computed_permanent(dragon).unwrap().power;
    assert_eq!(power(&g), 3);
    for _ in 0..7 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    assert_eq!(power(&g), 3, "the Aura's controller's graveyard doesn't count");
    for _ in 0..7 {
        g.add_card_to_graveyard(1, catalog::island());
    }
    assert_eq!(power(&g), -1, "5 - 6: power may go negative");
}

/// Loathsome Troll's {3}{G} works only from the graveyard and always moves it
/// somewhere: library top, hand, or the battlefield tapped.
#[test]
fn loathsome_troll_climbs_out_of_the_graveyard() {
    let mut g = main_phase(2);
    let troll = g.add_card_to_graveyard(0, catalog::loathsome_troll());
    flood(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: troll,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("activate from the graveyard");
    drain_stack(&mut g);
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == troll), "it left the graveyard");
}

/// Divine Smite: a black permanent is exiled; any other phases out
/// (CR 702.26) and is still there, just treated as though it doesn't exist.
#[test]
fn divine_smite_exiles_black_and_phases_out_the_rest() {
    let mut g = main_phase(2);
    let black = g.add_card_to_battlefield(1, catalog::eyeblight_assassin());
    let red = g.add_card_to_battlefield(1, catalog::velukan_dragon());
    for target in [black, red] {
        let smite = g.add_card_to_hand(0, catalog::divine_smite());
        flood(&mut g, 0);
        cast_as(&mut g, 0, smite, Some(Target::Permanent(target))).expect("cast");
    }
    assert!(g.exile.iter().any(|c| c.id == black), "black: exiled");
    assert!(!g.exile.iter().any(|c| c.id == red), "red: phased out, not exiled");
    assert!(g.battlefield_find(red).is_none(), "a phased-out permanent is treated as though it doesn't exist");
}

/// Pack's Disdain counts permanents of the type chosen as it resolves.
#[test]
fn packs_disdain_scales_with_the_chosen_type() {
    let mut g = main_phase(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::lys_alana_bowmaster());
    }
    let dragon = g.add_card_to_battlefield(1, catalog::velukan_dragon());
    let spell = g.add_card_to_hand(0, catalog::packs_disdain());
    flood(&mut g, 0);
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::CreatureType(crabomination::card::CreatureType::Elf),
    ]));
    cast_as(&mut g, 0, spell, Some(Target::Permanent(dragon))).expect("cast");
    let cp = g.computed_permanent(dragon).expect("5/5 survives -3/-3");
    assert_eq!((cp.power, cp.toughness), (2, 2), "three Elves");
}

/// Guardians of Koilos returns the historic permanent to its OWNER's hand:
/// a borrowed artifact goes home.
#[test]
fn guardians_of_koilos_returns_to_the_owners_hand() {
    let mut g = main_phase(2);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let steal = crabomination::effect::Effect::GainControl {
        what: crabomination::effect::Selector::ExactObjects(vec![ring]),
        to: None,
        duration: crabomination::effect::Duration::Permanent,
    };
    g.resolve_effect(&steal, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0)).unwrap();
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([
        crabomination::decision::DecisionAnswer::Bool(true),
    ]));
    let guardians = g.add_card_to_battlefield(0, catalog::guardians_of_koilos());
    let etb = catalog::guardians_of_koilos().triggered_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_trigger(guardians, 0, Some(Target::Permanent(ring)), 0);
    g.resolve_effect(&etb, &ctx).unwrap();
    assert!(g.players[1].hand.iter().any(|c| c.id == ring), "its owner's hand");
}

/// CR 702.62 — Venser's Diffusion targets "nonland permanent or suspended
/// card": a suspended card in exile returns to its owner's hand.
#[test]
fn cr_702_62_vensers_diffusion_returns_a_suspended_card() {
    let mut g = main_phase(2);
    let watcher = g.add_card_to_hand(1, catalog::watcher_of_hours());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.active_player_idx = 1;
    g.perform_action(GameAction::Suspend { card_id: watcher }).expect("suspend");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == watcher), "suspended");
    let vd = g.add_card_to_hand(0, catalog::vensers_diffusion());
    flood(&mut g, 0);
    cast_as(&mut g, 0, vd, Some(Target::Permanent(watcher))).expect("cast at the suspended card");
    assert!(g.players[1].hand.iter().any(|c| c.id == watcher), "back in its owner's hand");
}

/// Moonlit Lamenter's "remove a counter" takes any kind, not only the -1/-1
/// counter it enters with.
#[test]
fn moonlit_lamenter_pays_with_any_kind_of_counter() {
    use crabomination::card::CounterType;
    let mut g = main_phase(2);
    let lamenter = g.add_card_to_battlefield(0, catalog::moonlit_lamenter());
    let card = g.battlefield_find_mut(lamenter).unwrap();
    card.counters.clear();
    card.add_counters(CounterType::Oil, 1);
    g.add_card_to_library(0, catalog::island());
    flood(&mut g, 0);
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateAbility { card_id: lamenter, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
        .expect("{1}{W}, remove the oil counter");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1);
    assert_eq!(g.battlefield_find(lamenter).unwrap().counter_count(CounterType::Oil), 0);
}
