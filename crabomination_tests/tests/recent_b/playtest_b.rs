//! `decks::playtest_b` — dice, coins, charms, and double legends on ordinary rules.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::format::{Deck, validate_commander_deck};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn rolls(g: &mut GameState, faces: &[u8]) {
    script(g, faces.iter().map(|&f| DecisionAnswer::DieRoll(f)));
}

fn made(g: &mut GameState, id: CardId, index: usize) -> u32 {
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: index,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(g);
    g.players[0].mana_pool.total()
}

fn cast_mode(g: &mut GameState, def: CardDefinition, mode: usize, targets: &[Target]) {
    let name = def.name;
    let id = hand(g, 0, def);
    assert!(cast_x(g, id, targets, None, Some(mode)), "{name} {mode}");
}

fn equip(g: &mut GameState, equipment: CardId, target: CardId) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Equip { equipment, target }).unwrap();
    drain_stack(g);
}

#[test]
fn lands() {
    let mut g = pod(2);
    let bayou = ready(&mut g, 0, catalog::noxious_bayou());
    assert_eq!((made(&mut g, bayou, 1), g.players[0].poison_counters), (1, 1));
    let prairie = enters(&mut g, 0, catalog::enchanted_prairie());
    assert!(tapped(&g, prairie) && g.battlefield_find(prairie).unwrap().definition.is_enchantment());
    let crag = ready(&mut g, 0, catalog::aggressive_crag());
    begin(&mut g, 1, TurnStep::BeginCombat);
    assert!(!tapped(&g, crag));
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(tapped(&g, crag));
}

#[test]
fn a_coin_for_mana_screw() {
    for (win, mana) in [(true, 2), (false, 0)] {
        let mut g = pod(2);
        let screw = ready(&mut g, 0, catalog::mana_screw());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(1);
        script(&mut g, [DecisionAnswer::Bool(win)]);
        g.perform_action(GameAction::ActivateAbility {
            card_id: screw,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].mana_pool.total(), mana);
    }
}

/// Each face of the die, and what it does.
#[test]
fn jack_in_the_mox_pays_or_pops() {
    for face in 1..=6 {
        let mut g = pod(2);
        let jack = ready(&mut g, 0, catalog::jack_in_the_mox());
        rolls(&mut g, &[face]);
        let mana = made(&mut g, jack, 0);
        let pops = face == 1;
        assert_eq!((mana, on_board(&g, jack), life(&g, 0)), if pops { (0, false, 15) } else { (1, true, 20) });
        if !pops {
            assert_eq!(g.players[0].mana_pool.amount(Color::ALL[face as usize - 2]), 1);
        }
    }
}

#[test]
fn die_spells() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    rolls(&mut g, &[4]);
    cast(&mut g, catalog::growth_spurt(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (6, 6));
    rolls(&mut g, &[5]);
    cast(&mut g, catalog::box_of_free_range_goblins(), &[]);
    assert_eq!(named(&g, "Goblin"), 5);

    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    rolls(&mut g, &[3]);
    cast(&mut g, catalog::time_out(), &[perm(theirs)]);
    assert_eq!(g.players[1].library[3].id, theirs);

    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    rolls(&mut g, &[2]);
    cast(&mut g, catalog::hammer_helper(), &[perm(theirs)]);
    let c = g.computed_permanent(theirs).unwrap();
    assert_eq!((c.controller, pt(&g, theirs), tapped(&g, theirs)), (0, (8, 4), false));
    assert!(has(&g, theirs, Keyword::Haste));

    let ring = g.add_card_to_library(0, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::DieRoll(4), DecisionAnswer::Search(Some(ring))]);
    cast(&mut g, catalog::goblin_tutor(), &[]);
    assert!(in_hand(&g, 0, ring));
}

/// "Whenever you roll": the least it answers, and one below.
#[test]
fn dice_are_heard() {
    let subject = ready;
    let mut g = pod(2);
    let (spider, squirrel) =
        (subject(&mut g, 0, catalog::willing_test_subject()), subject(&mut g, 0, catalog::steel_squirrel()));
    ready(&mut g, 0, catalog::chittering_doom());
    let luck = ready(&mut g, 0, catalog::as_luck_would_have_it());
    for (face, counters, squirrels, size) in [(3, 0, 0, 1), (4, 1, 1, 1), (6, 2, 2, 7)] {
        rolls(&mut g, &[face]);
        assert!(activate(&mut g, spider, 0, &[]));
        assert_eq!(count(&g, spider, CounterType::PlusOnePlusOne), counters);
        assert_eq!((named(&g, "Squirrel"), pt(&g, squirrel)), (squirrels, (size, size)));
    }
    assert_eq!(count(&g, luck, CounterType::Luck), 13);
    g.battlefield_find_mut(luck).unwrap().add_counters(CounterType::Luck, 85);
    rolls(&mut g, &[2]);
    activate(&mut g, squirrel, 0, &[]);
    assert!(g.is_game_over());
}

#[test]
fn upkeep_dice() {
    let mut g = pod(2);
    let pain = ready(&mut g, 0, catalog::painiac());
    rolls(&mut g, &[5]);
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, pain), (5, 3));

    let mut g = pod(2);
    let mania = ready(&mut g, 0, catalog::inhumaniac());
    for (face, counters) in [(2, 0), (3, 1), (6, 3), (1, 0)] {
        rolls(&mut g, &[face]);
        upkeep(&mut g, 0);
        assert_eq!(count(&g, mania, CounterType::PlusOnePlusOne), counters, "{face}");
    }

    for face in [5, 6] {
        let mut g = pod(2);
        let egg = ready(&mut g, 0, catalog::chicken_egg());
        rolls(&mut g, &[face]);
        upkeep(&mut g, 0);
        assert_eq!((on_board(&g, egg), named(&g, "Giant Bird")), if face == 6 { (false, 1) } else { (true, 0) });
    }

    let mut g = pod(2);
    let (kow, bear) = (ready(&mut g, 0, catalog::krazy_kow()), ready(&mut g, 1, catalog::grizzly_bears()));
    rolls(&mut g, &[1]);
    upkeep(&mut g, 0);
    assert_eq!((on_board(&g, kow), on_board(&g, bear), life(&g, 0), life(&g, 1)), (false, false, 17, 17));
}

#[test]
fn poultrygeist_gambles_on_every_death() {
    let mut g = pod(2);
    let ghost = ready(&mut g, 0, catalog::poultrygeist());
    for face in [4, 1] {
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [yes(), DecisionAnswer::DieRoll(face)]);
        destroy(&mut g, bear);
        assert_eq!(on_board(&g, ghost), face != 1);
    }
}

#[test]
fn dice_on_equipment() {
    let mut g = pod(2);
    let (bear, lobber) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::lobe_lobber()));
    equip(&mut g, lobber, bear);
    for (face, turned) in [(5, false), (4, true)] {
        rolls(&mut g, &[face]);
        assert!(activate(&mut g, bear, 0, &[Target::Player(1)]));
        assert_eq!(tapped(&g, bear), turned);
    }
    assert_eq!(life(&g, 1), 18);

    // A 20 goes again.
    let mut g = pod(2);
    let (bear, sword) =
        (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::sword_of_dungeons_and_dragons()));
    equip(&mut g, sword, bear);
    assert!(has(&g, bear, Keyword::ProtectionFromCreatureType(CreatureType::Cleric)));
    rolls(&mut g, &[20, 7]);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!((life(&g, 1), named(&g, "Dragon"), pt(&g, tokens(&g, 0)[0])), (16, 2, (4, 4)));
}

#[test]
fn elvish_impersonators_roll_a_body() {
    let mut g = pod(2);
    rolls(&mut g, &[2, 5]);
    let elves = enters(&mut g, 0, catalog::elvish_impersonators());
    assert_eq!(pt(&g, elves), (2, 5));
}

#[test]
fn coins_and_chance() {
    let mut g = pod(2);
    let flock = hand(&mut g, 0, catalog::flock_of_rabid_sheep());
    script(&mut g, [true, false, true].map(DecisionAnswer::Bool));
    assert!(cast_x(&mut g, flock, &[], Some(3), None));
    assert_eq!(named(&g, "Rabid Sheep"), 2);

    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::hapatos_might(), &[perm(bear)]);
    let (p, t) = pt(&g, bear);
    assert!((2..=8).contains(&p) && t == 2);

    let mut g = pod(2);
    let twins = ready(&mut g, 0, catalog::toothy_and_zndrsplt());
    script(&mut g, [true, true, false].map(DecisionAnswer::Bool));
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, twins), (4, 4));
    destroy(&mut g, twins);
    assert_eq!(cards(&g, 0), 2);
}

#[test]
fn goblin_secret_agent_shows_and_keeps() {
    let mut g = pod(2);
    let agent = ready(&mut g, 0, catalog::goblin_secret_agent());
    hand(&mut g, 0, catalog::island());
    upkeep(&mut g, 0);
    assert!(cards(&g, 0) == 1 && has(&g, agent, Keyword::FirstStrike));
}

#[test]
fn charms() {
    let mut g = pod(2);
    let (land, bear) = (g.add_card_to_library(0, catalog::forest()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Search(Some(land))]);
    cast_mode(&mut g, catalog::growth_charm(), 0, &[]);
    cast_mode(&mut g, catalog::growth_charm(), 1, &[perm(bear)]);
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    cast_mode(&mut g, catalog::growth_charm(), 2, &[perm(bolt)]);
    assert!(tapped(&g, land) && pt(&g, bear) == (5, 5) && in_hand(&g, 0, bolt));

    let mut g = pod(2);
    let (ring, bear) = (ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast_mode(&mut g, catalog::honk(), 0, &[perm(ring)]);
    assert!(!on_board(&g, ring) && tokens(&g, 1).len() == 1);
    cast_mode(&mut g, catalog::honk(), 1, &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 3) && tokens(&g, 0).len() == 1);

    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    for mode in 0..4 {
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let library = g.players[1].library.len();
        cast_mode(&mut g, catalog::common_black_removal(), mode, &[perm(wurm)]);
        assert!(!on_board(&g, wurm));
        assert_eq!(library - g.players[1].library.len(), if mode == 3 { 6 } else { 0 });
    }
    assert!(named(&g, "Food") == 1 && named(&g, "Treasure") == 1 && has(&g, mine, Keyword::Menace));

    let mut g = pod(2);
    cast_mode(&mut g, catalog::evil_boros_charm(), 0, &[Target::Player(1)]);
    cast_mode(&mut g, catalog::evil_boros_charm(), 2, &[]);
    assert_eq!((life(&g, 0), life(&g, 1), pt(&g, tokens(&g, 0)[0])), (22, 18, (1, 1)));

    let mut g = pod(2);
    for (corpse, drawn) in [(catalog::walking_corpse(), 1), (catalog::grizzly_bears(), 0)] {
        let held = cards(&g, 0);
        let id = bury(&mut g, 0, corpse);
        cast_mode(&mut g, catalog::innistrad_charm(), 0, &[perm(id)]);
        assert_eq!((in_hand(&g, 0, id), cards(&g, 0) - held), (true, 1 + drawn));
    }
    let (bolt, _) = (hand(&mut g, 1, catalog::lightning_bolt()), hand(&mut g, 1, catalog::grizzly_bears()));
    cast_mode(&mut g, catalog::innistrad_charm(), 1, &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, bolt));
    let human = ready(&mut g, 1, catalog::elite_vanguard());
    cast_mode(&mut g, catalog::innistrad_charm(), 2, &[perm(human)]);
    assert!(!on_board(&g, human));
}

#[test]
fn delve_too_deep_wakes_something_at_seven() {
    for (x, demons) in [(6, 0), (7, 1)] {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let delve = hand(&mut g, 0, catalog::delve_too_deep());
        assert!(cast_x(&mut g, delve, &[perm(wurm)], Some(x), None));
        assert_eq!((on_board(&g, wurm), named(&g, "Demon")), (false, demons));
    }
}

/// Tokens that go off: the slam's reflexive hit (CR 603.12), the Devils' end, the thrown Shade.
#[test]
fn spells_with_a_second_act() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    cast(&mut g, catalog::windmill_slam(), &[]);
    assert_eq!((named(&g, "Windmill"), life(&g, 1)), (1, 16));

    let mut g = pod(2);
    cast(&mut g, catalog::diabolical_salvation(), &[]);
    assert_eq!(named(&g, "Devil"), 4);
    end_step(&mut g, 0);
    assert_eq!((named(&g, "Devil"), named(&g, "Treasure")), (0, 4));

    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::throw_shade(), &[]);
    let shade = tokens(&g, 0)[0];
    assert!(activate(&mut g, shade, 0, &[]) && activate(&mut g, shade, 0, &[]) && activate(&mut g, shade, 0, &[]));
    script(&mut g, [DecisionAnswer::Target(perm(wurm))]);
    end_step(&mut g, 0);
    assert!(!on_board(&g, shade) && !on_board(&g, wurm), "four damage from a 4/4 Shade");
}

#[test]
fn once_more_with_feeling_starts_over() {
    let mut g = pod(2);
    let (bear, dead) = (ready(&mut g, 1, catalog::grizzly_bears()), bury(&mut g, 1, catalog::craw_wurm()));
    hand(&mut g, 1, catalog::forest());
    let spell = cast(&mut g, catalog::once_more_with_feeling(), &[]);
    assert!(exiled(&g, bear) && exiled(&g, dead) && exiled(&g, spell));
    assert_eq!([0, 1].map(|s| (life(&g, s), cards(&g, s), g.players[s].library.len())), [(10, 7, 3), (10, 7, 4)]);
}

#[test]
fn incoming_empties_every_library_onto_the_table() {
    let mut g = pod(2);
    let theirs = g.add_card_to_library(1, catalog::craw_wurm());
    let bolt = g.add_card_to_library(1, catalog::lightning_bolt());
    let mine = g.add_card_to_library(0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![mine]), DecisionAnswer::Cards(vec![theirs])]);
    cast(&mut g, catalog::incoming(), &[]);
    let of = |id| g.battlefield_find(id).map(|c| c.controller);
    assert_eq!((of(mine), of(theirs), of(bolt)), (Some(0), Some(1), None));
}

#[test]
fn organ_harvest_pays_two_a_body() {
    let mut g = pod(2);
    let bodies = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant())];
    script(&mut g, [DecisionAnswer::Cards(bodies.to_vec())]);
    let harvest = hand(&mut g, 0, catalog::organ_harvest());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Black, 1);
    let spell = GameAction::CastSpell { card_id: harvest, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.players[0].mana_pool.amount(Color::Black), bodies.map(|id| on_board(&g, id))), (4, [false, false]));
}

#[test]
fn auras() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::fowl_play(), &[perm(angel)]);
    assert!(pt(&g, angel) == (1, 1) && !has(&g, angel, Keyword::Flying));

    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::one_does_not(), &[perm(bear)]);
    ready(&mut g, 1, catalog::cloudpost());
    let wall = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(wall, bear)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear), "simply doesn't");

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::primetime_suspect(), &[perm(bear)]);
    resolve(&mut g, &Effect::Suspect { what: Selector::This }, bear, 0);
    let lands: Vec<_> = (0..2).map(|_| g.add_card_to_library(0, catalog::forest())).collect();
    script(&mut g, [yes()].into_iter().chain(lands.iter().map(|&id| DecisionAnswer::Search(Some(id)))));
    assert!(attack(&mut g, bear, 1));
    assert!(lands.iter().all(|&id| on_board(&g, id) && tapped(&g, id)));
}

#[test]
fn cgi_fight_sequence_costs_a_treasure_a_turn() {
    let mut g = pod(2);
    let fx = ready(&mut g, 0, catalog::cgi_fight_sequence());
    let (wurm, bear) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(attack(&mut g, wurm, 1));
    assert!(!on_board(&g, bear));
    upkeep(&mut g, 0);
    assert!(!on_board(&g, fx));
}

/// CR 603.8 — a state trigger, off an empty hand and a bare board.
#[test]
fn the_cheese_stands_alone() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 0, catalog::the_cheese_stands_alone());
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(!g.is_game_over());
    destroy(&mut g, ring);
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(g.is_game_over());
}

#[test]
fn artifacts() {
    let mut g = pod(2);
    let slaw = ready(&mut g, 0, catalog::simic_slaw());
    for _ in 0..2 {
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        destroy(&mut g, bear);
    }
    assert!(activate(&mut g, slaw, 0, &[]));
    assert_eq!((cards(&g, 0), life(&g, 0)), (2, 22));

    let mut g = pod(2);
    let (bob, bear) = (ready(&mut g, 0, catalog::bob_the_claymore()), ready(&mut g, 0, catalog::grizzly_bears()));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    equip(&mut g, bob, bear);
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(wurm, bear)]));
    assert!(!on_board(&g, wurm));

    let mut g = pod(2);
    enters(&mut g, 0, catalog::kibos_bananamobile());
    let raider = ready(&mut g, 1, catalog::grizzly_bears());
    let banana = tokens(&g, 0)[0];
    assert_eq!(tokens(&g, 0).len(), 3);
    g.active_player_idx = 1;
    assert!(attack(&mut g, raider, 0));
    script(&mut g, [DecisionAnswer::Target(perm(raider)), yes()]);
    assert!(activate(&mut g, banana, 0, &[]));
    assert!(!on_board(&g, raider) && life(&g, 0) == 22);
}

#[test]
fn bodies() {
    use Keyword as K;
    let table: [(CardDefinition, (i32, i32), &[Keyword]); 5] = [
        (catalog::literal_delver_of_secrets(), (3, 2), &[K::Delve, K::Flying]),
        (catalog::old_fogey(), (7, 7), &[K::Phasing, K::Flanking, K::Rampage(2), K::Fading(3)]),
        (catalog::emrakul_and_chatterfang(), (15, 15), &[K::Flying, K::Trample]),
        (catalog::kevin_questing_dragon(), (8, 8), &[K::Bushido(2), K::TrampleOverPlaneswalkers]),
        (catalog::the_powerful_dragon(), (3, 5), &[K::Flying]),
    ];
    let mut g = pod(2);
    for (def, body, keywords) in table {
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert!(pt(&g, id) == body && keywords.iter().all(|k| has(&g, id, k.clone())), "{name}");
    }
    let mino = ready(&mut g, 0, catalog::target_minotaur());
    cast(&mut g, catalog::sol_ring(), &[]);
    assert_eq!(pt(&g, mino), (3, 2));
}

#[test]
fn fruitcake_keeps_on_giving() {
    let mut g = pod(2);
    let cake = ready(&mut g, 0, catalog::fruitcake_elemental());
    end_step(&mut g, 0);
    assert_eq!(life(&g, 0), 13);
    assert!(activate(&mut g, cake, 0, &[Target::Player(1)]));
    end_step(&mut g, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (13, 13));
}

#[test]
fn robot_chicken_lays_and_avenges() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::robot_chicken());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    let (egg, wurm) = (tokens(&g, 0)[0], ready(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, [DecisionAnswer::Target(perm(wurm))]);
    destroy(&mut g, egg);
    assert!(!on_board(&g, wurm));
}

#[test]
fn sizes_that_count() {
    let mut g = pod(2);
    let nim = enters(&mut g, 0, catalog::nim_mongoose());
    ready(&mut g, 0, catalog::sol_ring());
    assert!(tapped(&g, nim) && pt(&g, nim) == (2, 1));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::island());
    }
    assert_eq!(pt(&g, nim), (3, 1));

    let win = ready(&mut g, 0, catalog::control_win_condition());
    let turns = g.players[0].turns_begun as i32 + i32::from(g.starting_player == 0);
    assert_eq!(pt(&g, win), (turns, turns));

    let mut g = pod(2);
    bury(&mut g, 1, catalog::ornithopter());
    let goyf = ready(&mut g, 0, catalog::chimney_goyf());
    assert_eq!(pt(&g, goyf), (2, 3), "an artifact and a creature");
}

/// Pips of any of the three colors, each once.
#[test]
fn devotion_to_a_clan() {
    let mut g = pod(2);
    let dog = ready(&mut g, 0, catalog::devoted_abzan());
    ready(&mut g, 0, catalog::serra_angel());
    // {B} and {W}{W}: three of the five.
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: dog,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), life(&g, 0)), (1, 19));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::devoted_temur());
    assert_eq!(pt(&g, bear), (4, 4), "its {{R}} and the bear's {{G}}");

    let mardu = ready(&mut g, 0, catalog::devoted_mardu());
    assert!(attack(&mut g, mardu, 1));
    assert_eq!(named(&g, "Warrior"), 2, "{{R}} and {{W}}");
}

#[test]
fn legends() {
    let mut g = pod(2);
    let hero = enters(&mut g, 0, catalog::the_bringer_of_the_red_beard());
    let (beard, bear) = (tokens(&g, 0)[0], ready(&mut g, 0, catalog::grizzly_bears()));
    assert_eq!(pt(&g, hero), (2, 1));
    equip(&mut g, beard, bear);
    assert_eq!(pt(&g, bear), (4, 2), "red, and equipped");

    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_bird_champion());
    upkeep(&mut g, 0);
    upkeep(&mut g, 0);
    assert_eq!(named(&g, "Bird"), 3);
    g.players[0].life = 0;
    let mut dead = g.clone();
    dead.check_state_based_actions();
    assert!(dead.is_game_over());
    for _ in 0..8 {
        ready(&mut g, 0, catalog::birds_of_paradise());
    }
    g.check_state_based_actions();
    assert!(!g.is_game_over());

    let mut g = pod(2);
    let cook = enters(&mut g, 0, catalog::the_cookout_creator());
    upkeep(&mut g, 0);
    assert!(named(&g, "Human") == 1 && !activate(&mut g, cook, 0, &[]));
    ready(&mut g, 0, catalog::elite_vanguard());
    ready(&mut g, 0, catalog::elite_vanguard());
    assert!(activate(&mut g, cook, 0, &[]));
    assert_eq!((cards(&g, 0), named(&g, "Treasure")), (1, 1));

    let mut g = pod(2);
    let burner = ready(&mut g, 0, catalog::tragda_the_burner());
    let land = ready(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Target(perm(land))]);
    assert!(attack(&mut g, burner, 1));
    assert!(!on_board(&g, land) && pt(&g, burner) == (8, 8));
}

/// Eminence (CR 903.6b's zone): the discount reaches out of the command zone.
#[test]
fn efteekay_burns_with_every_kavu() {
    let mut g = pod(2);
    let flame = hand(&mut g, 0, catalog::efteekay_flame_of_the_kav());
    let card = g.players[0].hand.iter().position(|c| c.id == flame).unwrap();
    let card = g.players[0].hand.remove(card);
    g.players[0].command.push(card);
    g.players[0].commanders.push(flame);
    let kavu = hand(&mut g, 0, catalog::flametongue_kavu());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Red, 3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let spell = GameAction::CastSpell { card_id: kavu, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).expect("{3}{R} less one");
    drain_stack(&mut g);
    assert!(!on_board(&g, wurm));

    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Target(perm(wurm))]);
    enters(&mut g, 0, catalog::efteekay_flame_of_the_kav());
    assert!(!on_board(&g, wurm), "4 damage");
}

/// Each copy ability once, ever.
#[test]
fn riku_and_riku_copy_once_each() {
    let mut g = pod(2);
    let riku = ready(&mut g, 0, catalog::riku_and_riku());
    let bolt = |g: &mut GameState| {
        let bolt = hand(g, 0, catalog::lightning_bolt());
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        bolt
    };
    let first = bolt(&mut g);
    assert!(activate(&mut g, riku, 0, &[perm(first)]));
    assert_eq!(life(&g, 1), 14);
    let second = bolt(&mut g);
    assert!(!activate(&mut g, riku, 0, &[perm(second)]));
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let spell = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).unwrap();
    assert!(activate(&mut g, riku, 1, &[perm(bear)]));
    assert_eq!(named(&g, "Grizzly Bears"), 2);
}

#[test]
fn makers() {
    let mut g = pod(2);
    let saw = hand(&mut g, 0, catalog::sawtooth_avenger());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    let spell = GameAction::CastSpell { card_id: saw, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, saw), (4, 4));
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, saw, 0, &[]) && has(&g, saw, Keyword::Deathtouch) && pt(&g, saw) == (1, 1));

    let mut g = pod(2);
    let crafter = enters(&mut g, 0, catalog::the_crafter());
    g.clear_sickness(crafter);
    assert_eq!(named(&g, "Scrap"), 2);
    assert!(activate(&mut g, crafter, 0, &[]));
    assert_eq!((named(&g, "Scrap"), named(&g, "Bling")), (1, 1));

    let mut g = pod(2);
    let both = hand(&mut g, 0, catalog::emrakul_and_chatterfang());
    assert!(cast_x(&mut g, both, &[], None, None));
    assert_eq!(named(&g, "Eldrazi Squirrel Scion"), 15);
    assert!(g.computed_permanent(both).unwrap().colors.is_empty());

    let mut g = pod(2);
    let brood = ready(&mut g, 0, catalog::slivdrazi_monstrosity());
    assert!(activate(&mut g, brood, 0, &[]));
    let sliver = ready(&mut g, 0, catalog::sinew_sliver());
    assert!(has(&g, tokens(&g, 0)[0], Keyword::Annihilator(1)) && has(&g, sliver, Keyword::Annihilator(1)));
    assert!(g.computed_permanent(sliver).unwrap().colors.is_empty());
}

/// Rulebreaker opens a Commander deck to what it names, and to nothing else (CR 903.4).
#[test]
fn rulebreakers_open_the_deck() {
    let table: [(fn() -> CardDefinition, fn() -> CardDefinition, fn() -> CardDefinition, fn() -> CardDefinition); 3] = [
        // Commander, its basic, a card it lets in, one it doesn't.
        (catalog::daxiver_izzet_electromancer, catalog::island, catalog::giant_growth, catalog::grizzly_bears),
        (catalog::hadran_naya_sunseeder, catalog::forest, catalog::serra_angel, catalog::savannah_lions),
        (catalog::arvad_of_the_weatherlight, catalog::plains, catalog::thrun_the_last_troll, catalog::grizzly_bears),
    ];
    for (commander, basic, allowed, refused) in table {
        let errors = |extra: CardDefinition| {
            let mut main = vec![basic(); 98];
            main.push(extra);
            let deck = Deck { main, commanders: vec![commander()], ..Default::default() };
            validate_commander_deck(&deck).err().map_or(0, |(_, identity)| identity.len())
        };
        assert!(errors(allowed()) < errors(refused()), "{}", commander().name);
    }
}

#[test]
fn commanders_that_mine_and_marshal() {
    let mut g = pod(2);
    let elec = ready(&mut g, 0, catalog::daxiver_izzet_electromancer());
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    made(&mut g, elec, 0);
    assert_eq!(g.players[0].mana_pool.restricted_total(), 1);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::hadran_naya_sunseeder());
    enters(&mut g, 0, catalog::craw_wurm());
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(cards(&g, 0), 1);

    let mut g = pod(2);
    let arvad = ready(&mut g, 0, catalog::arvad_of_the_weatherlight());
    let dog = hand(&mut g, 0, catalog::isamaru_hound_of_konda());
    hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![dog])]);
    assert!(attack(&mut g, arvad, 1));
    combat(&mut g);
    assert!(on_board(&g, dog));
}

#[test]
fn exile_and_play() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_powerful_dragon());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let top = on_top(&mut g, 0, catalog::sol_ring());
    let grow = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::Const(3) };
    resolve(&mut g, &grow, bear, 0);
    assert!(exiled(&g, top) && g.players[0].library.len() == 10, "once for the three");

    let mut g = pod(2);
    let jugg = ready(&mut g, 0, catalog::the_great_juggernaut());
    assert!(attack(&mut g, jugg, 1));
    assert_eq!(g.exile.iter().filter(|c| c.may_play_until.is_some()).count(), 1);
    upkeep(&mut g, 0);
    assert!(!on_board(&g, jugg), "no card to discard");
}

#[test]
fn kevin_takes_land_and_hope() {
    let mut g = pod(2);
    let kevin = ready(&mut g, 0, catalog::kevin_questing_dragon());
    let land = ready(&mut g, 1, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    let source = bury(&mut g, 1, catalog::island());
    resolve(&mut g, &Effect::GainLife { who: Selector::You, amount: Value::Const(5) }, source, 1);
    assert_eq!(life(&g, 1), 20);
    assert!(attack(&mut g, kevin, 1));
    combat(&mut g);
    assert_eq!((life(&g, 1), g.battlefield_find(land).unwrap().controller, tapped(&g, land)), (12, 0, false));
}

#[test]
fn euroakus_convenes() {
    let mut g = pod(2);
    for land in [catalog::forest(), catalog::forest(), catalog::island()] {
        ready(&mut g, 0, land);
    }
    let oak = enters(&mut g, 0, catalog::euroakus());
    assert_eq!(named(&g, "Human Wizard"), 2);
    assert!(activate(&mut g, oak, 0, &[]));
    assert_eq!((cards(&g, 0), pt(&g, oak)), (3, (9, 9)));
}

#[test]
fn deaths_that_stack_their_library() {
    for (def, count) in [(catalog::chimney_goyf(), 1), (catalog::phyrexian_chimney_imp(), 2)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        for _ in 0..3 {
            hand(&mut g, 1, catalog::forest());
        }
        let library = g.players[1].library.len();
        destroy(&mut g, id);
        assert_eq!((cards(&g, 1), g.players[1].library.len() - library), (3 - count, count));
        assert_eq!(g.players[1].library[0].definition.name, "Forest");
    }
}

#[test]
fn soul_of_mirrodin_works_dead_or_alive() {
    let mut g = pod(2);
    let ring = g.add_card_to_library(0, catalog::sol_ring());
    let top = g.add_card_to_library(0, catalog::ornithopter());
    let soul = bury(&mut g, 0, catalog::soul_of_mirrodin());
    script(&mut g, [DecisionAnswer::Search(Some(ring))]);
    assert!(activate(&mut g, soul, 1, &[]) && exiled(&g, soul) && on_board(&g, ring) && tapped(&g, ring));
    let soul = ready(&mut g, 0, catalog::soul_of_mirrodin());
    script(&mut g, [DecisionAnswer::Search(Some(top))]);
    assert!(activate(&mut g, soul, 0, &[]) && on_board(&g, top));
}

#[test]
fn seer_of_the_bright_side_gets_out() {
    let mut g = pod(2);
    let seer = enters(&mut g, 0, catalog::seer_of_the_bright_side());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(has(&g, seer, Keyword::CantAttack) && has(&g, seer, Keyword::CantBlock));
    upkeep(&mut g, 0);
    assert!(on_board(&g, wurm));
    upkeep(&mut g, 0);
    assert!(!on_board(&g, wurm) && !has(&g, seer, Keyword::CantAttack));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert!(on_board(&g, bear), "only as the last comes off");
}

/// CR 702.14 for two land types, and the mill.
#[test]
fn the_milling_runner_slips_by() {
    let mut g = pod(2);
    let runner = ready(&mut g, 0, catalog::the_milling_runner());
    let wall = ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 1, catalog::swamp());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, runner, 1) && !block(&mut g, &[(wall, runner)]));
    combat(&mut g);
    assert_eq!((life(&g, 1), g.players[1].graveyard.len()), (19, 3));
}
