//! Planechase (CR 311 / 312 / 901) — `catalog::sets::ohop`.

use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{GameAction, PlanarFace, Target};
use crabomination::game::*;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..2 {
        for _ in 0..30 {
            g.add_card_to_library(seat, catalog::mountain());
        }
    }
    g
}

/// A planar deck for seat 0 with `defs` in order, with the first plane already
/// face up as the starting plane (CR 901.5).
fn planar(g: &mut GameState, defs: Vec<crabomination::card::CardDefinition>) {
    g.seat_planar_deck(0, defs);
    g.set_starting_plane(0);
}

fn roll(g: &mut GameState, face: PlanarFace) -> Result<Vec<GameEvent>, GameError> {
    let die = match face {
        PlanarFace::Planeswalker => 1,
        PlanarFace::Chaos => 2,
        PlanarFace::Blank => 5,
    };
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::DieRoll(die)]));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::RollPlanarDie)
}

#[test]
fn cr_901_5_the_starting_plane_skips_phenomena() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::mutual_epiphany(), catalog::krosa()]);
    let face_up = g.face_up_planes();
    assert_eq!(face_up.len(), 1);
    assert_eq!(g.players[0].command[0].definition.name, "Krosa");
    // The skipped phenomenon went to the bottom, and no ability triggered.
    assert_eq!(g.players[0].command.len(), 1);
    assert_eq!(g.players[0].hand.len(), 0);
}

#[test]
fn cr_901_7_a_planes_static_functions_from_the_command_zone() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    planar(&mut g, vec![catalog::krosa()]);
    let cp = g.computed_permanent(bear).expect("bear");
    assert_eq!((cp.power, cp.toughness), (4, 4), "Krosa pumps everyone's creatures");
}

#[test]
fn cr_901_9_the_roll_costs_one_more_each_time() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::krosa(), catalog::panopticon()]);
    // The first roll of the turn is free.
    assert!(roll(&mut g, PlanarFace::Blank).is_ok());
    assert_eq!(g.players[0].planar_die_rolls_this_turn, 1);
    // The second costs {1}, which an empty pool can't pay.
    g.players[0].mana_pool = Default::default();
    assert!(roll(&mut g, PlanarFace::Blank).is_err());
    g.players[0].mana_pool.add_colorless(1);
    assert!(roll(&mut g, PlanarFace::Blank).is_ok());
}

#[test]
fn cr_901_9_the_die_is_only_legal_in_your_own_main_phase() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::krosa()]);
    g.step = TurnStep::Upkeep;
    assert!(roll(&mut g, PlanarFace::Blank).is_err());
}

#[test]
fn cr_901_9b_chaos_fires_the_face_up_planes_chaos_trigger() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::panopticon()]);
    let before = g.players[0].hand.len();
    roll(&mut g, PlanarFace::Chaos).expect("roll");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), before + 1);
}

#[test]
fn cr_901_9c_the_planeswalker_symbol_turns_the_next_plane_up() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::krosa(), catalog::panopticon()]);
    roll(&mut g, PlanarFace::Planeswalker).expect("roll");
    drain_stack(&mut g);
    assert_eq!(g.players[0].command[0].definition.name, "Panopticon");
    // Panopticon's "when you planeswalk to this" drew a card.
    assert_eq!(g.players[0].hand.len(), 1);
    // Krosa went to the bottom of the planar deck.
    assert_eq!(g.players[0].planar_deck.last().expect("bottom").definition.name, "Krosa");
}

#[test]
fn cr_311_planeswalking_away_fires_the_leaving_planes_trigger() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    planar(&mut g, vec![catalog::sanctum_of_serra(), catalog::krosa()]);
    roll(&mut g, PlanarFace::Planeswalker).expect("roll");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "Sanctum's farewell wipes the board");
}

#[test]
fn cr_312_a_phenomenon_resolves_then_planeswalks_away() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    planar(
        &mut g,
        vec![catalog::krosa(), catalog::planewide_disaster(), catalog::panopticon()],
    );
    roll(&mut g, PlanarFace::Planeswalker).expect("roll");
    drain_stack(&mut g);
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(g.battlefield.is_empty(), "the phenomenon swept the board");
    // CR 704.6f — its trigger left the stack, so we planeswalked on to the plane.
    assert_eq!(g.players[0].command[0].definition.name, "Panopticon");
}

#[test]
fn cr_901_7_a_planes_step_trigger_fires_from_the_command_zone() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::lethe_lake()]);
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), 10);
}

#[test]
fn the_eon_fog_locks_untap_steps() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).expect("bear").tapped = true;
    planar(&mut g, vec![catalog::the_eon_fog()]);
    g.do_untap();
    assert!(g.battlefield_find(bear).expect("bear").tapped);
    roll(&mut g, PlanarFace::Chaos).expect("roll");
    drain_stack(&mut g);
    assert!(!g.battlefield_find(bear).expect("bear").tapped, "chaos untaps your board");
}

#[test]
fn goldmeadow_pays_three_goats_per_land() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::goldmeadow()]);
    let land = g.add_card_to_hand(1, catalog::mountain());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::PlayLand(land)).expect("land");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Goat").count(), 3);
}

#[test]
fn the_fourth_sphere_eats_a_nonblack_creature_each_upkeep() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    planar(&mut g, vec![catalog::the_fourth_sphere()]);
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());
}

#[test]
fn academy_at_tolaria_west_refills_an_empty_hand() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::academy_at_tolaria_west()]);
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 7);
    // With cards in hand, the intervening 'if' keeps it quiet.
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 7);
}

#[test]
fn naar_isle_burns_hotter_every_upkeep() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::naar_isle()]);
    for _ in 0..2 {
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].life, 20 - 1 - 2);
}

#[test]
fn the_hippodrome_shrinks_everything_and_chaos_finishes_it() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    planar(&mut g, vec![catalog::the_hippodrome()]);
    assert_eq!(g.computed_permanent(bear).expect("bear").power, -3);
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::DieRoll(2),
        DecisionAnswer::Bool(true),
        DecisionAnswer::Target(Target::Permanent(bear)),
    ]));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::RollPlanarDie).expect("roll");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none());
}

/// Undercity Reaches — chaos gives you no maximum hand size for the rest of
/// the game (it drew two cards).
#[test]
fn undercity_reaches_chaos_lifts_the_hand_size_cap() {
    let mut g = main_phase();
    planar(&mut g, vec![catalog::undercity_reaches()]);
    let before = g.players[0].hand.len();
    assert!(g.effective_max_hand_size(0).is_some());
    roll(&mut g, PlanarFace::Chaos).expect("roll");
    drain_stack(&mut g);
    assert!(g.effective_max_hand_size(0).is_none());
    assert_eq!(g.players[0].hand.len(), before);
}

/// Susan Foreman — "if you would planeswalk, instead look at the top two
/// cards of your planar deck, put one on the bottom and the other on top,
/// then planeswalk": choosing the second turns it up instead.
#[test]
fn susan_foreman_picks_which_of_the_top_two_planes_comes_up() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::susan_foreman());
    planar(&mut g, vec![catalog::krosa(), catalog::panopticon(), catalog::naar_isle()]);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(1)]));
    g.planeswalk(0);
    drain_stack(&mut g);
    assert_eq!(g.players[0].command.iter().find(|c| c.definition.is_plane()).unwrap().definition.name, "Naar Isle");
    let names: Vec<_> = g.players[0].planar_deck.iter().map(|c| c.definition.name).collect();
    assert_eq!(names, vec!["Panopticon", "Krosa"]);
}

/// The planes that hold for everyone's creatures, on a Bear of each player's.
#[test]
fn planes_change_every_creature() {
    use crabomination::card::Keyword;
    let bears = |plane: crabomination::card::CardDefinition| {
        let mut g = main_phase();
        let bears = [0, 1].map(|seat| g.add_card_to_battlefield(seat, catalog::grizzly_bears()));
        planar(&mut g, vec![plane]);
        (g, bears)
    };
    let table = [
        (catalog::gavony(), (2, 2), Some(Keyword::Vigilance)),
        (catalog::the_great_forest(), (2, 2), Some(Keyword::AssignsCombatDamageByToughness)),
        (catalog::megaflora_jungle(), (4, 4), None),
        (catalog::onakke_catacomb(), (2, 2), Some(Keyword::Deathtouch)),
        (catalog::ravens_run(), (2, 2), Some(Keyword::Wither)),
        (catalog::sokenzan(), (3, 3), Some(Keyword::Haste)),
        (catalog::tazeem(), (2, 2), Some(Keyword::CantBlock)),
        (catalog::the_zephyr_maze(), (0, 2), None),
    ];
    for (plane, size, keyword) in table {
        let name = plane.name;
        let (g, bears) = bears(plane);
        for bear in bears {
            let bear = g.computed_permanent(bear).unwrap();
            assert_eq!((bear.power, bear.toughness), size, "{name}");
            assert!(keyword.as_ref().is_none_or(|k| bear.keywords().contains(k)), "{name}");
        }
    }
    let (g, [bear, _]) = bears(catalog::onakke_catacomb());
    assert!(g.computed_permanent(bear).unwrap().colors.contains(&crabomination::mana::Color::Black));
    // Only the biggest sit still on the Hedron Fields.
    let (mut g, [bear, _]) = bears(catalog::hedron_fields_of_agadeem());
    let wurm = g.add_card_to_battlefield(0, catalog::worldspine_wurm());
    let still = |g: &GameState, id| g.computed_permanent(id).unwrap().keywords().contains(&Keyword::CantAttack);
    assert!(still(&g, wurm) && !still(&g, bear));
}

/// What chaos does on each of these for whoever rolled it, who has two Bears.
#[test]
fn chaos_on_each_plane() {
    use crabomination::card::{CounterType, Keyword};
    let answered = |plane: crabomination::card::CardDefinition, answers| {
        let mut g = main_phase();
        let bears = [0, 1].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        g.add_card_to_battlefield(1, catalog::hill_giant());
        g.add_card_to_graveyard(0, catalog::craw_wurm());
        planar(&mut g, vec![plane]);
        roll(&mut g, PlanarFace::Chaos).expect("roll");
        g.decider = Box::new(ScriptedDecider::new(answers));
        drain_stack(&mut g);
        (g, bears)
    };
    let chaos = |plane| answered(plane, vec![]);
    let made = |g: &GameState, name: &str| g.battlefield.iter().filter(|c| c.definition.name == name).count();
    let has = |g: &GameState, id, keyword| g.computed_permanent(id).unwrap().keywords().contains(&keyword);

    let (g, bears) = chaos(catalog::gavony());
    assert!(bears.iter().all(|b| has(&g, *b, Keyword::Indestructible)));
    let (g, [bear, _]) = chaos(catalog::the_great_forest());
    assert_eq!(g.computed_permanent(bear).unwrap().toughness, 4);
    assert!(has(&g, bear, Keyword::Trample));
    for (plane, token) in [
        (catalog::hedron_fields_of_agadeem(), "Eldrazi"),
        (catalog::megaflora_jungle(), "Butterfly"),
        (catalog::spectrox_mines(), "Human Rogue"),
    ] {
        assert_eq!(made(&chaos(plane).0, token), 1, "{token}");
    }
    let (g, [bear, _]) = chaos(catalog::onakke_catacomb());
    assert!(has(&g, bear, Keyword::FirstStrike) && g.computed_permanent(bear).unwrap().power == 3);
    let (g, bears) = chaos(catalog::unit_headquarters());
    assert!(bears.iter().all(|b| g.battlefield_find(*b).unwrap().counter_count(CounterType::PlusOnePlusOne) == 1));
    assert_eq!(chaos(catalog::tazeem()).0.players[0].hand.len(), 3, "a card a land");
    assert_eq!(chaos(catalog::truga_jungle()).0.players[0].hand.len(), 3, "all three are lands");
    let (g, _) = chaos(catalog::takenuma());
    assert_eq!(g.players[0].hand.len(), 2, "the Bear, and a card for its leaving");
    let (g, _) = chaos(catalog::stronghold_furnace());
    assert!(g.players[1].life == 18 || g.battlefield.iter().any(|c| c.damage == 2), "one damage, doubled");
    let bear = DecisionAnswer::CreatureType(crabomination::card::CreatureType::Bear);
    let (g, bears) = answered(catalog::littjara(), vec![bear]);
    assert!(bears.iter().all(|b| g.battlefield_find(*b).unwrap().counter_count(CounterType::PlusOnePlusOne) == 1));
    for plane in [catalog::inys_haen(), catalog::nephalia()] {
        assert_eq!(chaos(plane).0.players[0].hand.len(), 1, "the Wurm is back");
    }
    let (g, _) = chaos(catalog::tember_city());
    assert_eq!(made(&g, "Hill Giant"), 0, "the others sacrifice");
    let (g, _) = chaos(catalog::ravens_run());
    let shrunk: u32 = g.battlefield.iter().map(|c| c.counter_count(CounterType::MinusOneMinusOne)).sum();
    assert!(shrunk > 0 || g.battlefield.iter().filter(|c| c.definition.is_creature()).count() < 3);
    let (g, bears) = chaos(catalog::sokenzan());
    assert!(bears.iter().all(|b| g.battlefield_find(*b).is_some()));
}

/// The planes that give whoever's turn it is something as they arrive, and in
/// each of their upkeeps.
#[test]
fn planes_that_pay_each_turn() {
    let table = [
        (catalog::antarctic_research_base(), "Clue", 1),
        (catalog::littjara(), "Shapeshifter", 1),
        (catalog::riptide_island(), "Sliver", 2),
        (catalog::spectrox_mines(), "Treasure", 1),
        (catalog::unit_headquarters(), "Soldier", 1),
    ];
    for (plane, token, each) in table {
        let mut g = main_phase();
        planar(&mut g, vec![catalog::krosa(), plane]);
        roll(&mut g, PlanarFace::Planeswalker).expect("roll");
        drain_stack(&mut g);
        let made = |g: &GameState| g.battlefield.iter().filter(|c| c.definition.name == token).count();
        assert_eq!(made(&g), each, "{token}, arriving");
        g.step = TurnStep::Upkeep;
        g.fire_step_triggers(TurnStep::Upkeep);
        drain_stack(&mut g);
        assert_eq!(made(&g), 2 * each, "{token}, in the upkeep");
    }
}

/// The planes that do something about what the players do.
#[test]
fn planes_that_watch_the_game() {
    use crabomination::card::Keyword;
    // Llanowar: every creature taps for two green.
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    planar(&mut g, vec![catalog::llanowar()]);
    let tap = |card_id| GameAction::ActivateAbility {
        card_id,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(tap(bear)).expect("a Bear taps for mana");
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Green), 2);

    // Bloodhill Bastion: they arrive swinging.
    let mut g = main_phase();
    planar(&mut g, vec![catalog::bloodhill_bastion()]);
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    let cast = |card_id| GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast(bear)).expect("cast");
    drain_stack(&mut g);
    let keywords = g.computed_permanent(bear).unwrap().keywords().to_vec();
    assert!(keywords.contains(&Keyword::DoubleStrike) && keywords.contains(&Keyword::Haste));

    // Minamo: a card for whoever casts.
    let mut g = main_phase();
    planar(&mut g, vec![catalog::minamo()]);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    g.perform_action(cast(bear)).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 1);

    // Tember City: lands burn.
    let mut g = main_phase();
    planar(&mut g, vec![catalog::tember_city()]);
    let land = g.add_card_to_battlefield(0, catalog::mountain());
    g.perform_action(tap(land)).expect("tap");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 19);

    // Inys Haen: the lands come back as you leave.
    let mut g = main_phase();
    planar(&mut g, vec![catalog::inys_haen(), catalog::krosa()]);
    g.add_card_to_graveyard(1, catalog::island());
    roll(&mut g, PlanarFace::Planeswalker).expect("roll");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Island" && c.controller == 1 && c.tapped));

    // Stronghold Furnace: everything hits twice as hard.
    let mut g = main_phase();
    planar(&mut g, vec![catalog::stronghold_furnace()]);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    let at = GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(at).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 14);
}
