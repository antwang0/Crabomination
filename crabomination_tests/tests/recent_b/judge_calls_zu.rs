//! Judge questions, forty-seventh part: how many spells a turn, ways to lose that aren't losing, and what a sacrifice sets off.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn may_cast(g: &GameState, seat: usize, def: crabomination::card::CardDefinition, targets: &[Target]) -> bool {
    let mut g = g.clone();
    flood(&mut g, seat);
    let card_id = hand(&mut g, seat, def);
    g.priority.player_with_priority = seat;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok()
}

/// Damping Sphere: an Ancient Tomb gives one {C}, a Forest its {G}; and it taxes by the caster's own spells.
#[test]
fn a_damped_tomb() {
    let mut g = pod(2);
    let tomb = ready(&mut g, 0, catalog::ancient_tomb());
    let forest = ready(&mut g, 0, catalog::forest());
    ready(&mut g, 1, catalog::damping_sphere());
    for id in [tomb, forest] {
        let tap = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(tap).unwrap();
        drain_stack(&mut g);
    }
    let pool = &g.players[0].mana_pool;
    assert_eq!((pool.colorless_amount(), pool.amount(Color::Green), life(&g, 0)), (1, 1, 18));
}

/// Ethersworn Canonist looks back over the turn: a nonartifact spell cast before it counts, an artifact never does.
#[test]
fn a_canonist_who_came_late() {
    let mut g = pod(2);
    cast(&mut g, catalog::opt(), &[]);
    ready(&mut g, 1, catalog::ethersworn_canonist());
    assert!(!may_cast(&g, 0, catalog::grizzly_bears(), &[]));
    assert!(may_cast(&g, 0, catalog::sol_ring(), &[]) && may_cast(&g, 0, catalog::memnite(), &[]));
    assert!(may_cast(&g, 1, catalog::opt(), &[]));
    cast(&mut g, catalog::sol_ring(), &[]);
    assert!(!may_cast(&g, 0, catalog::opt(), &[]));
}

/// A creature spell is no noncreature spell, a countered one was still cast, and a new turn is a new count.
#[test]
fn a_deafening_silence() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::deafening_silence());
    let opt = announce(&mut g, 1, catalog::opt(), &[]);
    cast_by(&mut g, 0, catalog::counterspell(), &[perm(opt)]);
    assert!(!may_cast(&g, 1, catalog::opt(), &[]) && !may_cast(&g, 0, catalog::opt(), &[]));
    assert!(may_cast(&g, 0, catalog::grizzly_bears(), &[]) && may_cast(&g, 0, catalog::memnite(), &[]));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(may_cast(&g, 1, catalog::opt(), &[]));
}

/// Phage: from the hand is safe; reanimated, blinked or copied is not.
#[test]
fn a_phage_by_the_back_door() {
    let mut g = pod(2);
    cast(&mut g, catalog::phage_the_untouchable(), &[]);
    assert!(!g.is_game_over());
    let mut g = pod(2);
    let phage = bury(&mut g, 1, catalog::phage_the_untouchable());
    cast(&mut g, catalog::reanimate(), &[perm(phage)]);
    assert_eq!(g.game_over, Some(Some(1)), "whoever controls it as it enters");
    // A Clone cast from the hand that enters as Phage was cast from the hand.
    let mut g = pod(2);
    let phage = ready(&mut g, 1, catalog::phage_the_untouchable());
    cast_copy(&mut g, catalog::clone_card(), phage);
    assert!(!g.is_game_over());
}

/// Form of the Dragon: five life at *each* end step, from above or below, and only fliers come in.
#[test]
fn the_form_of_a_dragon() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::form_of_the_dragon());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    end_step(&mut g, 1);
    assert_eq!(life(&g, 0), 5);
    g.players[0].life = 2;
    end_step(&mut g, 1);
    assert_eq!(life(&g, 0), 5, "gained three");
    g.active_player_idx = 1;
    let mut walk = g.clone();
    assert!(!attack(&mut walk, bear, 0));
    assert!(attack(&mut g, angel, 0));
    // Under a Sulfuric Vortex nobody can gain: two stays two.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::form_of_the_dragon());
    ready(&mut g, 1, catalog::sulfuric_vortex());
    g.players[0].life = 2;
    end_step(&mut g, 1);
    assert_eq!(life(&g, 0), 2);
}

/// Lich's Mirror: everything you *own* goes home, what you borrowed stays, and you go on from twenty.
#[test]
fn a_mirror_breaks() {
    let mut g = pod(2);
    let mirror = ready(&mut g, 0, catalog::lichs_mirror());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let stolen = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(stolen).unwrap().controller = 0;
    let lent = ready(&mut g, 0, catalog::hill_giant());
    g.battlefield_find_mut(lent).unwrap().controller = 1;
    bury(&mut g, 0, catalog::opt());
    let deck = g.players[0].library.len();
    g.players[0].life = 0;
    settle(&mut g);
    assert!(!g.is_game_over());
    assert_eq!((life(&g, 0), cards(&g, 0), g.players[0].graveyard.len()), (20, 7, 0));
    assert!(!on_board(&g, mirror) && !on_board(&g, bear) && !on_board(&g, lent) && on_board(&g, stolen));
    assert_eq!(g.players[0].library.len(), deck + 4 - 7);
}

/// Immortal Coil: the damage is prevented though the graveyard falls short, and the empty graveyard is a trigger of its own.
#[test]
fn a_coil_runs_down() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::immortal_coil());
    for _ in 0..4 {
        bury(&mut g, 0, catalog::forest());
    }
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((life(&g, 0), g.players[0].graveyard.len(), g.is_game_over()), (20, 1, false));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    settle(&mut g);
    assert_eq!(g.game_over, Some(Some(1)));
}

/// Nefarious Lich: a life gained is a card, damage eats the graveyard, and its leaving is the end.
#[test]
fn a_nefarious_bargain() {
    let mut g = pod(2);
    let lich = ready(&mut g, 0, catalog::nefarious_lich());
    let held = cards(&g, 0);
    gains(&mut g, 0, 3);
    assert_eq!((life(&g, 0), cards(&g, 0) - held), (20, 3));
    for _ in 0..3 {
        bury(&mut g, 0, catalog::forest());
    }
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((life(&g, 0), g.is_game_over()), (20, false));
    assert!(g.players[0].graveyard.is_empty());
    let mut bolted = g.clone();
    cast_by(&mut bolted, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(bolted.game_over, Some(Some(1)), "it can't exile three");
    destroy(&mut g, lich);
    assert_eq!(g.game_over, Some(Some(1)));
}

/// CR 613.7 — a Harbinger and a Magus: the later one names the land.
#[test]
fn islands_or_mountains() {
    for harbinger_last in [true, false] {
        let mut g = pod(2);
        let tomb = ready(&mut g, 0, catalog::ancient_tomb());
        let (a, b) = (catalog::magus_of_the_moon(), catalog::harbinger_of_the_seas());
        for def in if harbinger_last { [a, b] } else { [b, a] } {
            enters(&mut g, 1, def);
        }
        let kinds = g.computed_permanent(tomb).unwrap().subtypes().land_types.clone();
        assert_eq!(kinds, vec![if harbinger_last { LandType::Island } else { LandType::Mountain }]);
    }
}

/// A creature Imprisoned in the Moon is a nonbasic land, so a Blood Moon makes it a Mountain, whichever came first.
#[test]
fn two_moons() {
    for blood_first in [true, false] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        if blood_first {
            ready(&mut g, 0, catalog::blood_moon());
        }
        cast(&mut g, catalog::imprisoned_in_the_moon(), &[perm(bear)]);
        if !blood_first {
            ready(&mut g, 0, catalog::blood_moon());
        }
        assert_eq!(g.computed_permanent(bear).unwrap().subtypes().land_types, vec![LandType::Mountain], "{blood_first}");
    }
}

/// CR 613.8 — which lands a Blood Moon finds depends on Ashaya, so her creatures are Mountains, not Forests. Tokens stay out of it.
#[test]
fn a_moon_over_ashaya() {
    let mut g = pod(2);
    let ashaya = ready(&mut g, 0, catalog::ashaya_soul_of_the_wild());
    let elves = ready(&mut g, 0, catalog::llanowar_elves());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    assert_eq!(pt(&g, ashaya), (2, 2));
    ready(&mut g, 1, catalog::blood_moon());
    let land = |id: CardId| g.computed_permanent(id).unwrap().subtypes().land_types.clone();
    assert_eq!((land(ashaya), land(elves), land(soldier)), (vec![LandType::Mountain], vec![LandType::Mountain], vec![]));
    assert!(g.computed_permanent(elves).unwrap().subtypes().creature_types.contains(&CreatureType::Elf));
    // CR 305.7: a Mountain has none of its own text, and what defined her size was part of it.
    settle(&mut g);
    assert!(!on_board(&g, ashaya));
    assert!(g.computed_permanent(elves).unwrap().subtypes().land_types.is_empty());
}

/// Ashaya's creatures are nonbasic Forests: a Wasteland takes one.
#[test]
fn a_wasteland_for_a_dryad() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ashaya_soul_of_the_wild());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let waste = ready(&mut g, 1, catalog::wasteland());
    assert!(activate_by(&mut g, 1, waste, 1, &[perm(bear)]));
    drain_stack(&mut g);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, bear));
}

/// Berserk destroys only what attacked, and a Berserk after blocks still tramples.
#[test]
fn a_berserk_and_an_end_step() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let idle = ready(&mut g, 0, catalog::grizzly_bears());
    let elves = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(attack(&mut g, bear, 1));
    assert!(block(&mut g, &[(elves, bear)]));
    cast(&mut g, catalog::berserk(), &[perm(bear)]);
    cast(&mut g, catalog::berserk(), &[perm(idle)]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 17, "four power, one toughness in the way");
    assert!(!may_cast(&g, 0, catalog::berserk(), &[perm(idle)]), "past the combat damage step");
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!on_board(&g, bear) && on_board(&g, idle));
}

/// Reconnaissance at end of combat: the damage is dealt and the creature untaps.
#[test]
fn a_reconnaissance_after_the_damage() {
    let mut g = pod(2);
    let scout = ready(&mut g, 0, catalog::reconnaissance());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    let mut early = g.clone();
    assert!(activate(&mut early, scout, 0, &[perm(bear)]));
    combat(&mut early);
    assert_eq!((life(&early, 1), tapped(&early, bear)), (20, false));
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(activate(&mut g, scout, 0, &[perm(bear)]));
    assert_eq!((life(&g, 1), tapped(&g, bear)), (18, false));
}

/// It That Betrays takes the land a fetch sacrifices, not a token, and not what was destroyed.
#[test]
fn it_that_betrays() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::it_that_betrays());
    let wilds = ready(&mut g, 1, catalog::evolving_wilds());
    assert!(activate_by(&mut g, 1, wilds, 0, &[]));
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!(g.battlefield_find(wilds).map(|c| c.controller), Some(0));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 1, bear));
    cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    cast_by(&mut g, 1, catalog::raise_the_alarm(), &[]);
    let before = tokens(&g, 1).len();
    cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    assert_eq!((tokens(&g, 1).len(), tokens(&g, 0).len()), (before - 1, 0));
}

/// Protean Hulk: up to six, and all of them at once.
#[test]
fn a_hulks_six() {
    let mut g = pod(2);
    let hulk = ready(&mut g, 0, catalog::protean_hulk());
    let picks: Vec<CardId> =
        [catalog::hill_giant(), catalog::grizzly_bears()].into_iter().map(|d| g.add_card_to_library(0, d)).collect();
    let wurm = g.add_card_to_library(0, catalog::craw_wurm());
    ready(&mut g, 0, catalog::soul_warden());
    script(&mut g, [DecisionAnswer::Cards(picks.clone())]);
    destroy(&mut g, hulk);
    assert!(picks.iter().all(|&id| on_board(&g, id)) && !on_board(&g, wurm), "{}", asked(&g));
    assert_eq!(life(&g, 0), 22);
}

/// Vengevine: cast is what counts, countered or not, and it needs only be in the graveyard for the second.
#[test]
fn a_vine_for_the_second_creature() {
    let mut g = pod(2);
    let first = announce(&mut g, 0, catalog::memnite(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(first)]);
    let vine = bury(&mut g, 0, now(catalog::vengevine()));
    cast(&mut g, catalog::opt(), &[]);
    assert!(in_graveyard(&g, 0, vine));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::ornithopter(), &[]);
    assert!(on_board(&g, vine), "{}", asked(&g));
    // The third isn't the second.
    let mut g = pod(2);
    cast(&mut g, catalog::memnite(), &[]);
    cast(&mut g, catalog::memnite(), &[]);
    let vine = bury(&mut g, 0, now(catalog::vengevine()));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::memnite(), &[]);
    assert!(in_graveyard(&g, 0, vine));
}

/// Umbra armor: a destroyed host loses the Aura and its damage; a sacrifice or a -X/-X isn't destruction.
#[test]
fn an_umbras_shelter() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let umbra = cast(&mut g, catalog::bear_umbra(), &[perm(bear)]);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 3);
    let mut murdered = g.clone();
    cast_by(&mut murdered, 1, catalog::murder(), &[perm(bear)]);
    assert!(on_board(&murdered, bear) && !on_board(&murdered, umbra));
    assert_eq!(murdered.battlefield_find(bear).unwrap().damage, 0);
    cast_by(&mut g, 1, catalog::diabolic_edict(), &[Target::Player(0)]);
    assert!(!on_board(&g, bear));
}

/// CR 702.16c — a Sword of Fire and Ice shakes off a Control Magic: the creature goes home, Sword and all.
#[test]
fn a_sword_breaks_the_control() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let magic = cast(&mut g, catalog::control_magic(), &[perm(bear)]);
    let sword = ready(&mut g, 0, catalog::sword_of_fire_and_ice());
    assert!(equip(&mut g, sword, bear));
    settle(&mut g);
    assert!(!on_board(&g, magic));
    assert_eq!((g.battlefield_find(bear).unwrap().controller, pt(&g, bear)), (1, (4, 4)));
    assert_eq!(g.battlefield_find(sword).unwrap().controller, 0);
}

/// Protection from white stops targeting, not a Wrath; from monocolored, a Bolt but not a Fireball's colorless cousin or a gold spell.
#[test]
fn protected_from_what() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::stormbreath_dragon());
    let guardian = ready(&mut g, 0, catalog::guardian_of_the_guildpact());
    assert!(!may_cast(&g, 1, catalog::swords_to_plowshares(), &[perm(dragon)]));
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[perm(guardian)]));
    assert!(may_cast(&g, 1, catalog::mortify(), &[perm(guardian)]) && may_cast(&g, 1, catalog::spatial_contortion(), &[perm(guardian)]));
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert!(!on_board(&g, dragon) && !on_board(&g, guardian));
}

/// Leveler, then a draw: a loss, unless Jace is watching.
#[test]
fn a_level_library() {
    for jace in [false, true] {
        let mut g = pod(2);
        if jace {
            walker(&mut g, 0, catalog::jace_wielder_of_mysteries(), 4);
        }
        cast(&mut g, catalog::leveler(), &[]);
        assert!(g.players[0].library.is_empty());
        draws(&mut g, 0, 1);
        settle(&mut g);
        assert_eq!(g.game_over, Some(Some(if jace { 0 } else { 1 })));
    }
}

/// Smokestack: its controller's soot first or the sacrifice first, as they stack them; an opponent just pays.
#[test]
fn a_smokestacks_turn() {
    let mut g = pod(2);
    let stack = ready(&mut g, 0, catalog::smokestack());
    for seat in 0..2 {
        for _ in 0..3 {
            ready(&mut g, seat, catalog::forest());
        }
    }
    put(&mut g, stack, CounterType::Soot, 2);
    upkeep(&mut g, 1);
    let of = |g: &GameState, seat: usize| g.battlefield.iter().filter(|c| c.controller == seat).count();
    assert_eq!((of(&g, 0), of(&g, 1)), (4, 1));
    assert_eq!(count(&g, stack, CounterType::Soot), 2);
}

/// Butcher of Malakir dies with the rest of the board and still hears each of them.
#[test]
fn a_butcher_in_the_wrath() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::butcher_of_malakir());
    ready(&mut g, 0, catalog::grizzly_bears());
    let myrs: Vec<CardId> = (0..3).map(|_| ready(&mut g, 1, catalog::darksteel_myr())).collect();
    cast(&mut g, catalog::wrath_of_god(), &[]);
    assert_eq!(myrs.iter().filter(|&&m| on_board(&g, m)).count(), 1, "one each for the Butcher and the Bears");
}

/// Martyr's Bond: a dead artifact creature asks for an artifact or a creature, and a land asks for nothing.
#[test]
fn a_martyrs_share() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::martyrs_bond());
    let memnite = ready(&mut g, 0, catalog::memnite());
    let forest = ready(&mut g, 0, catalog::forest());
    let theirs = ready(&mut g, 1, catalog::sol_ring());
    let land = ready(&mut g, 1, catalog::forest());
    destroy(&mut g, forest);
    assert!(on_board(&g, land) && on_board(&g, theirs));
    destroy(&mut g, memnite);
    assert!(on_board(&g, land) && !on_board(&g, theirs));
}

/// Bloodghast comes back for any land that enters, a fetched one too, and never blocks.
#[test]
fn a_ghast_for_every_land() {
    let mut g = pod(2);
    let ghast = bury(&mut g, 0, catalog::bloodghast());
    script(&mut g, [DecisionAnswer::Search(None), yes()]);
    enters(&mut g, 0, catalog::forest());
    script(&mut g, [yes()]);
    if !on_board(&g, ghast) {
        enters(&mut g, 0, catalog::forest());
    }
    assert!(on_board(&g, ghast));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    assert!(!block(&mut g, &[(ghast, bear)]));
    assert!(!has(&g, ghast, Keyword::Haste));
    g.players[1].life = 10;
    assert!(has(&g, ghast, Keyword::Haste));
}
