//! Statics whose set or condition asks about their own source: "of the chosen color", "as long as this is untapped",
//! "that shares a card type with the exiled card". A filter that lost sight of its source answered no for everything.

use crabomination::card::{Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn chosen(g: &mut GameState, id: crabomination::card::CardId, color: Color) {
    g.battlefield_find_mut(id).unwrap().chosen_color = Some(color);
}

fn set_tapped(g: &mut GameState, id: crabomination::card::CardId, to: bool) {
    g.battlefield_find_mut(id).unwrap().tapped = to;
}

/// Gauntlet of Power: creatures of the color, and one more from a basic tapped for it.
#[test]
fn a_gauntlets_color() {
    let mut g = pod(2);
    let gauntlet = ready(&mut g, 1, catalog::gauntlet_of_power());
    chosen(&mut g, gauntlet, Color::Green);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert_eq!((pt(&g, bear), pt(&g, giant)), ((3, 3), (3, 3)));
    let forest = ready(&mut g, 0, catalog::forest());
    g.priority.player_with_priority = 0;
    let tap = |card_id| GameAction::ActivateAbility { card_id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.perform_action(tap(forest)).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);
}

/// Teferi's Moat: ground creatures of the color can't attack *you*.
#[test]
fn a_moat_of_one_color() {
    let mut g = pod(3);
    let moat = ready(&mut g, 1, catalog::teferis_moat());
    chosen(&mut g, moat, Color::Green);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert!(!attack(&mut g.clone(), bear, 1) && attack(&mut g.clone(), bear, 2) && attack(&mut g.clone(), giant, 1));
}

/// Shimmer phases out the lands of its type.
#[test]
fn a_shimmer_on_the_forests() {
    let mut g = pod(2);
    let shimmer = ready(&mut g, 0, catalog::shimmer());
    g.battlefield_find_mut(shimmer).unwrap().chosen_land_type = Some(LandType::Forest);
    let forest = ready(&mut g, 1, catalog::forest());
    let island = ready(&mut g, 1, catalog::island());
    assert!(has(&g, forest, Keyword::Phasing) && !has(&g, island, Keyword::Phasing));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, forest) && on_board(&g, island));
}

/// "As long as this creature is untapped / tapped": each reads itself, live.
#[test]
fn statics_that_sleep_with_their_source() {
    let mut g = pod(2);
    let advocate = ready(&mut g, 0, catalog::juniper_order_advocate());
    let raptors = ready(&mut g, 0, catalog::castle_raptors());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((pt(&g, bear), pt(&g, raptors)), ((3, 3), (3, 5)));
    set_tapped(&mut g, advocate, true);
    set_tapped(&mut g, raptors, true);
    assert_eq!((pt(&g, bear), pt(&g, raptors)), ((2, 2), (3, 3)));
}

/// Arcades Sabboth: untapped, and not attacking (a vigilant attacker loses it).
#[test]
fn a_dragon_shelters_the_idle() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::arcades_sabboth());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((pt(&g, bear), pt(&g, dragon), pt(&g, angel)), ((2, 4), (7, 9), (4, 6)));
    set_tapped(&mut g, bear, true);
    assert_eq!(pt(&g, bear), (2, 2));
    assert!(attack(&mut g, angel, 1));
    assert_eq!(pt(&g, angel), (4, 4));
}

/// Lost in the Maze, Oak Street Innkeeper: tapped creatures of yours are hexproof, the second on others' turns.
#[test]
fn hexproof_while_tapped() {
    let mut g = pod(2);
    let maze = ready(&mut g, 0, catalog::lost_in_the_maze());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!has(&g, bear, Keyword::Hexproof));
    set_tapped(&mut g, bear, true);
    assert!(has(&g, bear, Keyword::Hexproof));
    destroy(&mut g, maze);
    ready(&mut g, 0, catalog::oak_street_innkeeper());
    assert!(!has(&g, bear, Keyword::Hexproof));
    g.active_player_idx = 1;
    assert!(has(&g, bear, Keyword::Hexproof));
}

/// Guardian Beast untapped: the Ring can't be destroyed, enchanted or taken; tapped, all three.
#[test]
fn a_beast_guards_the_ring() {
    for asleep in [false, true] {
        let mut g = pod(2);
        let beast = ready(&mut g, 0, catalog::guardian_beast());
        let ring = ready(&mut g, 0, catalog::sol_ring());
        set_tapped(&mut g, beast, asleep);
        let mut taken = g.clone();
        cast_by(&mut taken, 1, catalog::disenchant(), &[perm(ring)]);
        assert_eq!(on_board(&taken, ring), !asleep);
        g.active_player_idx = 1;
        flood(&mut g, 1);
        let card_id = hand(&mut g, 1, catalog::steal_artifact());
        g.priority.player_with_priority = 1;
        let steal = GameAction::CastSpell { card_id, target: Some(perm(ring)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(steal).is_ok(), asleep, "it can't be enchanted");
    }
}

/// Spectral Guardian and Cloak: shroud while it, or the enchanted creature, is untapped.
#[test]
fn shroud_until_it_taps() {
    let mut g = pod(2);
    let guardian = ready(&mut g, 0, catalog::spectral_guardian());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let memnite = ready(&mut g, 1, catalog::memnite());
    assert!(has(&g, ring, Keyword::Shroud) && !has(&g, memnite, Keyword::Shroud));
    set_tapped(&mut g, guardian, true);
    assert!(!has(&g, ring, Keyword::Shroud));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::spectral_cloak(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Shroud));
    set_tapped(&mut g, bear, true);
    assert!(!has(&g, bear, Keyword::Shroud));
}

/// Centaur Omenreader taps for a discount.
#[test]
fn an_omenreaders_discount() {
    let mut g = pod(2);
    let centaur = ready(&mut g, 0, catalog::centaur_omenreader());
    let cheap = |g: &GameState| {
        let mut g = g.clone();
        let card_id = hand(&mut g, 0, catalog::hill_giant());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(1);
        g.players[0].mana_pool.add(Color::Red, 1);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(!cheap(&g));
    set_tapped(&mut g, centaur, true);
    assert!(cheap(&g));
}

/// Cemetery Illuminator: one spell a turn off the top, if it shares a type with what the Spirit exiled.
#[test]
fn a_cemeterys_light() {
    let mut g = pod(2);
    let grave = bury(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![grave])]);
    let spirit = enters(&mut g, 0, catalog::cemetery_illuminator());
    assert_eq!(g.exile.iter().find(|c| c.id == grave).and_then(|c| c.exiled_with), Some(spirit), "{}", asked(&g));
    let from_top = |g: &GameState, def| {
        let mut g = g.clone();
        let card_id = on_top(&mut g, 0, def);
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(from_top(&g, catalog::hill_giant()) && !from_top(&g, catalog::divination()));
}

/// Hexgold Hoverwings: every creature of yours that is equipped, by whatever.
#[test]
fn equipped_by_anything() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hexgold_hoverwings());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blade = ready(&mut g, 0, catalog::bonesplitter());
    assert_eq!(pt(&g, bear), (2, 2));
    assert!(equip(&mut g, blade, bear));
    assert_eq!(pt(&g, bear), (5, 2));
}

/// Rabid Wombat: +2/+2 an Aura, an opponent's too, and an Equipment is none.
#[test]
fn a_wombat_wrapped_up() {
    let mut g = pod(2);
    let wombat = ready(&mut g, 0, catalog::rabid_wombat());
    cast(&mut g, catalog::rancor(), &[perm(wombat)]);
    let blade = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, blade, wombat));
    assert_eq!(pt(&g, wombat), (0 + 2 + 2 + 2, 1 + 2));
}

/// Favor of the Mighty: the greatest mana value among creatures, ties and all.
#[test]
fn the_mightiest_are_favored() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::favor_of_the_mighty());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let safe = |g: &GameState, id| has(g, id, Keyword::Protection(Color::Red));
    assert!(safe(&g, wurm) && !safe(&g, bear));
    let mut other = g.clone();
    let second = ready(&mut other, 0, catalog::craw_wurm());
    assert!(safe(&other, wurm) && safe(&other, second));
    destroy(&mut g, wurm);
    assert!(safe(&g, bear));
}

/// Curse of Hospitality, Triarch Stalker, Beckoning Will-o'-Wisp: creatures attacking *that* player.
#[test]
fn those_who_attack_the_chosen() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::triarch_stalker());
    ready(&mut g, 0, catalog::beckoning_will_o_wisp());
    cast(&mut g, catalog::curse_of_hospitality(), &[Target::Player(2)]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    for id in g.battlefield.iter().filter(|c| c.controller == 0).map(|c| (c.id, c.chosen_player)).collect::<Vec<_>>() {
        if id.1.is_some() {
            g.battlefield_find_mut(id.0).unwrap().chosen_player = Some(2);
        }
    }
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let at = |attacker, p| Attack { attacker, target: AttackTarget::Player(p) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(a, 1), at(b, 2)])).unwrap();
    assert_eq!((pt(&g, a), pt(&g, b)), ((2, 2), (3, 2)), "{}", asked(&g));
    for k in [Keyword::Trample, Keyword::Menace] {
        assert!(!has(&g, a, k.clone()) && has(&g, b, k));
    }
}

/// Siege Elemental: untapped creatures can't block; tapped ones can.
#[test]
fn a_siege_upside_down() {
    let mut g = pod(2);
    let siege = ready(&mut g, 0, catalog::siege_elemental());
    let awake = ready(&mut g, 1, catalog::grizzly_bears());
    let asleep = ready(&mut g, 1, catalog::grizzly_bears());
    set_tapped(&mut g, asleep, true);
    assert!(attack(&mut g, siege, 1));
    assert!(!block(&mut g.clone(), &[(awake, siege)]) && block(&mut g, &[(asleep, siege)]));
}

/// Throatseeker: lifelink for a Ninja nothing blocks, from the blocks on.
#[test]
fn a_throatseekers_ninjas() {
    let mut g = pod(2);
    let seeker = ready(&mut g, 0, catalog::throatseeker());
    let ninja = ready(&mut g, 0, catalog::ninja_of_the_deep_hours());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(seeker, 1), (ninja, 1)], &[(bear, seeker)]);
    assert_eq!((life(&g, 1), life(&g, 0)), (18, 22));
}

/// Vampire Nocturnus: himself and the other Vampires, while the top card is black.
#[test]
fn a_nocturnal_library() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::vampire_nocturnus());
    let hawk = ready(&mut g, 0, catalog::vampire_nighthawk());
    assert_eq!((pt(&g, lord), pt(&g, hawk)), ((3, 3), (2, 3)));
    on_top(&mut g, 0, catalog::murder());
    assert_eq!((pt(&g, lord), pt(&g, hawk), flying(&g, lord)), ((5, 4), (4, 4), true));
}

/// Corrupted Key tapped: menace and deathtouch for the team. Etching of Kumano exiles what a source of yours burned.
#[test]
fn a_key_and_a_kumano() {
    let mut g = pod(2);
    let key = ready(&mut g, 0, catalog::corrupted_key());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!has(&g, bear, Keyword::Deathtouch));
    set_tapped(&mut g, key, true);
    assert!(has(&g, bear, Keyword::Deathtouch) && has(&g, bear, Keyword::Menace));
    let mut g = pod(2);
    ready(&mut g, 0, *catalog::kumano_faces_kakkazan().back_face.unwrap());
    let victim = ready(&mut g, 1, catalog::grizzly_bears());
    let other = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::lightning_bolt(), &[perm(victim)]);
    settle(&mut g);
    destroy(&mut g, other);
    assert!(exiled(&g, victim) && in_graveyard(&g, 1, other));
}

/// Sting: first strike only while it fights a Goblin or an Orc.
#[test]
fn a_dagger_that_glows() {
    let mut g = pod(2);
    let sting = ready(&mut g, 0, catalog::sting_the_glinting_dagger());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, sting, bear));
    let goblin = ready(&mut g, 1, catalog::raging_goblin());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(attack(&mut g, bear, 1));
    let mut dull = g.clone();
    assert!(block(&mut dull, &[(elf, bear)]) && !has(&dull, bear, Keyword::FirstStrike));
    assert!(block(&mut g, &[(goblin, bear)]) && has(&g, bear, Keyword::FirstStrike));
}

/// "Each *other* …": a count that forgot its source counted it too (Serah Farron alone was two legends).
#[test]
fn others_do_not_include_oneself() {
    let mut g = pod(2);
    let eagle = ready(&mut g, 0, catalog::eagle_of_the_great_shelf());
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, eagle, 1));
    let base = catalog::eagle_of_the_great_shelf();
    assert_eq!(pt(&g, eagle).0, base.power + 1);
}
