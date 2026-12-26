//! `decks::playtest_{j,k}` — Contraptions, and the Riggers that put them together (`game/contraptions.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{GameAction, GameState, Target, TurnStep, drain_stack};

use super::cmdr_kit::*;

/// On to `seat`'s next upkeep, by the turn structure: the crank is a turn-based action.
fn upkeep(g: &mut GameState, seat: usize) {
    let n = g.players.len();
    g.active_player_idx = (seat + n - 1) % n;
    g.priority.player_with_priority = g.active_player_idx;
    g.step = TurnStep::End;
    until(g, seat, TurnStep::Upkeep);
}

/// `defs` on top of seat 0's Contraption deck, first one first.
fn deck(g: &mut GameState, defs: Vec<CardDefinition>) -> Vec<CardId> {
    g.seat_contraption_deck(0, defs)
}

fn sprocket(g: &GameState, id: CardId) -> u8 {
    g.battlefield_find(id).expect("assembled").sprocket
}

fn faces(g: &mut GameState, rolls: &[u8]) {
    script(g, rolls.iter().map(|&f| DecisionAnswer::DieRoll(f)));
}

/// Back to seat 0's main phase.
fn main_phase(g: &mut GameState) {
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
}

/// Seat 0 has `def` on its next sprocket and cranks it.
fn cranked(g: &mut GameState, def: CardDefinition) -> CardId {
    main_phase(g);
    g.players[0].crank_sprocket = 0;
    let id = deck(g, vec![def])[0];
    let rigger = hand(g, 0, catalog::wrench_rigger());
    assert!(cast_x(g, rigger, &[], None, None));
    drain_stack(g);
    assert_eq!(sprocket(g, id), 1, "a headless seat takes the soonest sprocket");
    upkeep(g, 0);
    id
}

#[test]
fn the_crank_counter_goes_round_the_three_sprockets() {
    let mut g = pod(2);
    let ids = deck(&mut g, vec![catalog::division_table(), catalog::division_table(), catalog::sap_sucker()]);
    // Sprocket 1, then (as listed: 1, 2, 3) sprocket 2.
    script(&mut g, [0, 1].map(DecisionAnswer::Amount));
    cast(&mut g, catalog::work_a_double(), &[]);
    drain_stack(&mut g);
    assert_eq!((sprocket(&g, ids[0]), sprocket(&g, ids[1])), (1, 2));
    assert_eq!(g.players[0].contraption_deck.len(), 1);
    let was = life(&g, 1);
    for (turn, lost) in [(1, 2), (2, 4), (3, 4), (4, 6)] {
        script(&mut g, [DecisionAnswer::Cards(ids.clone())]);
        upkeep(&mut g, 0);
        assert_eq!(g.players[0].crank_sprocket, (turn - 1) % 3 + 1);
        drain_stack(&mut g);
        assert_eq!(was - life(&g, 1), lost, "turn {turn}");
    }
    // An opponent's upkeep moves nothing.
    upkeep(&mut g, 1);
    assert_eq!(g.players[0].crank_sprocket, 1);
}

#[test]
fn cranking_is_optional_and_a_person_is_asked() {
    let mut g = pod(2);
    let ids = deck(&mut g, vec![catalog::division_table()]);
    let was = life(&g, 1);
    cast(&mut g, catalog::work_a_double(), &[]);
    drain_stack(&mut g);
    g.players[0].wants_ui = true;
    upkeep(&mut g, 0);
    assert!(g.pending_decision.is_some(), "crank which?");
    let mut declined = g.clone();
    declined.submit_decision(DecisionAnswer::Cards(vec![])).expect("none is an answer");
    assert_eq!(declined.players[0].crank_sprocket, 1, "the counter moved all the same");
    drain_stack(&mut declined);
    assert_eq!(life(&declined, 1), was);
    g.submit_decision(DecisionAnswer::Cards(ids)).expect("crank it");
    assert_eq!(g.players[0].crank_sprocket, 1);
    if g.pending_decision.is_some() {
        g.submit_decision(DecisionAnswer::Target(Target::Player(1))).expect("aim it");
    }
    g.players[0].wants_ui = false;
    drain_stack(&mut g);
    assert_eq!(was - life(&g, 1), 2);
}

#[test]
fn a_person_puts_each_contraption_on_a_sprocket() {
    let mut g = pod(2);
    let ids = deck(&mut g, vec![catalog::arms_depot(), catalog::auto_key(), catalog::sap_sucker()]);
    g.players[0].wants_ui = true;
    let spell = hand(&mut g, 0, catalog::work_a_double());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    // Listed soonest first: 1, 2, 3.
    g.submit_decision(DecisionAnswer::Amount(2)).unwrap();
    g.submit_decision(DecisionAnswer::Amount(1)).unwrap();
    assert!(g.pending_decision.is_none());
    assert_eq!((sprocket(&g, ids[0]), sprocket(&g, ids[1])), (3, 2));
    assert_eq!(g.players[0].contraption_deck.len(), 1);
}

#[test]
fn a_contraption_leaves_for_the_scrapyard_but_exile_takes_it() {
    let mut g = pod(2);
    let gone = ready(&mut g, 0, catalog::sap_sucker());
    let bounced = ready(&mut g, 0, catalog::auto_key());
    let taken = ready(&mut g, 0, catalog::arms_depot());
    destroy(&mut g, gone);
    cast(&mut g, catalog::boomerang(), &[perm(bounced)]);
    drain_stack(&mut g);
    cast(&mut g, catalog::vindicate(), &[perm(taken)]);
    drain_stack(&mut g);
    assert_eq!(g.players[0].scrapyard.iter().map(|c| c.id).collect::<Vec<_>>(), [gone, bounced, taken]);
    assert!(!in_graveyard(&g, 0, gone) && !in_hand(&g, 0, bounced));
    let exile = ready(&mut g, 0, catalog::sap_sucker());
    cast(&mut g, catalog::scour_from_existence(), &[perm(exile)]);
    drain_stack(&mut g);
    assert!(exiled(&g, exile));
}

/// Its second line was missing: "If a Rigger you control would assemble a Contraption, it assembles two instead."
#[test]
fn steamflogger_boss_doubles_what_riggers_assemble() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::steamflogger_boss());
    deck(&mut g, vec![catalog::sap_sucker(); 7]);
    cast(&mut g, catalog::wrench_rigger(), &[]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 2);
    // A sorcery's assembling is no Rigger's.
    cast(&mut g, catalog::work_a_double(), &[]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 4);
    ready(&mut g, 0, catalog::steamflogger_boss());
    cast(&mut g, catalog::joyride_rigger(), &[]);
    drain_stack(&mut g);
    assert_eq!((named(&g, "Sap Sucker"), g.players[0].contraption_deck.len()), (7, 0), "four, of the three left");
}

#[test]
fn what_enters_to_assemble() {
    let table: [(fn() -> CardDefinition, usize); 4] = [
        (catalog::wrench_rigger, 1),
        (catalog::joyride_rigger, 1),
        (catalog::steady_handed_mook, 1),
        (catalog::crafty_octopus, 1),
    ];
    for (card, built) in table {
        let mut g = pod(2);
        deck(&mut g, vec![catalog::sap_sucker(); 4]);
        cast(&mut g, card(), &[]);
        drain_stack(&mut g);
        assert_eq!(named(&g, "Sap Sucker"), built, "{}", card().name);
    }
    let mut g = pod(2);
    deck(&mut g, vec![catalog::sap_sucker(); 9]);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sundering_fork());
    }
    cast(&mut g, catalog::steamflogger_of_the_month(), &[]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 2, "one for each you control");
    let x = hand(&mut g, 0, catalog::incite_insight());
    assert!(cast_x(&mut g, x, &[], Some(3), None));
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 5);
    let temp = ready(&mut g, 0, catalog::steamflogger_temp());
    assert!(activate(&mut g, temp, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((named(&g, "Sap Sucker"), tapped(&g, temp)), (6, true));
}

#[test]
fn garbage_elemental_is_thrown_out() {
    let mut g = pod(2);
    let bolt = on_top(&mut g, 0, catalog::shock());
    script(&mut g, [yes(), DecisionAnswer::DieRoll(5)]);
    cast(&mut g, catalog::garbage_elemental(), &[]);
    drain_stack(&mut g);
    assert!(!g.players[0].library.iter().any(|c| c.id == bolt), "cascaded into");
    assert!(life(&g, 1) <= 15);
}

#[test]
fn spells_that_assemble() {
    let mut g = pod(2);
    deck(&mut g, vec![catalog::sap_sucker(); 9]);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::first_pick(), &[perm(ring)]);
    drain_stack(&mut g);
    cast(&mut g, catalog::finders_keepers(), &[perm(bear)]);
    drain_stack(&mut g);
    assert_eq!((on_board(&g, ring), on_board(&g, bear), named(&g, "Sap Sucker")), (false, false, 2));
    faces(&mut g, &[4]);
    cast(&mut g, catalog::steamfloggery(), &[]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 6);
    let upgrade = hand(&mut g, 0, catalog::midlife_upgrade());
    assert!(cast_x(&mut g, upgrade, &[], Some(2), None));
    drain_stack(&mut g);
    assert_eq!((named(&g, "Sap Sucker"), g.players[0].scrapyard.len()), (7, 2), "two scrapped, three built");
}

#[test]
fn spell_suck_counters_and_builds() {
    let mut g = pod(2);
    deck(&mut g, vec![catalog::sap_sucker()]);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    let suck = hand(&mut g, 0, catalog::spell_suck());
    flood(&mut g, 0);
    for (card_id, target) in [(bolt, Target::Player(1)), (suck, perm(bolt))] {
        g.perform_action(GameAction::CastSpell { card_id, target: Some(target), additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
    }
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), named(&g, "Sap Sucker")), (20, 1));
}

#[test]
fn scrap_and_build() {
    for (card, grown) in [(catalog::chipper_chopper as fn() -> CardDefinition, (3, 3)), (catalog::riveting_rigger, (4, 4))] {
        let mut g = pod(2);
        deck(&mut g, vec![catalog::arms_depot()]);
        let ring = ready(&mut g, 0, catalog::sol_ring());
        script(&mut g, [yes(), DecisionAnswer::Cards(vec![ring])]);
        let id = enters(&mut g, 0, card());
        drain_stack(&mut g);
        assert_eq!((pt(&g, id), on_board(&g, ring), named(&g, "Arms Depot")), (grown, false, 1), "{}", card().name);
    }
    let mut g = pod(2);
    deck(&mut g, vec![catalog::arms_depot()]);
    let toaster = ready(&mut g, 0, catalog::aerial_toastmaster());
    assert!(!activate(&mut g, toaster, 0, &[]), "another artifact to sacrifice");
    ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, toaster, 0, &[]));
    drain_stack(&mut g);
    assert_eq!(named(&g, "Arms Depot"), 1);
}

#[test]
fn jackknight_cheers_a_contraption() {
    let mut g = pod(2);
    deck(&mut g, vec![catalog::arms_depot()]);
    let jack = ready(&mut g, 0, catalog::jackknight());
    cast(&mut g, catalog::sol_ring(), &[]);
    drain_stack(&mut g);
    assert_eq!((pt(&g, jack), has(&g, jack, Keyword::Lifelink)), ((2, 2), false));
    cast(&mut g, catalog::wrench_rigger(), &[]);
    drain_stack(&mut g);
    assert_eq!((pt(&g, jack), has(&g, jack, Keyword::Lifelink)), ((3, 3), true));
}

#[test]
fn the_nanny_and_the_operative_connect() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::arms_depot());
    g.battlefield_find_mut(theirs).unwrap().sprocket = 3;
    let nanny = ready(&mut g, 0, catalog::suspicious_nanny());
    let agent = ready(&mut g, 0, catalog::overt_operative());
    deck(&mut g, vec![catalog::sap_sucker()]);
    assert!(attack_all(&mut g, &[(nanny, 1), (agent, 1)]));
    combat(&mut g);
    drain_stack(&mut g);
    let c = g.battlefield_find(theirs).unwrap();
    assert_eq!((c.controller, c.sprocket, named(&g, "Sap Sucker")), (0, 1, 1));
    // Reassembled, it is cranked at its new controller's upkeep.
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    let counters: u32 = [nanny, agent].iter().map(|&id| count(&g, id, CounterType::PlusOnePlusOne)).sum();
    assert_eq!(counters, 2);
}

#[test]
fn cogmentor_the_clock_and_the_cannon() {
    let mut g = pod(2);
    let depot = ready(&mut g, 0, catalog::arms_depot());
    let mentor = ready(&mut g, 0, catalog::cogmentor());
    // Listed 1, 2, 3: onto the second.
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, mentor, 0, &[perm(depot)]));
    drain_stack(&mut g);
    assert_eq!(sprocket(&g, depot), 2);
    let clock = ready(&mut g, 0, catalog::clock_of_doooooooooooom());
    script(&mut g, []);
    assert!(activate(&mut g, clock, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((g.players[0].crank_sprocket, count(&g, mentor, CounterType::PlusOnePlusOne)), (1, 0), "nothing on sprocket 1");
    g.battlefield_find_mut(clock).unwrap().tapped = false;
    g.decider = Box::new(crabomination::decision::AutoDecider);
    assert!(activate(&mut g, clock, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((g.players[0].crank_sprocket, count(&g, mentor, CounterType::PlusOnePlusOne)), (2, 2));
    let cannon = ready(&mut g, 0, catalog::contraption_cannon());
    let was = life(&g, 1);
    assert!(activate(&mut g, cannon, 0, &[Target::Player(1)]));
    drain_stack(&mut g);
    assert_eq!((was - life(&g, 1), on_board(&g, cannon)), (1, false));
}

#[test]
fn service_rep_pays_for_each_goblin() {
    let mut g = pod(2);
    deck(&mut g, vec![catalog::sap_sucker(); 3]);
    ready(&mut g, 0, catalog::steamflogger_service_rep());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::goblin_piker());
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 1);
    enters(&mut g, 0, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 1, "a Bear is no Goblin");
}

/// Each on a 2/2 of its controller's: what the creature is once cranked.
#[test]
fn contraptions_that_dress_up_a_creature() {
    let table: [(fn() -> CardDefinition, (i32, i32), Option<Keyword>, bool); 12] = [
        (catalog::applied_aeronautics, (3, 2), Some(Keyword::Flying), true),
        (catalog::arms_depot, (4, 4), None, false),
        (catalog::auto_key, (2, 2), None, true),
        (catalog::buzz_buggy, (4, 2), Some(Keyword::Trample), false),
        (catalog::genetic_recombinator, (4, 4), None, false),
        (catalog::goblin_slingshot, (4, 2), Some(Keyword::Trample), false),
        (catalog::inflation_station, (5, 5), None, false),
        (catalog::optical_optimizer, (2, 2), None, true),
        (catalog::quick_stick_lick_trick, (3, 3), Some(Keyword::Lifelink), false),
        (catalog::top_secret_tunnel, (2, 2), Some(Keyword::Unblockable), false),
        (catalog::tread_mill, (3, 4), Some(Keyword::Vigilance), true),
        (catalog::turbo_thwacking_auto_hammer, (2, 2), Some(Keyword::DoubleStrike), false),
    ];
    for (card, size, keyword, artifact) in table {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let id = ready(&mut g, 0, card());
        g.battlefield_find_mut(id).unwrap().sprocket = 1;
        g.players[0].crank_sprocket = 3;
        upkeep(&mut g, 0);
        drain_stack(&mut g);
        let c = g.computed_permanent(bear).unwrap();
        let name = card().name;
        assert_eq!((c.power, c.toughness), size, "{name}");
        assert!(keyword.is_none_or(|k| c.keywords().contains(&k)), "{name}");
        assert_eq!(c.card_types().contains(&CardType::Artifact), artifact, "{name}");
    }
}

#[test]
fn contraptions_that_count_your_side() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    for def in [catalog::accessories_to_murder(), catalog::oaken_power_suit()] {
        cranked(&mut g, def);
    }
    drain_stack(&mut g);
    let grown = pt(&g, bear).0 + pt(&g, wurm).0 - 8;
    assert!(grown > 0, "{grown}");
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sol_ring());
    cranked(&mut g, catalog::rapid_prototyper());
    drain_stack(&mut g);
    let construct = tokens(&g, 0)[0];
    assert_eq!(pt(&g, construct), (2, 2), "the Ring and the Contraption: X is counted first");
    let mut g = pod(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    let was = (g.players[1].library.len(), life(&g, 0));
    cranked(&mut g, catalog::hypnotic_swirly_disc());
    drain_stack(&mut g);
    assert_eq!(was.0 - g.players[1].library.len(), 4, "with the Wrench-Rigger");
    let mut g = pod(2);
    ready(&mut g, 0, catalog::craw_wurm());
    cranked(&mut g, catalog::dogsnail_engine());
    drain_stack(&mut g);
    assert_eq!(life(&g, 0) - was.1, 6);
}

#[test]
fn contraptions_that_make_tokens() {
    for (card, made, kind) in [
        (catalog::dispatch_dispensary as fn() -> CardDefinition, 1, CreatureType::Rogue),
        (catalog::gnomeball_machine, 2, CreatureType::Gnome),
        (catalog::faerie_aerie, 2, CreatureType::Faerie),
    ] {
        let mut g = pod(2);
        cranked(&mut g, card());
        drain_stack(&mut g);
        let t = tokens(&g, 0);
        assert_eq!(t.len(), made, "{}", card().name);
        assert!(g.battlefield_find(t[0]).unwrap().definition.has_creature_type(kind));
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(tokens(&g, 0).is_empty(), kind == CreatureType::Faerie, "exiled at the end step");
    }
}

#[test]
fn contraptions_that_throw_two_dice() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::gift_horse());
    g.battlefield_find_mut(id).unwrap().sprocket = 1;
    g.players[0].crank_sprocket = 3;
    script(&mut g, [DecisionAnswer::Cards(vec![id]), DecisionAnswer::DieRoll(6), DecisionAnswer::DieRoll(2)]);
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 4);
    for (card, hurt) in [(catalog::boomflinger as fn() -> CardDefinition, 5), (catalog::hard_hat_area, 0)] {
        let mut g = pod(2);
        deck(&mut g, vec![catalog::sap_sucker(); 9]);
        let id = ready(&mut g, 0, card());
        g.battlefield_find_mut(id).unwrap().sprocket = 1;
        g.players[0].crank_sprocket = 3;
        script(&mut g, [DecisionAnswer::Cards(vec![id]), DecisionAnswer::DieRoll(1), DecisionAnswer::DieRoll(6)]);
        upkeep(&mut g, 0);
        drain_stack(&mut g);
        assert_eq!((20 - life(&g, 1), named(&g, "Sap Sucker")), (hurt, 5 - hurt as usize), "{}", card().name);
    }
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = ready(&mut g, 0, catalog::thud_for_duds());
    g.battlefield_find_mut(id).unwrap().sprocket = 1;
    g.players[0].crank_sprocket = 3;
    script(&mut g, [DecisionAnswer::Cards(vec![id]), DecisionAnswer::DieRoll(4), DecisionAnswer::DieRoll(4)]);
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert!(on_board(&g, bear), "no difference, no damage");
}

#[test]
fn contraptions_that_work_on_the_other_side() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    cranked(&mut g, catalog::sundering_fork());
    drain_stack(&mut g);
    assert!(!on_board(&g, ring));
    for card in [catalog::jamming_device as fn() -> CardDefinition, catalog::mandatory_friendship_shackles, catalog::guest_list] {
        let mut g = pod(2);
        bury(&mut g, 1, catalog::craw_wurm());
        let elf = ready(&mut g, 1, catalog::llanowar_elves());
        cranked(&mut g, card());
        drain_stack(&mut g);
        assert!(!on_board(&g, elf), "{}", card().name);
    }
    let mut g = pod(2);
    let held = hand(&mut g, 1, catalog::craw_wurm());
    cranked(&mut g, catalog::insufferable_syphon());
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, held));
    cranked(&mut g, catalog::pet_project());
    g.players[0].crank_sprocket = 3;
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(held).map(|c| c.controller), Some(0));
}

#[test]
fn neural_network_needs_a_full_graveyard() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = cranked(&mut g, catalog::neural_network());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1, "power 2, no creature cards");
    for _ in 0..2 {
        bury(&mut g, 1, catalog::craw_wurm());
    }
    g.battlefield_find_mut(id).unwrap().sprocket = 1;
    g.players[0].crank_sprocket = 3;
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!((g.battlefield_find(bear).unwrap().controller, tapped(&g, bear), has(&g, bear, Keyword::Haste)), (0, false, true));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

#[test]
fn contraptions_that_dig() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    cranked(&mut g, catalog::refibrillator());
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, wurm));
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    cranked(&mut g, catalog::lackey_recycler());
    g.players[0].crank_sprocket = 3;
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert!(g.players[0].library.first().is_some_and(|c| c.id == bear) || in_hand(&g, 0, bear));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sol_ring());
    let held = cards(&g, 0);
    cranked(&mut g, catalog::record_store());
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn borrowed_abilities_and_borrowed_shapes() {
    // Optical Optimizer: the creature taps to draw this turn only.
    let mut g = pod(2);
    cranked(&mut g, catalog::optical_optimizer());
    drain_stack(&mut g);
    let host = g.battlefield.iter().find(|c| c.definition.is_creature()).unwrap().id;
    g.clear_sickness(host);
    main_phase(&mut g);
    let held = cards(&g, 0);
    assert!(activate(&mut g, host, 0, &[]));
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
    // Bee-Bee Gun: {2}: it fights another target creature.
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let gun = ready(&mut g, 0, catalog::bee_bee_gun());
    g.battlefield_find_mut(gun).unwrap().sprocket = 1;
    g.players[0].crank_sprocket = 3;
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    main_phase(&mut g);
    assert!(activate(&mut g, wurm, 0, &[perm(bear)]));
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && on_board(&g, wurm));
    // Duplication Device: a copy that is an artifact too, for the turn.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let device = ready(&mut g, 0, catalog::duplication_device());
    g.battlefield_find_mut(device).unwrap().sprocket = 1;
    g.players[0].crank_sprocket = 3;
    script(
        &mut g,
        [DecisionAnswer::Cards(vec![device]), DecisionAnswer::Cards(vec![wurm])],
    );
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (6, 4));
    assert!(g.computed_permanent(bear).unwrap().card_types().contains(&CardType::Artifact));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn contraptions_that_bend_combat_and_mana() {
    for (card, keyword) in [(catalog::head_banger as fn() -> CardDefinition, Keyword::MustBeBlocked), (catalog::targeting_rocket, Keyword::MustBlock)] {
        let mut g = pod(2);
        let one = ready(&mut g, 1, catalog::grizzly_bears());
        cranked(&mut g, card());
        drain_stack(&mut g);
        let own = g.battlefield.iter().any(|c| has(&g, c.id, keyword.clone()));
        assert!(own || has(&g, one, keyword), "{}", card().name);
    }
    // Sap Sucker's {G} is there in the main phase.
    let mut g = pod(2);
    cranked(&mut g, catalog::sap_sucker());
    drain_stack(&mut g);
    let before = g.players[0].mana_pool.amount(crabomination::mana::Color::Green);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(before >= 1 && g.players[0].mana_pool.amount(crabomination::mana::Color::Green) >= 1);
    // Dual Doomsuits doubles a bolt.
    let mut g = pod(2);
    cranked(&mut g, catalog::dual_doomsuits());
    drain_stack(&mut g);
    main_phase(&mut g);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 14);
    // Twiddlestick Charger taps a blocker of theirs.
    let mut g = pod(2);
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let stick = ready(&mut g, 0, catalog::twiddlestick_charger());
    g.battlefield_find_mut(stick).unwrap().sprocket = 1;
    g.players[0].crank_sprocket = 3;
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert!(tapped(&g, wall));
}

#[test]
fn what_a_contraption_teaches_a_creature_that_connects() {
    for card in [catalog::dictation_quillograph as fn() -> CardDefinition, catalog::deadly_poison_sampler] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let foe = ready(&mut g, 1, catalog::craw_wurm());
        g.battlefield_find_mut(foe).unwrap().tapped = true;
        let id = ready(&mut g, 0, card());
        g.battlefield_find_mut(id).unwrap().sprocket = 1;
        g.players[0].crank_sprocket = 3;
        hand(&mut g, 0, catalog::shock());
        upkeep(&mut g, 0);
        drain_stack(&mut g);
        main_phase(&mut g);
        let buried = g.players[0].graveyard.len();
        script(&mut g, [yes()]);
        assert!(attack(&mut g, bear, 1));
        combat(&mut g);
        drain_stack(&mut g);
        assert!(g.players[0].graveyard.len() > buried || !on_board(&g, foe), "{}", card().name);
    }
}

#[test]
fn widgets_build_widgets() {
    let mut g = pod(2);
    deck(&mut g, vec![catalog::widget_contraption(), catalog::sap_sucker()]);
    cast(&mut g, catalog::wrench_rigger(), &[]);
    drain_stack(&mut g);
    upkeep(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Sap Sucker"), 1);
    assert!(g.players[0].contraption_deck.is_empty());
    // An empty deck: nothing happens, and nobody loses.
    main_phase(&mut g);
    cast(&mut g, catalog::work_a_double(), &[]);
    drain_stack(&mut g);
    assert!(g.players[0].is_alive());
}

#[test]
fn contraption_zones_reach_the_view_and_a_reload() {
    let mut g = pod(2);
    let ids = deck(&mut g, vec![catalog::division_table(), catalog::sap_sucker()]);
    cast(&mut g, catalog::wrench_rigger(), &[]);
    drain_stack(&mut g);
    let view = crabomination::server::view::project(&g, 1);
    let them = view.players.iter().find(|p| p.seat == 0).unwrap();
    assert_eq!((them.contraption_deck_size, them.crank_sprocket), (1, 3));
    let shown = view.battlefield.iter().find(|p| p.id == ids[0]).unwrap();
    assert_eq!(shown.sprocket, Some(1));
    let json = serde_json::to_string(&g).unwrap();
    let mut back: GameState = serde_json::from_str(&json).unwrap();
    assert_eq!((sprocket(&back, ids[0]), back.players[0].contraption_deck.len()), (1, 1));
    upkeep(&mut back, 0);
    drain_stack(&mut back);
    assert_eq!(life(&back, 1), 18);
}
