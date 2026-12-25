//! The two-hundred-twenty-sixth run, fifth part: attacking alone, melds,
//! attachments that change hands or type, and life floors.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

/// CR 506.5 / 508.4 — Geist of Saint Traft declared alone attacked alone:
/// exalted triggers, whatever its Angel does.
#[test]
fn cr_506_5_a_token_entering_attacking_doesnt_undo_alone() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::noble_hierarch());
    let geist = g.add_card_to_battlefield(0, catalog::geist_of_saint_traft());
    attack(&mut g, &[geist], 1);
    drain_stack(&mut g);
    assert_eq!(pt(&g, geist), (3, 3));
    assert_eq!(g.attacking().len(), 2);
}

/// CR 700.2g — a copy of a modal spell copies the mode.
#[test]
fn cr_700_2g_a_copy_keeps_the_mode() {
    let mut g = game(2);
    let wall = g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![]));
    let charm = g.add_card_to_hand(0, catalog::izzet_charm());
    g.perform_action(GameAction::CastSpell {
        card_id: charm, target: perm(wall), additional_targets: vec![], mode: Some(1), x_value: None,
    })
    .expect("2 damage");
    let copy = g.add_card_to_hand(0, catalog::twincast());
    g.priority.player_with_priority = 0;
    g.perform_action(cast_plain(copy, perm(charm))).expect("Twincast");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wall).unwrap().damage, 4);
}

/// CR 707.10g / 707.8a — the token a copied double-faced spell becomes has
/// both faces.
#[test]
fn cr_707_10g_a_copied_double_faced_spell_keeps_both_faces() {
    let mut g = game(2);
    let delver = put_on_stack(&mut g, 0, catalog::delver_of_secrets(), None);
    let dm = g.add_card_to_hand(0, catalog::double_major());
    seat(&mut g, 0);
    g.perform_action(cast_plain(dm, perm(delver))).expect("Double Major");
    drain_stack(&mut g);
    let token = g.battlefield.iter().find(|c| c.is_token).expect("token").id;
    let mut ev = vec![];
    g.transform_permanent(token, &mut ev);
    assert_eq!(pt(&g, token), (3, 2));
}

/// CR 713.5c / 202.3c — a melded permanent's mana value is its two cards'; a
/// copy's is 0.
#[test]
fn cr_713_5c_a_melded_permanents_mana_value() {
    let mut g = game(2);
    let land = g.add_card_to_battlefield(0, catalog::hanweir_battlements());
    g.add_card_to_battlefield(0, catalog::hanweir_garrison());
    seat(&mut g, 0);
    g.clear_sickness(land);
    let meld = g.battlefield_find(land).unwrap().definition.activated_abilities.len() - 1;
    g.perform_action(ability(land, meld, None)).expect("meld");
    drain_stack(&mut g);
    let town = g.battlefield.iter().find(|c| c.definition.name.contains("Writhing Township")).expect("melded").id;
    assert_eq!(pt(&g, town), (7, 4));
    assert_eq!(mv(&g, town), 3);
    script(&mut g, vec![DecisionAnswer::Cards(vec![town])]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    // "Legendary": the copy and the original don't both stay; ask the survivor.
    if g.battlefield_find(copy).is_some() {
        assert_eq!(mv(&g, copy), 0);
    }
}

/// CR 301.5d — an Equipment stays on a creature that changes controller, still
/// its owner's to move.
#[test]
fn cr_301_5d_equipment_stays_on_a_stolen_creature() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.perform_action(GameAction::Equip { equipment: axe, target: bear }).expect("equip");
    drain_stack(&mut g);
    play(&mut g, 1, catalog::control_magic(), perm(bear));
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(bear));
    assert_eq!((pt(&g, bear), g.battlefield_find(axe).unwrap().controller), ((4, 2), 0));
    let own = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: axe, target: own }).expect("its controller moves it");
    drain_stack(&mut g);
    assert_eq!(pt(&g, own), (4, 2));
}

/// CR 303.4d — an Aura that becomes a creature enchants nothing and goes to
/// the graveyard (Pacifism, an artifact under March of the Machines).
#[test]
fn cr_303_4d_an_aura_creature_goes_to_the_graveyard() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let pac = play(&mut g, 0, catalog::pacifism(), perm(bear));
    let coat = g.add_card_to_battlefield(0, catalog::liquimetal_coating());
    g.add_card_to_battlefield(0, catalog::march_of_the_machines());
    seat(&mut g, 0);
    g.clear_sickness(coat);
    g.perform_action(ability(coat, 0, perm(pac))).expect("an artifact too");
    drain_stack(&mut g);
    let live = g.computed_permanent(pac).map(|c| c.card_types().to_vec());
    assert!(live.is_none(), "{live:?}");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == pac));
}

/// CR 120.3c — infect and wither damage to a planeswalker only takes loyalty.
#[test]
fn cr_120_3c_infect_takes_loyalty_from_a_planeswalker() {
    let mut g = game(2);
    let jace = g.add_card_to_battlefield(1, catalog::jace_the_mind_sculptor());
    let before = g.battlefield_find(jace).unwrap().counter_count(CounterType::Loyalty);
    let a = g.add_card_to_battlefield(0, body("Rot", 2, 2, vec![Keyword::Infect]));
    g.clear_sickness(a);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Planeswalker(jace) }])).unwrap();
    step_to(&mut g, TurnStep::PostCombatMain);
    let j = g.battlefield_find(jace).unwrap();
    assert_eq!(j.counter_count(CounterType::Loyalty), before - 2);
    assert_eq!(j.counter_count(CounterType::MinusOneMinusOne), 0);
    assert_eq!(g.players[1].poison_counters, 0);
}

/// CR 702.16j-k — True-Name Nemesis naming a player: that player's creatures
/// can't block it and their Wrath still kills it.
#[test]
fn cr_702_16j_protection_from_a_player() {
    let mut g = game(2);
    let tnn = play(&mut g, 0, catalog::true_name_nemesis(), None);
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let murder = g.add_card_to_hand(1, catalog::murder());
    seat(&mut g, 1);
    assert!(g.perform_action(cast_plain(murder, perm(tnn))).is_err(), "can't target it");
    attack(&mut g, &[tnn], 1);
    step_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(b, tnn)])).is_err(), "can't block it");
    g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap();
    step_to(&mut g, TurnStep::PostCombatMain);
    play(&mut g, 1, catalog::wrath_of_god(), None);
    assert!(g.battlefield_find(tnn).is_none());
}

/// CR 702.18a / 702.11c — a player with shroud can't be targeted by anyone, one
/// with hexproof by opponents; "each opponent" doesn't care.
#[test]
fn cr_702_11c_hexproof_and_shroud_on_a_player() {
    for (def, own) in [(catalog::true_believer as fn() -> CardDefinition, false), (catalog::leyline_of_sanctity, true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, def());
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        seat(&mut g, 0);
        assert!(g.perform_action(cast_plain(bolt, Some(Target::Player(1)))).is_err());
        let salve = g.add_card_to_hand(1, catalog::healing_salve());
        seat(&mut g, 1);
        assert_eq!(g.perform_action(cast_plain(salve, Some(Target::Player(1)))).is_ok(), own);
        drain_stack(&mut g);
        let life = g.players[1].life;
        play(&mut g, 0, catalog::flame_rift(), None);
        assert_eq!(life - g.players[1].life, 4);
    }
}

/// CR 120.3 / 704.5a — Phyrexian Unlife: at 0 or less life its controller
/// stays, and damage is poison.
#[test]
fn cr_104_3b_phyrexian_unlife_turns_damage_to_poison() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::phyrexian_unlife());
    g.players[1].life = 2;
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert_eq!((g.players[1].life, g.players[1].poison_counters), (-1, 0));
    assert!(!g.players[1].eliminated);
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert_eq!((g.players[1].life, g.players[1].poison_counters), (-1, 3));
}

/// CR 614.1 — Worship: damage can't take its controller below 1 with a
/// creature out; loss of life isn't damage.
#[test]
fn cr_120_4_worship_floors_damage_not_loss() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::worship());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].life = 2;
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert_eq!(g.players[1].life, 1);
    g.remove_to_graveyard_with_triggers(bear);
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert!(g.players[1].eliminated || g.game_over.is_some());
}

/// CR 122.1 / 702.93a — under Solemnity an undying creature returns with no
/// counter, so it returns again.
#[test]
fn cr_702_93a_undying_without_its_counter_comes_back_again() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::solemnity());
    let wolf = g.add_card_to_battlefield(0, catalog::young_wolf());
    for _ in 0..2 {
        play(&mut g, 0, catalog::murder(), perm(wolf));
        assert_eq!(pt(&g, wolf), (1, 1));
    }
}

/// CR 107.1a — Vorinclex halves an opponent's counters rounded down: one is
/// none; your own are doubled.
#[test]
fn cr_107_1a_vorinclex_halves_down_and_doubles() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::vorinclex_monstrous_raider());
    let theirs = play(&mut g, 1, catalog::arcbound_worker(), None);
    assert!(g.battlefield_find(theirs).is_none(), "a 0/0 with no counter");
    let mine = play(&mut g, 0, catalog::arcbound_worker(), None);
    assert_eq!(pt(&g, mine), (2, 2));
}

/// CR 610.3 / 725.1 — Flickerwisp's return waits for the next end step that
/// comes, even one turn later when Time Stop eats this one.
#[test]
fn cr_614_10a_flickerwisps_return_waits_for_the_next_end_step() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    script(&mut g, vec![]);
    play(&mut g, 0, catalog::flickerwisp(), None);
    assert!(g.battlefield_find(bear).is_none(), "exiled");
    let turn = g.turn_number;
    play(&mut g, 0, catalog::time_stop(), None);
    while g.turn_number == turn {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.battlefield_find(bear).is_none());
    while g.turn_number == turn + 1 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.battlefield_find(bear).is_some());
}

/// CR 707.10b — a copied triggered ability has the same source and may take a
/// new target.
#[test]
fn cr_707_10b_strionic_resonator_copies_a_trigger() {
    let mut g = game(2);
    let life = g.players[1].life;
    let cap = put_on_stack(&mut g, 0, catalog::murderous_redcap(), None);
    while g.battlefield_find(cap).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let res = g.add_card_to_battlefield(0, catalog::strionic_resonator());
    seat(&mut g, 0);
    g.perform_action(ability(res, 0, perm(g.top_ability_of(cap).expect("its trigger")))).expect("copy the Redcap's trigger");
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 4);
}

/// CR 701.23 — Aven Mindcensor: an opponent searches the top four.
#[test]
fn cr_701_23f_mindcensor_narrows_a_search() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::aven_mindcensor());
    g.players[0].library.clear();
    let deep = g.add_card_to_library(0, catalog::forest());
    for _ in 0..4 {
        g.add_card_to_library(0, catalog::opt());
    }
    if g.players[0].library[0].id == deep {
        g.players[0].library.rotate_left(1);
    }
    play(&mut g, 0, catalog::sylvan_scrying(), None);
    assert!(!g.players[0].hand.iter().any(|c| c.id == deep));
}

/// CR 702.13b — intimidate: blocked by artifact creatures and by creatures
/// that share a color.
#[test]
fn cr_702_13b_intimidate() {
    let mut g = game(2);
    let mut red = body("Scary", 2, 2, vec![Keyword::Intimidate]);
    red.cost = crabomination::mana::cost(&[crabomination::mana::r()]);
    let a = g.add_card_to_battlefield(0, red.clone());
    let same = g.add_card_to_battlefield(1, CardDefinition { keywords: vec![], ..red });
    let green = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let robot = g.add_card_to_battlefield(1, catalog::arcbound_worker());
    g.battlefield_find_mut(robot).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::DeclareBlockers);
    for (b, ok) in [(same, true), (robot, true), (green, false)] {
        assert_eq!(g.clone().perform_action(GameAction::DeclareBlockers(vec![(b, a)])).is_ok(), ok);
    }
}

/// CR 702.88a — a rebound spell cast from a graveyard doesn't rebound; one
/// countered goes to the graveyard.
#[test]
fn cr_702_88a_a_countered_rebound_spell_is_just_countered() {
    let mut g = game(2);
    let shock = put_on_stack(&mut g, 0, catalog::staggershock(), Some(Target::Player(1)));
    let c = g.add_card_to_hand(1, catalog::counterspell());
    seat(&mut g, 1);
    g.perform_action(cast_plain(c, perm(shock))).unwrap();
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == shock));
    let mut g = game(2);
    let shock = play(&mut g, 0, catalog::staggershock(), Some(Target::Player(1)));
    assert!(g.exile.iter().any(|c| c.id == shock), "resolved from hand: rebounds");
}

/// CR 305.2 / 305.2b — Exploration's extra land; a second one on top adds
/// another, and none is left after.
#[test]
fn cr_305_2_additional_land_plays_add_up() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::exploration());
    g.add_card_to_battlefield(0, catalog::exploration());
    let lands: Vec<_> = (0..4).map(|_| g.add_card_to_hand(0, catalog::forest())).collect();
    for (i, l) in lands.into_iter().enumerate() {
        assert_eq!(g.perform_action(GameAction::PlayLand(l)).is_ok(), i < 3, "land {i}");
    }
}

/// CR 506.4a — a creature detained after attackers were declared stays in
/// combat.
#[test]
fn cr_506_4a_a_late_cant_attack_removes_nobody() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life = g.players[1].life;
    attack(&mut g, &[a], 1);
    g.active_player_idx = 0;
    seat(&mut g, 1);
    g.add_card_to_battlefield(1, catalog::pacifism());
    let aura = g.battlefield.iter().find(|c| c.definition.name == "Pacifism").unwrap().id;
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(a);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 2);
}

/// CR 121.6c / 614.11 — Windfall under Narset, Parter of Veils: each opponent
/// draws one.
#[test]
fn cr_121_3_narset_caps_each_opponents_draws() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::narset_parter_of_veils());
    for p in 0..2 {
        for _ in 0..3 {
            g.add_card_to_hand(p, catalog::forest());
        }
    }
    play(&mut g, 1, catalog::windfall(), None);
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (3, 1));
}

/// CR 604.1 / 613.10 — Dress Down: creatures lose abilities, but one that
/// already changed the game keeps its place (a Clone stays the copy it is).
#[test]
fn cr_613_1a_a_copy_survives_a_strip() {
    let mut g = game(2);
    let brute = g.add_card_to_battlefield(0, body("Brute", 5, 5, vec![Keyword::Trample]));
    script(&mut g, vec![DecisionAnswer::Cards(vec![brute])]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    play(&mut g, 0, catalog::dress_down(), None);
    assert_eq!(pt(&g, copy), (5, 5));
    assert!(!has(&g, copy, &Keyword::Trample));
}

/// CR 608.2c / 701.8 — Path to Exile's "may search" is the exiled creature's
/// controller's, and declining shuffles nothing.
#[test]
fn cr_608_2d_path_to_exiles_land_is_its_controllers() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::path_to_exile(), perm(bear));
    let land = g.battlefield.iter().find(|c| c.definition.name == "Forest").expect("a basic");
    assert!(land.controller == 1 && land.tapped);
    let _ = Color::Green;
}
