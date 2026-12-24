//! `decks::cmdr_dec23_c` — Commander cards at EDHREC ranks 13,000–27,000.

use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::mana::Color;

use super::cmdr_kit::*;

type Factory = fn() -> CardDefinition;
const P1: CounterType = CounterType::PlusOnePlusOne;

fn plain(card_id: crabomination::card::CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

/// Dies with its host, comes back a Curse on the targeted opponent only.
#[test]
fn radiant_grace_comes_back_as_a_curse() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::radiant_grace(), &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 2) && has(&g, bear, Keyword::Vigilance));
    script(&mut g, [DecisionAnswer::Target(Target::Player(2))]);
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(aura).unwrap().definition.name, "Radiant Restraints");
    let cursed = g.battlefield_find(aura).unwrap().attached_to_player.unwrap();
    for seat in 0..3 {
        let c = g.move_card_to_battlefield_for_test(seat, catalog::grizzly_bears());
        assert_eq!(tapped(&g, c), seat == cursed, "seat {seat}, cursed {cursed}");
    }
    assert_ne!(cursed, 0);
}

#[test]
fn hidetsugu_consumes_then_becomes_a_vessel() {
    let mut g = pod(2);
    let doomed = [catalog::sol_ring(), catalog::llanowar_elves()].map(|d| ready(&mut g, 1, d));
    let spared = ready(&mut g, 1, catalog::grizzly_bears());
    let saga = cast(&mut g, catalog::hidetsugu_consumes_all(), &[]);
    assert!(doomed.iter().all(|&d| !on_board(&g, d)) && on_board(&g, spared));
    for chapter in 2..=3 {
        g.saga_advance(saga);
        drain_stack(&mut g);
        assert!(g.players.iter().all(|p| p.graveyard.is_empty()), "chapter {chapter}");
    }
    let vessel = g.battlefield.iter().find(|c| c.definition.name == "Vessel of the All-Consuming").unwrap().id;
    g.clear_sickness(vessel);
    g.battlefield_find_mut(vessel).unwrap().add_counters(P1, 3);
    // 6, then 7 this turn: thirteen from this creature.
    for (life_left, over) in [(14, false), (0, true)] {
        g.battlefield_find_mut(vessel).unwrap().tapped = false;
        assert!(attack(&mut g, vessel, 1));
        combat_or_over(&mut g);
        assert_eq!(g.game_over.is_some(), over);
        assert!(over || life(&g, 1) == life_left);
        g.step = TurnStep::PreCombatMain;
    }
}

fn combat_or_over(g: &mut crabomination::game::GameState) {
    while g.step != TurnStep::PostCombatMain && g.game_over.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// The first card of your own draw step draws another; nine in hand frees the hidden card.
#[test]
fn wiretapping_listens_to_the_draw_step() {
    for (held, freed) in [(7, true), (0, false)] {
        let mut g = pod(2);
        for _ in 0..5 {
            g.add_card_to_library(0, catalog::grizzly_bears());
        }
        g.players[0].library.rotate_right(5);
        cast(&mut g, catalog::wiretapping(), &[]);
        assert_eq!(g.exile.len(), 1);
        for _ in 0..held {
            hand(&mut g, 0, catalog::island());
        }
        g.step = TurnStep::Draw;
        script(&mut g, [yes(), yes()]);
        let ctx = crabomination::game::effects::EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
        let ev = g.resolve_effect(&crabomination::effect::shortcut::draw(1), &ctx).unwrap();
        g.dispatch_triggers_for_events(&ev);
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0), held + 2, "one draw, one extra, and no loop");
        assert_eq!(g.exile.is_empty(), freed);
    }
}

/// {U} less per instant or sorcery cast, and a graveyard cast for four of them.
#[test]
fn demilich_studies() {
    let mut g = pod(2);
    let d = hand(&mut g, 0, catalog::demilich());
    g.players[0].mana_pool.add(Color::Blue, 3);
    assert!(g.clone().perform_action(plain(d, None)).is_err());
    let bolt = hand(&mut g, 0, catalog::shock());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(plain(bolt, Some(Target::Player(1)))).unwrap();
    drain_stack(&mut g);
    g.perform_action(plain(d, None)).unwrap();
    drain_stack(&mut g);
    g.clear_sickness(d);
    let recalled = bury(&mut g, 0, catalog::shock());
    script(&mut g, [DecisionAnswer::Target(perm(recalled)), yes(), DecisionAnswer::Target(Target::Player(1))]);
    flood(&mut g, 0);
    assert!(attack(&mut g, d, 1));
    assert_eq!(g.exile.iter().filter(|c| c.definition.name == "Shock").count(), 1);
}

/// You pick from the hand and the top card together.
#[test]
fn psychotic_episode_buries_either() {
    for from_hand in [true, false] {
        let mut g = pod(2);
        let held = hand(&mut g, 1, catalog::craw_wurm());
        let top = g.players[1].library[0].id;
        let pick = if from_hand { held } else { top };
        script(&mut g, [DecisionAnswer::Cards(vec![pick])]);
        cast(&mut g, catalog::psychotic_episode(), &[Target::Player(1)]);
        assert_eq!(g.players[1].library.last().unwrap().id, pick);
        assert_eq!(in_hand(&g, 1, held), !from_hand);
    }
}

#[test]
fn burning_of_xinye_takes_four_and_four() {
    let mut g = pod(3);
    for seat in 0..3 {
        for _ in 0..6 {
            ready(&mut g, seat, catalog::mountain());
        }
    }
    ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::burning_of_xinye(), &[Target::Player(1)]);
    let left = |s| g.battlefield.iter().filter(|c| c.controller == s).count();
    assert_eq!((left(0), left(1), left(2)), (2, 2, 6));
}

#[test]
fn goblin_lyre_plays_both_ways() {
    let mut g = pod(3);
    for (seat, k) in [(0, 2), (1, 3), (2, 1)] {
        for _ in 0..k {
            ready(&mut g, seat, catalog::grizzly_bears());
        }
    }
    for (won, lives) in [(true, (20, 18, 20)), (false, (17, 20, 20))] {
        let mut g = g.clone();
        let lyre = ready(&mut g, 0, catalog::goblin_lyre());
        script(&mut g, [DecisionAnswer::Bool(won)]);
        assert!(activate(&mut g, lyre, 0, &[Target::Player(1)]));
        assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), lives);
    }
}

/// Opponents' blue and black spells only; your own still find the creature.
#[test]
fn display_of_dominance_shuts_out_blue_and_black() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let d = hand(&mut g, 0, catalog::display_of_dominance());
    assert!(cast_x(&mut g, d, &[], None, Some(1)));
    for (seat, def, ok) in [
        (1, catalog::murder as Factory, false),
        (1, catalog::lightning_bolt, true),
        (0, catalog::murder, true),
    ] {
        let mut g = g.clone();
        let id = hand(&mut g, seat, def());
        flood(&mut g, seat);
        g.priority.player_with_priority = seat;
        assert_eq!(g.perform_action(plain(id, Some(perm(bear)))).is_ok(), ok, "{} from {seat}", def().name);
    }
}

#[test]
fn ordruun_mentor_backs_the_attack() {
    let mut g = pod(2);
    let m = ready(&mut g, 0, catalog::ordruun_mentor());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(attack_all(&mut g, &[(m, 1), (elf, 1)]));
    assert_eq!(count(&g, elf, P1), 1);
    assert!(has(&g, m, Keyword::FirstStrike) || has(&g, elf, Keyword::FirstStrike));
}

/// Attack or die, on another player's turn and before attackers only.
#[test]
fn nettling_imp_and_sirens_call_demand_attacks() {
    let mut g = pod(2);
    let imp = ready(&mut g, 0, catalog::nettling_imp());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate(&mut g.clone(), imp, 0, &[perm(bear)]), "not on your own turn");
    g.active_player_idx = 1;
    assert!(activate(&mut g, imp, 0, &[perm(bear)]));
    assert!(has(&g, bear, Keyword::MustAttack));
    end_step(&mut g, 1);
    assert!(!on_board(&g, bear));
    // Siren's Call: every non-Wall that stayed home.
    let mut g = pod(2);
    assert!(!legal(&g, catalog::sirens_call(), &[]));
    let [goes, stays] = [(); 2].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    g.active_player_idx = 1;
    cast(&mut g, catalog::sirens_call(), &[]);
    assert!(has(&g, stays, Keyword::MustAttack));
    g.battlefield_find_mut(stays).unwrap().tapped = true;
    assert!(attack(&mut g, goes, 0));
    end_step(&mut g, 1);
    assert_eq!([goes, stays, wall, mine].map(|c| on_board(&g, c)), [true, false, true, true]);
}

/// Prevention: Revealing Wind for everyone's combat, Auriok Replica for one source.
#[test]
fn wind_and_replica_prevent() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(attack(&mut g, wurm, 1));
    cast(&mut g, catalog::revealing_wind(), &[]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    let mut g = pod(2);
    let r = ready(&mut g, 0, catalog::auriok_replica());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.active_player_idx = 1;
    assert!(attack(&mut g, wurm, 0));
    assert!(activate(&mut g, r, 0, &[]));
    combat(&mut g);
    assert_eq!(life(&g, 0), 20);
}

/// Granted abilities: Slivers name cards, artificers tap for artifact mana.
#[test]
fn dementia_sliver_and_battery_bearer_lend_abilities() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dementia_sliver());
    let other = ready(&mut g, 0, catalog::muscle_sliver());
    let held = hand(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::NamedCard("Craw Wurm".into())]);
    assert!(activate(&mut g, other, 0, &[Target::Player(1)]));
    assert!(in_graveyard(&g, 1, held));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::battery_bearer());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, bear, 0, &[]) && tapped(&g, bear));
    for (def, drew) in [(catalog::darksteel_colossus as Factory, 1), (catalog::sol_ring, 0), (catalog::craw_wurm, 0)] {
        let mut g = g.clone();
        cast(&mut g, def(), &[]);
        assert_eq!(cards(&g, 0), drew, "{}", def().name);
    }
}

#[test]
fn whetwheel_grinds_xx() {
    let mut g = pod(2);
    let w = ready(&mut g, 0, catalog::whetwheel());
    assert!(activate_x(&mut g, w, 0, &[Target::Player(1)], Some(3), None));
    assert_eq!((g.players[1].graveyard.len(), g.players[1].library.len()), (3, 7));
}

/// Four aims, one random hit a turn, until one aim is left.
#[test]
fn haphazard_bombardment_shells_until_one_is_left() {
    let mut g = pod(2);
    for _ in 0..5 {
        ready(&mut g, 1, catalog::island());
    }
    cast(&mut g, catalog::haphazard_bombardment(), &[]);
    let aims = |g: &crabomination::game::GameState| {
        g.battlefield.iter().filter(|c| c.counter_count(CounterType::Aim) > 0).count()
    };
    for left in [4, 3, 2, 1, 1] {
        assert_eq!(aims(&g), left);
        end_step(&mut g, 0);
    }
}

#[test]
fn sarkhans_whelp_answers_sarkhan() {
    for (walker, dealt) in [(catalog::sarkhan_the_masterless as Factory, 1), (catalog::jace_beleren, 0)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::sarkhans_whelp());
        let w = ready(&mut g, 0, walker());
        script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
        g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: w, ability_index: 0, target: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        assert_eq!(20 - life(&g, 1), dealt);
    }
}

#[test]
fn creepy_puppeteer_wants_exactly_one_partner() {
    for partners in 0..=2 {
        let mut g = pod(2);
        let p = ready(&mut g, 0, catalog::creepy_puppeteer());
        let elves: Vec<_> = (0..partners).map(|_| ready(&mut g, 0, catalog::llanowar_elves())).collect();
        script(&mut g, [yes()]);
        let all: Vec<_> = elves.iter().chain([&p]).map(|&c| (c, 1)).collect();
        assert!(attack_all(&mut g, &all));
        for &e in &elves {
            assert_eq!(pt(&g, e), if partners == 1 { (4, 3) } else { (1, 1) });
        }
    }
}

/// Per pair of a color, not per mana.
#[test]
fn bladecoil_serpent_counts_pairs() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 1, catalog::island());
    }
    let s = hand(&mut g, 0, catalog::bladecoil_serpent());
    for (c, k) in [(Color::Blue, 4), (Color::Black, 3), (Color::Red, 2)] {
        g.players[0].mana_pool.add(c, k);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: s,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(3),
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((cards(&g, 0), cards(&g, 1), pt(&g, s)), (2, 2, (6, 4)));
    assert!(has(&g, s, Keyword::Haste));
}

/// The opponent chooses, the caster gets it.
#[test]
fn library_of_lat_nam_is_their_choice() {
    for (pick, now) in [(0, 0), (1, 1)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Amount(pick)]);
        cast(&mut g, catalog::library_of_lat_nam(), &[]);
        assert_eq!((cards(&g, 0), cards(&g, 1)), (now, 0));
        if pick == 0 {
            g.turn_number += 1;
            upkeep(&mut g, 1);
            assert_eq!(cards(&g, 0), 3);
        }
    }
}

#[test]
fn jokulmorder_eats_lands_and_waits_for_an_island() {
    for (lands, stays) in [(5, true), (4, false)] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::forest());
        }
        let j = cast(&mut g, catalog::jokulmorder(), &[]);
        assert_eq!(on_board(&g, j), stays);
        if !stays {
            continue;
        }
        assert!(tapped(&g, j));
        g.do_untap();
        assert!(tapped(&g, j));
        for (land, up) in [(catalog::forest(), false), (catalog::island(), true)] {
            g.players[0].lands_played_this_turn = 0;
            g.priority.player_with_priority = 0;
            let l = hand(&mut g, 0, land);
            script(&mut g, [yes()]);
            g.perform_action(GameAction::PlayLand(l)).unwrap();
            drain_stack(&mut g);
            assert_eq!(!tapped(&g, j), up);
        }
    }
}

#[test]
fn orcish_librarian_burns_half_the_shelf() {
    let mut g = pod(2);
    let o = ready(&mut g, 0, catalog::orcish_librarian());
    assert!(activate(&mut g, o, 0, &[]));
    assert_eq!((g.exile.len(), g.players[0].library.len()), (4, 6));
}

/// It lives until targeted; without the counter it stays.
#[test]
fn makeshift_mannequin_falls_apart_when_touched() {
    for counter in [true, false] {
        let mut g = pod(2);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::makeshift_mannequin(), &[perm(bear)]);
        assert_eq!(count(&g, bear, CounterType::Mannequin), 1);
        if !counter {
            g.battlefield_find_mut(bear).unwrap().remove_counters(CounterType::Mannequin, 1);
        }
        cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
        assert_eq!(on_board(&g, bear), !counter);
    }
}

#[test]
fn spare_dagger_is_thrown_by_its_bearer() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let dagger = ready(&mut g, 0, catalog::spare_dagger());
    assert!(activate(&mut g, dagger, 0, &[perm(bear)]) || g.battlefield_find(dagger).unwrap().attached_to.is_none());
    g.battlefield_find_mut(dagger).unwrap().attached_to = Some(bear);
    assert_eq!(pt(&g, bear), (3, 2));
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, bear, 1));
    assert!(!on_board(&g, dagger));
    assert_eq!(life(&g, 1), 19);
}

/// It pays the dead creature's mana value, once, from five.
#[test]
fn magnanimous_magistrate_reprieves() {
    let mut g = pod(2);
    let m = cast(&mut g, catalog::magnanimous_magistrate(), &[]);
    assert_eq!(count(&g, m, CounterType::Reprieve), 5);
    let ornithopter = ready(&mut g, 0, catalog::ornithopter());
    for (def, back, left) in [
        (catalog::grizzly_bears as Factory, true, 3),
        (catalog::hill_giant, false, 3),
        (catalog::llanowar_elves, true, 2),
    ] {
        let c = ready(&mut g, 0, def());
        script(&mut g, [yes()]);
        cast(&mut g, catalog::murder(), &[perm(c)]);
        assert_eq!(on_board(&g, c), back, "{}", def().name);
        assert_eq!(count(&g, m, CounterType::Reprieve), left);
    }
    script(&mut g, [yes()]);
    destroy(&mut g, ornithopter);
    assert!(!on_board(&g, ornithopter), "mana value 0");
}

/// Fetching by name: the wish board, the library, the graveyard.
#[test]
fn named_fetches() {
    let mut g = pod(2);
    g.add_card_to_sideboard(0, catalog::legion_angel());
    let first = hand(&mut g, 0, catalog::legion_angel());
    script(&mut g, [yes()]);
    assert!(cast_x(&mut g, first, &[], None, None));
    assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.name == "Legion Angel").count(), 1);
    let mut g = pod(2);
    let aid = cast(&mut g, catalog::ajanis_aid(), &[]);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.active_player_idx = 1;
    assert!(attack(&mut g, wurm, 0));
    assert!(activate(&mut g, aid, 0, &[]));
    combat(&mut g);
    assert_eq!(life(&g, 0), 20);
}

/// It grounds fliers for good and ignores everything else.
#[test]
fn earthbind_only_minds_fliers() {
    for (def, flies) in [(catalog::air_elemental as Factory, true), (catalog::craw_wurm, false)] {
        let mut g = pod(2);
        let c = ready(&mut g, 1, def());
        cast(&mut g, catalog::earthbind(), &[perm(c)]);
        assert_eq!(g.battlefield_find(c).unwrap().damage, if flies { 2 } else { 0 });
        g.battlefield_find_mut(c).unwrap().damage = 0;
        assert!(!has(&g, c, Keyword::Flying));
    }
}

#[test]
fn sanity_grinding_counts_blue_symbols() {
    let mut g = pod(2);
    for def in [catalog::counterspell(), catalog::air_elemental()] {
        g.add_card_to_library(0, def);
    }
    g.players[0].library.rotate_right(2);
    let bottom = g.players[0].library[11].id;
    cast(&mut g, catalog::sanity_grinding(), &[Target::Player(1)]);
    assert_eq!(g.players[1].graveyard.len(), 4);
    assert_eq!(g.players[0].library[1].id, bottom, "ten went under");
}

/// Two costs, and anyone may pay either.
#[test]
fn tidal_control_is_everyones() {
    let mut g = pod(2);
    let t = ready(&mut g, 0, catalog::tidal_control());
    for (ability, def, ok) in [
        (0, catalog::hill_giant as Factory, true),
        (1, catalog::grizzly_bears, true),
        (0, catalog::air_elemental, false),
    ] {
        let mut g = g.clone();
        let spell = hand(&mut g, 0, def());
        flood(&mut g, 0);
        g.perform_action(plain(spell, None)).unwrap();
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: t,
            ability_index: ability,
            target: Some(perm(spell)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        assert_eq!(r.is_ok(), ok, "{}", def().name);
        drain_stack(&mut g);
        assert_eq!(on_board(&g, spell), !ok);
        assert_eq!(life(&g, 1), if ok && ability == 0 { 18 } else { 20 });
    }
}

/// CR 614.6 — milled, discarded, destroyed or cast, the enchanted player's cards go under the
/// library; nobody else's do, and what went there never died.
#[test]
fn cr_614_6_wheel_of_sun_and_moon_turns_over_one_library() {
    let mut g = pod(3);
    cast(&mut g, catalog::wheel_of_sun_and_moon(), &[Target::Player(1)]);
    ready(&mut g, 0, catalog::blood_artist());
    let bears = [1, 2].map(|s| ready(&mut g, s, catalog::grizzly_bears()));
    let before = life(&g, 0);
    cast(&mut g, catalog::murder(), &[perm(bears[0])]);
    assert_eq!(g.players[1].library.last().unwrap().id, bears[0]);
    assert_eq!(life(&g, 0), before, "it didn't die");
    cast(&mut g, catalog::murder(), &[perm(bears[1])]);
    assert!(in_graveyard(&g, 2, bears[1]) && life(&g, 0) == before + 1);
    let held = hand(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!(g.players[1].library.last().unwrap().id, held);
    assert!(g.players[1].graveyard.is_empty());
}

/// Hand attacks that put the card back: which card is the caster's pick, where it goes is printed.
#[test]
fn perish_the_thought_and_lost_hours_return_a_card() {
    let mut g = pod(2);
    let held = [catalog::island(), catalog::craw_wurm()].map(|d| hand(&mut g, 1, d));
    script(&mut g, [DecisionAnswer::Cards(vec![held[1]])]);
    cast(&mut g, catalog::lost_hours(), &[Target::Player(1)]);
    assert_eq!(g.players[1].library[2].id, held[1]);
    script(&mut g, [DecisionAnswer::Cards(vec![held[0]])]);
    cast(&mut g, catalog::perish_the_thought(), &[Target::Player(1)]);
    assert!(cards(&g, 1) == 0 && g.players[1].library.iter().any(|c| c.id == held[0]));
}

/// Reveals that read a mana value, a name or a symbol.
#[test]
fn reveals_that_pay_off() {
    // Erratic Mutation: past two lands to a six-drop.
    let mut g = pod(2);
    g.add_card_to_library(0, catalog::craw_wurm());
    let wall = ready(&mut g, 1, catalog::darksteel_colossus());
    cast(&mut g, catalog::erratic_mutation(), &[perm(wall)]);
    assert_eq!(pt(&g, wall), (17, 5));
    // Stomping Slabs, with and without another copy in the top seven.
    for (copy, dealt) in [(true, 7), (false, 0)] {
        let mut g = pod(2);
        let id = g.add_card_to_library(0, if copy { catalog::stomping_slabs() } else { catalog::shock() });
        let i = g.players[0].library.iter().position(|c| c.id == id).unwrap();
        g.players[0].library.swap(0, i);
        cast(&mut g, catalog::stomping_slabs(), &[Target::Player(1)]);
        assert_eq!(20 - life(&g, 1), dealt);
        assert!(g.players[0].library.iter().skip(4).any(|c| c.id == id));
    }
    // Candles of Leng: a name already buried is buried, any other card is drawn.
    for (buried, drawn) in [(catalog::island as Factory, 0), (catalog::forest, 1)] {
        let mut g = pod(2);
        let c = ready(&mut g, 0, catalog::candles_of_leng());
        bury(&mut g, 0, buried());
        assert!(activate(&mut g, c, 0, &[]));
        assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (drawn, 2 - drawn));
    }
    // Phosphorescent Feast: two life a green symbol.
    let mut g = pod(2);
    for def in [catalog::craw_wurm(), catalog::llanowar_elves(), catalog::shock()] {
        hand(&mut g, 0, def);
    }
    cast(&mut g, catalog::phosphorescent_feast(), &[]);
    assert_eq!(life(&g, 0), 26);
}

/// Psychic Miasma returns only off a discarded land.
#[test]
fn psychic_miasma_comes_back_for_lands() {
    for (def, back) in [(catalog::island as Factory, true), (catalog::shock, false)] {
        let mut g = pod(2);
        hand(&mut g, 1, def());
        let m = cast(&mut g, catalog::psychic_miasma(), &[Target::Player(1)]);
        assert_eq!((in_hand(&g, 0, m), cards(&g, 1)), (back, 0));
    }
}

/// Combat permissions that read the board.
#[test]
fn foxes_and_bruiser_read_the_board() {
    for (land, ok) in [(catalog::snow_covered_island as Factory, false), (catalog::island, true)] {
        let mut g = pod(2);
        let fox = ready(&mut g, 0, catalog::arctic_foxes());
        ready(&mut g, 1, land());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        assert!(attack(&mut g, fox, 1));
        assert_eq!(block(&mut g, &[(bear, fox)]), ok);
    }
    let mut g = pod(2);
    let b = ready(&mut g, 0, catalog::backstreet_bruiser());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for (counters, ok) in [(0, false), (1, false), (2, true)] {
        g.battlefield_find_mut(bear).unwrap().counters.clear();
        if counters > 0 {
            g.battlefield_find_mut(bear).unwrap().add_counters(P1, counters);
        }
        assert_eq!(attack(&mut g.clone(), b, 1), ok);
    }
}

#[test]
fn spectral_prison_holds_until_a_spell_finds_it() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let p = cast(&mut g, catalog::spectral_prison(), &[perm(bear)]);
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.do_untap();
    assert!(tapped(&g, bear));
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    assert!(!on_board(&g, p));
}

/// Pumps that count: mana value, and creatures blocking.
#[test]
fn surge_and_barreling_attack_count() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(!legal(&g, catalog::surge_of_strength(), &[perm(wurm)]), "nothing red or green to discard");
    hand(&mut g, 0, catalog::shock());
    cast(&mut g, catalog::surge_of_strength(), &[perm(wurm)]);
    assert!(pt(&g, wurm) == (12, 4) && has(&g, wurm, Keyword::Trample));
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let walls = [(); 2].map(|_| ready(&mut g, 1, catalog::wall_of_stone()));
    cast(&mut g, catalog::barreling_attack(), &[perm(wurm)]);
    assert!(attack(&mut g, wurm, 1));
    assert!(block(&mut g, &walls.map(|w| (w, wurm))));
    assert_eq!(pt(&g, wurm), (8, 6));
}

#[test]
fn cruel_fate_bins_one_of_five() {
    let mut g = pod(2);
    let pick = g.players[1].library[3].id;
    script(&mut g, [DecisionAnswer::Cards(vec![pick])]);
    cast(&mut g, catalog::cruel_fate(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, pick) && g.players[1].library.len() == 9);
}

/// Pay 2 life or be tapped.
#[test]
fn vectis_dominator_taxes_untapped_creatures() {
    for pay in [true, false] {
        let mut g = pod(2);
        let v = ready(&mut g, 0, catalog::vectis_dominator());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Bool(pay)]);
        assert!(activate(&mut g, v, 0, &[perm(bear)]));
        assert_eq!((tapped(&g, bear), life(&g, 1)), if pay { (false, 18) } else { (true, 20) });
    }
}

/// The age counters come due when the Aura goes.
#[test]
fn krovikan_whispers_bills_its_age() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let w = cast(&mut g, catalog::krovikan_whispers(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
    g.battlefield_find_mut(w).unwrap().add_counters(CounterType::Age, 3);
    cast(&mut g, catalog::demystify(), &[perm(w)]);
    assert_eq!((life(&g, 0), g.battlefield_find(bear).unwrap().controller), (14, 1));
}

#[test]
fn brackwater_elemental_ebbs_either_way() {
    for attacks in [true, false] {
        let mut g = pod(2);
        let b = ready(&mut g, 0, catalog::brackwater_elemental());
        let other = ready(&mut g, 1, catalog::llanowar_elves());
        if attacks {
            assert!(attack(&mut g, b, 1));
        } else {
            g.active_player_idx = 1;
            assert!(attack(&mut g, other, 0) && block(&mut g, &[(b, other)]));
        }
        assert!(on_board(&g, b));
        let seat = g.active_player_idx;
        end_step(&mut g, seat);
        assert!(in_graveyard(&g, 0, b));
    }
}

/// "An opponent chooses one": each half, and whose cards it touches.
#[test]
fn misfortune_is_their_choice() {
    for pick in [0, 1] {
        let mut g = pod(2);
        let [mine, theirs] = [0, 1].map(|s| ready(&mut g, s, catalog::craw_wurm()));
        script(&mut g, [DecisionAnswer::Amount(pick)]);
        cast(&mut g, catalog::misfortune(), &[]);
        let want = if pick == 0 { ((7, 5), (6, 4), 24, 20) } else { ((6, 4), (5, 3), 20, 16) };
        assert_eq!((pt(&g, mine), pt(&g, theirs), life(&g, 0), life(&g, 1)), want);
    }
}

#[test]
fn martyr_of_ashes_burns_by_red_cards() {
    let mut g = pod(2);
    let m = ready(&mut g, 0, catalog::martyr_of_ashes());
    for def in [catalog::shock(), catalog::shock(), catalog::island()] {
        hand(&mut g, 0, def);
    }
    let [bear, flier] = [catalog::grizzly_bears(), catalog::air_elemental()].map(|d| ready(&mut g, 1, d));
    assert!(activate(&mut g, m, 0, &[]));
    assert!(!on_board(&g, bear) && g.battlefield_find(flier).unwrap().damage == 0);
}

#[test]
fn providence_sets_twenty_six() {
    let mut g = pod(2);
    g.players[0].life = 40;
    cast(&mut g, catalog::providence(), &[]);
    assert_eq!(life(&g, 0), 26);
}

#[test]
fn diviners_lockbox_opens_on_the_right_name() {
    for (guess, opened) in [("Island", true), ("Forest", false)] {
        let mut g = pod(2);
        let l = ready(&mut g, 0, catalog::diviners_lockbox());
        script(&mut g, [DecisionAnswer::NamedCard(guess.into())]);
        assert!(activate(&mut g, l, 0, &[]));
        assert_eq!((cards(&g, 0), on_board(&g, l)), if opened { (3, false) } else { (0, true) });
    }
}

/// Any player may pay to keep it shut; unpaid, the creature comes back.
#[test]
fn icy_prison_melts_unless_someone_pays() {
    for payer in [None, Some(0), Some(2)] {
        let mut g = pod(3);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Target(perm(bear))]);
        let p = cast(&mut g, catalog::icy_prison(), &[]);
        assert!(exiled(&g, bear));
        for p in &mut g.players {
            p.mana_pool.empty();
        }
        if let Some(seat) = payer {
            g.players[seat].mana_pool.add_colorless(3);
        }
        script(&mut g, [yes(), yes(), yes()]);
        upkeep(&mut g, 0);
        assert_eq!((on_board(&g, p), on_board(&g, bear)), (payer.is_some(), payer.is_none()), "{payer:?}");
    }
}

#[test]
fn splintering_wind_leaves_splinters() {
    let mut g = pod(2);
    let w = ready(&mut g, 0, catalog::splintering_wind());
    let [mine, theirs] = [0, 1].map(|s| ready(&mut g, s, catalog::grizzly_bears()));
    assert!(activate(&mut g, w, 0, &[perm(theirs)]));
    let s = tokens(&g, 0)[0];
    assert!(has(&g, s, Keyword::Flying));
    destroy(&mut g, s);
    let hurt = |id| g.battlefield_find(id).unwrap().damage;
    assert_eq!((life(&g, 0), hurt(mine), hurt(theirs)), (19, 1, 1));
}

/// Attacking: it slips through. Blocking: neither side of that block is hurt.
#[test]
fn sewers_of_estark_hides_either_side() {
    let mut g = pod(2);
    let raider = ready(&mut g, 0, catalog::grizzly_bears());
    let guard = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, raider, 1));
    let mut out = g.clone();
    cast(&mut out, catalog::sewers_of_estark(), &[perm(raider)]);
    assert!(!block(&mut out, &[(guard, raider)]));
    assert!(block(&mut g, &[(guard, raider)]));
    cast(&mut g, catalog::sewers_of_estark(), &[perm(guard)]);
    combat(&mut g);
    assert!(on_board(&g, raider) && g.battlefield_find(guard).unwrap().damage == 0);
}

/// Library and graveyard both, one card a name.
#[test]
fn nissa_and_yanggu_call_their_cards() {
    let mut g = pod(2);
    bury(&mut g, 0, catalog::nissa_genesis_mage());
    g.add_card_to_library(0, catalog::forest());
    cast(&mut g, catalog::nissas_encouragement(), &[]);
    assert_eq!(cards(&g, 0), 2);
    let mut g = pod(2);
    cast(&mut g, catalog::journey_for_the_elixir(), &[]);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn wishes_reach_exile_and_the_sideboard() {
    let mut g = pod(2);
    let e = g.add_card_to_exile(0, catalog::ulamog_the_infinite_gyre());
    script(&mut g, [DecisionAnswer::Cards(vec![e])]);
    cast(&mut g, catalog::coax_from_the_blind_eternities(), &[]);
    assert!(in_hand(&g, 0, e));
    for by_cast in [true, false] {
        let mut g = pod(2);
        g.add_card_to_sideboard(0, catalog::shock());
        script(&mut g, [yes()]);
        if by_cast {
            cast(&mut g, catalog::north_wind_avatar(), &[]);
        } else {
            let id = g.move_card_to_battlefield_for_test(0, catalog::north_wind_avatar());
            g.dispatch_triggers_for_events(&[crabomination::game::types::GameEvent::PermanentEntered { card_id: id }]);
            drain_stack(&mut g);
        }
        assert_eq!(cards(&g, 0), usize::from(by_cast));
    }
}

#[test]
fn rageform_and_rock_hydra() {
    let mut g = pod(2);
    let r = cast(&mut g, catalog::rageform(), &[]);
    let host = g.battlefield_find(r).unwrap().attached_to.unwrap();
    assert!(pt(&g, host) == (2, 2) && has(&g, host, Keyword::DoubleStrike));
    let mut g = pod(2);
    let h = hand(&mut g, 0, catalog::rock_hydra());
    assert!(cast_x(&mut g, h, &[], Some(4), None));
    cast(&mut g, catalog::lightning_bolt(), &[perm(h)]);
    assert_eq!((pt(&g, h), g.battlefield_find(h).unwrap().damage), ((1, 1), 0));
    assert!(!activate(&mut g, h, 1, &[]));
    g.step = TurnStep::Upkeep;
    assert!(activate(&mut g, h, 1, &[]) && pt(&g, h) == (2, 2));
}
