//! The last Commander-legal cards of TRK / TRC (`decks::trek_singles10`) and
//! MSH / MSC / HOB (`decks::marvel_singles`).

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[seat].mana_pool.add(c, 3);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast_action(id: CardId, targets: &[Target], mode: Option<usize>) -> GameAction {
    GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode,
        x_value: None,
    }
}

/// Cast `def` from seat 0's hand with a full pool and resolve everything.
fn cast(g: &mut GameState, def: crabomination::card::CardDefinition, targets: &[Target], mode: Option<usize>) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(cast_action(id, targets, mode)).expect(name);
    drain_stack(g);
    id
}

fn activate(g: &mut GameState, id: CardId, idx: usize, target: Option<Target>) {
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: idx,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("activate");
    drain_stack(g);
}

fn run(g: &mut GameState, source: CardId, fx: &Effect) {
    let ctx = EffectContext::for_ability(source, 0, None);
    let ev = g.resolve_effect(fx, &ctx).expect("effect");
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn named(g: &GameState, seat: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).map(|c| c.id).collect()
}

fn to_combat(g: &mut GameState) {
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    while g.step != TurnStep::BeginCombat {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(g);
}

/// Alien Invasion: the token carries a counter per invasion counter already
/// there, then the enchantment gets one more.
#[test]
fn alien_invasion_grows_each_combat() {
    let mut g = pod(3);
    let inv = ready(&mut g, 0, catalog::alien_invasion());
    for want in 0..3 {
        to_combat(&mut g);
        let newest = *named(&g, 0, "Alien").last().unwrap();
        let t = g.battlefield_find(newest).unwrap();
        assert_eq!(t.counter_count(CounterType::PlusOnePlusOne), want);
        assert_eq!(g.battlefield_find(inv).unwrap().counter_count(CounterType::Invasion), want + 1);
    }
}

/// Live Long and Prosper (CR 701.10d): 13 life doubles to 26, the hand doubles,
/// and cleanup discards nothing.
#[test]
fn live_long_and_prosper_doubles_and_keeps_the_hand() {
    let mut g = pod(3);
    g.players[0].life = 13;
    for _ in 0..5 {
        g.add_card_to_hand(0, catalog::island());
    }
    cast(&mut g, catalog::live_long_and_prosper(), &[], None);
    assert_eq!((g.players[0].life, g.players[0].hand.len()), (26, 10));
    g.do_cleanup(&mut Vec::new());
    assert_eq!(g.players[0].hand.len(), 10, "no maximum hand size");
}

/// Rules of Acquisition: "that opponent" is who controlled the permanent before
/// it changed hands; the giving mode draws only if they gained it.
#[test]
fn rules_of_acquisition_pays_for_what_changes_hands() {
    let mut g = pod(3);
    let ring = ready(&mut g, 2, catalog::sol_ring());
    let hands: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
    cast(&mut g, catalog::rules_of_acquisition(), &[Target::Permanent(ring)], Some(0));
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
    assert_eq!(g.players[2].hand.len(), hands[2] + 3, "the Ring's old controller draws");
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (hands[0], hands[1]));

    let mut g = pod(3);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::rules_of_acquisition(), &[Target::Player(1), Target::Permanent(ring)], Some(1));
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 1);
    assert_eq!(g.players[0].hand.len(), 3);
}

/// Mirror Universe Intrusion: unkicked copies the target; kicked (CR 702.33)
/// it targets an opponent and copies each creature that player controls.
#[test]
fn mirror_universe_intrusion_copies_one_or_all_of_one_opponents() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 2, catalog::hill_giant());
    cast(&mut g, catalog::mirror_universe_intrusion(), &[Target::Permanent(bear)], None);
    let copy = named(&g, 0, "Grizzly Bears");
    assert_eq!(copy.len(), 1);
    assert!(g.computed_permanent(copy[0]).unwrap().keywords().contains(&Keyword::Menace));

    let kicked = g.add_card_to_hand(0, catalog::mirror_universe_intrusion());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: kicked,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked");
    drain_stack(&mut g);
    assert_eq!(named(&g, 0, "Grizzly Bears").len(), 2);
    assert_eq!(named(&g, 0, "Hill Giant").len(), 1, "seat 1's Giant, not seat 2's");
}

/// Worlds Within Worlds: the exiled cards return to hand only after everyone
/// has put creatures in, so the swept Bears can't come straight back.
#[test]
fn worlds_within_worlds_swaps_board_and_hands() {
    let mut g = pod(3);
    let swept = ready(&mut g, 1, catalog::grizzly_bears());
    let held = g.add_card_to_hand(1, catalog::hill_giant());
    let mine = g.add_card_to_hand(0, catalog::hill_giant());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![mine]), DecisionAnswer::Cards(vec![held])]));
    let spell = cast(&mut g, catalog::worlds_within_worlds(), &[], None);
    assert!(g.battlefield_find(mine).is_some() && g.battlefield_find(held).is_some());
    assert!(g.battlefield_find(swept).is_none());
    assert!(g.players[1].hand.iter().any(|c| c.id == swept));
    assert!(g.exile.iter().any(|c| c.id == spell), "exiles itself");
}

/// Voracious Brood (CR 603.2c): two creature cards milled at once are one
/// trigger for two counters; the Island among them counts for nothing.
#[test]
fn voracious_brood_counts_the_batch() {
    let mut g = pod(3);
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let brood = cast(&mut g, catalog::voracious_brood(), &[], None);
    let count = |g: &GameState| g.battlefield_find(brood).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!(count(&g), 1);
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.players[0].library.rotate_right(1);
    }
    run(&mut g, brood, &Effect::Mill { who: Selector::You, amount: Value::Const(3) });
    assert_eq!(count(&g), 3);
}

/// Holo-Engineer (CR 614.1a): every token is an Illusion instead, noncreature
/// ones included, keeping "tapped"; an opponent's token is untouched.
#[test]
fn cr_614_1a_holo_engineer_turns_every_token_into_an_illusion() {
    let mut g = pod(3);
    let eng = ready(&mut g, 0, catalog::holo_engineer());
    run(&mut g, eng, &crabomination::effect::shortcut::mint_tapped_treasures(2));
    let holos = named(&g, 0, "Illusion");
    assert_eq!(holos.len(), 2);
    assert!(named(&g, 0, "Treasure").is_empty());
    for id in holos {
        let c = g.battlefield_find(id).unwrap();
        assert!(c.tapped);
        assert_eq!((c.definition.power, c.definition.activated_abilities.len()), (3, 0));
    }
    let other = ready(&mut g, 1, catalog::sol_ring());
    let ctx = EffectContext::for_ability(other, 1, None);
    g.resolve_effect(&crabomination::effect::shortcut::mint_treasures(1), &ctx).unwrap();
    assert_eq!(named(&g, 1, "Treasure").len(), 1);
}

/// Vulcan Mind-Meld: one card of mine goes to the target opponent, two of
/// theirs to me; the third seat is untouched.
#[test]
fn vulcan_mind_meld_trades_library_tops() {
    let mut g = pod(3);
    let mine = g.players[0].library[0].id;
    let theirs = [g.players[1].library[0].id, g.players[1].library[1].id];
    cast(&mut g, catalog::vulcan_mind_meld(), &[Target::Player(1)], None);
    let holder = |id: CardId| {
        let c = g.exile.iter().find(|c| c.id == id).expect("exiled");
        assert!(c.face_down);
        c.may_play_until.expect("playable").player
    };
    assert_eq!(holder(mine), 1);
    assert_eq!(theirs.map(holder), [0, 0]);
    assert_eq!(g.players[2].library.len(), 10);
}

/// First Contact gains 2 only as the first spell of the game (its own cast
/// doesn't disqualify it), and not when the same card is cast again.
#[test]
fn first_contact_gains_life_as_the_first_spell_only() {
    let mut g = pod(2);
    let life = g.players[0].life;
    let fc = cast(&mut g, catalog::first_contact(), &[], None);
    assert_eq!(g.players[0].life, life + 2);
    let i = g.players[0].graveyard.iter().position(|c| c.id == fc).unwrap();
    let card = g.players[0].graveyard.remove(i);
    g.players[0].hand.push(card);
    flood(&mut g, 0);
    g.perform_action(cast_action(fc, &[], None)).expect("recast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 2, "the second cast is not the first spell");
}

/// Infinite Diversity: X is the creature types among non-Borg creatures (Bear
/// here; the Borg adds none), one free Bolt copy each.
#[test]
fn infinite_diversity_casts_a_copy_per_creature_type() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::hill_giant());
    ready(&mut g, 0, catalog::tenacious_drone());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
    let before: i32 = g.players.iter().map(|p| p.life).sum();
    let id = cast(&mut g, catalog::infinite_diversity(), &[Target::Permanent(bolt)], None);
    let lost = before - g.players.iter().map(|p| p.life).sum::<i32>();
    let burned = g.battlefield.iter().map(|c| c.damage as i32).sum::<i32>();
    let died = g.players.iter().flat_map(|p| p.graveyard.iter()).filter(|c| c.definition.is_creature()).count() as i32;
    assert_eq!(lost + burned + 3 * died, 6, "two Bolts, whatever they hit");
    assert!(g.exile.iter().any(|c| c.id == id) && g.exile.iter().any(|c| c.id == bolt));
}

/// The City on the Edge of Forever: chapter I phases out every artifact and
/// creature, and nothing phases in while its Human lives (CR 702.26).
#[test]
fn city_on_the_edge_holds_the_board_out_of_time() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    cast(&mut g, catalog::the_city_on_the_edge_of_forever(), &[], None);
    assert!(g.battlefield_find(bear).is_none() && g.battlefield_find(ring).is_none());
    let human = named(&g, 0, "Human")[0];
    g.active_player_idx = 0;
    g.do_untap();
    assert!(g.battlefield_find(bear).is_none(), "the Human holds it out");
    let ctx = EffectContext::for_ability(human, 0, None);
    g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.do_untap();
    assert!(g.battlefield_find(bear).is_some());
}

/// All Good Things... chapter IV: no exiled cards share vacuously (its ruling),
/// a land and a creature share nothing, two creatures do.
#[test]
fn all_good_things_checks_a_shared_card_type() {
    let gains = |defs: Vec<crabomination::card::CardDefinition>| {
        let mut g = pod(2);
        let saga = ready(&mut g, 0, catalog::all_good_things());
        for d in defs {
            let id = g.add_card_to_hand(0, d);
            let fx = Effect::ExileFromHandLinked { who: Selector::You, amount: Value::ONE };
            run(&mut g, saga, &fx);
            assert!(g.exile.iter().any(|c| c.id == id && c.exiled_with == Some(saga)));
        }
        let chapter = g.battlefield_find(saga).unwrap().definition.saga_chapters[3].1.clone();
        let life = g.players[0].life;
        run(&mut g, saga, &chapter);
        g.players[0].life - life
    };
    assert_eq!(gains(vec![]), 10);
    assert_eq!(gains(vec![catalog::grizzly_bears(), catalog::island()]), 0);
    assert_eq!(gains(vec![catalog::grizzly_bears(), catalog::hill_giant()]), 10);
}

/// De-evolve: a -4/-0 Salamander that can't block; threshold exiles it at any
/// player's upkeep.
#[test]
fn de_evolve_makes_a_salamander_and_exiles_at_threshold() {
    let mut g = pod(3);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::de_evolve(), &[Target::Permanent(giant)], None);
    let cp = g.computed_permanent(giant).unwrap();
    assert_eq!((cp.power, cp.toughness), (-1, 3));
    assert_eq!(cp.subtypes().creature_types, [CreatureType::Salamander]);
    assert!(cp.keywords().contains(&Keyword::CantBlock));
    drop(cp);
    g.active_player_idx = 2;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.battlefield_find(giant).is_some(), "no threshold yet");
    for _ in 0..7 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == giant));
}

/// Species 8472: an opponent's artifact can't target it with an ability; its
/// controller's can, and so can an opponent's spell.
#[test]
fn species_8472_shrugs_off_opposing_artifact_abilities() {
    let mut g = pod(2);
    let species = ready(&mut g, 0, catalog::species_8472());
    let shoot = |g: &mut GameState, seat: usize| {
        let rod = ready(g, seat, catalog::rod_of_ruin());
        flood(g, seat);
        g.priority.player_with_priority = seat;
        g.would_accept(GameAction::ActivateAbility {
            card_id: rod,
            ability_index: 0,
            target: Some(Target::Permanent(species)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
    };
    assert!(!shoot(&mut g, 1));
    assert!(shoot(&mut g, 0));
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    assert!(g.would_accept(cast_action(bolt, &[Target::Permanent(species)], None)), "a spell still can");
}

/// MACO Strike Team: an opponent's Bolt at another creature of yours makes a
/// tapped Officer; your own spell does not.
#[test]
fn maco_strike_team_answers_opposing_targets() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::maco_strike_team());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    cast(&mut g, catalog::giant_growth(), &[Target::Permanent(giant)], None);
    assert!(named(&g, 0, "Officer").is_empty());
    let bolt = g.add_card_to_hand(2, catalog::lightning_bolt());
    flood(&mut g, 2);
    g.priority.player_with_priority = 2;
    g.perform_action(cast_action(bolt, &[Target::Permanent(giant)], None)).expect("bolt");
    drain_stack(&mut g);
    let officers = named(&g, 0, "Officer");
    assert_eq!(officers.len(), 1);
    assert!(g.battlefield_find(officers[0]).unwrap().tapped);
}

/// Combadge: the copy is a token, and the attacker is unblockable only beside
/// another Communicator carrier.
#[test]
fn combadge_needs_a_second_carrier() {
    let mut g = pod(2);
    cast(&mut g, catalog::combadge(), &[], None);
    let badges = named(&g, 0, "Combadge");
    assert_eq!(badges.len(), 2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    let attack = |g: &mut GameState| {
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Player(1) }]))
            .expect("attack");
        drain_stack(g);
        g.computed_permanent(a).unwrap().keywords().contains(&Keyword::Unblockable)
    };
    g.battlefield_find_mut(badges[0]).unwrap().attached_to = Some(a);
    assert!(!attack(&mut g.clone()));
    g.battlefield_find_mut(badges[1]).unwrap().attached_to = Some(b);
    assert!(attack(&mut g));
}

/// Eagle's Rescue comes back from the graveyard only onto a small creature.
#[test]
fn eagles_rescue_returns_to_a_small_creature() {
    let mut g = pod(2);
    let small = ready(&mut g, 0, catalog::tenacious_drone());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let aura = g.add_card_to_graveyard(0, catalog::eagles_rescue());
    flood(&mut g, 0);
    let to = |t: CardId| GameAction::ActivateAbility {
        card_id: aura,
        ability_index: 0,
        target: Some(Target::Permanent(t)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    assert!(!g.would_accept(to(small)), "power 2");
    g.perform_action(to(elf)).expect("return");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(elf));
    assert_eq!(g.computed_permanent(elf).unwrap().power, 3);
}

/// The Holodeck: one permanent card a turn from the graveyard, land or spell;
/// an instant never, and the permanent keeps no rider (CR 400.7).
#[test]
fn the_holodeck_replays_one_permanent_a_turn() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_holodeck());
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let land = g.add_card_to_graveyard(0, catalog::forest());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    flood(&mut g, 0);
    assert!(!g.would_accept(cast_action(bolt, &[Target::Player(1)], None)));
    assert!(g.would_accept(GameAction::PlayLandFromGraveyard(land)));
    g.perform_action(cast_action(bear, &[], None)).expect("recast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some());
    assert!(!g.would_accept(GameAction::PlayLandFromGraveyard(land)), "once a turn");
    let life = g.players[0].life;
    let ctx = EffectContext::for_ability(bear, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear) && g.players[0].life == life);
}

/// Virtual Assistant watches teamwork, not a mana kicker or a plain cast.
#[test]
fn virtual_assistant_rewards_teamwork() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::virtual_assistant());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    cast(&mut g, catalog::go_nuts(), &[Target::Permanent(giant)], Some(0));
    assert!(named(&g, 0, "Robot Hero").is_empty());
    let nuts = g.add_card_to_hand(0, catalog::go_nuts());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: nuts,
        target: Some(Target::Permanent(giant)),
        additional_targets: vec![],
        mode: Some(0),
        x_value: None,
    })
    .expect("teamwork");
    drain_stack(&mut g);
    assert_eq!(named(&g, 0, "Robot Hero").len(), 1);
}

/// Cantankerous Captain: the +1/+0 counts toward the total of 8.
#[test]
fn cantankerous_captain_counts_its_own_pump() {
    for (extra, menace) in [(catalog::hill_giant(), false), (catalog::craw_wurm(), true)] {
        let mut g = pod(2);
        let cap = ready(&mut g, 0, catalog::cantankerous_captain());
        ready(&mut g, 0, extra);
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Permanent(cap))]));
        to_combat(&mut g);
        let got = g
            .battlefield
            .iter()
            .filter(|c| c.controller == 0)
            .any(|c| g.computed_permanent(c.id).unwrap().keywords().contains(&Keyword::Menace));
        assert_eq!(got, menace);
    }
}

/// Gaseous Anomaly leaves a tapped Planet that makes any color.
#[test]
fn gaseous_anomaly_becomes_a_planet() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::gaseous_anomaly());
    flood(&mut g, 0);
    let hand = g.players[0].hand.len();
    activate(&mut g, land, 1, None);
    assert_eq!(g.players[0].hand.len(), hand + 2);
    let planet = named(&g, 0, "New Planet")[0];
    let c = g.battlefield_find(planet).unwrap();
    assert!(c.tapped && c.definition.is_land() && c.definition.activated_abilities.len() == 1);
}

/// Temporal Conqueror returns a land already in the graveyard, and makes a
/// Treasure when three spells are milled into an empty one.
#[test]
fn temporal_conqueror_finds_a_land_or_a_treasure() {
    let mut g = pod(2);
    let hand = g.players[0].hand.len();
    cast(&mut g, catalog::temporal_conqueror(), &[], None);
    assert_eq!((g.players[0].hand.len(), named(&g, 0, "Treasure").len()), (hand + 1, 0));
    let mut g = pod(2);
    g.players[0].library.clear();
    cast(&mut g, catalog::temporal_conqueror(), &[], None);
    assert_eq!(named(&g, 0, "Treasure").len(), 1);
}

/// Common Goal: both chosen creatures hit the one opposing target.
#[test]
fn common_goal_teams_up() {
    let mut g = pod(3);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    let wurm = ready(&mut g, 2, catalog::craw_wurm());
    cast(&mut g, catalog::common_goal(), &[Target::Permanent(wurm), Target::Permanent(a), Target::Permanent(b)], None);
    assert!(g.battlefield_find(wurm).is_none(), "2 + 3 kills the 6/4");
}

/// Discounts: Guidance Failure at an attacker, Truck Toss beside a Vehicle,
/// Ravenous Cosmozoan per noncreature nonland card in the graveyard.
#[test]
fn discounts_apply_only_under_their_condition() {
    let pays = |g: &mut GameState, id: CardId, t: &[Target], generic: u32, color: Color, pips: u32| {
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(color, pips);
        g.players[0].mana_pool.add_colorless(generic);
        g.would_accept(cast_action(id, t, None))
    };
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let fail = g.add_card_to_hand(0, catalog::guidance_failure());
    let t = [Target::Permanent(giant)];
    assert!(!pays(&mut g, fail, &t, 2, Color::Blue, 1));
    assert!(pays(&mut g, fail, &t, 3, Color::Blue, 1));
    g.attacking.push(Attack { attacker: giant, target: AttackTarget::Player(0) });
    assert!(pays(&mut g, fail, &t, 2, Color::Blue, 1));

    let mut g = pod(2);
    let toss = g.add_card_to_hand(0, catalog::truck_toss());
    let t = [Target::Player(1)];
    assert!(!pays(&mut g, toss, &t, 0, Color::Red, 2));
    ready(&mut g, 0, catalog::big_wheel());
    assert!(pays(&mut g, toss, &t, 0, Color::Red, 2));

    let mut g = pod(2);
    let coz = g.add_card_to_hand(0, catalog::ravenous_cosmozoan());
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::island());
    assert!(!pays(&mut g, coz, &[], 3, Color::Red, 1));
    assert!(pays(&mut g, coz, &[], 4, Color::Red, 1));
}

/// Secure Detention stops mana abilities too (CR 602.5).
#[test]
fn secure_detention_silences_a_mana_rock() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let tap = GameAction::ActivateAbility {
        card_id: ring,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    cast(&mut g, catalog::secure_detention(), &[Target::Permanent(ring)], None);
    assert_eq!(named(&g, 0, "Soldier").len(), 1);
    g.priority.player_with_priority = 1;
    assert!(!g.would_accept(tap));
}

/// Starfleet Spanner Jockey attacks once a noncreature spell was cast.
#[test]
fn spanner_jockey_attacks_after_a_noncreature_spell() {
    let mut g = pod(2);
    let jockey = ready(&mut g, 0, catalog::starfleet_spanner_jockey());
    let swing = GameAction::DeclareAttackers(vec![Attack { attacker: jockey, target: AttackTarget::Player(1) }]);
    let can = |g: &GameState| {
        let mut g = g.clone();
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.would_accept(swing.clone())
    };
    cast(&mut g, catalog::grizzly_bears(), &[], None);
    assert!(!can(&g));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)], None);
    assert!(can(&g));
}

/// Andromedan Automatons fetches every other copy at once.
#[test]
fn andromedan_automatons_fetches_the_rest() {
    let mut g = pod(2);
    let ids: Vec<CardId> = (0..2).map(|_| g.add_card_to_library(0, catalog::andromedan_automatons())).collect();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Cards(ids.clone())]));
    cast(&mut g, catalog::andromedan_automatons(), &[], None);
    assert!(ids.iter().all(|id| g.players[0].hand.iter().any(|c| c.id == *id)));
}
