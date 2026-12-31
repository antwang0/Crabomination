//! Rows of INCOMPLETE_CARDS, closed: a ruling each.

use crabomination::card::{CounterType, LandType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use crabomination::mana::Color;

use super::judge_kit::*;

/// Seat 0's `step` begins; what triggers waits on the stack.
fn starts(g: &mut GameState, step: TurnStep) {
    g.active_player_idx = 0;
    g.step = step;
    g.fire_step_triggers(step);
    assert!(!g.stack.is_empty());
}

/// "That creature" is the one the Aura was on as it triggered, not where the Aura has gone since.
#[test]
fn an_auras_trigger_remembers_its_host() {
    let mut g = pod(2);
    let (idle, other) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::serra_angel()));
    let aura = ready(&mut g, 0, catalog::aggression());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(idle);
    starts(&mut g, TurnStep::End);
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(other);
    drain_stack(&mut g);
    assert!(!on_board(&g, idle) && on_board(&g, other));

    let mut g = pod(2);
    let (seen, other) = (ready(&mut g, 0, catalog::serra_angel()), ready(&mut g, 0, catalog::craw_wurm()));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::infinite_reflection(), &[perm(seen)]);
    while of_name(&g, "Infinite Reflection").is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let aura = of_name(&g, "Infinite Reflection")[0];
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(other);
    drain_stack(&mut g);
    assert_eq!(name(&g, bear), "Serra Angel");
}

/// The counter goes to the creature that ate the small one, wherever the Aura is by the end step.
#[test]
fn infinite_authority_feeds_the_creature_it_was_on() {
    let mut g = pod(2);
    let (tree, idle) = (ready(&mut g, 1, catalog::tree_of_redemption()), ready(&mut g, 1, catalog::craw_wurm()));
    let aura = ready(&mut g, 0, catalog::infinite_authority());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(tree);
    let small = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, small, 1));
    assert!(block(&mut g, &[(tree, small)]));
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(idle);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!on_board(&g, small));
    let counters = |id| g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!((counters(tree), counters(idle)), (1, 0));
}

/// The creature has the trigger: with the Aura on another by then it still dies, and the Aura goes to what is revealed.
#[test]
fn shifting_shadow_moved_in_response() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
    let aura = ready(&mut g, 0, catalog::shifting_shadow());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    let angel = g.add_card_to_library(0, catalog::serra_angel());
    starts(&mut g, TurnStep::Upkeep);
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(wurm);
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && on_board(&g, wurm) && on_board(&g, angel));
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(angel));
}

/// "Whenever equipped creature mentors": nothing once the Aegis is elsewhere.
#[test]
fn aegis_of_the_legion_moved_in_response() {
    for moved in [false, true] {
        let mut g = pod(2);
        let (wurm, bear) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears()));
        let idle = ready(&mut g, 0, catalog::serra_angel());
        let aegis = ready(&mut g, 0, catalog::aegis_of_the_legion());
        g.battlefield_find_mut(aegis).unwrap().attached_to = Some(wurm);
        g.step = TurnStep::DeclareAttackers;
        let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at(wurm), at(bear)])).unwrap();
        if moved {
            g.battlefield_find_mut(aegis).unwrap().attached_to = Some(idle);
        }
        drain_stack(&mut g);
        let c = g.battlefield_find(bear).unwrap();
        assert_eq!((c.counter_count(CounterType::PlusOnePlusOne), c.counter_count(CounterType::Shield)), (1, u32::from(!moved)));
    }
}

/// What the wearer did counts, whoever held the Axe as it did (its 2016-07-13 ruling).
#[test]
fn thirsting_axe_asks_the_creature() {
    for equipped_after in [false, true] {
        let mut g = pod(2);
        let (wurm, idle) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::serra_angel()));
        let axe = ready(&mut g, 0, catalog::thirsting_axe());
        let foe = ready(&mut g, 1, catalog::grizzly_bears());
        fight_out(&mut g, &[(wurm, 1)], &[(foe, wurm)]);
        g.battlefield_find_mut(axe).unwrap().attached_to = Some(if equipped_after { wurm } else { idle });
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(on_board(&g, wurm));
        assert_eq!(on_board(&g, idle), equipped_after);
    }
}

/// "Targets only a single creature": as many times as the spell likes.
#[test]
fn muck_drubb_takes_a_spell_that_names_one_creature_twice() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    let drubb = ready(&mut g, 0, catalog::muck_drubb());
    let def = catalog::muck_drubb();
    let filter = def.triggered_abilities[0].effect.primary_target_filter().unwrap();
    assert!(!g.evaluate_requirement_static(filter, &perm(bolt), 0, Some(drubb)));
    drain_stack(&mut g);
    let wound = announce(&mut g, 1, catalog::seeds_of_strength(), &[perm(bear), perm(bear), perm(bear)]);
    assert!(g.evaluate_requirement_static(filter, &perm(wound), 0, Some(drubb)));
}

/// X is the opponent's black permanents as it is cast; what they lose in response doesn't shrink it.
#[test]
fn reap_counts_as_it_is_cast() {
    let mut g = pod(2);
    let dead: Vec<_> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::grizzly_bears())).collect();
    let black: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::typhoid_rats())).collect();
    announce(&mut g, 0, catalog::reap(), &[Target::Player(1), perm(dead[0]), perm(dead[1])]);
    for id in black {
        destroy(&mut g, id);
    }
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 2);
}

/// "Your first Omen spell each turn", one cast before the Prodigy came included.
#[test]
fn dragonsoul_prodigy_counts_the_turn() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let omen = |g: &mut GameState, angel| {
        let id = hand(g, 0, catalog::dirgur_island_dragon());
        let side = GameAction::CastOmen {
            card_id: id, target: Some(perm(angel)), additional_targets: vec![], mode: None, x_value: None,
        };
        flood(g, 0);
        g.perform_action(side).unwrap();
        drain_stack(g);
    };
    omen(&mut g, angel);
    ready(&mut g, 0, catalog::dragonsoul_prodigy());
    let back = ready(&mut g, 1, catalog::serra_angel());
    omen(&mut g, back);
    assert_eq!(of_name(&g, "Dirgur Island Dragon").len(), 0, "the second this turn");
}

/// Its 2010-06-15 ruling: cast in a third main phase, no phase is created.
#[test]
fn world_at_war_in_a_third_main_phase() {
    let mut g = pod(2);
    begin(&mut g, 0, TurnStep::PostCombatMain);
    g.combat_phases_this_turn = 2;
    cast(&mut g, catalog::world_at_war(), &[]);
    assert_eq!(g.additional_post_main_combats, 0);
}

/// Every counter counts, not loyalty alone.
#[test]
fn luxior_ignited_counts_every_counter() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let luxior = walker(&mut g, 0, catalog::luxior_ignited(), 2);
    g.battlefield_find_mut(luxior).unwrap().attached_to = Some(bear);
    put(&mut g, luxior, CounterType::Charge, 3);
    assert_eq!(pt(&g, bear), (7, 7));
}

/// "The rest on the bottom of your library in any order": yours to say.
#[test]
fn the_rest_go_to_the_bottom_in_your_order() {
    for def in [catalog::recross_the_paths(), catalog::fathom_trawl()] {
        let trawl = def.name == "Fathom Trawl";
        let mut g = pod(2);
        let bear = on_top(&mut g, 0, catalog::grizzly_bears());
        let top = if trawl {
            // Two more nonlands on either side of the lands.
            let isle = on_top(&mut g, 0, catalog::island());
            let forest = on_top(&mut g, 0, catalog::forest());
            on_top(&mut g, 0, catalog::craw_wurm());
            on_top(&mut g, 0, catalog::serra_angel());
            [forest, isle]
        } else {
            on_top(&mut g, 0, catalog::forest());
            let ring = on_top(&mut g, 0, catalog::sol_ring());
            [on_top(&mut g, 0, catalog::craw_wurm()), ring]
        };
        let mut answers = vec![DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![top[1], top[0]] }];
        if !trawl {
            answers.push(DecisionAnswer::Bool(false)); // the clash
        }
        answering(&mut g, 0, &answers, |g| {
            cast(g, def, &[]);
        });
        let lib = &g.players[0].library;
        let at = |id| lib.iter().position(|c| c.id == id).unwrap();
        assert!(at(top[1]) < at(top[0]), "{trawl}");
        assert_eq!(in_hand(&g, 0, bear), trawl);
    }
}

/// CR 611.2b: the land is blighted as long as its counter is, Ultima or no Ultima; no other land is.
#[test]
fn ultima_leaves_the_land_blighted() {
    let mut g = pod(2);
    let ultima = ready(&mut g, 0, catalog::ultima_origin_of_oblivion());
    let (land, other) = (ready(&mut g, 1, catalog::forest()), ready(&mut g, 0, catalog::forest()));
    put(&mut g, other, CounterType::Blight, 1);
    assert!(attack(&mut g, ultima, 1));
    let types = |g: &GameState, id| g.computed_permanent(id).unwrap().subtypes().land_types.to_vec();
    assert_eq!((types(&g, land), types(&g, other)), (vec![], vec![LandType::Forest]));
    destroy(&mut g, ultima);
    assert!(types(&g, land).is_empty());
    flood(&mut g, 1);
    let had = g.players[1].mana_pool.colorless_amount();
    assert!(activate_by(&mut g, 1, land, catalog::forest().activated_abilities.len(), &[]));
    assert!(g.players[1].mana_pool.colorless_amount() > had);
    g.battlefield_find_mut(land).unwrap().remove_counters(CounterType::Blight, 1);
    settle(&mut g);
    assert_eq!(types(&g, land), [LandType::Forest]);
}

/// Its 2024-06-07 rulings: the permanent has the ability, so it hears counters however they come, those it entered with too.
#[test]
fn cursed_wombat_hears_every_counter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cursed_wombat());
    let hydra = announce_x(&mut g, 0, catalog::endless_one(), &[], Some(3));
    drain_stack(&mut g);
    assert_eq!(count(&g, hydra, CounterType::PlusOnePlusOne), 4);
    let worker = ready(&mut g, 0, catalog::steel_overseer());
    assert!(activate(&mut g, worker, 0, &[]));
    assert_eq!(count(&g, worker, CounterType::PlusOnePlusOne), 2);
    // Once each turn.
    g.battlefield_find_mut(worker).unwrap().tapped = false;
    assert!(activate(&mut g, worker, 0, &[]));
    assert_eq!(count(&g, worker, CounterType::PlusOnePlusOne), 3);
}

/// Crafty Cutpurse's 2018-01-19 ruling: it applies first, so the opponent's doubler does nothing and the thief's does.
#[test]
fn stolen_tokens_are_doubled_by_the_thief() {
    for (doubler, made) in [(0, 1), (1, 2)] {
        let mut g = pod(2);
        ready(&mut g, doubler, catalog::anointed_procession());
        g.players[1].steals_opponent_tokens_this_turn = true;
        cast(&mut g, catalog::raise_the_alarm(), &[]);
        assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (0, 2 * made));
    }
}

/// "Whenever you cast": a trigger, so a spell already on the stack as Runadi arrives gets nothing, and one cast before it
/// left keeps its counters.
#[test]
fn runadi_behemoth_caller_triggers_on_the_cast() {
    let mut g = pod(2);
    let late = announce(&mut g, 0, catalog::craw_wurm(), &[]);
    let runadi = ready(&mut g, 0, catalog::runadi_behemoth_caller());
    drain_stack(&mut g);
    assert_eq!(pt(&g, late), (6, 4));
    let wurm = announce(&mut g, 0, catalog::craw_wurm(), &[]);
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    destroy(&mut g, runadi);
    drain_stack(&mut g);
    assert_eq!(pt(&g, wurm), (8, 6));
}

/// A Mass that dies in the same combat still makes its copy (its ruling: last-known information).
#[test]
fn permeating_mass_from_the_graveyard() {
    let mut g = pod(2);
    let (mass, wurm) = (ready(&mut g, 0, catalog::permeating_mass()), ready(&mut g, 1, catalog::craw_wurm()));
    fight_out(&mut g, &[(mass, 1)], &[(wurm, mass)]);
    assert!(!on_board(&g, mass));
    assert_eq!(name(&g, wurm), "Permeating Mass");
}

/// Lorwyn Arena: "clash with target opponent" names one, and a slot walker finds it.
#[test]
fn a_clash_with_a_target_has_a_target() {
    use crabomination::effect::{Effect, PlayerRef};
    let clash = Effect::ClashWithOpponent { on_win: Box::new(Effect::Noop), on_lose: None, with: Some(PlayerRef::Target(0)) };
    assert!(clash.requires_target());
    assert!(clash.target_filter_for_slot(0).is_some());
}

/// "It" of an attachment's trigger is the creature it triggered about (CR 608.2h), the attachment moved or its wearer dead
/// by then; one that left and came back is another object (CR 400.7).
#[test]
fn cr_608_2h_it_is_the_creature_that_did_it() {
    // An attack trigger waits on the stack; the attachment goes to `idle`.
    let swing = |def: crabomination::card::CardDefinition| {
        let mut g = pod(2);
        let (wearer, idle) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::serra_angel()));
        let gear = ready(&mut g, 0, def);
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(wearer);
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wearer, target: AttackTarget::Player(1) }])).unwrap();
        assert!(!g.stack.is_empty());
        g.battlefield_find_mut(gear).unwrap().attached_to = Some(idle);
        drain_stack(&mut g);
        (g, wearer, idle)
    };
    let counters = |g: &GameState, id| count(g, id, CounterType::PlusOnePlusOne);
    let (g, wearer, idle) = swing(catalog::bone_sabres());
    assert_eq!((counters(&g, wearer), counters(&g, idle)), (4, 0));
    let (g, wearer, idle) = swing(catalog::greatsword_of_tyr());
    assert_eq!((counters(&g, wearer), counters(&g, idle)), (1, 0));
    let (g, wearer, idle) = swing(catalog::strength_testing_hammer());
    assert!(pt(&g, wearer).0 > 6 && pt(&g, idle).0 < 11);

    // A step of its controller's.
    for (def, kind) in [(catalog::unstable_mutation(), CounterType::MinusOneMinusOne), (catalog::essence_flare(), CounterType::MinusZeroMinusOne)] {
        let mut g = pod(2);
        let (host, idle) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 0, catalog::serra_angel()));
        let aura = ready(&mut g, 0, def);
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
        starts(&mut g, TurnStep::Upkeep);
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(idle);
        drain_stack(&mut g);
        assert_eq!((count(&g, host, kind), count(&g, idle, kind)), (1, 0));
    }
}

/// Two Fishing Poles on one creature: each ability baits its own ("refers only to the Fishing Pole granting that ability").
#[test]
fn two_fishing_poles() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let poles = [0, 1].map(|_| ready(&mut g, 0, catalog::fishing_pole()));
    for id in poles {
        g.battlefield_find_mut(id).unwrap().attached_to = Some(bear);
    }
    assert!(activate(&mut g, bear, 0, &[]));
    assert_eq!(poles.map(|id| count(&g, id, CounterType::Bait)).iter().sum::<u32>(), 1);
}

/// Face Yourself's ruling: "The tokens see each other enter the battlefield."
#[test]
fn face_yourself_makes_them_at_once() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 1, catalog::soul_warden());
    }
    let had = life(&g, 0);
    cast(&mut g, catalog::face_yourself(), &[Target::Player(1)]);
    assert_eq!((of_name(&g, "Soul Warden").len(), life(&g, 0)), (4, had + 2));
}

/// Seat 0 casts `lace` at `spell`, naming `colors` (the word that goes, then the word that comes).
fn dye(g: &mut GameState, lace: crabomination::card::CardDefinition, spell: crabomination::card::CardId, colors: &[Color]) {
    g.decider = Box::new(ScriptedDecider::new(colors.iter().map(|c| DecisionAnswer::Color(*c)).collect::<Vec<_>>()));
    announce(g, 0, lace, &[perm(spell)]);
    g.perform_action(GameAction::PassPriority).unwrap();
    while g.stack.len() > 1 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// CR 612.2 — a spell's words can be changed as it waits: "nonblack" is "nongreen" now, so its target is illegal; the
/// tokens it makes are the new color; a permanent keeps the change.
#[test]
fn cr_612_2_the_words_of_a_spell() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blade = announce(&mut g, 1, catalog::doom_blade(), &[perm(bear)]);
    dye(&mut g, catalog::sleight_of_mind(), blade, &[Color::Black, Color::Green]);
    drain_stack(&mut g);
    assert!(on_board(&g, bear));

    let mut g = pod(2);
    let seeds = announce(&mut g, 0, catalog::scatter_the_seeds(), &[]);
    dye(&mut g, catalog::glamerdye(), seeds, &[Color::Green, Color::Red]);
    drain_stack(&mut g);
    let token = of_name(&g, "Saproling")[0];
    assert_eq!(g.computed_permanent(token).unwrap().colors.to_vec(), [Color::Red]);

    let mut g = pod(2);
    let paladin = announce(&mut g, 0, catalog::northern_paladin(), &[]);
    dye(&mut g, catalog::alter_reality(), paladin, &[Color::Black, Color::Green]);
    drain_stack(&mut g);
    g.battlefield_find_mut(paladin).unwrap().summoning_sick = false;
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, paladin, 0, &[perm(bear)]) && !on_board(&g, bear));

    // On the battlefield too, and only its text: the paladin stays white.
    let mut g = pod(2);
    let (paladin, bear) = (ready(&mut g, 0, catalog::northern_paladin()), ready(&mut g, 1, catalog::grizzly_bears()));
    g.decider = Box::new(ScriptedDecider::new([Color::Black, Color::Green].map(DecisionAnswer::Color)));
    cast(&mut g, catalog::sleight_of_mind(), &[perm(paladin)]);
    assert!(activate(&mut g, paladin, 0, &[perm(bear)]) && !on_board(&g, bear));
    assert_eq!(g.computed_permanent(paladin).unwrap().colors.to_vec(), [Color::White]);
}

/// Magical Hack: "destroy all Islands" of a spell is another land's.
#[test]
fn magical_hack_turns_a_tsunami() {
    let mut g = pod(2);
    let (island, forest) = (ready(&mut g, 1, catalog::island()), ready(&mut g, 1, catalog::forest()));
    let wave = announce(&mut g, 0, catalog::tsunami(), &[]);
    dye(&mut g, catalog::magical_hack(), wave, &[Color::Blue, Color::Green]);
    drain_stack(&mut g);
    assert!(on_board(&g, island) && !on_board(&g, forest));
}

/// CR 105.3 — a spell takes the color as it waits, and the permanent it becomes keeps it: for the turn from Blind Seer,
/// until it leaves from a lace or the Gnomes.
#[test]
fn a_recolored_spell_becomes_a_recolored_permanent() {
    let colors = |g: &GameState, id| g.computed_permanent(id).unwrap().colors.to_vec();
    let mut g = pod(2);
    let seer = ready(&mut g, 0, catalog::blind_seer());
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Black)]));
    assert!(activate(&mut g, seer, 0, &[perm(bear)]));
    drain_stack(&mut g);
    assert_eq!(colors(&g, bear), [Color::Black]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(colors(&g, bear), [Color::Green]);

    for (def, want) in [(catalog::thoughtlace(), vec![Color::Blue]), (catalog::ersatz_gnomes(), vec![])] {
        let mut g = pod(2);
        let bear = if want.is_empty() {
            let gnomes = ready(&mut g, 0, def);
            let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
            assert!(activate(&mut g, gnomes, 0, &[perm(bear)]));
            bear
        } else {
            let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
            dye(&mut g, def, bear, &[]);
            bear
        };
        drain_stack(&mut g);
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(colors(&g, bear), want);
        destroy(&mut g, bear);
        assert_eq!(g.players[0].graveyard.last().unwrap().definition.printed_colors(), [Color::Green]);
    }
}

/// "Sacrifice it unless you exile a creature you control": its controller may let the Drake go.
#[test]
fn wormfang_drake_may_be_let_go() {
    for (named, drake_stays) in [(0, true), (1, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(named)]));
        let drake = cast(&mut g, catalog::wormfang_drake(), &[]);
        assert_eq!((on_board(&g, drake), on_board(&g, bear)), (drake_stays, !drake_stays));
    }
}

/// Nathan Drake's mana: any color works a permanent he took, not one he owns.
#[test]
fn nathan_drake_works_what_he_stole() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::nathan_drake_treasure_hunter());
    let (theirs, own) = (ready(&mut g, 1, catalog::blind_seer()), ready(&mut g, 0, catalog::blind_seer()));
    g.battlefield_find_mut(theirs).unwrap().controller = 0;
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Red, 4);
    let tap = |card_id| GameAction::ActivateAbility {
        card_id, ability_index: 0, target: Some(perm(card_id)), additional_targets: vec![], x_value: None, mode: None,
    };
    assert!(g.perform_action(tap(own)).is_err() && g.perform_action(tap(theirs)).is_ok());
}

/// CR 113.6 — Lightning Storm's ability works while the spell is on the stack, for any player: two counters, a new target.
#[test]
fn cr_113_6_lightning_storm_is_fed_from_the_stack() {
    let mut g = pod(2);
    let storm = announce(&mut g, 0, catalog::lightning_storm(), &[Target::Player(1)]);
    let feed = |g: &mut GameState, seat: usize| {
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::ActivateAbility {
            card_id: storm, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        })
    };
    assert!(feed(&mut g, 1).is_err(), "no land to discard");
    let land = hand(&mut g, 1, catalog::island());
    let spare = hand(&mut g, 1, catalog::grizzly_bears());
    assert!(feed(&mut g, 1).is_ok());
    assert!(g.players[1].graveyard.iter().any(|c| c.id == land) && g.players[1].hand.iter().any(|c| c.id == spare));
    let had = (life(&g, 0), life(&g, 1));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (had.0 - 5, had.1), "turned on its caster, two counters up");
    assert!(feed(&mut g, 1).is_err(), "gone from the stack");
}

/// CR 400.7 — a recolored spell's permanent that left and came back this turn is another object: its color stays its own.
#[test]
fn a_blink_ends_the_spells_new_color() {
    let mut g = pod(2);
    let seer = ready(&mut g, 0, catalog::blind_seer());
    let bear = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Black)]));
    assert!(activate(&mut g, seer, 0, &[perm(bear)]));
    drain_stack(&mut g);
    cast(&mut g, catalog::cloudshift(), &[perm(bear)]);
    assert_eq!(g.computed_permanent(bear).unwrap().colors.to_vec(), [Color::Green]);
    cast(&mut g, catalog::thoughtlace(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.computed_permanent(bear).unwrap().colors.to_vec(), [Color::Blue]);
}
