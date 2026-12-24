//! `decks::playtest_a` — playtest cards on ordinary rules. Definitions are held to the printed text by the audits; these
//! play the cards.

use crabomination::card::{CardDefinition, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn draws(g: &mut GameState, seat: usize, count: i32) {
    let source = bury(g, seat, catalog::island());
    resolve(g, &Effect::Draw { who: Selector::You, amount: Value::Const(count) }, source, seat);
}

fn untapped(g: &mut GameState, id: crabomination::card::CardId) {
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

/// Mana `seat` gets from `id`'s ability `index`, off an empty pool.
fn mana_from(g: &mut GameState, id: crabomination::card::CardId, index: usize) -> u32 {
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

/// The bodies whose text is keywords alone.
#[test]
fn keyword_bodies() {
    use Keyword as K;
    let table: [(CardDefinition, (i32, i32), &[Keyword]); 7] = [
        (catalog::phyrexian_ornithopter(), (0, 2), &[K::Flying, K::Toxic(1)]),
        (catalog::colossal_dreadmaw_and_storm_crow(), (7, 8), &[K::Flying, K::Trample]),
        (catalog::golgari_death_swarm(), (4, 4), &[K::Flying, K::Vigilance]),
        (catalog::novellamental(), (2, 1), &[K::Flying, K::CanBlockOnlyFlying]),
        (catalog::jeska_and_kamahl(), (4, 1), &[K::Haste, K::FirstStrike]),
        (catalog::char_dog(), (1, 1), &[K::Protection(Color::Red)]),
        (catalog::wurmcoil_broodmother(), (9, 9), &[K::Deathtouch, K::Lifelink]),
    ];
    let mut g = pod(2);
    for (def, body, keywords) in table {
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert_eq!(pt(&g, id), body, "{name}");
        assert!(keywords.iter().all(|k| has(&g, id, k.clone())), "{name}");
    }
}

#[test]
fn mana_abilities_make_what_they_say() {
    let mut g = pod(2);
    let table: [(CardDefinition, usize, u32); 7] = [
        (catalog::riven_turnbull_and_princess_lucrezia(), 0, 2),
        (catalog::manakin_and_millikin(), 0, 2),
        (catalog::mox_poison(), 0, 1),
        (catalog::the_alright_henge(), 0, 2),
        (catalog::taiga_stadium(), 1, 1),
        (catalog::waste_land(), 0, 1),
        (catalog::the_forgotten_place(), 0, 1),
    ];
    for (def, index, made) in table {
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert_eq!(mana_from(&mut g, id, index), made, "{name}");
    }
    assert_eq!((g.players[0].poison_counters, g.players[0].graveyard.len()), (2, 1), "a poisoned Mox, a mill");
}

/// A removal or combat trick with one target, and what it leaves.
#[test]
fn one_target_spells() {
    let mut g = pod(2);
    let raider = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(!legal(&g, catalog::penance_stare(), &[perm(raider)]), "not attacking");
    g.active_player_idx = 1;
    assert!(attack(&mut g, raider, 0));
    cast(&mut g, catalog::penance_stare(), &[perm(raider)]);
    assert!(!on_board(&g, raider));
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;

    cast(&mut g, catalog::where_were_going(), &[perm(wurm)]);
    assert!(has(&g, wurm, Keyword::Flying) && cards(&g, 0) == 1);

    // Four damage on a 2/2: the excess is its controller's.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::super_duper_death_ray(), &[perm(bear)]);
    assert_eq!((on_board(&g, bear), life(&g, 1)), (false, 18));

    let giant = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    cast(&mut g, catalog::my_deck_is_about_a_seven(), &[perm(giant)]);
    assert!(!on_board(&g, giant));

    cast(&mut g, catalog::believe_in_the_cleave(), &[perm(wurm)]);
    assert!(pt(&g, wurm) == (7, 5) && has(&g, wurm, Keyword::DoubleStrike) && has(&g, wurm, Keyword::Trample));
}

/// The priest burns the artifact it is told to, itself included.
#[test]
fn red_priest_of_yawgmoth_burns_artifacts() {
    let mut g = pod(2);
    let priest = ready(&mut g, 0, catalog::red_priest_of_yawgmoth());
    assert_eq!(mana_from(&mut g, priest, 0), 2);
    assert!(in_graveyard(&g, 0, priest));
}

#[test]
fn one_with_death_ends_you() {
    let mut g = pod(2);
    cast(&mut g, catalog::one_with_death(), &[]);
    assert!(!g.players[0].is_alive() || g.is_game_over());
}

/// Tokens by the count, and what they are.
#[test]
fn token_makers() {
    let mut g = pod(2);
    cast(&mut g, catalog::imaginary_friends(), &[]);
    assert_eq!(named(&g, "Spirit"), 0, "0/0s don't live");
    let maws = hand(&mut g, 0, catalog::then_dreadmaws_ate_everyone());
    assert!(cast_x(&mut g, maws, &[], Some(2), None));
    assert_eq!((named(&g, "Colossal Dreadmaw"), pt(&g, tokens(&g, 0)[0])), (2, (6, 6)));

    let mut g = pod(2);
    ready(&mut g, 0, catalog::generated_horizons());
    upkeep(&mut g, 0);
    let forest = tokens(&g, 0)[0];
    assert!(g.battlefield_find(forest).unwrap().definition.is_land());
    assert_eq!(mana_from(&mut g, forest, 0), 1);

    // Storm counts the spells before it (CR 702.40a).
    for (def, name) in [
        (catalog::crow_storm(), "Storm Crow"),
        (catalog::chatterstorm_and_awaken_the_woods(), "Forest Dryad Squirrel"),
        (catalog::stormscale_wurm(), "Stormscale Wurm"),
    ] {
        let mut g = pod(2);
        cast(&mut g, catalog::llanowar_elves(), &[]);
        cast(&mut g, def, &[]);
        assert_eq!(named(&g, name), 2);
        if name == "Stormscale Wurm" {
            assert!(tokens(&g, 0).iter().all(|&id| pt(&g, id) == (7, 7)), "each is the other's lord");
        }
    }
}

#[test]
fn timmy_and_johnny_get_what_they_want() {
    let mut g = pod(2);
    let (timmy, johnny) = (ready(&mut g, 0, catalog::timmy_power_gamer()), ready(&mut g, 0, catalog::johnny_combo_player()));
    let wurm = g.add_card_to_library(0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Search(Some(wurm))]);
    assert!(activate(&mut g, johnny, 0, &[]) && in_hand(&g, 0, wurm));
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(activate(&mut g, timmy, 0, &[]) && on_board(&g, wurm));
}

/// Paper covers rock, rock smashes scissors, scissors cut paper.
#[test]
fn paper_rock_scissors() {
    let mut g = pod(2);
    let mine = [catalog::paper_tiger(), catalog::rock_lobster(), catalog::scissors_lizard()].map(|c| ready(&mut g, 0, c));
    assert!(mine.iter().all(|&id| has(&g, id, Keyword::CantAttack) && has(&g, id, Keyword::CantBlock)));
    destroy(&mut g, mine[0]);
    assert!(!has(&g, mine[1], Keyword::CantAttack) && has(&g, mine[2], Keyword::CantAttack));
}

#[test]
fn sacrificial_bodies() {
    let mut g = pod(2);
    let (auteur, aura) = (ready(&mut g, 0, catalog::amateur_auteur()), ready(&mut g, 1, catalog::exploration()));
    assert!(activate(&mut g, auteur, 0, &[perm(aura)]) && !on_board(&g, aura));

    let (bird, bear) = (ready(&mut g, 0, catalog::recycla_bird()), ready(&mut g, 0, catalog::grizzly_bears()));
    destroy(&mut g, bird);
    assert!(has(&g, bear, Keyword::Flying));

    let mother = ready(&mut g, 0, catalog::wurmcoil_broodmother());
    destroy(&mut g, mother);
    assert_eq!((named(&g, "Wurmcoil Engine"), named(&g, "Wurmcoil Larva")), (1, 1));
    for id in tokens(&g, 0) {
        destroy(&mut g, id);
    }
    let sizes: Vec<_> = tokens(&g, 0).iter().map(|&id| pt(&g, id)).collect();
    assert_eq!(sizes, [(3, 3), (3, 3), (1, 2), (2, 1)]);
}

#[test]
fn spells_that_come_back() {
    let mut g = pod(2);
    let busy = cast(&mut g, catalog::how_to_keep_an_izzet_mage_busy(), &[]);
    assert!(in_hand(&g, 0, busy));
    // Behind on poison it returns; level, it doesn't.
    let pulse = cast(&mut g, catalog::pulse_of_the_hunter_maze(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 0, pulse) && g.players[1].poison_counters == 1);
    g.players[0].poison_counters = 3;
    let pulse = cast(&mut g, catalog::pulse_of_the_hunter_maze(), &[Target::Player(1)]);
    assert!(in_hand(&g, 0, pulse));
}

#[test]
fn domesticated_mammoth_comes_pacified() {
    let mut g = pod(2);
    let mammoth = enters(&mut g, 0, catalog::domesticated_mammoth());
    assert!(has(&g, mammoth, Keyword::CantAttack) && has(&g, mammoth, Keyword::CantBlock));
    let pacifism = g.battlefield.iter().find(|c| c.definition.name == "Pacifism").unwrap().id;
    assert_eq!(g.battlefield_find(pacifism).unwrap().attached_to, Some(mammoth));
    destroy(&mut g, pacifism);
    assert!(!has(&g, mammoth, Keyword::CantAttack));
}

#[test]
fn equipment() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let equip = |g: &mut GameState, id| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Equip { equipment: id, target: bear }).unwrap();
        drain_stack(g);
    };
    let wheel = ready(&mut g, 0, catalog::unicycle());
    equip(&mut g, wheel);
    assert!(has(&g, bear, Keyword::FirstStrike) && has(&g, bear, Keyword::Haste));
    let helmet = ready(&mut g, 0, catalog::toe_breaking_helmet());
    equip(&mut g, helmet);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(activate(&mut g, helmet, 0, &[perm(giant)]));
    assert_eq!((pt(&g, giant), pt(&g, bear)), ((1, 1), (2, 2)));
    let clamp = ready(&mut g, 0, catalog::original_skullclamp());
    equip(&mut g, clamp);
    assert_eq!(pt(&g, bear), (3, 3));
    destroy(&mut g, bear);
    assert_eq!(cards(&g, 0), 2);
}

#[test]
fn lantern_of_undersight_draws_from_below() {
    let mut g = pod(2);
    let bottom = g.add_card_to_library(0, catalog::craw_wurm());
    ready(&mut g, 0, catalog::lantern_of_undersight());
    draws(&mut g, 0, 1);
    assert!(in_hand(&g, 0, bottom));
}

#[test]
fn opponents_pay_the_colorshifted_taxes() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::white_rhystic_study());
    script(&mut g, [yes()]);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    for c in [Color::Green, Color::Green] {
        g.players[1].mana_pool.add(c, 1);
    }
    let spell = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 1);

    // Two damage if they'll have it, else a Treasure.
    for take in [true, false] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::red_smothering_tithe());
        script(&mut g, [DecisionAnswer::Bool(take)]);
        draws(&mut g, 1, 1);
        assert_eq!((life(&g, 1), named(&g, "Treasure")), if take { (18, 0) } else { (20, 1) });
    }
}

#[test]
fn patient_turtle_waits_its_turn() {
    for (first, body) in [(0, (3, 3)), (1, (5, 5))] {
        let mut g = pod(2);
        g.starting_player = first;
        let turtle = enters(&mut g, 0, catalog::patient_turtle());
        assert_eq!(pt(&g, turtle), body);
    }
}

#[test]
fn sweepers() {
    let mut g = pod(2);
    let lands: Vec<_> = (0..5).map(|_| ready(&mut g, 0, catalog::forest())).collect();
    for &id in &lands {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::wrath_of_leknif(), &[]);
    assert!(!on_board(&g, bear));
    assert_eq!(lands.iter().filter(|&&id| !tapped(&g, id)).count(), 4);

    // Rats live, and each player's Army is as large as their Rats are many.
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::ravenous_rats());
    }
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::rat_of_god(), &[]);
    assert!(!on_board(&g, bear) && named(&g, "Ravenous Rats") == 2);
    let army = tokens(&g, 0)[0];
    assert_eq!(count(&g, army, CounterType::PlusOnePlusOne), 2);
    assert!(g.computed_permanent(army).unwrap().subtypes().creature_types.contains(&CreatureType::Rat));

    let mut g = pod(2);
    let flier = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::wrath_of_oko(), &[]);
    let elk = g.computed_permanent(flier).unwrap();
    assert_eq!((pt(&g, flier), has(&g, flier, Keyword::Flying)), ((3, 3), false));
    assert!(elk.subtypes().creature_types == [CreatureType::Elk]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, flier), (3, 3), "for good");
}

#[test]
fn corrupted_key_works_turned() {
    let mut g = pod(2);
    let (key, bear) = (ready(&mut g, 0, catalog::corrupted_key()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(!has(&g, bear, Keyword::Menace));
    g.battlefield_find_mut(key).unwrap().tapped = true;
    assert!(has(&g, bear, Keyword::Menace) && has(&g, bear, Keyword::Deathtouch));
}

#[test]
fn mini_apolis_shrinks_what_they_cast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::welcome_to_mini_apolis());
    g.active_player_idx = 1;
    let angel = hand(&mut g, 1, catalog::serra_angel());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let spell = GameAction::CastSpell { card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).unwrap();
    drain_stack(&mut g);
    let copy = tokens(&g, 0)[0];
    assert!(pt(&g, copy) == (1, 1) && has(&g, copy, Keyword::Flying) && pt(&g, angel) == (4, 4));
}

#[test]
fn attackers() {
    let mut g = pod(2);
    let swarm = ready(&mut g, 0, catalog::swarm_of_locus());
    ready(&mut g, 0, catalog::the_forgotten_place());
    assert!(attack(&mut g, swarm, 1));
    assert_eq!(pt(&g, swarm), (3, 1), "itself and the land");

    let mut g = pod(2);
    let steed = ready(&mut g, 0, catalog::incisor_steed());
    ready(&mut g, 0, catalog::ornithopter());
    ready(&mut g, 0, catalog::ornithopter());
    assert_eq!(pt(&g, steed), (1, 4));
    g.players[1].poison_counters = 3;
    assert_eq!(pt(&g, steed), (4, 4));

    let mut g = pod(2);
    let bane = enters(&mut g, 0, catalog::tarkiran_towelsbane());
    let rebels = tokens(&g, 0);
    assert_eq!(rebels.len(), 5);
    rebels.iter().chain([&bane]).for_each(|&id| g.clear_sickness(id));
    assert!(attack_all(&mut g, &rebels.iter().map(|&id| (id, 1)).collect::<Vec<_>>()));
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 15));
}

#[test]
fn tappers_that_draw() {
    let mut g = pod(2);
    let strange = ready(&mut g, 0, catalog::doctor_strange_master_of_magic());
    assert!(!activate(&mut g, strange, 0, &[]));
    cast(&mut g, catalog::sol_ring(), &[]);
    assert!(activate(&mut g, strange, 0, &[]) && cards(&g, 0) == 1 && pt(&g, strange) == (3, 4));

    let mut g = pod(2);
    let zatcatl = ready(&mut g, 0, catalog::the_massive_zatcatl());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(cards(&g, 0), 1);
    ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(mana_from(&mut g, zatcatl, 0), 3);

    // A Goblin off the top is playable; a land isn't.
    let mut g = pod(2);
    let savant = ready(&mut g, 0, catalog::goblin_savant());
    let goblin = on_top(&mut g, 0, catalog::raging_goblin());
    assert!(activate(&mut g, savant, 0, &[]) && exiled(&g, goblin));
    assert!(g.exile.iter().find(|c| c.id == goblin).unwrap().may_play_until.is_some());
    untapped(&mut g, savant);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, savant, 0, &[]));
    assert!(g.exile.iter().find(|c| c.id == bear).unwrap().may_play_until.is_none());
}

#[test]
fn knowing_is_half_the_battle_and_the_other_half() {
    let mut g = pod(2);
    cast(&mut g, catalog::knowing_half_the_battle(), &[]);
    assert_eq!(cards(&g, 0), 3);
    cast(&mut g, catalog::start_fire(), &[]);
    let warriors = tokens(&g, 0);
    assert!(warriors.len() == 2 && has(&g, warriors[0], Keyword::Vigilance));
}

#[test]
fn the_juzam_master_bills_you_for_each() {
    let mut g = pod(2);
    let (master, bear) = (ready(&mut g, 0, catalog::the_juzam_master()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert_eq!((pt(&g, master), pt(&g, bear)), ((5, 5), (3, 2)));
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 18);
}

#[test]
fn entry_counters() {
    let mut g = pod(2);
    let henge = ready(&mut g, 0, catalog::the_alright_henge());
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(on_board(&g, henge) && pt(&g, bear) == (3, 3));
    let dogs = ready(&mut g, 0, catalog::isamaru_and_yoshimaru());
    enters(&mut g, 0, catalog::llanowar_elves());
    enters(&mut g, 0, catalog::hill_giant());
    assert_eq!(count(&g, dogs, CounterType::PlusOnePlusOne), 1);

    let mut g = pod(2);
    let cobra = ready(&mut g, 0, catalog::locus_cobra());
    enters(&mut g, 0, catalog::forest());
    assert_eq!((pt(&g, cobra), g.players[0].mana_pool.total()), ((1, 1), 1));
    enters(&mut g, 0, catalog::cloudpost());
    assert_eq!(pt(&g, cobra), (2, 2));
}

#[test]
fn establishing_shot_opens_louder() {
    let mut g = pod(2);
    cast(&mut g, catalog::establishing_shot(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 17);
    cast(&mut g, catalog::establishing_shot(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 15);
}

#[test]
fn granted_keywords() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let fear = ready(&mut g, 0, catalog::fear_of_fear_itself());
    assert!(activate(&mut g, fear, 0, &[perm(bear)]) && has(&g, bear, Keyword::Fear));
    cast(&mut g, catalog::math_is_for_blockers(), &[]);
    assert!([Keyword::DoubleStrike, Keyword::Trample, Keyword::MustAttack].into_iter().all(|k| has(&g, bear, k)));

    let mut g = pod(2);
    let cats = ready(&mut g, 0, catalog::rin_and_seri_inseparabler());
    let lion = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let types = g.computed_permanent(lion).unwrap();
    assert!(types.subtypes().creature_types.contains(&CreatureType::Dog) && has(&g, lion, Keyword::Haste));
    assert!(on_board(&g, cats));
}

#[test]
fn sliv_mizzet_teaches_the_brood() {
    let mut g = pod(2);
    let hive = ready(&mut g, 0, catalog::sliv_mizzet_hivemind());
    let sliver = ready(&mut g, 0, catalog::metallic_sliver());
    assert!(has(&g, sliver, Keyword::Flying));
    script(&mut g, [DecisionAnswer::Target(Target::Player(1)), DecisionAnswer::Target(Target::Player(1))]);
    assert!(activate(&mut g, sliver, 0, &[]));
    assert_eq!((cards(&g, 0), life(&g, 1)), (1, 18));
    assert!(on_board(&g, hive));
}

#[test]
fn uktabi_kong_breaks_everything_and_breeds() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let kong = enters(&mut g, 0, catalog::uktabi_kong());
    g.clear_sickness(kong);
    assert!(!on_board(&g, ring) && !activate(&mut g, kong, 0, &[]));
    let ape = ready(&mut g, 0, catalog::kird_ape());
    assert!(activate(&mut g, kong, 0, &[]) && tapped(&g, ape) && named(&g, "Ape") == 1);
}

#[test]
fn first_stage_does_five_things() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::first_stage_of_magic_design(), &[Target::Player(1), perm(bear)]);
    assert_eq!((life(&g, 0), life(&g, 1), cards(&g, 0), pt(&g, bear)), (23, 17, 3, (5, 5)));
}

/// CR 205.1a — it stops being a creature, and keeps its abilities.
#[test]
fn enchantmentize_leaves_an_enchantment() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    cast(&mut g, catalog::enchantmentize(), &[perm(elf)]);
    let it = g.computed_permanent(elf).unwrap();
    assert_eq!(*it.card_types(), [CardType::Enchantment]);
    assert_eq!(mana_from(&mut g, elf, 0), 1);
}

#[test]
fn life_cloud_gives_everyone_x() {
    let mut g = pod(2);
    for seat in 0..2 {
        bury(&mut g, seat, catalog::grizzly_bears());
        bury(&mut g, seat, catalog::forest());
    }
    let cloud = hand(&mut g, 0, catalog::life_cloud());
    assert!(cast_x(&mut g, cloud, &[], Some(1), None));
    for seat in 0..2 {
        assert_eq!((life(&g, seat), cards(&g, seat)), (21, 1));
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == seat).count(), 2);
    }
}

#[test]
fn teferi_gives_flash_to_creatures_alone() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::teferi_druid_of_argoth());
    g.active_player_idx = 1;
    assert!(legal(&g, catalog::grizzly_bears(), &[]) && !legal(&g, catalog::sol_ring(), &[]));
    g.active_player_idx = 0;
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let spell = GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(spell).is_err());
}

#[test]
fn search_elemental_scries_and_grows() {
    let mut g = pod(2);
    let looker = ready(&mut g, 0, catalog::search_elemental());
    let source = bury(&mut g, 0, catalog::island());
    let search = Effect::Search {
        who: crabomination::effect::PlayerRef::You,
        filter: crabomination::card::SelectionRequirement::Land,
        to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::You),
    };
    resolve(&mut g, &search, source, 0);
    assert!(pt(&g, looker) == (2, 2) && has(&g, looker, Keyword::Unblockable));
}

#[test]
fn elemental_my_dear_counts_the_clues() {
    let mut g = pod(2);
    let dear = hand(&mut g, 0, catalog::elemental_my_dear());
    assert!(cast_x(&mut g, dear, &[], Some(3), None));
    let elemental = g.battlefield.iter().find(|c| c.definition.name == "Elemental").unwrap().id;
    assert_eq!((named(&g, "Clue"), pt(&g, elemental)), (3, (3, 3)));
}

#[test]
fn land_traders_leave_a_land() {
    for (def, index, victim, gift) in [
        (catalog::dwarven_confluencer(), 0, catalog::forest(), "Mana Confluence"),
        (catalog::waste_land(), 1, catalog::cloudpost(), "Wastes"),
    ] {
        let mut g = pod(2);
        let (id, land) = (ready(&mut g, 0, def), ready(&mut g, 1, victim));
        assert!(activate(&mut g, id, index, &[perm(land)]));
        let gift = g.battlefield.iter().find(|c| c.definition.name == gift).expect(gift);
        assert!(!on_board(&g, land) && gift.controller == 1);
    }
}

#[test]
fn foods() {
    let mut g = pod(2);
    let dog = enters(&mut g, 0, catalog::char_dog());
    assert_eq!(life(&g, 0) + life(&g, 1), 34);
    g.clear_sickness(dog);
    let before = life(&g, 0);
    assert!(activate(&mut g, dog, 0, &[]) && life(&g, 0) == before + 3);

    let mut g = pod(2);
    for (mode, after) in [(0, (20, 19, 0, 0)), (1, (20, 19, 2, 0)), (2, (23, 19, 2, 1))] {
        let spud = ready(&mut g, 0, catalog::potatoes());
        let aim: &[Target] = if mode == 0 { &[Target::Player(1)] } else { &[] };
        assert!(activate_x(&mut g, spud, 0, aim, None, Some(mode)));
        assert_eq!((life(&g, 0), life(&g, 1), named(&g, "Food"), cards(&g, 0)), after);
    }

    let mut g = pod(2);
    let oven = enters(&mut g, 0, catalog::cat_oven());
    assert!(activate(&mut g, oven, 0, &[]));
    assert_eq!((named(&g, "Food"), named(&g, "Cat"), life(&g, 0), life(&g, 1)), (0, 1, 21, 19));

    let mut g = pod(2);
    let pie = ready(&mut g, 0, catalog::color_pie());
    let card = bury(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, pie, 0, &[Target::Player(0), perm(card)]));
    assert_eq!((life(&g, 0), life(&g, 1), cards(&g, 0), exiled(&g, card)), (23, 19, 1, true));

    // Every Food of the Teakeeper's scalds.
    let mut g = pod(2);
    enters(&mut g, 0, catalog::the_bearded_teakeeper());
    let cup = tokens(&g, 0)[0];
    assert!(activate(&mut g, cup, 1, &[Target::Player(1)]) && life(&g, 1) == 18);
}

/// CR 702.62 — no mana cost, so only off suspend.
#[test]
fn deep_dish_pizza_is_worth_the_wait() {
    let mut g = pod(2);
    let pizza = hand(&mut g, 0, catalog::deep_dish_pizza());
    assert!(!cast_x(&mut g, pizza, &[], None, None));
    let pizza = ready(&mut g, 0, catalog::deep_dish_pizza());
    let held = cards(&g, 0);
    assert!(activate(&mut g, pizza, 0, &[]));
    assert_eq!((life(&g, 0), life(&g, 1), cards(&g, 0)), (23, 17, held + 3));
}

#[test]
fn glorious_dragon_kin_shields_the_shiny() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    let kin = enters(&mut g, 0, catalog::glorious_dragon_kin());
    let (top, bear) = (ready(&mut g, 0, catalog::ornithopter()), ready(&mut g, 0, catalog::grizzly_bears()));
    let red = Keyword::Protection(Color::Red);
    assert!(has(&g, kin, red.clone()) && has(&g, top, red.clone()) && !has(&g, bear, red));
}

#[test]
fn avacyn_and_griselbrand_draw_for_the_flock() {
    let mut g = pod(2);
    let both = ready(&mut g, 0, catalog::avacyn_and_griselbrand());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, both, 0, &[]) && activate(&mut g, both, 0, &[]) && !activate(&mut g, both, 0, &[]));
    assert!(has(&g, bear, Keyword::Indestructible));
    assert_eq!((life(&g, 0), cards(&g, 0)), (4, 4));
}

#[test]
fn the_roaring_toeclaws_wake_bigger() {
    let mut g = pod(2);
    let claws = ready(&mut g, 0, catalog::the_roaring_toeclaws());
    let (wurm, bear) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears()));
    for id in [claws, wurm, bear] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
        resolve(&mut g, &Effect::Untap { what: Selector::This, up_to: None }, id, 0);
    }
    assert_eq!([claws, wurm, bear].map(|id| pt(&g, id)), [(10, 10), (12, 10), (2, 2)]);
}

/// Each charm's modes, in order.
#[test]
fn charms() {
    let mut g = pod(2);
    let mode = |g: &mut GameState, def: CardDefinition, m, targets: &[Target]| {
        let name = def.name;
        let id = hand(g, 0, def);
        assert!(cast_x(g, id, targets, None, Some(m)), "{name} {m}");
    };
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    mode(&mut g, catalog::tarkir_charm(), 0, &[perm(wurm)]);
    assert!(!on_board(&g, wurm));
    mode(&mut g, catalog::tarkir_charm(), 1, &[]);
    assert_eq!(named(&g, "Goblin"), 3);
    let dragon = g.add_card_to_library(0, catalog::shivan_dragon());
    script(&mut g, [DecisionAnswer::Search(Some(dragon))]);
    mode(&mut g, catalog::tarkir_charm(), 2, &[]);
    assert!(in_hand(&g, 0, dragon));

    let mut g = pod(2);
    mode(&mut g, catalog::kamigawa_charm(), 0, &[]);
    assert_eq!((life(&g, 0), cards(&g, 0)), (26, 1));
    let lands: Vec<_> = (0..2).map(|_| g.add_card_to_library(0, catalog::forest())).collect();
    script(&mut g, lands.iter().map(|&id| DecisionAnswer::Search(Some(id))));
    mode(&mut g, catalog::kamigawa_charm(), 1, &[]);
    assert!(tapped(&g, lands[0]) && in_hand(&g, 0, lands[1]));
    let legend = g.add_card_to_library(0, catalog::isamaru_hound_of_konda());
    script(&mut g, [DecisionAnswer::Search(Some(legend))]);
    mode(&mut g, catalog::kamigawa_charm(), 2, &[]);
    assert!(in_hand(&g, 0, legend));

    let mut g = pod(2);
    let (ring, giant) = (ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 1, catalog::craw_wurm()));
    let small = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = g.add_card_to_library(0, catalog::exploration());
    script(&mut g, [DecisionAnswer::Search(Some(aura))]);
    mode(&mut g, catalog::theros_charm(), 0, &[]);
    mode(&mut g, catalog::theros_charm(), 1, &[perm(ring)]);
    mode(&mut g, catalog::theros_charm(), 2, &[perm(giant)]);
    assert!(in_hand(&g, 0, aura) && exiled(&g, ring) && in_graveyard(&g, 1, giant));
    let id = hand(&mut g, 0, catalog::theros_charm());
    assert!(!cast_x(&mut g, id, &[perm(small)], None, Some(2)), "power 4 or greater");

    let mut g = pod(2);
    let bolt = g.add_card_to_library(0, catalog::counterspell());
    script(&mut g, [DecisionAnswer::Search(Some(bolt))]);
    mode(&mut g, catalog::ulgrotha_charm(), 0, &[]);
    assert!(in_hand(&g, 0, bolt));
    for _ in 0..3 {
        hand(&mut g, 1, catalog::forest());
    }
    mode(&mut g, catalog::ulgrotha_charm(), 2, &[Target::Player(1)]);
    let islands = g.players[1].hand.iter().filter(|c| c.definition.name == "Island").count();
    assert_eq!((cards(&g, 1), islands), (3, 2));

    // Oil: the second mode wants a creature, artifact or planeswalker spell.
    let mut g = pod(2);
    mode(&mut g, catalog::more_of_that_strange_oil(), 0, &[]);
    assert_eq!(cards(&g, 0), 1);
}

/// Counter magic answers a spell on the stack.
#[test]
fn answers_on_the_stack() {
    let their_bear = |g: &mut GameState| {
        g.active_player_idx = 1;
        let bear = hand(g, 1, catalog::grizzly_bears());
        flood(g, 1);
        g.priority.player_with_priority = 1;
        let spell = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(spell).unwrap();
        bear
    };
    let mut g = pod(2);
    let bear = their_bear(&mut g);
    let oil = hand(&mut g, 0, catalog::more_of_that_strange_oil());
    assert!(cast_x(&mut g, oil, &[perm(bear)], None, Some(1)) && in_graveyard(&g, 1, bear));
    let bear = their_bear(&mut g);
    let charm = hand(&mut g, 0, catalog::ulgrotha_charm());
    assert!(cast_x(&mut g, charm, &[perm(bear)], None, Some(1)));
    assert_eq!(g.players[1].library[0].id, bear);

    // A Bolt, copied for a life and a red card.
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    let (force, _) = (hand(&mut g, 0, catalog::force_of_rowan()), hand(&mut g, 0, catalog::shivan_dragon()));
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    let pitch = g.players[0].hand.iter().find(|c| c.definition.name == "Shivan Dragon").unwrap().id;
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: force,
        pitch_card: Some(pitch),
        target: Some(perm(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1), exiled(&g, pitch)), (19, 14, true));
}

#[test]
fn cyclopean_titan_sinks_two_lands() {
    let mut g = pod(2);
    let (titan, bear) = (ready(&mut g, 0, catalog::cyclopean_titan()), ready(&mut g, 1, catalog::grizzly_bears()));
    let lands = [ready(&mut g, 1, catalog::forest()), ready(&mut g, 1, catalog::island())];
    assert!(activate(&mut g.clone(), titan, 0, &[perm(bear)]));
    destroy(&mut g, titan);
    assert!(exiled(&g, titan));
    use crabomination::card::LandType;
    assert!(lands.iter().all(|&id| g.computed_permanent(id).unwrap().subtypes().land_types == [LandType::Swamp]));
}

#[test]
fn partners_find_and_help_each_other() {
    let mut g = pod(2);
    let alena = g.add_card_to_library(0, catalog::alena_frontline_rush());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(alena))]);
    let halana = enters(&mut g, 0, catalog::halana_covering_fire());
    assert!(in_hand(&g, 0, alena));
    let alena = ready(&mut g, 0, catalog::alena_frontline_rush());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(pt(&g, alena).0 >= 2 && pt(&g, halana).0 == 2 && has(&g, halana, Keyword::Haste));
}

#[test]
fn peel_out_fogs_and_feeds() {
    let mut g = pod(2);
    let raider = ready(&mut g, 1, catalog::craw_wurm());
    g.active_player_idx = 1;
    assert!(attack(&mut g, raider, 0));
    cast(&mut g, catalog::peel_out(), &[]);
    combat(&mut g);
    assert_eq!(life(&g, 0), 20);
    let banana = tokens(&g, 0)[0];
    assert_eq!((mana_from(&mut g, banana, 0), life(&g, 0)), (1, 22));
}

/// The plane is as large as its pilot's Bears.
#[test]
fn the_bear_force_flies() {
    for def in [catalog::the_bear_force_pilot(), catalog::the_bear_force_pilot_runner()] {
        let mut g = pod(2);
        let pilot = enters(&mut g, 0, def);
        ready(&mut g, 0, catalog::grizzly_bears());
        let plane = tokens(&g, 0)[0];
        g.clear_sickness(pilot);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Crew { vehicle: plane, crew_creatures: vec![pilot] }).unwrap();
        drain_stack(&mut g);
        assert!(pt(&g, plane) == (2, 2) && has(&g, plane, Keyword::Flying));
    }
}

#[test]
fn leisure_bicycle_takes_its_rider_exploring() {
    let mut g = pod(2);
    let (bike, rider) = (ready(&mut g, 0, catalog::leisure_bicycle()), ready(&mut g, 0, catalog::grizzly_bears()));
    let idler = ready(&mut g, 0, catalog::hill_giant());
    on_top(&mut g, 0, catalog::craw_wurm());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Crew { vehicle: bike, crew_creatures: vec![rider] }).unwrap();
    drain_stack(&mut g);
    assert!(attack(&mut g, bike, 1));
    assert_eq!((pt(&g, rider), pt(&g, idler)), ((3, 3), (3, 3)));
}

#[test]
fn black_tulip_blooms_on_turn_six() {
    let mut g = pod(2);
    let tulip = ready(&mut g, 0, catalog::black_tulip());
    g.players[0].turns_begun = 4;
    assert!(!activate(&mut g, tulip, 0, &[]));
    g.players[0].turns_begun = 6;
    assert_eq!(mana_from(&mut g, tulip, 0), 3);
}

#[test]
fn stone_drake_distracts_or_enthralls() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Target(perm(land))]);
    enters(&mut g, 0, catalog::stone_drake());
    assert!(tapped(&g, land) && cards(&g, 0) == 1);
}

/// CR 702.31 — horsemanship, for the commanders beside it too.
#[test]
fn the_dilu_horse_mounts_the_commanders() {
    let mut g = edh(2);
    let horse = ready(&mut g, 0, catalog::the_dilu_horse());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, horse, Keyword::Horsemanship) && !has(&g, bear, Keyword::Horsemanship));
    g.players[0].commanders.push(bear);
    assert!(has(&g, bear, Keyword::Horsemanship));
}

#[test]
fn the_dogronmaster_cloaks_dragons_and_dogs() {
    let mut g = pod(2);
    let master = enters(&mut g, 0, catalog::the_dogronmaster());
    assert_eq!((pt(&g, master), has(&g, master, Keyword::Trample)), ((5, 4), true));
    enters(&mut g, 0, catalog::grizzly_bears());
    let dog = enters(&mut g, 0, catalog::isamaru_hound_of_konda());
    assert_eq!((named(&g, "Armadillo Cloak"), pt(&g, dog)), (2, (4, 4)));
    g.clear_sickness(dog);
    assert!(attack(&mut g, dog, 1));
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (24, 16));
}

#[test]
fn oilskelion_is_oiled_by_the_colors() {
    let mut g = pod(2);
    let skel = hand(&mut g, 0, catalog::oilskelion());
    for c in [Color::White, Color::Blue, Color::Red] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(2);
    let spell = GameAction::CastSpell { card_id: skel, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, skel, CounterType::Oil), 3);
    assert!(activate(&mut g, skel, 0, &[Target::Player(1)]));
    assert_eq!((count(&g, skel, CounterType::Oil), life(&g, 1)), (2, 19));
}

#[test]
fn forestfolk_come_and_go() {
    let mut g = pod(2);
    let land = g.add_card_to_library(0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(land))]);
    let folk = enters(&mut g, 0, catalog::forestfolk());
    assert!(on_board(&g, land) && tapped(&g, land));
    destroy(&mut g, folk);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn phyrexian_broodstar_counts_its_kin() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::phyrexian_ornithopter());
    ready(&mut g, 0, catalog::incisor_steed());
    let star = hand(&mut g, 0, catalog::phyrexian_broodstar());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 7);
    let spell = GameAction::CastSpell { card_id: star, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(spell).expect("one Phyrexian makes it seven");
    drain_stack(&mut g);
    assert_eq!(pt(&g, star), (2, 2));
}

#[test]
fn the_wiley_speedster_has_three_tricks() {
    for (mode, check) in [(1, "ping"), (2, "gold")] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::the_wiley_speedster());
        script(&mut g, [DecisionAnswer::Mode(mode), DecisionAnswer::Target(Target::Player(1))]);
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!((life(&g, 1), named(&g, "Treasure")), if check == "ping" { (19, 0) } else { (20, 1) });
    }
}

#[test]
fn eldest_dragon_highlander_leads_the_elders() {
    let mut g = pod(2);
    let eldest = ready(&mut g, 0, catalog::eldest_dragon_highlander());
    let young = ready(&mut g, 0, catalog::shivan_dragon());
    assert!(activate(&mut g, eldest, 0, &[]));
    assert_eq!((pt(&g, eldest), pt(&g, young)), ((14, 14), (5, 5)));
    g.players[0].mana_pool.empty();
    upkeep(&mut g, 0);
    assert!(!on_board(&g, eldest));
}

/// CR 702.56 — replicate copies the whole meal.
#[test]
fn ate_o_clock_does_everything() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    cast(&mut g, catalog::ate_o_clock(), &[perm(bear)]);
    assert_eq!((count(&g, bear, CounterType::PlusOnePlusOne), named(&g, "Clue")), (2, 1));
    destroy(&mut g, bear);
    assert!(on_board(&g, bear) && tapped(&g, bear));
}
