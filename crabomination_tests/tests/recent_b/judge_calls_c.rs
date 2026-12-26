//! Judge questions, third part: spells on the stack, life swings, animated lands and what a player's leaving undoes.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

/// The text a Commander game plays, for a card a duel still plays by an older one.
fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

/// `seat` casts `def`, the stack left as it is.
fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target], x: Option<u32>) -> CardId {
    let name = def.name;
    flood(g, seat);
    let id = hand(g, seat, now(def));
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: x,
    })
    .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    id
}

fn board(g: &GameState) -> Vec<&'static str> {
    g.battlefield.iter().map(|c| c.definition.name).collect()
}

#[test]
fn cr_701_6_a_flashed_back_spell_that_leaves_the_stack() {
    for counter in [catalog::remand as fn() -> CardDefinition, catalog::memory_lapse, catalog::counterspell] {
        let mut g = pod(2);
        flood(&mut g, 0);
        let twice = bury(&mut g, 0, catalog::think_twice());
        g.perform_action(GameAction::CastFlashback { card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        announce(&mut g, 1, counter(), &[perm(twice)], None);
        drain_stack(&mut g);
        assert!(exiled(&g, twice), "{}", counter().name);
    }
}

#[test]
fn cr_707_10_a_copied_kicked_spell_is_kicked() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    flood(&mut g, 0);
    let rite = hand(&mut g, 0, catalog::rite_of_replication());
    g.perform_action(GameAction::CastSpellKicked { card_id: rite, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    announce(&mut g, 0, catalog::twincast(), &[perm(rite)], None);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Grizzly Bears"), 11);
}

#[test]
fn cr_608_2i_fireball_divides_as_it_resolves() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ball = hand(&mut g, 0, catalog::fireball());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: ball, target: Some(perm(bear)), additional_targets: vec![Target::Player(1)], mode: None, x_value: Some(6) }).unwrap();
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)], None);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 14, "the only legal target takes it all");
}

#[test]
fn cr_701_6_a_cast_trigger_outlives_the_spell() {
    let mut g = pod(2);
    flood(&mut g, 0);
    let emra = hand(&mut g, 0, catalog::emrakul_the_aeons_torn());
    g.perform_action(GameAction::CastSpell { card_id: emra, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    announce(&mut g, 1, catalog::counterspell(), &[perm(emra)], None);
    drain_stack(&mut g);
    assert!(on_board(&g, emra), "can't be countered");
    until(&mut g, 0, TurnStep::End);
    g.perform_action(GameAction::PassPriority).unwrap();
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(g.active_player_idx, 0);
}

#[test]
fn cr_119_life_loops_end_with_someone_dead() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sanguine_bond());
    ready(&mut g, 0, catalog::exquisite_blood());
    announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)], None);
    while !g.is_game_over() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn cr_119_sulfuric_vortex_and_lifelink() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sulfuric_vortex());
    let nighthawk = ready(&mut g, 0, catalog::vampire_nighthawk());
    attack(&mut g, nighthawk, 1);
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 18));
    let mut g = pod(2);
    ready(&mut g, 1, catalog::tainted_remedy());
    cast(&mut g, catalog::beacon_of_immortality(), &[Target::Player(0)]);
    assert!(g.is_game_over(), "a doubled life total gained is lost instead");
}

#[test]
fn cr_704_skullclamp_on_a_token() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let clamp = ready(&mut g, 0, catalog::skullclamp());
    let held = cards(&g, 0);
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: clamp, target: elf }).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, elf));
    assert_eq!(cards(&g, 0) - held, 2);
}

#[test]
fn cr_613_a_factory_under_humility() {
    // The animation is later: 2/2; but the abilities it had are gone.
    let mut g = pod(2);
    let fac = ready(&mut g, 0, catalog::mishras_factory());
    ready(&mut g, 1, catalog::humility());
    assert!(activate(&mut g, fac, 1, &[]));
    assert_eq!(pt(&g, fac), (2, 2));
    assert!(!activate(&mut g, fac, 0, &[]), "a creature: it can't tap for mana");
    // Animated first, Humility is later.
    let mut g = pod(2);
    let fac = ready(&mut g, 0, catalog::mishras_factory());
    assert!(activate(&mut g, fac, 1, &[]));
    ready(&mut g, 1, catalog::humility());
    assert_eq!(pt(&g, fac), (1, 1));
}

#[test]
fn cr_704_5f_an_animated_mox_dies() {
    let mut g = pod(2);
    let mox = ready(&mut g, 1, catalog::mox_ruby());
    let karn = ready(&mut g, 0, catalog::karn_silver_golem());
    assert!(activate(&mut g, karn, 0, &[perm(mox)]));
    assert!(!on_board(&g, mox));
    // Under Mycosynth Lattice a land's mana value is zero as well.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mycosynth_lattice());
    let karn = ready(&mut g, 0, catalog::karn_silver_golem());
    let land = ready(&mut g, 1, catalog::island());
    assert!(activate(&mut g, karn, 0, &[perm(land)]));
    assert!(!on_board(&g, land));
}

#[test]
fn cr_603_bridge_from_below() {
    let mut g = pod(2);
    let bridge = bury(&mut g, 0, catalog::bridge_from_below());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(named(&g, "Zombie"), 1);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, theirs);
    assert!(exiled(&g, bridge));
    // One wipe: both trigger, the Zombie comes, then the Bridge goes.
    let mut g = pod(2);
    let bridge = bury(&mut g, 0, catalog::bridge_from_below());
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert!(exiled(&g, bridge));
}

#[test]
fn cr_614_colossi_shuffle_instead() {
    for def in [catalog::blightsteel_colossus as fn() -> CardDefinition, catalog::progenitus, catalog::darksteel_colossus] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        ready(&mut g, 0, catalog::blood_artist());
        let sac = crabomination::effect::Effect::SacrificeSource;
        resolve(&mut g, &sac, id, 0);
        assert!(g.players[0].library.iter().any(|c| c.id == id), "{}", def().name);
        assert_eq!(life(&g, 0), 20, "it never died");
    }
    // Emrakul reaches the graveyard first, and takes it along.
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let emra = ready(&mut g, 0, catalog::emrakul_the_aeons_torn());
    resolve(&mut g, &crabomination::effect::Effect::SacrificeSource, emra, 0);
    assert!(!in_graveyard(&g, 0, bolt) && !in_graveyard(&g, 0, emra));
}

#[test]
fn cr_502_winter_orb_turned_off() {
    let mut g = pod(2);
    let orb = ready(&mut g, 0, catalog::winter_orb());
    let lands: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::island())).collect();
    let tap = |g: &mut GameState, id: CardId| g.battlefield_find_mut(id).unwrap().tapped = true;
    lands.iter().for_each(|&id| tap(&mut g, id));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(lands.iter().filter(|&&id| !tapped(&g, id)).count(), 1);
    lands.iter().for_each(|&id| tap(&mut g, id));
    until(&mut g, 1, TurnStep::PreCombatMain);
    tap(&mut g, orb);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(lands.iter().filter(|&&id| !tapped(&g, id)).count(), 3);
}

#[test]
fn cr_702_103_bestow_with_the_host_gone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    let satyr = hand(&mut g, 0, catalog::boon_satyr());
    g.perform_action(GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    announce(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)], None);
    drain_stack(&mut g);
    assert!(on_board(&g, satyr), "resolves as a creature");
    assert_eq!(pt(&g, satyr), (4, 2));
}

#[test]
fn cr_708_a_flickered_morph_and_a_copied_one() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::exalted_angel());
    g.battlefield_find_mut(angel).unwrap().turn_face_down();
    assert_eq!(pt(&g, angel), (2, 2));
    let image = hand(&mut g, 0, catalog::phantasmal_image());
    script(&mut g, [DecisionAnswer::Cards(vec![angel])]);
    assert!(cast_x(&mut g, image, &[], None, None));
    assert_eq!(pt(&g, image), (2, 2));
    assert!(!has(&g, image, Keyword::Flying));
    cast(&mut g, catalog::cloudshift(), &[perm(angel)]);
    assert_eq!(pt(&g, angel), (4, 5));
}

#[test]
fn cr_120_reflected_and_redirected() {
    let mut g = pod(2);
    let reck = ready(&mut g, 1, catalog::boros_reckoner());
    script(&mut g, [DecisionAnswer::Target(Target::Player(0))]);
    cast(&mut g, catalog::blasphemous_act(), &[]);
    assert!(!on_board(&g, reck));
    assert_eq!(life(&g, 0), 7);
}

#[test]
fn cr_118_a_doubled_gain() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rhox_faithmender());
    ready(&mut g, 0, catalog::alhammarrets_archive());
    let held = cards(&g, 0);
    resolve(&mut g, &crabomination::effect::shortcut::gain_life(3), CardId(0), 0);
    assert_eq!(life(&g, 0), 32);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0) - held, 4);
}

#[test]
fn cr_205_songs_and_prisons() {
    // Song of the Dryads on a legendary creature: a colorless Forest that taps for green and does nothing else.
    let mut g = pod(2);
    let god = ready(&mut g, 1, catalog::purphoros_god_of_the_forge());
    let song = cast(&mut g, catalog::song_of_the_dryads(), &[perm(god)]);
    let c = g.computed_permanent(god).unwrap();
    assert!(c.colors.is_empty());
    assert!(!c.keywords().contains(&Keyword::Indestructible));
    cast(&mut g, catalog::disenchant(), &[perm(song)]);
    assert!(g.computed_permanent(god).unwrap().keywords().contains(&Keyword::Indestructible));
    // Oko's Elk keeps its counters and loses its text.
    let mut g = pod(2);
    let ball = ready(&mut g, 1, catalog::walking_ballista());
    g.battlefield_find_mut(ball).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    let oko = ready(&mut g, 0, catalog::oko_thief_of_crowns());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: oko, ability_index: 1, target: Some(perm(ball)), x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, ball), (5, 5));
    g.priority.player_with_priority = 1;
    let ping = GameAction::ActivateAbility { card_id: ball, ability_index: 1, target: Some(Target::Player(0)), additional_targets: vec![], x_value: None, mode: None };
    assert!(g.perform_action(ping).is_err());
}

#[test]
fn cr_800_4a_what_a_leaver_takes_and_leaves() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    g.active_player_idx = 1;
    announce(&mut g, 1, catalog::control_magic(), &[perm(bear)], None);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 1;
    g.concede(1);
    assert!(!on_board(&g, angel));
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(2), "{:?}", board(&g));
}

#[test]
fn cr_903_9_a_commander_under_rest_in_peace() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rest_in_peace());
    let dog = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.players[0].commanders.push(dog);
    script(&mut g, [yes(), yes()]);
    destroy(&mut g, dog);
    cast(&mut g, catalog::fog(), &[]);
    assert!(g.players[0].command.iter().any(|c| c.id == dog), "exiled, then to the command zone");
}

#[test]
fn cr_702_40_storm_copies_are_not_cast() {
    let mut g = pod(2);
    let watcher = ready(&mut g, 0, catalog::young_pyromancer());
    for _ in 0..3 {
        cast(&mut g, catalog::fog(), &[]);
    }
    let made = tokens(&g, 0).len();
    cast(&mut g, catalog::grapeshot(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 16);
    assert_eq!((made, tokens(&g, 0).len()), (3, 4));
    let _ = watcher;
}

#[test]
fn cr_702_6_equipment_and_hexproof_lost_and_gained() {
    // An Aura that gives shroud doesn't knock itself off; protection does.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let greaves = ready(&mut g, 0, catalog::lightning_greaves());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    for e in [axe, greaves] {
        g.battlefield_find_mut(e).unwrap().attached_to = Some(bear);
    }
    cast(&mut g, catalog::fog(), &[]);
    assert_eq!(pt(&g, bear), (4, 2));
    flood(&mut g, 0);
    let other = ready(&mut g, 0, catalog::bonesplitter());
    assert!(g.perform_action(GameAction::Equip { equipment: other, target: bear }).is_err());
}

#[test]
fn cr_510_1c_an_unblockable_lure_and_banding_of_one() {
    // A creature that must be blocked by all able leaves its friends unblocked.
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::elvish_bard());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let a = ready(&mut g, 1, catalog::hill_giant());
    let b = ready(&mut g, 1, catalog::hill_giant());
    attack_all(&mut g, &[(elf, 1), (bear, 1)]);
    assert!(!block(&mut g.clone(), &[(a, bear), (b, bear)]));
    assert!(block(&mut g, &[(a, elf), (b, elf)]));
    combat(&mut g);
    assert_eq!(life(&g, 1), 18);
}

#[test]
fn cr_120_erebos_stops_a_drain_from_healing() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::erebos_god_of_the_dead());
    let artist = ready(&mut g, 0, catalog::blood_artist());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 19));
    let _ = artist;
}
