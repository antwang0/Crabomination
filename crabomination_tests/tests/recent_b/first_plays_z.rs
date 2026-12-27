//! Cards no test had ever played: names `a` to `r`, third part.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

const FOE: Target = Target::Player(1);
const ME: Target = Target::Player(0);
const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn graves(g: &GameState, seat: usize) -> usize {
    g.players[seat].graveyard.len()
}

fn hurt(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().damage
}

fn fresh(g: &mut GameState, id: CardId) {
    g.clear_sickness(id);
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

fn combat_begins(g: &mut GameState) {
    begin(g, 0, TurnStep::BeginCombat);
}

fn is_type(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn owner_of(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

fn moded(g: &mut GameState, def: CardDefinition, targets: &[Target], mode: usize) -> CardId {
    let (name, id) = (def.name, hand(g, 0, def));
    assert!(cast_x(g, id, targets, None, Some(mode)), "{name}");
    id
}

fn kicked(g: &mut GameState, def: CardDefinition, target: Option<Target>) -> CardId {
    let (name, card_id) = (def.name, hand(g, 0, def));
    flood(g, 0);
    let act = GameAction::CastSpellKicked { card_id, target, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    drain_stack(g);
    card_id
}

#[test]
fn dora_milaje_elite() {
    let mut g = pod(3);
    let boss = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    enters(&mut g, 0, catalog::dora_milaje_elite());
    assert!(tokens(&g, 0).is_empty());
    ready(&mut g, 2, catalog::island());
    let id = enters(&mut g, 0, catalog::dora_milaje_elite());
    assert!(tokens(&g, 0).len() == 1 && tapped(&g, tokens(&g, 0)[0]));
    assert!(activate(&mut g, id, 0, &[]) && has(&g, boss, Keyword::Indestructible));
}

/// The monarchy waits for the death, and asks for the commander then.
#[test]
fn fight_for_the_throne() {
    for commands in [false, true] {
        let mut g = pod(2);
        let (wurm, bear) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
        cast(&mut g, catalog::fight_for_the_throne(), &[perm(wurm), perm(bear)]);
        assert_eq!((pt(&g, wurm), g.monarch), ((7, 5), None));
        let mut g = pod(2);
        let boss = g.players[0].commanders[0];
        if commands {
            let card = GameAction::CastFromCommandZone { card_id: boss, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None };
            flood(&mut g, 0);
            g.perform_action(card).unwrap();
            drain_stack(&mut g);
        }
        let (wurm, bear) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
        cast(&mut g, catalog::fight_for_the_throne(), &[perm(wurm), perm(bear)]);
        settle(&mut g);
        assert_eq!((on_board(&g, bear), g.monarch), (false, commands.then_some(0)));
    }
}

#[test]
fn ambassador_kehleyr() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::ambassador_kehleyr());
    on_top(&mut g, 0, catalog::opt());
    on_top(&mut g, 2, catalog::opt());
    combat_begins(&mut g);
    assert_eq!((count(&g, id, PLUS), [0, 1, 2].map(|s| cards(&g, s))), (2, [1; 3]));
}

#[test]
fn juggernaut_peddler() {
    let mut g = pod(2);
    let (bolt, _land) = (hand(&mut g, 1, catalog::lightning_bolt()), hand(&mut g, 1, catalog::island()));
    script(&mut g, [picks(&[bolt])]);
    cast(&mut g, catalog::juggernaut_peddler(), &[]);
    assert!(exiled(&g, bolt), "{}", asked(&g));
    assert!(g.players[1].hand.iter().any(|c| c.definition.name == "Juggernaut") && cards(&g, 1) == 2);
}

#[test]
fn brokers_charm() {
    let mut g = pod(2);
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    moded(&mut g, catalog::brokers_charm(), &[perm(bear), perm(foe)], 0);
    settle(&mut g);
    assert!(!on_board(&g, foe) && hurt(&g, bear) == 0);
    moded(&mut g, catalog::brokers_charm(), &[], 2);
    assert_eq!(cards(&g, 0), 2);
}

#[test]
fn decadent_dragon() {
    let mut g = pod(2);
    let tops = [catalog::lightning_bolt(), catalog::forest()].map(|d| on_top(&mut g, 1, d));
    let card_id = hand(&mut g, 0, catalog::decadent_dragon());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure { card_id, target: Some(FOE), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(tops.iter().all(|&t| exiled(&g, t)));
    let mut h = g.clone();
    h.active_player_idx = 1;
    h.step = TurnStep::PreCombatMain;
    h.priority.player_with_priority = 1;
    flood(&mut h, 1);
    let bolt = GameAction::CastSpell { card_id: tops[0], target: Some(ME), additional_targets: vec![], mode: None, x_value: None };
    assert!(h.perform_action(bolt).is_err());
    assert!(cast_x(&mut g, tops[0], &[FOE], None, None) && life(&g, 1) == 17);
    g.perform_action(GameAction::PlayLand(tops[1])).unwrap();
}

#[test]
fn eomer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::eomer_marshal_of_rohan());
    let legends = [catalog::isamaru_hound_of_konda(), catalog::kari_zev_skyship_raider()].map(|d| ready(&mut g, 0, d));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(attack_all(&mut g, &[(id, 1), (legends[0], 1), (legends[1], 1)]));
    assert!(block(&mut g, &[(wurm, legends[0])]));
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
        settle(&mut g);
    }
    assert!(!on_board(&g, legends[0]) && !tapped(&g, id));
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, id, 1));
}

#[test]
fn curzon_dax() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::curzon_dax_bound_by_blood());
    let orc = ready(&mut g, 0, catalog::kolaghan_warmonger());
    destroy(&mut g, orc);
    assert_eq!([1, 2].map(|s| life(&g, s)), [19; 2]);
    let (bear, wurm) = (hand(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [picks(&[bear])]);
    destroy(&mut g, id);
    assert!(on_board(&g, bear) && in_hand(&g, 0, wurm), "{}", asked(&g));
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn bringer_of_the_black_dawn() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bringer_of_the_black_dawn());
    let want = g.add_card_to_library(0, catalog::craw_wurm());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(want))]);
    upkeep(&mut g, 0);
    assert!(life(&g, 0) == 18 && g.players[0].library[0].id == want, "{}", asked(&g));
}

#[test]
fn arbalest_engineers() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(2)]);
    cast(&mut g, catalog::arbalest_engineers(), &[]);
    assert!(named(&g, "Powerstone") == 1 && tapped(&g, tokens(&g, 0)[0]), "{}", asked(&g));
}

#[test]
fn lrell() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::lrell_fierce_visionary());
    assert!(!activate(&mut g, id, 0, &[]));
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert!(tokens(&g, 0).len() == 1 && has(&g, tokens(&g, 0)[0], Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn kirk() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::kirk_commanding_officer());
    let land = on_top(&mut g, 0, catalog::forest());
    let mut h = g.clone();
    assert!(attack(&mut h, id, 1) && !exiled(&h, land));
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(attack(&mut g, id, 1) && exiled(&g, land));
    let ring = ready(&mut g, 1, catalog::sol_ring());
    assert!(activate(&mut g, id, 0, &[perm(ring)]) && !on_board(&g, ring) && !on_board(&g, id));
}

/// She keeps her name and the ability, so she changes again next turn, counters and all.
#[test]
fn irma_part_time_mutant() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::irma_part_time_mutant());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    combat_begins(&mut g);
    assert_eq!((name(&g, id), pt(&g, id)), ("Irma, Part-Time Mutant", (4, 4)));
    let mut h = g.clone();
    destroy(&mut h, giant);
    combat_begins(&mut h);
    assert_eq!(pt(&h, id), (5, 5));
    ready(&mut h, 0, catalog::craw_wurm());
    combat_begins(&mut h);
    assert_eq!(pt(&h, id), (9, 7));
}

#[test]
fn elder_pine_of_jukai() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::elder_pine_of_jukai());
    on_top(&mut g, 0, catalog::opt());
    let lib = g.players[0].library.len();
    cast(&mut g, catalog::glacial_ray(), &[FOE]);
    assert_eq!((cards(&g, 0), g.players[0].library.len()), (2, lib - 2));
}

/// Scourge's Dragon Auras come back on anybody's six-drop.
#[test]
fn dragon_auras() {
    for (def, seat) in [(catalog::dragon_scales(), 0), (catalog::dragon_wings(), 1), (catalog::dragon_shadow(), 0)] {
        let name_ = def.name;
        let mut g = pod(2);
        let id = bury(&mut g, 0, def);
        script(&mut g, [yes()]);
        enters(&mut g, seat, catalog::hill_giant());
        assert!(in_graveyard(&g, 0, id));
        script(&mut g, [yes()]);
        let wurm = enters(&mut g, seat, catalog::craw_wurm());
        assert!(on_board(&g, id), "{name_}");
        assert_eq!((g.battlefield_find(id).unwrap().attached_to, owner_of(&g, id)), (Some(wurm), 0), "{name_}");
    }
}

#[test]
fn dathon_and_picard() {
    let mut g = pod(3);
    let rings = [1, 2].map(|s| ready(&mut g, s, catalog::sol_ring()));
    let mine = ready(&mut g, 0, catalog::sol_ring());
    moded(&mut g, catalog::dathon_and_picard_at_el_adrel(), &[], 1);
    assert!(rings.iter().all(|&r| !on_board(&g, r)) && on_board(&g, mine));
}

#[test]
fn current_curriculum() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::current_curriculum());
    let two = [0; 2].map(|_| ready(&mut g, 0, catalog::memnite()));
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Stonybrook Schoolmaster"), 0);
    g.step = TurnStep::PreCombatMain;
    let fish = [0; 2].map(|_| hand(&mut g, 0, catalog::ink_dissolver()));
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Blue, 2);
    let act = |card_id, with: Vec<CardId>| GameAction::CastSpellConvoke { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, convoke_creatures: with };
    g.perform_action(act(fish[0], two.to_vec())).unwrap();
    drain_stack(&mut g);
    fresh(&mut g, two[0]);
    fresh(&mut g, two[1]);
    assert!(g.clone().perform_action(act(fish[1], two.to_vec())).is_err());
    for t in two {
        g.battlefield_find_mut(t).unwrap().tapped = true;
    }
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Stonybrook Schoolmaster"), 1);
}

#[test]
fn felidar_retreat() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::felidar_retreat());
    script(&mut g, [DecisionAnswer::Mode(0)]);
    enters(&mut g, 0, catalog::island());
    assert_eq!(tokens(&g, 0).len(), 1);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::island());
    let cat = tokens(&g, 0)[0];
    assert!(pt(&g, cat) == (3, 3) && has(&g, cat, Keyword::Vigilance), "{}", asked(&g));
}

#[test]
fn bagel_and_schmear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ids = [0; 3].map(|_| ready(&mut g, 0, catalog::bagel_and_schmear()));
    assert!(activate(&mut g, ids[0], 0, &[perm(bear)]) && pt(&g, bear) == (3, 3) && cards(&g, 0) == 1);
    assert!(activate(&mut g, ids[1], 1, &[]) && life(&g, 0) == 23 && cards(&g, 0) == 2);
    assert!(activate(&mut g, ids[2], 0, &[]) && cards(&g, 0) == 3, "no target");
}

#[test]
fn avengers_quinjet() {
    let mut g = pod(2);
    let (hero, wurm) = (hand(&mut g, 0, catalog::human_torch()), hand(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [DecisionAnswer::Mode(0), yes(), picks(&[hero])]);
    cast(&mut g, catalog::avengers_quinjet(), &[]);
    assert!(on_board(&g, hero) && in_hand(&g, 0, wurm), "{}", asked(&g));
}

#[test]
fn q_continuum() {
    let mut g = pod(2);
    let first = hand(&mut g, 0, catalog::q_continuum());
    g.perform_action(GameAction::PlayLand(first)).unwrap();
    drain_stack(&mut g);
    assert!(tapped(&g, first));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::island());
    let mut h = g.clone();
    h.players[0].lands_played_this_turn = 0;
    let second = hand(&mut h, 0, catalog::q_continuum());
    script(&mut h, [DecisionAnswer::Mode(0)]);
    h.perform_action(GameAction::PlayLand(second)).unwrap();
    drain_stack(&mut h);
    assert!(!tapped(&h, second) && pt(&h, bear) == (3, 3), "{}", asked(&h));
}

#[test]
fn maturation_chamber() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::maturation_chamber());
    cast(&mut g, catalog::sol_ring(), &[]);
    cast(&mut g, catalog::memnite(), &[]);
    assert!(activate(&mut g, id, 0, &[]) && tokens(&g, 0).len() == 2 && count(&g, id, CounterType::Charge) == 2);
}

#[test]
fn mathise() {
    for (roll, mine, theirs, left) in [(5, 1, 1, 15), (15, 1, 0, 15), (20, 0, 0, 10)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::mathise_surge_channeler());
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        cast(&mut g, catalog::lava_axe(), &[FOE]);
        assert_eq!((cards(&g, 0), cards(&g, 1), life(&g, 1)), (mine, theirs, left), "{roll} {}", asked(&g));
    }
}

#[test]
fn inquisitorial_rosette() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::inquisitorial_rosette()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(equip(&mut g, id, bear) && attack(&mut g, bear, 1));
    let t = tokens(&g, 0)[0];
    assert!(g.attacking.len() == 2 && has(&g, t, Keyword::Menace) && has(&g, bear, Keyword::Menace) && !tapped(&g, t));
}

/// Two more of Innistrad's day-and-night werewolves, the turn's spells counted by the upkeep.
#[test]
fn quiet_night_werewolves() {
    for (def, day, night) in [
        (catalog::hinterland_logger(), "Hinterland Logger", "Timber Shredder"),
        (catalog::gatstaf_arsonists(), "Gatstaf Arsonists", "Gatstaf Ravagers"),
        (catalog::hanweir_watchkeep(), "Hanweir Watchkeep", "Bane of Hanweir"),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        until(&mut g, 1, TurnStep::Draw);
        assert_eq!(name(&g, id), night);
        until(&mut g, 1, TurnStep::PreCombatMain);
        for _ in 0..2 {
            cast_by(&mut g, 1, catalog::memnite(), &[]);
        }
        until(&mut g, 0, TurnStep::Draw);
        assert_eq!(name(&g, id), day);
    }
}

#[test]
fn hinterland_chef() {
    let mut g = pod(2);
    cast(&mut g, catalog::hinterland_chef(), &[]);
    assert_eq!(cards(&g, 0), 1);
    let c = &g.players[0].hand[0];
    assert!(c.definition.card_types.contains(&CardType::Artifact), "{}", c.definition.name);
}

#[test]
fn forerunners() {
    let mut g = pod(2);
    let fish = g.add_card_to_library(0, catalog::ink_dissolver());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(fish))]);
    let id = cast(&mut g, catalog::forerunner_of_the_heralds(), &[]);
    assert_eq!(g.players[0].library[0].id, fish, "{}", asked(&g));
    enters(&mut g, 0, catalog::ink_dissolver());
    enters(&mut g, 1, catalog::ink_dissolver());
    assert_eq!(pt(&g, id), (4, 3));
    let mut g = pod(3);
    ready(&mut g, 0, catalog::forerunner_of_the_coalition());
    enters(&mut g, 0, catalog::ragavan_nimble_pilferer());
    assert_eq!([1, 2].map(|s| life(&g, s)), [19; 2]);
}

#[test]
fn minas_tirith_garrison() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::minas_tirith_garrison());
    let friends = [0; 2].map(|_| g.add_card_to_battlefield(0, catalog::savannah_lions()));
    let humans = [0; 2].map(|_| g.add_card_to_battlefield(0, catalog::youthful_knight()));
    script(&mut g, [picks(&humans)]);
    assert!(attack(&mut g, id, 1));
    assert_eq!((cards(&g, 0), pt(&g, id)), (2, (2, 5)), "{}", asked(&g));
    assert!(!tapped(&g, friends[0]));
}

#[test]
fn chefs_kiss() {
    let mut g = pod(3);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[ME]);
    cast(&mut g, catalog::chefs_kiss(), &[perm(bolt)]);
    assert_eq!(life(&g, 0), 20);
    assert_eq!(life(&g, 1) + life(&g, 2), 34);
}

#[test]
fn anina() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::anina_natural_parallelist());
    let ball = hand(&mut g, 0, catalog::fireball());
    assert!(cast_x(&mut g, ball, &[FOE], Some(3), None));
    let new: Vec<_> = g.battlefield.iter().filter(|c| c.id != id && c.controller == 0).collect();
    assert_eq!(new.iter().map(|c| c.definition.cost.cmc()).collect::<Vec<_>>(), [3]);
}

#[test]
fn ambergris_agent_of_law() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::ambergris_agent_of_law()), ready(&mut g, 0, catalog::grizzly_bears()));
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1) && pt(&g, bear) == (5, 5) && pt(&g, id) == (4, 3), "{}", asked(&g));
}

#[test]
fn sandstorm_crasher() {
    let mut g = pod(2);
    let (id, wurm) = (ready(&mut g, 0, catalog::sandstorm_crasher()), ready(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1));
    assert_eq!(tokens(&g, 0).len(), 1, "{}", asked(&g));
    let t = tokens(&g, 0)[0];
    assert!(tapped(&g, t) && g.attacking.len() == 2);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!on_board(&g, t) && on_board(&g, wurm));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, id), "exerted");
}

#[test]
fn planeswalker_deck_friends() {
    for (def, walker_) in [
        (catalog::ethereal_elk(), catalog::vivien_natures_avenger()),
        (catalog::garruks_warsteed(), catalog::garruk_savage_herald()),
        (catalog::chandras_firemaw(), catalog::chandra_flames_catalyst()),
        (catalog::rowans_stalwarts(), catalog::rowan_fearless_sparkmage()),
        (catalog::goldmane_griffin(), catalog::ajani_inspiring_leader()),
        (catalog::gideons_resolve(), catalog::gideon_martial_paragon()),
    ] {
        let name_ = def.name;
        for buried in [false, true] {
            let mut g = pod(2);
            let id = if buried { bury(&mut g, 0, walker_.clone()) } else { g.add_card_to_library(0, walker_.clone()) };
            script(&mut g, [yes()]);
            cast(&mut g, def.clone(), &[]);
            assert!(in_hand(&g, 0, id), "{name_} {buried} {}", asked(&g));
        }
    }
}

#[test]
fn brutalizer_exarch() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Mode(1)]);
    cast(&mut g, catalog::brutalizer_exarch(), &[]);
    assert_eq!(g.players[1].library.last().unwrap().id, ring, "{}", asked(&g));
}

/// Thallids and their kin: a spore each upkeep, three for a Saproling, and what a Saproling pays for.
#[test]
fn spore_growers() {
    for def in [catalog::psychotrope_thallid(), catalog::elvish_farmer()] {
        let mut g = pod(2);
        let name_ = def.name;
        let id = ready(&mut g, 0, def);
        for _ in 0..3 {
            assert!(!activate(&mut g, id, 0, &[]), "{name_}");
            upkeep(&mut g, 0);
        }
        assert!(activate(&mut g, id, 0, &[]) && tokens(&g, 0).len() == 1, "{name_}");
        assert!(activate(&mut g, id, 1, &[]) && tokens(&g, 0).is_empty(), "{name_}");
        assert_eq!((cards(&g, 0) as i32) * 2 + life(&g, 0), 22, "{name_}");
    }
}

#[test]
fn green_slime() {
    let mut g = pod(2);
    let mine = ready(&mut g, 1, catalog::rod_of_ruin());
    assert!(activate_by(&mut g, 1, mine, 0, &[ME]));
    cast(&mut g, catalog::green_slime(), &[]);
    assert!(!on_board(&g, mine) && life(&g, 0) == 20);
}

#[test]
fn from_the_rubble() {
    let mut g = pod(2);
    let (bear, giant) = (bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::hill_giant()));
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Bear)]);
    cast(&mut g, catalog::from_the_rubble(), &[]);
    end_step(&mut g, 0);
    end_step(&mut g, 0);
    assert!(on_board(&g, bear) && !on_board(&g, giant) && count(&g, bear, CounterType::Finality) == 1);
}

#[test]
fn blightwing_whelp() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::blightwing_whelp());
    let ring = g.add_card_to_library(0, catalog::sol_ring());
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert!(g.players[1].poison_counters == 1 && in_hand(&g, 0, ring) && life(&g, 1) == 18);
}

/// CR 717 (Licids): the creature becomes the Aura, and is itself again when the effect is paid off.
#[test]
fn licids() {
    for def in [catalog::quickening_licid(), catalog::calming_licid(), catalog::convulsing_licid()] {
        let mut g = pod(2);
        let name_ = def.name;
        let (id, foe) = (ready(&mut g, 0, def), ready(&mut g, 1, catalog::grizzly_bears()));
        assert!(activate(&mut g, id, 0, &[perm(foe)]), "{name_}");
        settle(&mut g);
        assert_eq!(g.battlefield_find(id).unwrap().attached_to, Some(foe), "{name_}");
        assert!(!is_type(&g, id, CardType::Creature) && is_type(&g, id, CardType::Enchantment), "{name_}");
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let mut h = g.clone();
        h.active_player_idx = 1;
        match name_ {
            "Quickening Licid" => assert!(has(&g, foe, Keyword::FirstStrike)),
            "Calming Licid" => assert!(!attack(&mut h, foe, 0)),
            _ => assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)])),
        }
        destroy(&mut g, foe);
        assert!(!on_board(&g, id), "{name_}");
    }
}

#[test]
fn imoen_wise_and_honorable() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::imoen_wise_trickster());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [picks(&[bolt])]);
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert!(exiled(&g, bolt) && cards(&g, 0) == 1);
    for _ in 0..2 {
        let land = hand(&mut g, 0, catalog::island());
        g.perform_action(GameAction::PlayLand(land)).unwrap();
    }
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::imoen_honorable_trickster()), ready(&mut g, 0, catalog::grizzly_bears()));
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [picks(&[bolt])]);
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert!(pt(&g, bear) == (3, 3) && pt(&g, id) == (4, 3));
}

#[test]
fn furnace_reins() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(foe).unwrap().tapped = true;
    cast(&mut g, catalog::furnace_reins(), &[perm(foe)]);
    fight_out(&mut g, &[(foe, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), named(&g, "Treasure"), owner_of(&g, foe)), (14, 1, 0));
}

#[test]
fn adverse_conditions() {
    let mut g = pod(2);
    let foes = [0; 2].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::adverse_conditions(), &foes.map(perm));
    assert!(tokens(&g, 0).len() == 1 && foes.iter().all(|&f| tapped(&g, f)));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(foes.iter().all(|&f| tapped(&g, f)));
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(foes.iter().all(|&f| !tapped(&g, f)));
}

#[test]
fn kinship() {
    for (def, kin) in [(catalog::nightshade_schemers(), catalog::faerie_mechanist()), (catalog::ink_dissolver(), catalog::ink_dissolver())] {
        let mut g = pod(3);
        let name_ = def.name;
        ready(&mut g, 0, def);
        on_top(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!((life(&g, 2), graves(&g, 2)), (20, 0), "{name_}");
        on_top(&mut g, 0, kin);
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert!((life(&g, 2), graves(&g, 2)) == (18, 0) || (life(&g, 2), graves(&g, 2)) == (20, 3), "{name_} {}", asked(&g));
    }
}

#[test]
fn maccready() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::maccready_lamplight_mayor());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g.clone(), bear, 1));
    let mut h = g.clone();
    assert!(attack(&mut h, bear, 1) && has(&h, bear, Keyword::Skulk));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.active_player_idx = 1;
    assert!(attack(&mut g, wurm, 0));
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

#[test]
fn invasion_of_shandalar() {
    let mut g = pod(2);
    let dead = [catalog::grizzly_bears(), catalog::sol_ring(), catalog::island()].map(|d| bury(&mut g, 0, d));
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::invasion_of_shandalar(), &[]);
    assert!(dead.iter().all(|&d| in_hand(&g, 0, d)) && in_graveyard(&g, 0, bolt));
}

#[test]
fn astute_terraformer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::astute_terraformer());
    for def in [catalog::island(), catalog::forest(), catalog::forest()] {
        ready(&mut g, 0, def);
    }
    let act = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.players[0].mana_pool.add_colorless(4);
    g.players[0].manual_mana = true;
    g.perform_action(act.clone()).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (4, 4));
    flood(&mut g, 0);
    assert!(g.perform_action(act).is_err());
}

#[test]
fn peter_parkers_camera() {
    use crabomination::game::types::StackItem;
    let mut g = pod(2);
    let (id, ping) = (cast(&mut g, catalog::peter_parkers_camera(), &[]), ready(&mut g, 0, catalog::prodigal_sorcerer()));
    assert!(activate_by(&mut g, 0, ping, 0, &[FOE]));
    let Some(StackItem::Trigger { ability_id, .. }) = g.stack.last() else { panic!() };
    let aim = perm(CardId(*ability_id));
    assert!(activate(&mut g, id, 0, &[aim]) && life(&g, 1) == 18);
}

/// CR 615: the kicked shield is four in all, not two and four.
#[test]
fn orims_touch() {
    for (with_kicker, left) in [(false, 19), (true, 20)] {
        let mut g = pod(2);
        if with_kicker {
            kicked(&mut g, catalog::orims_touch(), Some(ME));
        } else {
            cast(&mut g, catalog::orims_touch(), &[ME]);
        }
        cast_by(&mut g, 1, catalog::lightning_bolt(), &[ME]);
        assert_eq!(life(&g, 0), left);
        cast_by(&mut g, 1, catalog::lightning_bolt(), &[ME]);
        assert_eq!(life(&g, 0), left - if with_kicker { 2 } else { 3 });
    }
}

#[test]
fn lightning_runner() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::lightning_runner());
    g.players[0].energy = 6;
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1));
    assert!(g.players[0].energy == 0 && !tapped(&g, id), "{}", asked(&g));
    until(&mut g, 0, TurnStep::EndCombat);
    g.perform_action(GameAction::PassPriority).unwrap();
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(attack(&mut g, id, 1));
}

#[test]
fn couriers_briefcase() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::couriers_briefcase(), &[]);
    assert!(tokens(&g, 0).len() == 1 && activate(&mut g, id, 1, &[]) && cards(&g, 0) == 3);
}

#[test]
fn shuris_fabricator() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::shuris_fabricator(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2);
    let ring = bury(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, id, 0, &[perm(ring)]) && count(&g, ring, CounterType::Finality) == 1);
}

#[test]
fn kroxa_and_kunoros() {
    let mut g = pod(2);
    let food = [0; 5].map(|_| bury(&mut g, 0, catalog::island()));
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), picks(&food)]);
    cast(&mut g, catalog::kroxa_and_kunoros(), &[]);
    assert!(on_board(&g, wurm) && food.iter().all(|&f| exiled(&g, f)), "{}", asked(&g));
}

#[test]
fn collectors_cage() {
    let mut g = pod(2);
    let angel = on_top(&mut g, 0, catalog::serra_angel());
    script(&mut g, [picks(&[angel])]);
    let id = cast(&mut g, catalog::collectors_cage(), &[]);
    let bears = [catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::hill_giant()].map(|d| ready(&mut g, 0, d));
    // 3/3, 2/2, 3/3: two powers.
    script(&mut g, [yes(), yes()]);
    assert!(activate(&mut g, id, 0, &[perm(bears[0])]) && !on_board(&g, angel));
    fresh(&mut g, id);
    script(&mut g, [yes(), picks(&[angel]), yes()]);
    assert!(activate(&mut g, id, 0, &[perm(bears[0])]) && on_board(&g, angel), "{}", asked(&g));
}

#[test]
fn impulsivity() {
    let mut g = pod(2);
    let bolt = bury(&mut g, 1, catalog::divination());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::impulsivity(), &[]);
    assert!(exiled(&g, bolt) && cards(&g, 0) == 2, "{}", asked(&g));
}

#[test]
fn hidden_stockpile() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::hidden_stockpile());
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
    ready(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, id, 0, &[]));
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn bighorner_rancher() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::bighorner_rancher());
    ready(&mut g, 0, catalog::craw_wurm());
    let last = g.battlefield_find(id).unwrap().definition.activated_abilities.len() - 1;
    assert!(activate(&mut g.clone(), id, 0, &[]));
    assert!(activate(&mut g, id, last, &[]) && life(&g, 0) == 24);
}

#[test]
fn attempted_murder() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let id = hand(&mut g, 0, catalog::attempted_murder());
    assert!(cast_x(&mut g, id, &[perm(wurm)], Some(3), None));
    let birds = named(&g, "Storm Crow");
    let dead = g.battlefield_find(wurm).map_or(3, |c| c.counter_count(CounterType::MinusOneMinusOne) / 2);
    assert!(birds as u32 + dead == 3 || dead == 3 && birds <= 1, "{birds} {dead}");
}

#[test]
fn aethertorch_renegade() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::aethertorch_renegade(), &[]);
    g.clear_sickness(id);
    assert!(g.players[0].energy == 4 && !activate(&mut g, id, 1, &[FOE]));
    g.players[0].energy = 8;
    assert!(activate(&mut g, id, 1, &[FOE]) && life(&g, 1) == 14);
}

#[test]
fn pippin_warden_of_isengard() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::pippin_warden_of_isengard()), ready(&mut g, 0, catalog::grizzly_bears()));
    for n in 1..=4 {
        assert!(!activate(&mut g, id, 1, &[]) && activate(&mut g, id, 0, &[]));
        fresh(&mut g, id);
        assert_eq!(named(&g, "Food"), n);
    }
    assert!(activate(&mut g, id, 1, &[]) && pt(&g, bear) == (5, 5) && pt(&g, id) == (2, 2) && named(&g, "Food") == 0);
}

#[test]
fn oji() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::oji_the_exquisite_blade());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    cast(&mut g, catalog::opt(), &[]);
    let card_id = hand(&mut g, 0, catalog::memnite());
    let second = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    answering(&mut g, 0, &[DecisionAnswer::Target(perm(bear))], |g| drop(g.perform_action(second).unwrap()));
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn kari_zevs_expertise() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [picks(&[bear])]);
    cast(&mut g, catalog::kari_zevs_expertise(), &[perm(foe)]);
    assert!(owner_of(&g, foe) == 0 && on_board(&g, bear), "{}", asked(&g));
}

/// "Any player may activate this ability": the other seat strips the shield, for the turn.
#[test]
fn glittering_lynx() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::glittering_lynx());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(id)]);
    assert_eq!(hurt(&g, id), 0);
    assert!(activate_by(&mut g, 1, id, 0, &[]));
    drain_stack(&mut g);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(id)]);
    settle(&mut g);
    assert!(!on_board(&g, id));
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::flailing_manticore());
    for _ in 0..3 {
        assert!(activate_by(&mut g, 1, id, 1, &[]));
        drain_stack(&mut g);
    }
    settle(&mut g);
    assert!(!on_board(&g, id));
}

#[test]
fn deceivers() {
    for def in [catalog::feral_deceiver(), catalog::callous_deceiver()] {
        let mut g = pod(2);
        let name_ = def.name;
        let id = ready(&mut g, 0, def);
        let was = pt(&g, id);
        assert!(activate(&mut g, id, 1, &[]) && pt(&g, id) != was, "{name_}");
        assert!(!activate(&mut g, id, 1, &[]), "{name_}");
    }
}

#[test]
fn devouring_sugarmaw() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::devouring_sugarmaw());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [picks(&[ring])]);
    let mut h = g.clone();
    h.decider = Box::new(crabomination::decision::ScriptedDecider::new([yes(), picks(&[ring])]));
    upkeep(&mut h, 0);
    assert!(!on_board(&h, ring) && !tapped(&h, id), "{}", asked(&h));
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::devouring_sugarmaw());
    upkeep(&mut g, 0);
    assert!(tapped(&g, id));
}

#[test]
fn martha_jones() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::martha_jones(), &[]);
    let (clue, foe) = (tokens(&g, 0)[0], ready(&mut g, 1, catalog::memnite()));
    assert!(activate(&mut g, clue, 0, &[]) && cards(&g, 0) == 1);
    g.clear_sickness(id);
    assert!(attack(&mut g, id, 1) && !block(&mut g, &[(foe, id)]));
}

#[test]
fn code_of_constraint() {
    for (main, stuck) in [(true, true), (false, false)] {
        let mut g = pod(2);
        let foe = ready(&mut g, 1, catalog::craw_wurm());
        if !main {
            g.step = TurnStep::BeginCombat;
        }
        cast(&mut g, catalog::code_of_constraint(), &[perm(foe)]);
        assert!(pt(&g, foe) == (2, 4) && cards(&g, 0) == 1);
        until(&mut g, 1, TurnStep::PreCombatMain);
        assert_eq!(tapped(&g, foe), stuck);
    }
}

#[test]
fn behemoth_of_vault_0() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::behemoth_of_vault_0(), &[]);
    let bear = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [yes(), yes()]);
    destroy(&mut g, id);
    assert!(!on_board(&g, bear) && g.players[0].energy == 0, "{} {}", g.players[0].energy, asked(&g));
}

#[test]
fn kagemaro() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    let id = ready(&mut g, 0, catalog::kagemaro_first_to_suffer());
    let (giant, wurm) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::craw_wurm()));
    assert_eq!(pt(&g, id), (3, 3));
    assert!(activate(&mut g, id, 0, &[]));
    settle(&mut g);
    assert!(!on_board(&g, giant) && pt(&g, wurm) == (3, 1));
}

#[test]
fn hunting_grounds() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hunting_grounds());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert!(in_hand(&g, 0, wurm));
    script(&mut g, [yes(), picks(&[wurm])]);
    for _ in 0..7 {
        bury(&mut g, 0, catalog::island());
    }
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert!(on_board(&g, wurm), "{}", asked(&g));
}

#[test]
fn elemental_appeal() {
    let mut g = pod(2);
    kicked(&mut g, catalog::elemental_appeal(), None);
    let t = tokens(&g, 0)[0];
    assert!(pt(&g, t) == (14, 1) && has(&g, t, Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn bloodthirsty_ogre() {
    let mut g = pod(2);
    let (id, wurm) = (ready(&mut g, 0, catalog::bloodthirsty_ogre()), ready(&mut g, 1, catalog::craw_wurm()));
    for _ in 0..2 {
        assert!(activate(&mut g, id, 0, &[]));
        fresh(&mut g, id);
    }
    assert!(!activate(&mut g, id, 1, &[perm(wurm)]));
    ready(&mut g, 0, catalog::archdemon_of_paliano());
    assert!(activate(&mut g, id, 1, &[perm(wurm)]) && pt(&g, wurm) == (4, 2));
}

#[test]
fn hidden_stag() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::hidden_stag());
    let play = |g: &mut GameState, seat: usize| {
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        let land = hand(g, seat, catalog::island());
        g.perform_action(GameAction::PlayLand(land)).unwrap();
        drain_stack(g);
    };
    play(&mut g, 1);
    assert!(pt(&g, id) == (3, 2) && !is_type(&g, id, CardType::Enchantment));
    play(&mut g, 0);
    assert!(is_type(&g, id, CardType::Enchantment) && !is_type(&g, id, CardType::Creature));
}

#[test]
fn gate_to_the_aether() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gate_to_the_aether());
    let (wurm, bolt) = (on_top(&mut g, 1, catalog::craw_wurm()), on_top(&mut g, 0, catalog::lightning_bolt()));
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 1);
    upkeep(&mut g, 0);
    assert!(owner_of(&g, wurm) == 1 && g.players[0].library[0].id == bolt, "{}", asked(&g));
}

#[test]
fn conduit_goblin() {
    let mut g = pod(2);
    cast(&mut g, catalog::conduit_goblin(), &[]);
    let wurm = cast(&mut g, catalog::craw_wurm(), &[]);
    script(&mut g, [yes()]);
    combat_begins(&mut g);
    assert!(pt(&g, wurm) == (7, 4) && has(&g, wurm, Keyword::Haste) && g.players[0].energy == 1, "{}", asked(&g));
}

#[test]
fn commando_raid() {
    let mut g = pod(2);
    let (giant, foe) = (ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 1, catalog::trained_armodon()));
    cast(&mut g, catalog::commando_raid(), &[perm(giant)]);
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(giant, 1)], &[]);
    settle(&mut g);
    assert!(!on_board(&g, foe) && hurt(&g, giant) == 0, "{}", asked(&g));
}

#[test]
fn clockwork_vorrac() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::clockwork_vorrac(), &[]);
    g.clear_sickness(id);
    assert!(attack(&mut g, id, 1));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!((pt(&g, id), life(&g, 1)), ((3, 3), 16));
}

#[test]
fn chittering_witch() {
    let mut g = pod(4);
    let id = cast(&mut g, catalog::chittering_witch(), &[]);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(tokens(&g, 0).len() == 3 && activate(&mut g, id, 0, &[perm(wurm)]) && pt(&g, wurm) == (4, 2));
}

#[test]
fn bebop() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::bebop_skull_crossbones());
    plus(&mut g, id, 1);
    put(&mut g, id, CounterType::Charge, 2);
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), life(&g, 0)), (3, 17), "{}", asked(&g));
}

#[test]
fn rust_tick() {
    let mut g = pod(2);
    let (id, ring) = (ready(&mut g, 0, catalog::rust_tick()), ready(&mut g, 1, catalog::sol_ring()));
    assert!(activate(&mut g, id, 0, &[perm(ring)]) && tapped(&g, ring));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, ring) && tapped(&g, id));
    g.battlefield_find_mut(id).unwrap().tapped = false;
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, ring));
}

#[test]
fn zagorka() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::zagorka_mother_of_sanctum());
    script(&mut g, [yes(), yes(), DecisionAnswer::Bool(false)]);
    end_step(&mut g, 0);
    assert_eq!([0, 1, 2].map(|s| tokens(&g, s).len()), [1, 1, 0], "{}", asked(&g));
    let bears = [1, 2].map(|s| ready(&mut g, s, catalog::grizzly_bears()));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!attack(&mut g.clone(), bears[0], 0) && attack(&mut g.clone(), bears[0], 2));
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert!(attack(&mut g, bears[1], 0));
}

#[test]
fn agent_of_silly_robots() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::DieRoll(2)]);
    cast(&mut g, catalog::clowning_around(), &[]);
    let n = tokens(&g, 0).len();
    assert!(n == 2 || n == 3);
}
