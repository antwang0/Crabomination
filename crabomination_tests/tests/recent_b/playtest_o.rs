//! `decks::playtest_o` and `decks::unknown_event_f`, one test a rule.

use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn act(g: &mut GameState, seat: usize, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn only(g: &GameState, name: &str) -> CardId {
    g.battlefield.iter().find(|c| c.definition.name == name).unwrap_or_else(|| panic!("no {name}")).id
}

// ── `playtest_o` ────────────────────────────────────────────────────────────

#[test]
fn who_may_block() {
    let mut g = pod(2);
    let siege = ready(&mut g, 0, catalog::siege_elemental());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(wurm).unwrap().tapped = true;
    attack(&mut g, siege, 1);
    assert!(!block(&mut g.clone(), &[(bear, siege)]));
    assert!(block(&mut g, &[(wurm, siege)]));
    // Lazier Goblin: not before it is motivated, and that once.
    let mut g = pod(2);
    let goblin = enters(&mut g, 0, catalog::lazier_goblin());
    drain_stack(&mut g);
    g.clear_sickness(goblin);
    assert!(!attack(&mut g.clone(), goblin, 1));
    assert!(activate(&mut g, goblin, 0, &[]));
    assert!(!activate(&mut g.clone(), goblin, 0, &[]));
    assert!(attack(&mut g, goblin, 1));
}

#[test]
fn small_medium_large() {
    let sizes = [catalog::grizzly_bears as fn() -> CardDefinition, catalog::hill_giant, catalog::craw_wurm];
    for (mode, left) in [(0, [1, 2]), (1, [0, 2]), (2, [0, 1])] {
        let mut g = pod(2);
        let ids = sizes.map(|d| ready(&mut g, 1, d()));
        let id = hand(&mut g, 0, catalog::scaled_destruction());
        assert!(cast_x(&mut g, id, &[], None, Some(mode)));
        let alive: Vec<usize> = (0..3).filter(|&i| on_board(&g, ids[i])).collect();
        assert_eq!(alive, left, "mode {mode}");
    }
}

#[test]
fn plane_merge_elf_looks_and_counts_kin() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::plane_merge_elf());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    let elf = only(&g, "Elf Warrior");
    assert_eq!(pt(&g, elf), (2, 2), "it entered, a Warrior like its maker");
}

#[test]
fn personal_decoy_takes_no_attacks() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let duck = cast(&mut g, catalog::personal_decoy(), &[]);
    assert_eq!(count(&g, duck, CounterType::Loyalty), 20);
    g.active_player_idx = 1;
    assert!(!attack(&mut g.clone(), bear, 0));
    destroy(&mut g, duck);
    assert!(exiled(&g, duck));
}

#[test]
fn loopy_lobster_goes_round() {
    let mut g = pod(2);
    let lobster = enters(&mut g, 0, catalog::loopy_lobster());
    g.clear_sickness(lobster);
    let mut seen = vec![pt(&g, lobster)];
    for _ in 0..4 {
        if tapped(&g, lobster) {
            g.battlefield_find_mut(lobster).unwrap().tapped = false;
        }
        resolve(&mut g, &Effect::Tap { what: crabomination::effect::Selector::This }, lobster, 0);
        seen.push(pt(&g, lobster));
    }
    assert_eq!(seen, [(1, 4), (4, 1), (2, 4), (4, 4), (1, 4)]);
}

#[test]
fn a_curse_of_a_token() {
    let mut g = pod(3);
    let witch = enters(&mut g, 0, catalog::celestine_cave_witch());
    drain_stack(&mut g);
    g.clear_sickness(witch);
    assert_eq!(named(&g, "Insect"), 2);
    script(&mut g, [yes(), yes()]);
    attack(&mut g, witch, 2);
    drain_stack(&mut g);
    assert_eq!((named(&g, "Insect"), named(&g, "Curse")), (1, 1));
    upkeep(&mut g, 1);
    upkeep(&mut g, 2);
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 19));
}

#[test]
fn counters_that_run_out() {
    let mut g = pod(2);
    let mine = enters(&mut g, 0, catalog::gold_mine());
    for _ in 0..5 {
        g.battlefield_find_mut(mine).unwrap().tapped = false;
        assert!(act(&mut g, 0, mine, 1, &[]));
    }
    g.battlefield_find_mut(mine).unwrap().tapped = false;
    assert!(!act(&mut g, 0, mine, 1, &[]));
    // Dairy Cow: five for each Forest and each Plant.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forest());
    ready(&mut g, 0, catalog::wall_of_roots());
    let cow = cast(&mut g, catalog::dairy_cow(), &[]);
    assert_eq!(count(&g, cow, CounterType::Milk), 10);
}

#[test]
fn witty_demon_reads_the_deck() {
    for (size, hurt) in [(60, 4), (73, 0)] {
        let mut g = pod(2);
        g.players[0].starting_deck_size = size;
        cast(&mut g, catalog::witty_demon(), &[]);
        assert_eq!(20 - life(&g, 0), hurt, "{size} cards");
    }
}

#[test]
fn vuzzle_spaceship_loses_its_hull() {
    let mut g = pod(2);
    let ship = cast(&mut g, catalog::vuzzle_spaceship(), &[]);
    assert_eq!((pt(&g, ship), has(&g, ship, Keyword::Flying)), ((6, 6), true));
    cast(&mut g, catalog::shock(), &[perm(ship)]);
    assert_eq!((pt(&g, ship), has(&g, ship, Keyword::Flying)), ((4, 4), false));
    g.clear_sickness(ship);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    attack(&mut g, ship, 1);
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn everyone_gets_a_lotus() {
    let mut g = pod(3);
    script(&mut g, [yes(), yes()]);
    let lotus = cast(&mut g, catalog::mirrored_lotus(), &[]);
    let of = |g: &GameState, seat| g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == "Mirrored Lotus").count();
    assert_eq!((of(&g, 0), of(&g, 1), of(&g, 2)), (1, 1, 1));
    assert_eq!(named(&g, "Mirrored Lotus"), 3, "a copy reflects nothing");
    assert!(activate(&mut g, lotus, 0, &[]));
    assert!(exiled(&g, lotus));
}

#[test]
fn a_new_commander() {
    let mut g = edh(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::youre_in_command(), &[perm(bear)]);
    assert_eq!(g.players[0].commanders, vec![bear]);
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    cast(&mut g, catalog::fog(), &[]);
    assert!(g.players[0].command.iter().any(|c| c.id == bear));
}

#[test]
fn vazal_borrows_from_everyone() {
    let mut g = pod(2);
    let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
    let vazal = ready(&mut g, 0, catalog::vazal_the_compleat());
    assert!(activate(&mut g, vazal, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
    assert!(!tapped(&g, pinger) && tapped(&g, vazal));
}

#[test]
fn a_lich_that_does_not_die() {
    let mut g = pod(2);
    let lich = cast(&mut g, catalog::everlasting_lich(), &[]);
    cast(&mut g, catalog::wrath_of_god(), &[]);
    resolve(&mut g, &Effect::SacrificeSource, lich, 0);
    assert_eq!((on_board(&g, lich), pt(&g, lich)), (true, (4, 0)));
}

#[test]
fn instants_wait_for_something_to_answer() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::priority_avenger());
    assert!(!legal(&g, catalog::lightning_bolt(), &[Target::Player(1)]));
    flood(&mut g, 0);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    assert!(legal(&g, catalog::lightning_bolt(), &[Target::Player(1)]));
}

#[test]
fn narod_counts_mana() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::narod_the_beige_flower());
    let shadow = ready(&mut g, 0, catalog::deaths_shadow());
    g.players[0].life = 5;
    attack(&mut g, shadow, 1);
    combat(&mut g);
    assert_eq!(life(&g, 1), 19, "8/8 for one mana");
}

#[test]
fn an_instant_creature() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let colt = hand(&mut g, 0, catalog::lightning_colt());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(cast_x(&mut g, colt, &[], None, None), "on their turn");
    assert!(on_board(&g, colt));
    assert_eq!(life(&g, 1), 17);
}

#[test]
fn an_insect_bought_back() {
    let mut g = pod(2);
    flood(&mut g, 0);
    let bug = hand(&mut g, 0, catalog::innocuous_insect());
    let held = cards(&g, 0);
    g.perform_action(GameAction::CastSpellBuyback { card_id: bug, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, bug) && !on_board(&g, bug));
    assert_eq!(cards(&g, 0), held + 1, "and a card for the cast");
}

#[test]
fn bucket_list_done() {
    let mut g = pod(2);
    let list = ready(&mut g, 0, catalog::bucket_list());
    let held = cards(&g, 0);
    for def in [catalog::ornithopter(), catalog::grizzly_bears(), catalog::fog(), catalog::rest_in_peace()] {
        cast(&mut g, def, &[]);
    }
    assert_eq!(cards(&g, 0) - held, 3, "the Ornithopter checked off both of its types");
    assert!(on_board(&g, list));
    let held = cards(&g, 0);
    cast(&mut g, catalog::flame_rift(), &[]);
    assert!(!on_board(&g, list));
    assert_eq!(cards(&g, 0) - held, 2);
}

// ── `unknown_event_f` ───────────────────────────────────────────────────────

#[test]
fn off_on_an_adventure() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::im_going_on_an_adventure(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    let held = cards(&g, 0);
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    assert_eq!(cards(&g, 0), held + 1, "it explored an Island");
}

#[test]
fn favorites_add_up() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Grizzly Bears".into()), DecisionAnswer::NamedCard("Fog".into())]);
    let keeper = enters(&mut g, 0, catalog::the_keeper_of_favorite_cards());
    drain_stack(&mut g);
    g.clear_sickness(keeper);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(g.battlefield_find(keeper).unwrap().named_card.as_deref(), Some("Grizzly Bears"));
    assert_eq!(pt(&g, bear), (3, 2));
    attack(&mut g, keeper, 1);
    cast(&mut g, catalog::fog(), &[]);
    assert_eq!(named(&g, "Soldier"), 1);
    assert_eq!(pt(&g, bear), (3, 2), "the first is a favorite yet");
}

#[test]
fn the_seasons_turn() {
    let mut g = pod(2);
    let queen = enters(&mut g, 0, catalog::the_underworld_fantasy_queen());
    drain_stack(&mut g);
    g.clear_sickness(queen);
    let season = |g: &GameState| g.battlefield_find(queen).unwrap().chosen_number;
    assert_eq!(season(&g), Some(1));
    upkeep(&mut g, 0);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, theirs);
    assert_eq!(pt(&g, queen), (4, 4), "summer");
    upkeep(&mut g, 0);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, mine);
    assert_eq!((life(&g, 0), life(&g, 1)), (21, 19), "fall");
    upkeep(&mut g, 0);
    assert!(!attack(&mut g.clone(), queen, 1), "winter");
    upkeep(&mut g, 0);
    assert_eq!(season(&g), Some(1));
}

#[test]
fn the_crimson_avenger_answers_in_kind() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::ornithopter());
    flood(&mut g, 1);
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    on_top(&mut g, 0, catalog::llanowar_elves());
    script(&mut g, [yes(), yes()]);
    let hero = hand(&mut g, 0, catalog::the_crimson_avenger());
    assert!(cast_x(&mut g, hero, &[], None, None));
    assert_eq!(named(&g, "Llanowar Elves"), 1, "one mana, like the Bolt");
}

#[test]
fn a_bringer_for_five_colors() {
    let mut g = pod(2);
    let two = hand(&mut g, 0, catalog::bringer_of_green_zeniths_twilight());
    assert!(cast_x(&mut g, two, &[], Some(2), None));
    assert_eq!(pt(&g, two), (4, 4));
    let six = hand(&mut g, 0, catalog::bringer_of_green_zeniths_twilight());
    assert!(cast_x(&mut g, six, &[], Some(6), None));
    assert_eq!(pt(&g, six), (14, 14));
    let alt = hand(&mut g, 0, catalog::bringer_of_green_zeniths_twilight());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative { card_id: alt, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, alt), (12, 12));
    destroy(&mut g, alt);
    assert!(g.players[0].library.iter().any(|c| c.id == alt));
}

#[test]
fn incubators_with_something_in_them() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::phyrexian_cytoshaper());
    drain_stack(&mut g);
    let egg = only(&g, "Incubator");
    assert_eq!(count(&g, egg, CounterType::PlusOnePlusOne), 1);
    enters(&mut g, 0, catalog::grizzly_bears());
    drain_stack(&mut g);
    enters(&mut g, 0, catalog::ornithopter());
    drain_stack(&mut g);
    assert_eq!(count(&g, egg, CounterType::PlusOnePlusOne), 2, "a 0/2 is no bigger than two");
    let mut g = pod(2);
    cast(&mut g, catalog::incubob(), &[]);
    let egg = tokens(&g, 0)[0];
    assert!(activate(&mut g, egg, 0, &[]));
    assert_eq!((g.battlefield_find(egg).unwrap().definition.name, pt(&g, egg)), ("Dark Confidant", (3, 2)));
    assert!(g.computed_permanent(egg).unwrap().subtypes().creature_types.contains(&CreatureType::Phyrexian));
    let held = cards(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn a_compleated_beast_and_its_poison() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::quest_compleated_beast());
    resolve(&mut g, &crabomination::effect::shortcut::mint_lorehold_spirits(1), CardId(0), 1);
    let ghosts = tokens(&g, 1);
    attack(&mut g, beast, 1);
    assert!(!block(&mut g.clone(), &[(ghosts[0], beast)]));
    combat(&mut g);
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (16, 2));
    let who = crabomination::effect::PlayerRef::EachPlayer;
    resolve(&mut g, &Effect::RemoveAllPlayerCounters { who }, CardId(0), 1);
    assert_eq!(g.players[1].poison_counters, 2);
    resolve(&mut g, &crabomination::effect::shortcut::gain_life(3), CardId(0), 1);
    assert_eq!(life(&g, 1), 16);
}

#[test]
fn hosting_season_is_every_day() {
    let mut g = edh(2);
    ready(&mut g, 0, catalog::hosting_season());
    let dog = hand(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.players[0].commanders.push(dog);
    assert!(cast_x(&mut g, dog, &[], None, None));
    assert_eq!(named(&g, "Isamaru, Hound of Konda"), 3, "it and two tokens, none under the legend rule");
    let twin = tokens(&g, 0)[0];
    assert_eq!(pt(&g, twin), (3, 3));
}

#[test]
fn everything_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::seventh_stage_of_magic_design());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14);
    let pinger = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, pinger, 0, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 12);
}

#[test]
fn a_sandwich_untaps() {
    let mut g = pod(2);
    let lunch = ready(&mut g, 0, catalog::ham_sandwich());
    assert!(activate(&mut g, lunch, 0, &[]));
    assert_eq!((life(&g, 1), tapped(&g, lunch)), (19, true));
    enters(&mut g, 0, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert!(!tapped(&g, lunch));
}

#[test]
fn a_tree_with_a_menu() {
    let mut g = pod(3);
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(1), DecisionAnswer::Amount(0)]);
    enters(&mut g, 0, catalog::maitre_tree());
    drain_stack(&mut g);
    let of = |seat| g.battlefield.iter().filter(|c| c.controller == seat && c.is_token).map(|c| c.definition.name).collect::<Vec<_>>();
    assert_eq!((of(0), of(1), of(2)), (vec!["Beast", "Treasure"], vec!["Treasure"], vec![]));
}

#[test]
fn a_mulligan_for_everyone() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 1, catalog::forest());
    }
    cast(&mut g, catalog::chancellor_of_the_mulligan(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 2));
}

#[test]
fn a_squire_heard_everywhere() {
    let mut g = pod(2);
    let squire = ready(&mut g, 0, catalog::syr_konrads_squire());
    destroy(&mut g, squire);
    assert_eq!(life(&g, 1), 19, "died");
    let squire = ready(&mut g, 0, catalog::syr_konrads_squire());
    cast(&mut g, catalog::capsize(), &[perm(squire)]);
    assert_eq!(life(&g, 1), 18, "returned");
}

#[test]
fn no_treasure_for_the_bard() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_no_mana_bard());
    resolve(&mut g, &crabomination::effect::shortcut::mint_treasures(2), CardId(0), 1);
    assert_eq!((named(&g, "Treasure"), life(&g, 1)), (0, 16));
}

#[test]
fn two_of_four_for_anothr() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(5)]);
    let kor = cast(&mut g, catalog::anothr_equipment_commander(), &[]);
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(kor);
    assert!(pt(&g, kor).0 >= 4, "{:?}", pt(&g, kor));
}
