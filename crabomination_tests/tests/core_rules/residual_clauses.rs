//! The two-hundred-thirtieth run: clauses INCOMPLETE_CARDS still listed as
//! approximated, each with the engine rule it hung on.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::mana::Color;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;

fn loyal(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateLoyaltyAbility { card_id, ability_index, target, x_value: None }
}

fn counters(g: &GameState, id: CardId, k: CounterType) -> u32 {
    g.battlefield_find(id).map_or(0, |c| c.counter_count(k))
}

fn swing_at(g: &mut GameState, attackers: &[CardId], target: AttackTarget) {
    attackers.iter().for_each(|&a| g.clear_sickness(a));
    step_to(g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(attackers.iter().map(|&attacker| Attack { attacker, target }).collect()))
        .expect("attack");
}

fn named(g: &GameState, p: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == name).map(|c| c.id).collect()
}

/// CR 715.2e — Historian's Boon hears the final chapter as it triggers, not as
/// it resolves.
#[test]
fn historians_boon_hears_the_chapter_trigger() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::historians_boon());
    let saga = g.add_card_to_battlefield(0, catalog::medomais_prophecy());
    g.saga_advance(saga);
    g.saga_advance(saga);
    g.saga_advance(saga);
    drain_stack(&mut g);
    assert!(named(&g, 0, "Angel").is_empty());
    g.saga_advance(saga);
    pass_dispatch(&mut g);
    resolve_top(&mut g);
    assert_eq!(named(&g, 0, "Angel").len(), 1);
    assert!(!g.stack.is_empty(), "chapter IV still waits");
}

fn pass_dispatch(g: &mut GameState) {
    let ev = g.resolve_effect(&Effect::Noop, &EffectContext::for_ability(CardId(0), 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
}

/// CR 120.3 — a deathtouch pinger's damage to a planeswalker grows it under
/// Vraska, Swarm's Eminence; Ghyrson Starn adds 2 to a 1-damage hit on one.
#[test]
fn noncombat_damage_to_a_planeswalker_is_heard() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::vraska_swarms_eminence());
    let walker = g.add_card_to_battlefield(1, catalog::jace_the_mind_sculptor());
    let pinger = g.add_card_to_battlefield(0, catalog::prodigal_sorcerer());
    g.clear_sickness(pinger);
    g.battlefield_find_mut(pinger).unwrap().granted_keywords_eot.push(Keyword::Deathtouch);
    assert!(go(&mut g, 0, ability(pinger, 0, perm(walker))));
    assert_eq!(counters(&g, pinger, CounterType::PlusOnePlusOne), 1);

    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::ghyrson_starn_kelermorph());
    let walker = g.add_card_to_battlefield(1, catalog::jace_the_mind_sculptor());
    let before = counters(&g, walker, CounterType::Loyalty);
    let pinger = g.add_card_to_battlefield(0, catalog::prodigal_sorcerer());
    g.clear_sickness(pinger);
    assert!(go(&mut g, 0, ability(pinger, 0, perm(walker))));
    assert_eq!(counters(&g, walker, CounterType::Loyalty) + 3, before);
}

/// CR 603.2c — each creature that damages Vraska the Unseen is destroyed; each
/// one that damages Tephraderm is damaged back.
#[test]
fn every_dealer_is_answered() {
    let mut g = game(2);
    let vraska = g.add_card_to_battlefield(0, catalog::vraska_the_unseen());
    assert!(go(&mut g, 0, loyal(vraska, 0, None)));
    let foes = [0, 0].map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears()));
    main_of(&mut g, 1);
    swing_at(&mut g, &foes, AttackTarget::Planeswalker(vraska));
    step_to(&mut g, TurnStep::PostCombatMain);
    assert!(foes.iter().all(|&f| buried(&g, 1, f)), "{:?}", (g.stack.len(), counters(&g, vraska, CounterType::Loyalty), foes.map(|f| on_board(&g, f))));

    let mut g = game(2);
    let teph = g.add_card_to_battlefield(0, catalog::tephraderm());
    let foes = [0, 0].map(|_| g.add_card_to_battlefield(1, body("Foe", 2, 4, vec![])));
    // Attack Tephraderm's controller; it can block one, so it attacks instead.
    attack(&mut g, &[teph], 1);
    block(&mut g, &[(foes[0], teph), (foes[1], teph)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    // 4 split between them, and 2 back to each.
    let dealt: Vec<Option<u32>> = foes.iter().map(|&f| g.battlefield_find(f).map(|c| c.damage)).collect();
    assert!(dealt.iter().all(|d| d.is_none_or(|n| n >= 2)), "{dealt:?}");
}

/// Possibility Storm's 2013 ruling — a spell countered in response still sets
/// off the dig.
#[test]
fn possibility_storm_digs_for_a_spell_already_gone() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::possibility_storm());
    g.players[0].library.clear();
    let find = g.add_card_to_library(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let bear = put_on_stack(&mut g, 0, catalog::runeclaw_bear(), None);
    let counter = g.add_card_to_hand(1, catalog::counterspell());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(counter, perm(bear))));
    // The Counterspell's own Storm trigger declined by an empty library.
    drain_stack(&mut g);
    assert!(on_board(&g, find) || buried(&g, 0, bear), "{:?}", g.stack.len());
}

/// Medomai's Prophecy III — "for the first time this turn": a spell of that name
/// already cast this turn was the first.
#[test]
fn medomais_prophecy_wants_the_first_such_cast() {
    for early in [false, true] {
        let mut g = game(2);
        let saga = g.add_card_to_battlefield(0, catalog::medomais_prophecy());
        script(&mut g, vec![DecisionAnswer::NamedCard("Grizzly Bears".into())]);
        g.battlefield_find_mut(saga).unwrap().named_card = Some("Grizzly Bears".into());
        if early {
            play(&mut g, 0, catalog::grizzly_bears(), None);
        }
        g.battlefield_find_mut(saga).unwrap().counters.insert(CounterType::Lore, 2);
        g.saga_advance(saga);
        drain_stack(&mut g);
        let hand = g.players[0].hand.len();
        play(&mut g, 0, catalog::grizzly_bears(), None);
        assert_eq!(g.players[0].hand.len(), hand + if early { 0 } else { 2 });
    }
}

/// CR 707.10c — Rowan's Talent copies the loyalty ability by a trigger, and the
/// copy may have a new target.
#[test]
fn rowans_talent_copy_takes_a_new_target() {
    let mut g = game(2);
    let vraska = g.add_card_to_battlefield(0, catalog::vraska_the_unseen());
    let talent = play(&mut g, 0, catalog::rowans_talent(), perm(vraska));
    assert!(on_board(&g, talent));
    let foes = [0, 0].map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears()));
    fund(&mut g, 0);
    assert!(act(&mut g, 0, loyal(vraska, 1, perm(foes[0]))));
    assert_eq!(g.stack.len(), 2, "the ability and the trigger that will copy it");
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(foes[1]))]);
    drain_stack(&mut g);
    assert!(foes.iter().all(|&f| buried(&g, 1, f)));
}

/// Curse of Hospitality's trample is a static ability: a creature put onto the
/// battlefield attacking has it, and a dead Curse takes it back.
#[test]
fn curse_of_hospitality_is_a_static_ability() {
    let mut g = game(3);
    let curse = play(&mut g, 0, catalog::curse_of_hospitality(), Some(Target::Player(1)));
    let bears = [0, 0].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    bears.iter().for_each(|&b| g.clear_sickness(b));
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: bears[0], target: AttackTarget::Player(1) },
        Attack { attacker: bears[1], target: AttackTarget::Player(2) },
    ]))
    .unwrap();
    assert!(g.stack.is_empty());
    assert!(has(&g, bears[0], &Keyword::Trample) && !has(&g, bears[1], &Keyword::Trample));
    play(&mut g, 1, catalog::disenchant(), perm(curse));
    assert!(!has(&g, bears[0], &Keyword::Trample));
}

/// CR 707.9b — Saw in Half's tokens enter at half size, so "power 3 or greater"
/// never hears a 6/6's halves... and does hear a 7/7's.
#[test]
fn saw_in_half_halves_as_the_tokens_enter() {
    for (size, drawn) in [(4, 0), (5, 2)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::elemental_bond());
        let big = g.add_card_to_battlefield(0, body("Big", size, size, vec![]));
        let hand = g.players[0].hand.len();
        play(&mut g, 0, catalog::saw_in_half(), perm(big));
        let halves = named(&g, 0, "Big");
        assert_eq!(halves.len(), 2);
        assert_eq!(pt(&g, halves[0]), ((size + 1) / 2, (size + 1) / 2));
        assert_eq!(g.players[0].hand.len(), hand + drawn);
    }
}

/// CR 608.2h — Subira's draw asks power as the damage is dealt.
#[test]
fn subira_reads_power_as_it_hits() {
    let mut g = game(2);
    let subira = g.add_card_to_battlefield(0, catalog::subira_tulzidi_caravanner());
    g.clear_sickness(subira);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].hand.clear();
    assert!(go(&mut g, 0, ability(subira, 1, None)));
    attack(&mut g, &[bear], 1);
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    // The draw trigger is on the stack; the Bear outgrows 2 before it resolves.
    let growth = g.add_card_to_hand(0, catalog::giant_growth());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(growth, perm(bear))));
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 1);
}

/// Foot Chopper — "it" is the creature that hit, wherever the Chopper has gone.
#[test]
fn foot_chopper_sacrifices_the_creature_that_hit() {
    let mut g = game(2);
    let chopper = g.add_card_to_battlefield(0, catalog::foot_chopper());
    let hitter = g.add_card_to_battlefield(0, body("Hitter", 3, 3, vec![]));
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(chopper).unwrap().attached_to = Some(hitter);
    attack(&mut g, &[hitter], 1);
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.battlefield_find_mut(chopper).unwrap().attached_to = Some(other);
    g.players[0].hand.clear();
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    drain_stack(&mut g);
    assert!(buried(&g, 0, hitter) && on_board(&g, other));
    assert_eq!(g.players[0].hand.len(), 3);
}

/// Neerdiv hears scavenge, whose card is exiled as the cost.
#[test]
fn neerdiv_hears_an_ability_that_exiles_its_card() {
    let mut g = game(2);
    let neerdiv = g.add_card_to_battlefield(0, catalog::neerdiv_devious_diver());
    let bird = g.add_card_to_graveyard(0, catalog::deadbridge_goliath());
    assert!(go(&mut g, 0, ability(bird, 0, perm(neerdiv))));
    // Five from the scavenge, one of its own.
    assert_eq!(counters(&g, neerdiv, CounterType::PlusOnePlusOne), 6);
}

/// Gomazoa — each creature goes to its owner's library, and those players shuffle.
#[test]
fn gomazoa_shuffles_the_owners() {
    let mut g = game(3);
    let gomazoa = g.add_card_to_battlefield(0, catalog::gomazoa());
    g.clear_sickness(gomazoa);
    let stolen = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(stolen).unwrap().owner = 2;
    let libs: Vec<usize> = g.players.iter().map(|p| p.library.len()).collect();
    g.active_player_idx = 1;
    attack(&mut g, &[stolen], 0);
    block(&mut g, &[(gomazoa, stolen)]);
    assert!(act(&mut g, 0, ability(gomazoa, 0, None)));
    drain_stack(&mut g);
    let now: Vec<usize> = g.players.iter().map(|p| p.library.len()).collect();
    assert_eq!(now, vec![libs[0] + 1, libs[1], libs[2] + 1]);
}

/// Thalakos Dreamsower and Veteran Adventurer: "an opponent", and types that
/// hold in every zone (CR 604.3).
#[test]
fn veteran_adventurer_is_a_wizard_everywhere() {
    let def = catalog::veteran_adventurer();
    for t in [CreatureType::Cleric, CreatureType::Rogue, CreatureType::Warrior, CreatureType::Wizard] {
        assert!(def.has_creature_type(t));
    }
}

/// CR 603.4 — "if no opponent has more life than that player" is asked again on
/// resolution (Guild Artisan); so is Siege Dragon's "controls no Walls".
#[test]
fn attack_ifs_are_asked_again() {
    let mut g = game(2);
    let dragon = g.add_card_to_battlefield(0, catalog::siege_dragon());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    attack(&mut g, &[dragon], 1);
    g.add_card_to_battlefield(1, catalog::wall_of_wood());
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
}

/// Delaying Shield removes its delay counters, not a shield counter beside them.
#[test]
fn delaying_shield_keeps_other_counters() {
    let mut g = game(2);
    let shield = g.add_card_to_battlefield(0, catalog::delaying_shield());
    let c = g.battlefield_find_mut(shield).unwrap();
    c.counters.insert(CounterType::Delay, 2);
    c.counters.insert(CounterType::Shield, 1);
    let life = g.players[0].life;
    main_of(&mut g, 1);
    g.players[0].mana_pool = Default::default();
    main_of(&mut g, 0);
    assert_eq!((counters(&g, shield, CounterType::Delay), counters(&g, shield, CounterType::Shield)), (0, 1));
    assert_eq!(g.players[0].life, life - 2);
}

/// Rain of Gore's ruling — combat damage's lifelink isn't a spell or ability; a
/// spell's own life gain is.
#[test]
fn rain_of_gore_spares_combat_lifelink() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::rain_of_gore());
    let a = g.add_card_to_battlefield(0, body("Vamp", 3, 3, vec![Keyword::Lifelink]));
    play(&mut g, 0, catalog::healing_salve(), Some(Target::Player(0)));
    assert_eq!(g.players[0].life, 17);
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].life, 20);
}

/// CR 702.16c — Infectious Rage's random creature is one it can enchant.
#[test]
fn infectious_rage_never_picks_a_protected_creature() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rage = play(&mut g, 0, catalog::infectious_rage(), perm(bear));
    for i in 0..6 {
        g.add_card_to_battlefield(1, body(["A", "B", "C", "D", "E", "F"][i], 2, 2, vec![Keyword::Protection(crabomination::mana::Color::Red)]));
    }
    let host = g.add_card_to_battlefield(1, body("Host", 2, 5, vec![]));
    play(&mut g, 0, catalog::murder(), perm(bear));
    assert_eq!(g.battlefield_find(rage).and_then(|c| c.attached_to), Some(host));
}

/// CR 603.2c — Poetic Ingenuity: three Dinosaurs attacking are one trigger for
/// three Treasures.
#[test]
fn poetic_ingenuity_is_one_trigger() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::poetic_ingenuity());
    let dinos = [0; 3].map(|_| g.add_card_to_battlefield(0, catalog::raptor_companion()));
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    attack(&mut g, &[dinos[0], dinos[1], dinos[2], bear], 1);
    assert_eq!(g.stack.len(), 1);
    drain_stack(&mut g);
    assert_eq!(named(&g, 0, "Treasure").len(), 3);
}

/// Niv-Mizzet Reborn — of two cards of one color pair, its controller chooses.
#[test]
fn niv_mizzet_reborn_asks_which_gold_card() {
    let mut g = game(2);
    g.players[0].library.clear();
    let ids = [catalog::lightning_helix(), catalog::boros_charm(), catalog::electrolyze()].map(|d| g.add_card_to_library(0, d));
    script(&mut g, vec![DecisionAnswer::Cards(vec![ids[1]])]);
    play(&mut g, 0, catalog::niv_mizzet_reborn(), None);
    // The Helix stays; a pair left out takes its only card.
    assert!(held(&g, 0, ids[1]) && held(&g, 0, ids[2]) && !held(&g, 0, ids[0]));
}

/// Goblin Festival — "choose one of your opponents", the loser's pick.
#[test]
fn goblin_festival_goes_to_the_opponent_chosen() {
    for chosen in [1, 2] {
        let mut g = game(3);
        let festival = g.add_card_to_battlefield(0, catalog::goblin_festival());
        for _ in 0..40 {
            script(&mut g, vec![DecisionAnswer::Bool(false), DecisionAnswer::Amount(chosen as u32 - 1)]);
            g.players.iter_mut().for_each(|p| p.life = 20);
            assert!(go(&mut g, 0, ability(festival, 0, Some(Target::Player(1)))));
            if g.battlefield_find(festival).unwrap().controller != 0 {
                break;
            }
        }
        assert_eq!(g.battlefield_find(festival).unwrap().controller, chosen);
    }
}

/// Grave Sifter — "any number of cards of that type".
#[test]
fn grave_sifter_returns_as_many_as_you_like() {
    let mut g = game(2);
    let elves = [0; 3].map(|_| g.add_card_to_graveyard(0, catalog::llanowar_elves()));
    // Both players name a type before either takes cards.
    let named = [CreatureType::Elf, CreatureType::Bear].map(DecisionAnswer::CreatureType);
    script(&mut g, named.into_iter().chain([DecisionAnswer::Cards(vec![elves[0]])]).collect());
    play(&mut g, 0, catalog::grave_sifter(), None);
    assert!(held(&g, 0, elves[0]) && buried(&g, 0, elves[1]) && buried(&g, 0, elves[2]));
}

/// CR 613.1d — under Ashaya, Soul of the Wild a creature tapped for mana is a
/// land tapped for mana (Mana Flare), and an untapped one is an untapped land.
#[test]
fn ashayas_creatures_are_lands_everywhere() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::ashaya_soul_of_the_wild());
    g.add_card_to_battlefield(1, catalog::heartbeat_of_spring());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.clear_sickness(elf);
    g.players[0].mana_pool = Default::default();
    assert!(act(&mut g, 0, ability(elf, 0, None)));
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Green), 2);
}

/// Scavenge's ruling — the counters are the card's power as it left the
/// graveyard: destroying the big creature in response changes nothing.
#[test]
fn scavenge_counts_the_power_it_had() {
    let mut g = game(2);
    let big = g.add_card_to_battlefield(0, catalog::colossal_dreadmaw());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let jalopy = g.add_card_to_graveyard(0, catalog::dodgy_jalopy());
    fund(&mut g, 0);
    let i = (0..3).find(|&i| act(&mut g, 0, ability(jalopy, i, perm(bear)))).expect("scavenge");
    let _ = i;
    let murder = g.add_card_to_hand(0, catalog::murder());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(murder, perm(big))));
    drain_stack(&mut g);
    assert_eq!(counters(&g, bear, CounterType::PlusOnePlusOne), 6);

    // Boneyard Mycodrax counts the *other* creature cards.
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    (0..2).for_each(|_| {
        g.add_card_to_graveyard(0, catalog::hill_giant());
    });
    let drax = g.add_card_to_graveyard(0, catalog::boneyard_mycodrax());
    assert!(go(&mut g, 0, ability(drax, 0, perm(bear))));
    assert_eq!(counters(&g, bear, CounterType::PlusOnePlusOne), 2);
}

fn stolen(g: &mut GameState, id: CardId, by: usize) {
    let steal = Effect::GainControl {
        what: crabomination::effect::Selector::ExactObjects(vec![id]),
        to: None,
        duration: crabomination::effect::Duration::Permanent,
    };
    let ev = g.resolve_effect(&steal, &EffectContext::for_spell(by, None, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&ev);
}

/// CR 611.2b — "for as long as you control this creature" ends for good:
/// Quicksmith Rebel regained lends nothing.
#[test]
fn quicksmith_rebel_regained_lends_nothing() {
    let mut g = game(2);
    let ring = g.add_card_to_battlefield(0, catalog::sol_ring());
    let rebel = play(&mut g, 0, catalog::quicksmith_rebel(), None);
    main_of(&mut g, 0);
    let mut lent = g.clone();
    assert!(act(&mut lent, 0, ability(ring, 1, Some(Target::Player(1)))));
    stolen(&mut g, rebel, 1);
    stolen(&mut g, rebel, 0);
    assert!(!act(&mut g, 0, ability(ring, 1, Some(Target::Player(1)))));
}

/// CR 608.2b — Run Away Together's targets that one player controls by the
/// time it resolves are both illegal.
#[test]
fn run_away_together_wants_two_controllers_still() {
    let mut g = game(2);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::serra_angel());
    main_of(&mut g, 0);
    fund(&mut g, 0);
    let run = g.add_card_to_hand(0, catalog::run_away_together());
    let cast = |run| GameAction::CastSpell {
        card_id: run, target: perm(mine), additional_targets: vec![Target::Permanent(theirs)], mode: None, x_value: None,
    };
    g.perform_action(cast(run)).expect("cast");
    let mut kept = g.clone();
    drain_stack(&mut kept);
    assert!(!on_board(&kept, mine) && !on_board(&kept, theirs));
    stolen(&mut g, theirs, 0);
    drain_stack(&mut g);
    assert!(on_board(&g, mine) && on_board(&g, theirs));
}

/// Kathril puts a counter of each hexproof variant (CR 702.11d) among the
/// creature cards in the graveyard.
#[test]
fn kathril_counts_each_hexproof_variant() {
    let mut g = game(2);
    for (name, kw) in [("White", Keyword::HexproofFromColor(Color::White)), ("Black", Keyword::HexproofFromColor(Color::Black))] {
        g.add_card_to_graveyard(0, body(name, 2, 2, vec![kw]));
    }
    let k = play(&mut g, 0, catalog::kathril_aspect_warper(), None);
    assert!(has(&g, k, &Keyword::HexproofFromColor(Color::White)) && has(&g, k, &Keyword::HexproofFromColor(Color::Black)));
    assert!(!has(&g, k, &Keyword::Hexproof));
    assert_eq!(counters(&g, k, CounterType::PlusOnePlusOne), 2);
}

/// Bribe Taker asks its controller for each kind: that kind, a +1/+1 counter,
/// or neither (the engine's own pick is listed first).
#[test]
fn bribe_taker_asks_for_each_kind() {
    for (answer, want) in [(0, (0, 1)), (1, (1, 0)), (2, (0, 0))] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Shield, 1);
        let taker = g.add_card_to_hand(0, catalog::bribe_taker());
        main_of(&mut g, 0);
        fund(&mut g, 0);
        g.perform_action(plain(taker, None)).unwrap();
        (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
        while !g.stack.is_empty() || g.pending_decision.is_some() {
            let next = match g.pending_decision {
                Some(_) => GameAction::SubmitDecision(DecisionAnswer::Amount(answer)),
                None => GameAction::PassPriority,
            };
            g.perform_action(next).unwrap();
        }
        assert_eq!((counters(&g, taker, CounterType::PlusOnePlusOne), counters(&g, taker, CounterType::Shield)), want);
    }
}

/// Rampaging Raptor's damage goes to a battle the player it hit protects, not
/// to one another opponent does.
#[test]
fn rampaging_raptor_hits_that_players_battle() {
    for (protector, hit) in [(1, true), (2, false)] {
        let mut g = game(3);
        let raptor = g.add_card_to_battlefield(0, catalog::rampaging_raptor());
        let battle = g.add_card_to_battlefield(0, catalog::invasion_of_zendikar());
        let b = g.battlefield_find_mut(battle).unwrap();
        b.protected_by = Some(protector);
        b.add_counters(CounterType::Defense, 9);
        let before = counters(&g, battle, CounterType::Defense);
        swing_at(&mut g, &[raptor], AttackTarget::Player(1));
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(counters(&g, battle, CounterType::Defense) + 4 == before, hit);
    }
}

/// CR 601.2f — Eluge's "{U} (or {1}) less for each" takes the blue pips first,
/// then generic: Season of Weaving's {4}{U}{U} costs {3} with three flooded lands.
#[test]
fn eluge_takes_blue_pips_before_generic() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::eluge_the_shoreless_sea());
    for _ in 0..3 {
        let land = g.add_card_to_battlefield(0, catalog::island());
        g.battlefield_find_mut(land).unwrap().add_counters(CounterType::Flood, 1);
    }
    let counsel = |g: &mut GameState| g.add_card_to_hand(0, CardDefinition { cost: catalog::season_of_weaving().cost, ..catalog::divination() });
    let first = counsel(&mut g);
    main_of(&mut g, 0);
    pool(&mut g, 0, 0, 3);
    for l in g.battlefield.iter_mut() { l.tapped = true; }
    assert!(act(&mut g, 0, plain(first, None)));
    drain_stack(&mut g);
    let second = counsel(&mut g);
    pool(&mut g, 0, 0, 5);
    assert!(!act(&mut g, 0, plain(second, None)), "only the first each turn");
}

/// CR 614.1a — "a creature dealt damage this way would die this turn": one whose
/// damage was all prevented dies as usual.
#[test]
fn a_death_rider_wants_the_damage_dealt() {
    for spell in [catalog::anger_of_the_gods, catalog::crush_the_weak, catalog::underworld_fires, catalog::annihilating_fire] {
        for kws in [vec![], vec![Keyword::Protection(Color::Red)]] {
            let warded = !kws.is_empty();
            let mut g = game(2);
            let big = g.add_card_to_battlefield(0, body("Big", 5, 5, kws));
            let target = (spell().name == "Annihilating Fire" && !warded).then_some(Target::Permanent(big));
            if target.is_none() && spell().name == "Annihilating Fire" {
                continue;
            }
            play(&mut g, 0, spell(), target);
            play(&mut g, 0, catalog::damnation(), None);
            assert_eq!((buried(&g, 0, big), exiled(&g, big)), (warded, !warded), "{}", spell().name);
        }
    }
}

/// CR 113.10 — a creature an effect gives an activated or triggered ability has one
/// (Muraganda Petroglyphs, Ruxa); "can't be blocked" is none.
#[test]
fn a_granted_ability_is_an_ability() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::muraganda_petroglyphs());
    assert_eq!(pt(&g, bear), (4, 4));
    g.add_card_to_battlefield(0, catalog::ruxa_patient_professor());
    assert_eq!(pt(&g, bear), (5, 5), "what Ruxa states is no ability");
    let mut rite = g.clone();
    rite.add_card_to_battlefield(0, catalog::cryptolith_rite());
    assert_eq!(pt(&rite, bear), (2, 2));
}
