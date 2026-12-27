//! Cards no test had ever played: names `a` to `r`, longest text first.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

const FOE: Target = Target::Player(1);

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn flip(g: &mut GameState, id: CardId) {
    let mut ev = vec![];
    g.transform_permanent(id, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// `def`, its back face up.
fn back(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = ready(g, 0, def);
    flip(g, id);
    g.clear_sickness(id);
    id
}

fn hurt(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().damage
}

fn mode(g: &mut GameState, def: CardDefinition, targets: &[Target], mode: usize) -> CardId {
    let (name, id) = (def.name, hand(g, 0, def));
    assert!(cast_x(g, id, targets, None, Some(mode)), "{name}");
    id
}

fn is_type(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn swing(ids: &[CardId], seat: usize) -> GameAction {
    use crabomination::game::types::{Attack, AttackTarget};
    GameAction::DeclareAttackers(ids.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(seat) }).collect())
}

/// Night falls, and what has nightbound turns.
fn night(g: &mut GameState) {
    let mut ev = vec![];
    g.set_day_night(crabomination::game::types::DayNight::Night, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    settle(g);
}

#[test]
fn runo_stromkirk() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::runo_stromkirk());
    on_top(&mut g, 0, catalog::hill_giant());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!(name(&g, id), "Runo Stromkirk");
    on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!(name(&g, id), "Krothuss, Lord of the Deep");
    let (bear, kraken) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::kraken_hatchling()));
    let mut h = g.clone();
    for g in [&mut g, &mut h] {
        g.step = TurnStep::DeclareAttackers;
    }
    let all = swing(&[id, bear, kraken], 1);
    answering(&mut g, 0, &[DecisionAnswer::Target(perm(kraken))], |g| drop(g.perform_action(all.clone()).unwrap()));
    assert_eq!(of_name(&g, "Kraken Hatchling").len(), 3, "{}", asked(&g));
    assert!(tokens(&g, 0).iter().all(|&t| tapped(&g, t)) && g.attacking.len() == 5);
    answering(&mut h, 0, &[DecisionAnswer::Target(perm(bear))], |g| drop(g.perform_action(all).unwrap()));
    assert_eq!(of_name(&h, "Grizzly Bears").len(), 2, "{}", asked(&h));
}

#[test]
fn remnant_of_the_rising_star() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::jugan_defends_the_temple());
    let size = pt(&g, id);
    script(&mut g, [DecisionAnswer::Amount(3)]);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, bear), (5, 5), "{}", asked(&g));
    for _ in 0..3 {
        let m = ready(&mut g, 0, catalog::memnite());
        plus(&mut g, m, 1);
    }
    assert_eq!(pt(&g, id), size);
    plus(&mut g, id, 1);
    assert!(pt(&g, id) == (size.0 + 6, size.1 + 6) && has(&g, id, Keyword::Trample));
}

#[test]
fn eddie_brock() {
    let mut g = pod(2);
    let small = bury(&mut g, 0, catalog::memnite());
    let id = cast(&mut g, catalog::eddie_brock(), &[]);
    assert!(on_board(&g, small));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(name(&g, id), "Venom, Lethal Protector");
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let (wurm, angel) = (hand(&mut g, 0, catalog::craw_wurm()), hand(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [yes(), picks(&[giant]), picks(&[angel])]);
    assert!(attack(&mut g, id, 1), "haste");
    assert!(!on_board(&g, giant) && on_board(&g, angel) && in_hand(&g, 0, wurm), "{}", asked(&g));
    assert_eq!(cards(&g, 0), 5);
}

#[test]
fn ratchet() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::ratchet_field_medic());
    let (ring, big) = (bury(&mut g, 0, catalog::sol_ring()), bury(&mut g, 0, catalog::hedron_archive()));
    script(&mut g, [yes()]);
    gains(&mut g, 0, 2);
    assert_eq!(name(&g, id), "Ratchet, Rescue Racer");
    assert!(on_board(&g, ring) && tapped(&g, ring) && in_graveyard(&g, 0, big));
    destroy(&mut g, ring);
    assert_eq!(name(&g, id), "Ratchet, Field Medic");
}

#[test]
fn tony_stark() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::tony_stark());
    assert!(is_type(&g, id, CardType::Artifact));
    let sword = hand(&mut g, 0, catalog::bonesplitter());
    script(&mut g, [yes(), picks(&[sword])]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(on_board(&g, sword) && pt(&g, id) == (7, 5), "{} {}", name(&g, id), asked(&g));
}

#[test]
fn arlinn_kord() {
    let mut g = pod(2);
    let id = walker(&mut g, 0, catalog::arlinn_kord(), 3);
    assert!(loyalty(&mut g, id, 1, None) && tokens(&g, 0).len() == 1);
    assert_eq!(name(&g, id), "Arlinn, Embraced by the Moon");
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(loyalty(&mut g, id, 1, Some(FOE)) && life(&g, 1) == 17);
    assert_eq!((name(&g, id), count(&g, id, CounterType::Loyalty)), ("Arlinn Kord", 2));
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(loyalty(&mut g, id, 0, Some(perm(foe))) && pt(&g, foe) == (4, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, foe), (2, 2));
}

#[test]
fn arlinns_emblem() {
    let mut g = pod(2);
    let id = walker(&mut g, 0, catalog::arlinn_kord(), 9);
    flip(&mut g, id);
    let n = count(&g, id, CounterType::Loyalty);
    assert_eq!(n, 9);
    assert!(loyalty(&mut g, id, 2, None));
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(has(&g, bear, Keyword::Haste) && activate(&mut g, bear, 0, &[FOE]) && life(&g, 1) == 18);
}

#[test]
fn primal_amulet() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::primal_amulet());
    for _ in 0..4 {
        script(&mut g, [yes()]);
        cast(&mut g, catalog::lightning_bolt(), &[FOE]);
    }
    assert_eq!((name(&g, id), life(&g, 1)), ("Primal Wellspring", 8));
    g.players[0].mana_pool = Default::default();
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    let card_id = hand(&mut g, 0, catalog::lightning_bolt());
    g.perform_action(GameAction::CastSpell { card_id, target: Some(FOE), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 2, "{}", asked(&g));
}

/// "The life that player lost this turn", in a pod: one opponent's, and nobody else's loss counts.
#[test]
fn blitzwing() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::blitzwing_cruel_tormentor());
    cast(&mut g, catalog::lightning_bolt(), &[FOE]);
    script(&mut g, [DecisionAnswer::Target(FOE)]);
    end_step(&mut g, 0);
    assert_eq!((life(&g, 1), life(&g, 2)), (14, 20), "{}", asked(&g));
    assert_eq!(name(&g, id), "Blitzwing, Cruel Tormentor");
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::blitzwing_cruel_tormentor());
    end_step(&mut g, 0);
    assert_eq!(name(&g, id), "Blitzwing, Adaptive Assailant");
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(has(&g, id, Keyword::Flying) != has(&g, id, Keyword::Indestructible));
    g.clear_sickness(id);
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!((name(&g, id), life(&g, 1)), ("Blitzwing, Cruel Tormentor", 17));
}

#[test]
fn hermit_of_the_natterknolls() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::hermit_of_the_natterknolls());
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert_eq!(cards(&g, 0), 1);
    flip(&mut g, id);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(cards(&g, 0), 3);
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(cards(&g, 0), 3);
}

#[test]
fn animus_of_nights_reach() {
    let mut g = pod(3);
    for (seat, n) in [(1, 1), (2, 3)] {
        for _ in 0..n {
            bury(&mut g, seat, catalog::grizzly_bears());
        }
        bury(&mut g, seat, catalog::island());
    }
    let id = back(&mut g, catalog::the_long_reach_of_night());
    assert_eq!(name(&g, id), "Animus of Night's Reach");
    assert!(attack(&mut g, id, 2) && pt(&g, id) == (3, 4));
}

#[test]
fn the_long_reach_of_night() {
    let mut g = pod(3);
    let bears = [1, 2].map(|s| ready(&mut g, s, catalog::grizzly_bears()));
    let card = hand(&mut g, 1, catalog::island());
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![card])]);
    cast(&mut g, catalog::the_long_reach_of_night(), &[]);
    assert!(on_board(&g, bears[0]) && in_graveyard(&g, 1, card) && !on_board(&g, bears[1]), "{}", asked(&g));
}

#[test]
fn goldbug() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::goldbug_humanitys_ally());
    let (squire, wurm) = (ready(&mut g, 0, catalog::savannah_lions()), ready(&mut g, 1, catalog::craw_wurm()));
    let human = ready(&mut g, 0, catalog::youthful_knight());
    assert!(attack_all(&mut g, &[(human, 1), (squire, 1)]) && block(&mut g, &[(wurm, human)]));
    combat(&mut g);
    settle(&mut g);
    assert!(on_board(&g, human) && hurt(&g, wurm) == 2);
    cast(&mut g, catalog::opt(), &[]);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(name(&g, id), "Goldbug, Scrappy Scout");
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let held = cards(&g, 0);
    assert!(attack_all(&mut g, &[(id, 1), (human, 1)]));
    assert_eq!((name(&g, id), cards(&g, 0)), ("Goldbug, Humanity's Ally", held + 1));
}

#[test]
fn panicked_bystander() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::panicked_bystander());
    for _ in 0..3 {
        let m = ready(&mut g, 0, catalog::memnite());
        destroy(&mut g, m);
    }
    assert_eq!(life(&g, 0), 23);
    end_step(&mut g, 0);
    assert_eq!(name(&g, id), "Cackling Culprit");
    destroy(&mut g, id);
    assert_eq!(life(&g, 0), 24);
}

#[test]
fn daybreak_ranger() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::daybreak_ranger());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    settle(&mut g);
    assert!(!on_board(&g, bear) && hurt(&g, id) == 2);
}

/// {B} for an instant or a sorcery, and for nothing else.
#[test]
fn memory_of_toshiro() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::life_of_toshiro_umezawa());
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert_eq!(life(&g, 0), 19);
    let (rat, ritual) = (hand(&mut g, 0, catalog::carnophage()), hand(&mut g, 0, catalog::dark_ritual()));
    let play = |g: &mut GameState, card_id| g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok();
    assert!(!play(&mut g, rat) && play(&mut g, ritual));
}

#[test]
fn ill_tempered_loner() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::ill_tempered_loner());
    let bear = ready(&mut g, 0, catalog::craw_wurm());
    cast_by(&mut g, 1, catalog::shock(), &[perm(id)]);
    assert_eq!(life(&g, 1), 18);
    cast_by(&mut g, 1, catalog::shock(), &[perm(bear)]);
    assert_eq!(life(&g, 1), 18);
    night(&mut g);
    cast_by(&mut g, 1, catalog::shock(), &[perm(bear)]);
    assert_eq!(life(&g, 1), 16);
    // A planeswalker is a permanent too.
    let jace = walker(&mut g, 0, catalog::jace_beleren(), 5);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(jace)]);
    assert_eq!(life(&g, 1), 13);
}

#[test]
fn kessig_naturalist() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::kessig_naturalist());
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1, "{}", asked(&g));
    let wolf = ready(&mut g, 0, catalog::young_wolf());
    night(&mut g);
    assert!(pt(&g, wolf) == (2, 2) && pt(&g, id) == (3, 3));
}

#[test]
fn olag_and_miau() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::olag_and_miau_new_friends());
    enters(&mut g, 0, catalog::carnophage());
    enters(&mut g, 0, catalog::savannah_lions());
    assert_eq!(pt(&g, id), (4, 4));
    enters(&mut g, 0, catalog::kitchen_finks());
    assert_eq!(pt(&g, id), (4, 4));
    g.battlefield_find_mut(id).unwrap().tapped = true;
    end_step(&mut g, 0);
    assert_eq!([1, 2].map(|s| life(&g, s)), [19; 2]);
}

/// Kamigawa's flip cards: ki for each Spirit or Arcane spell, turned at two, then spent.
#[test]
fn ki_flippers() {
    for (def, turned) in [
        (catalog::faithful_squire(), "Kaiso, Memory of Loyalty"),
        (catalog::callow_jushi(), "Jaraku the Interloper"),
        (catalog::hired_muscle(), "Scarmaker"),
    ] {
        let mut g = pod(2);
        let name_ = def.name;
        let id = ready(&mut g, 0, def);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        for _ in 0..2 {
            script(&mut g, [yes()]);
            cast(&mut g, catalog::glacial_ray(), &[FOE]);
        }
        cast(&mut g, catalog::opt(), &[]);
        assert_eq!(count(&g, id, CounterType::Ki), 2, "{name_}");
        script(&mut g, [yes()]);
        end_step(&mut g, 1);
        assert_eq!(name(&g, id), turned);
        match turned {
            "Scarmaker" => assert!(activate(&mut g, id, 0, &[perm(bear)]) && has(&g, bear, Keyword::Fear)),
            "Jaraku the Interloper" => {
                let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
                g.players[1].mana_pool = Default::default();
                assert!(activate(&mut g, id, 0, &[perm(bolt)]) && life(&g, 0) == 20);
            }
            _ => {
                assert!(activate(&mut g, id, 0, &[perm(bear)]));
                cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
                assert!(on_board(&g, bear) && hurt(&g, bear) == 0);
            }
        }
        assert_eq!(count(&g, id, CounterType::Ki), 1);
    }
}

#[test]
fn distracting_geist() {
    let mut g = pod(2);
    let (id, bear) = (bury(&mut g, 0, catalog::distracting_geist()), ready(&mut g, 0, catalog::grizzly_bears()));
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastDisturb { card_id: id, target: Some(perm(bear)), additional_targets: vec![] }).unwrap();
    drain_stack(&mut g);
    assert_eq!(name(&g, id), "Clever Distraction");
    assert!(attack(&mut g, bear, 1) && tapped(&g, foe));
    destroy(&mut g, id);
    assert!(exiled(&g, id));
}

#[test]
fn bloodrage_alpha() {
    let mut g = pod(2);
    let (wolf, foe) = (ready(&mut g, 0, catalog::young_wolf()), ready(&mut g, 1, catalog::memnite()));
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Target(perm(wolf)), DecisionAnswer::Target(perm(foe))]);
    let id = cast(&mut g, catalog::bloodrage_alpha(), &[]);
    settle(&mut g);
    assert!(!on_board(&g, foe) && hurt(&g, id) == 0, "{}", asked(&g));
}

#[test]
fn invasion_of_new_capenna() {
    let mut g = pod(2);
    let (fodder, foe) = (ready(&mut g, 0, catalog::memnite()), ready(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, [yes(), picks(&[fodder])]);
    let id = cast(&mut g, catalog::invasion_of_new_capenna(), &[]);
    assert!(exiled(&g, foe) && !on_board(&g, fodder), "{}", asked(&g));
    let _ = id;
    // Holy Frazzle-Cannon.
    let mut g = pod(2);
    let gun = back(&mut g, catalog::invasion_of_new_capenna());
    let [a, b, c] = [catalog::savannah_lions(), catalog::savannah_lions(), catalog::hill_giant()].map(|d| ready(&mut g, 0, d));
    assert!(equip(&mut g, gun, a) && attack(&mut g, a, 1));
    assert_eq!([a, b, c].map(|x| pt(&g, x).0), [3, 3, 3]);
}

#[test]
fn belligerent_regisaur() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::invasion_of_ixalan());
    assert_eq!(pt(&g, id), (4, 3));
    cast(&mut g, catalog::opt(), &[]);
    destroy(&mut g, id);
    assert!(on_board(&g, id));
}

#[test]
fn avabruck_caretaker() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::avabruck_caretaker()), ready(&mut g, 0, catalog::grizzly_bears()));
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, bear), (4, 4));
    night(&mut g);
    let land = ready(&mut g, 0, catalog::island());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(pt(&g, bear) == (6, 6) && pt(&g, id) == (8, 8) && has(&g, bear, Keyword::Hexproof));
    assert!(has(&g, land, Keyword::Hexproof));
}

/// The third ability makes only the colors of legendary permanents.
#[test]
fn plaza_of_heroes() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::plaza_of_heroes());
    let tap = GameAction::ActivateAbility { card_id: id, ability_index: 2, target: None, additional_targets: vec![], x_value: None, mode: None };
    ready(&mut g, 0, catalog::grizzly_bears());
    let mut h = g.clone();
    let made = |g: &GameState| Color::ALL.iter().filter(|c| g.players[0].mana_pool.amount(**c) > 0).copied().collect::<Vec<_>>();
    let _ = h.perform_action(tap.clone());
    assert_eq!(made(&h), []);
    let ragavan = ready(&mut g, 0, catalog::ragavan_nimble_pilferer());
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    g.perform_action(tap).unwrap();
    assert_eq!(made(&g), [Color::Red], "{}", asked(&g));
    g.battlefield_find_mut(id).unwrap().tapped = false;
    assert!(activate(&mut g, id, 3, &[perm(ragavan)]));
    assert!(exiled(&g, id) && has(&g, ragavan, Keyword::Hexproof) && has(&g, ragavan, Keyword::Indestructible));
}

#[test]
fn empty_the_laboratory() {
    let mut g = pod(2);
    let dead = [0; 2].map(|_| ready(&mut g, 0, catalog::carnophage()));
    let new = [0; 3].map(|_| g.add_card_to_library(0, catalog::carnophage()));
    let card = hand(&mut g, 0, catalog::empty_the_laboratory());
    let lib = g.players[0].library.len();
    assert!(cast_x(&mut g, card, &[], Some(4), None));
    assert!(dead.iter().all(|&d| !on_board(&g, d)));
    assert_eq!(new.iter().filter(|&&n| on_board(&g, n)).count(), 2);
    assert_eq!(g.players[0].library.len(), lib - 2);
}

#[test]
fn glorious_sunrise() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::glorious_sunrise());
    let (bear, land) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::island()));
    script(&mut g, [DecisionAnswer::Mode(0)]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(pt(&g, bear) == (3, 3) && has(&g, bear, Keyword::Trample), "{}", asked(&g));
    script(&mut g, [DecisionAnswer::Mode(2)]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(cards(&g, 0), 1);
    script(&mut g, [DecisionAnswer::Mode(1), DecisionAnswer::Target(perm(land))]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    let n = g.battlefield_find(land).unwrap().definition.activated_abilities.len();
    g.players[0].mana_pool = Default::default();
    assert!((0..=n + 1).any(|i| {
        let mut h = g.clone();
        let _ = h.perform_action(GameAction::ActivateAbility { card_id: land, ability_index: i, target: None, additional_targets: vec![], x_value: None, mode: None });
        h.players[0].mana_pool.amount(Color::Green) == 3
    }));
    let _ = id;
}

#[test]
fn pegasus_guardian() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::pegasus_guardian());
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::pegasus_guardian());
    flood(&mut g, 0);
    g.step = TurnStep::PostCombatMain;
    g.perform_action(GameAction::CastAdventure { card_id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && exiled(&g, card_id));
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
    let _ = id;
}

#[test]
fn portrait_of_michiko() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::michikos_reign_of_truth());
    assert_eq!(pt(&g, id), (1, 1));
    // Both an artifact and an enchantment: once.
    ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 1, catalog::sol_ring());
    assert_eq!(pt(&g, id), (2, 2));
}

#[test]
fn boughside_wanderers() {
    let mut g = pod(2);
    let (land, _bolt) = (on_top(&mut g, 0, catalog::forest()), on_top(&mut g, 0, catalog::lightning_bolt()));
    script(&mut g, [picks(&[land])]);
    let id = cast(&mut g, catalog::boughside_wanderers(), &[]);
    assert!(in_hand(&g, 0, land), "{}", asked(&g));
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (6, 6));
}

#[test]
fn creature_types_of_the_day() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::pious_kitsune());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 20);
    ready(&mut g, 1, catalog::eight_and_a_half_tails());
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 0), count(&g, id, CounterType::Devotion)), (22, 2));
    assert!(activate(&mut g, id, 0, &[]) && life(&g, 0) == 23);
    assert!(g.battlefield_find(id).unwrap().definition.subtypes.creature_types.contains(&CreatureType::Fox));
    let _ = mode;
}
