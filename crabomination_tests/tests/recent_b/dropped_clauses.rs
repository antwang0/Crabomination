//! Clauses older cards shipped without: each test pins the half that was missing.

use crabomination::card::{CardDefinition, CounterType, Keyword, Supertype};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

type Factory = fn() -> CardDefinition;
const P1: CounterType = CounterType::PlusOnePlusOne;

fn legendary(g: &GameState, id: crabomination::card::CardId) -> bool {
    g.battlefield_find(id).unwrap().definition.supertypes.contains(&Supertype::Legendary)
        || g.computed_permanent(id).unwrap().supertypes().contains(&Supertype::Legendary)
}

/// Genjus: the enchanted land going to a graveyard returns the Aura; the Aura
/// going there on its own doesn't. The Fens' pump and the Realm's "legendary".
#[test]
fn genjus_follow_their_land_not_themselves() {
    for (genju, land) in [
        (catalog::genju_of_the_fens as Factory, catalog::swamp as Factory),
        (catalog::genju_of_the_realm, catalog::island),
        (catalog::genju_of_the_cedars, catalog::forest),
    ] {
        for kill_land in [true, false] {
            let mut g = pod(2);
            let land = ready(&mut g, 0, land());
            let aura = cast(&mut g, genju(), &[perm(land)]);
            assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(land));
            script(&mut g, [yes()]);
            // Real priority passes: CR 704.3 bins the orphaned Aura before its trigger resolves.
            let shot = if kill_land { catalog::stone_rain() } else { catalog::demystify() };
            cast(&mut g, shot, &[perm(if kill_land { land } else { aura })]);
            assert_eq!(in_hand(&g, 0, aura), kill_land);
            assert_eq!(in_graveyard(&g, 0, aura), !kill_land);
        }
    }
    let mut g = pod(2);
    let swamp = ready(&mut g, 0, catalog::swamp());
    let aura = cast(&mut g, catalog::genju_of_the_fens(), &[perm(swamp)]);
    assert!(activate(&mut g, aura, 0, &[]));
    assert_eq!(pt(&g, swamp), (2, 2));
    let pump = g.battlefield_find(swamp).unwrap().definition.activated_abilities.len();
    assert!((pump..pump + 3).any(|i| activate(&mut g, swamp, i, &[]) && pt(&g, swamp) == (3, 3)));
    let mut g = pod(2);
    let island = ready(&mut g, 0, catalog::island());
    let aura = cast(&mut g, catalog::genju_of_the_realm(), &[perm(island)]);
    assert!(!legendary(&g, island) && activate(&mut g, aura, 0, &[]));
    assert!(legendary(&g, island) && pt(&g, island) == (8, 12));
}

/// CR 201.2 / 205.4 — Vitu-Ghazi is legendary and named, so a second one is the legend rule.
#[test]
fn awakening_of_vitu_ghazi_names_a_legend() {
    let mut g = pod(2);
    let lands = [catalog::forest(), catalog::island()].map(|l| ready(&mut g, 0, l));
    cast(&mut g, catalog::awakening_of_vitu_ghazi(), &[perm(lands[0])]);
    assert_eq!(g.battlefield_find(lands[0]).unwrap().definition.name, "Vitu-Ghazi");
    assert!(legendary(&g, lands[0]) && pt(&g, lands[0]) == (9, 9));
    cast(&mut g, catalog::awakening_of_vitu_ghazi(), &[perm(lands[1])]);
    assert_eq!(lands.iter().filter(|&&l| on_board(&g, l)).count(), 1);
}

/// "If that opponent controls no other creatures" reads one opponent, not the table.
#[test]
fn skulking_killer_reads_the_targets_controller() {
    for (extra_seat, dies) in [(2, true), (1, false)] {
        let mut g = pod(3);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        for _ in 0..2 {
            // Too big for the auto-picked target to be one of these.
            ready(&mut g, extra_seat, catalog::craw_wurm());
        }
        let k = hand(&mut g, 0, catalog::skulking_killer());
        flood(&mut g, 0);
        let act = GameAction::CastSpell { card_id: k, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(act).unwrap();
        script(&mut g, [DecisionAnswer::Target(perm(bear))]);
        drain_stack(&mut g);
        let shrunk = !on_board(&g, bear);
        assert_eq!(shrunk, dies, "others with seat {extra_seat}");
    }
}

/// CR 702.11d — hexproof from the chosen color only, and evasion from it only.
#[test]
fn sungold_sentinel_names_a_color() {
    let mut g = pod(2);
    let s = ready(&mut g, 0, catalog::sungold_sentinel());
    ready(&mut g, 0, catalog::craw_wurm());
    ready(&mut g, 0, catalog::grizzly_bears());
    let (red, green) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    assert!(activate(&mut g, s, 0, &[]));
    assert!(has(&g, s, Keyword::HexproofFromColor(Color::Red)) && !has(&g, s, Keyword::Hexproof));
    assert!(attack(&mut g, s, 1));
    assert!(!block(&mut g.clone(), &[(red, s)]) && block(&mut g, &[(green, s)]));
}

#[test]
fn karakyk_guardian_is_hexproof_until_it_connects() {
    let mut g = pod(2);
    let k = ready(&mut g, 0, catalog::karakyk_guardian());
    assert!(has(&g, k, Keyword::Hexproof));
    assert!(attack(&mut g, k, 1));
    combat(&mut g);
    assert!(life(&g, 1) < 20 && !has(&g, k, Keyword::Hexproof));
}

/// CR 609.4b — off-color mana pays for a planeswalker, and for nothing else.
#[test]
fn cr_609_4b_oath_of_nissa_pays_for_planeswalkers() {
    for (oath, def, ok) in [
        (true, catalog::jace_beleren as Factory, true),
        (false, catalog::jace_beleren, false),
        (true, catalog::air_elemental, false),
    ] {
        let mut g = pod(2);
        if oath {
            ready(&mut g, 0, catalog::oath_of_nissa());
        }
        let id = hand(&mut g, 0, def());
        g.players[0].mana_pool.add(Color::Red, 6);
        let act = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), ok, "{}", def().name);
    }
}

/// "Other than enchanted creature": alone, the host is no target.
#[test]
fn due_diligence_wants_another_creature() {
    for other in [true, false] {
        let mut g = pod(2);
        let host = ready(&mut g, 0, catalog::grizzly_bears());
        let mate = other.then(|| ready(&mut g, 0, catalog::grizzly_bears()));
        cast(&mut g, catalog::due_diligence(), &[perm(host)]);
        assert_eq!(pt(&g, host), (4, 4));
        if let Some(m) = mate {
            assert_eq!(pt(&g, m), (4, 4));
        }
    }
}

/// Discard or pay: with an empty pool the discard alone buys the Room.
#[test]
fn anthropede_discards_for_a_room() {
    let mut g = pod(2);
    let room = ready(&mut g, 1, catalog::dazzling_theater_prop_room());
    let a = hand(&mut g, 0, catalog::anthropede());
    let spare = hand(&mut g, 0, catalog::island());
    g.players[0].mana_pool.add(Color::Green, 4);
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![spare])]);
    g.perform_action(GameAction::CastSpell { card_id: a, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, spare) && !on_board(&g, room));
}

#[test]
fn synchronized_charge_covers_every_countered_creature() {
    let mut g = pod(2);
    let [a, old, plain] = [(); 3].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    g.battlefield_find_mut(old).unwrap().add_counters(CounterType::Charge, 1);
    cast(&mut g, catalog::synchronized_charge(), &[perm(a)]);
    assert_eq!(count(&g, a, P1), 2);
    for (id, want) in [(a, true), (old, true), (plain, false)] {
        assert_eq!(has(&g, id, Keyword::Trample) && has(&g, id, Keyword::Vigilance), want);
    }
}

/// "If a player is dealt damage this way, they discard a card" — a creature's controller doesn't.
#[test]
fn sonic_shrieker_strips_a_card_from_a_player() {
    for (face, cards_left) in [(true, 0), (false, 1)] {
        let mut g = pod(2);
        hand(&mut g, 1, catalog::island());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let s = hand(&mut g, 0, catalog::sonic_shrieker());
        flood(&mut g, 0);
        let def = &g.players[0].hand[0].definition.triggered_abilities[0].effect.clone();
        let target = if face { Target::Player(1) } else { perm(bear) };
        let ctx = crabomination::game::effects::EffectContext::for_ability(s, 0, Some(target));
        g.resolve_effect(def, &ctx).unwrap();
        drain_stack(&mut g);
        assert_eq!(cards(&g, 1), cards_left);
    }
}

/// "A land entered the battlefield", however it got there.
#[test]
fn earth_rumble_wrestlers_count_fetched_lands() {
    let mut g = pod(2);
    let w = ready(&mut g, 0, catalog::earth_rumble_wrestlers());
    assert_eq!(pt(&g, w), (3, 4));
    let forest = g.add_card_to_library(0, catalog::forest());
    script(&mut g, [DecisionAnswer::Search(Some(forest))]);
    cast(&mut g, catalog::rampant_growth(), &[]);
    assert!(on_board(&g, forest) && g.players[0].lands_played_this_turn == 0);
    assert!(pt(&g, w) == (4, 4) && has(&g, w, Keyword::Trample));
}

#[test]
fn terminal_velocity_lands_hard() {
    let mut g = pod(2);
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    let theirs = [catalog::hill_giant(), catalog::darksteel_colossus()].map(|d| ready(&mut g, 1, d));
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    cast(&mut g, catalog::terminal_velocity(), &[]);
    assert!(on_board(&g, wurm) && has(&g, wurm, Keyword::Haste));
    destroy(&mut g, wurm);
    assert!(!on_board(&g, theirs[0]));
    assert_eq!(g.battlefield_find(theirs[1]).unwrap().damage, 6, "its mana value");
}

/// Two targets, and a discount that counts names rather than lands.
#[test]
fn survey_mechan_splits_its_targets() {
    for (lands, ok) in [(vec![catalog::island(), catalog::forest()], true), (vec![catalog::island(), catalog::island()], false)] {
        let mut g = pod(3);
        let s = ready(&mut g, 0, catalog::survey_mechan());
        for l in lands {
            let l = ready(&mut g, 0, l);
            g.battlefield_find_mut(l).unwrap().tapped = true;
        }
        g.players[0].mana_pool.add_colorless(8);
        let act = GameAction::ActivateAbility {
            card_id: s,
            ability_index: 0,
            target: Some(Target::Player(1)),
            additional_targets: vec![Target::Player(2)],
            x_value: None,
            mode: None,
        };
        assert_eq!(g.perform_action(act).is_ok(), ok);
        drain_stack(&mut g);
        if ok {
            assert_eq!((life(&g, 1), life(&g, 2), cards(&g, 2), cards(&g, 0)), (17, 23, 3, 0));
        }
    }
}

/// Only an attacking creature may go on top, and only if you like.
#[test]
fn sweep_away_can_tuck_an_attacker() {
    for (attacking, take, top) in [(true, true, true), (true, false, false), (false, true, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = 1;
        if attacking {
            assert!(attack(&mut g, bear, 0));
        }
        script(&mut g, [DecisionAnswer::Bool(take)]);
        cast(&mut g, catalog::sweep_away(), &[perm(bear)]);
        assert_eq!(g.players[1].library.first().is_some_and(|c| c.id == bear), top);
        assert_eq!(in_hand(&g, 1, bear), !top);
    }
}

#[test]
fn touch_of_the_void_exiles_what_it_burns() {
    let mut g = pod(2);
    let [bear, spared] = [(); 2].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::touch_of_the_void(), &[perm(bear)]);
    destroy(&mut g, spared);
    assert!(exiled(&g, bear) && in_graveyard(&g, 1, spared));
}

/// Nine names among basics, Spheres and Loci — other lands don't count.
#[test]
fn monument_to_perfection_counts_the_right_lands() {
    let basics: [Factory; 6] =
        [catalog::plains, catalog::island, catalog::swamp, catalog::mountain, catalog::forest, catalog::wastes];
    for (more, ok) in [
        ([catalog::cloudpost as Factory, catalog::glimmerpost, catalog::the_dross_pits], true),
        ([catalog::cloudpost, catalog::glimmerpost, catalog::command_tower], false),
    ] {
        let mut g = pod(2);
        let m = ready(&mut g, 0, catalog::monument_to_perfection());
        for l in basics.iter().chain(&more) {
            ready(&mut g, 0, l());
        }
        assert_eq!(activate(&mut g, m, 1, &[]), ok);
    }
}

/// Each player's card is the other's pick.
#[test]
fn rakdos_augermage_trades_choices() {
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::rakdos_augermage());
    let mine = [catalog::island(), catalog::craw_wurm()].map(|d| hand(&mut g, 0, d));
    let theirs = [catalog::island(), catalog::hill_giant()].map(|d| hand(&mut g, 1, d));
    script(&mut g, [DecisionAnswer::Discard(vec![mine[0]]), DecisionAnswer::Discard(vec![theirs[1]])]);
    assert!(activate(&mut g, mage, 0, &[Target::Player(1)]));
    assert_eq!((cards(&g, 0), cards(&g, 1)), (1, 1));
    assert!(in_graveyard(&g, 0, mine[0]) && in_graveyard(&g, 1, theirs[1]));
}

/// "Put into your graveyard from anywhere": a discarded creature card discounts it too.
#[test]
fn macabre_reconstruction_counts_a_discard() {
    for (discarded, ok) in [(catalog::grizzly_bears as Factory, true), (catalog::island, false)] {
        let mut g = pod(2);
        let card = hand(&mut g, 0, discarded());
        let mut ev = vec![];
        g.discard_card(0, card, &mut ev);
        let m = hand(&mut g, 0, catalog::macabre_reconstruction());
        g.players[0].mana_pool.add(Color::Black, 2);
        let act = GameAction::CastSpell { card_id: m, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), ok);
    }
}

fn saddle_and_attack(g: &mut GameState, mount: crabomination::card::CardId, riders: &[crabomination::card::CardId]) {
    g.perform_action(GameAction::Saddle { mount, creatures: riders.to_vec() }).unwrap();
    drain_stack(g);
    assert!(attack(g, mount, 1));
}

/// "Any number of creatures that saddled it": one of two may go home.
#[test]
fn rambling_possum_picks_which_riders_go() {
    let mut g = pod(2);
    let mount = ready(&mut g, 0, catalog::rambling_possum());
    let [a, b] = [(); 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Cards(vec![a])]);
    saddle_and_attack(&mut g, mount, &[a, b]);
    assert!(in_hand(&g, 0, a) && on_board(&g, b) && pt(&g, mount) == (4, 5));
}

#[test]
fn giant_beaver_thanks_a_rider() {
    let mut g = pod(2);
    let mount = ready(&mut g, 0, catalog::giant_beaver());
    let bystander = ready(&mut g, 0, catalog::craw_wurm());
    let rider = ready(&mut g, 0, catalog::hill_giant());
    saddle_and_attack(&mut g, mount, &[rider]);
    assert_eq!((count(&g, rider, P1), count(&g, bystander, P1), count(&g, mount, P1)), (1, 0, 0));
}

/// CR 708.2a — a face-down creature has no name.
#[test]
fn cr_708_2a_pompous_gadabout_walks_past_the_nameless() {
    let mut g = pod(2);
    let gad = ready(&mut g, 0, catalog::pompous_gadabout());
    let [open, masked] = [(); 2].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    g.battlefield_find_mut(masked).unwrap().face_down = true;
    assert!(attack(&mut g, gad, 1));
    assert!(!block(&mut g.clone(), &[(masked, gad)]) && block(&mut g, &[(open, gad)]));
}

/// X is your Faerie count: with one Faerie they show one card, and that is all you may take.
#[test]
fn thieving_sprite_sees_only_what_is_revealed() {
    let mut g = pod(2);
    let theirs = [catalog::island(), catalog::craw_wurm()].map(|d| hand(&mut g, 1, d));
    let sprite = hand(&mut g, 0, catalog::thieving_sprite());
    assert!(cast_x(&mut g, sprite, &[], None, None));
    assert!(in_graveyard(&g, 1, theirs[0]) && in_hand(&g, 1, theirs[1]));
}

/// "That player loses 5 life" — the one of three opponents whose spell it was.
#[test]
fn psychic_purge_punishes_the_one_who_did_it() {
    let mut g = pod(3);
    hand(&mut g, 1, catalog::psychic_purge());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (15, 20, 20));
}

/// CR 601.2c — "from a single graveyard".
#[test]
fn cr_601_2c_decompose_works_one_graveyard() {
    let mut g = pod(2);
    let mine = bury(&mut g, 0, catalog::island());
    let theirs = [(); 2].map(|_| bury(&mut g, 1, catalog::island()));
    assert!(!legal(&g, catalog::decompose(), &[perm(mine), perm(theirs[0])]));
    cast(&mut g, catalog::decompose(), &theirs.map(perm));
    assert!(theirs.iter().all(|&c| exiled(&g, c)));
}

#[test]
fn perimeter_enforcer_salutes_a_reveal() {
    let mut g = pod(2);
    let e = ready(&mut g, 0, catalog::perimeter_enforcer());
    let d = ready(&mut g, 0, catalog::projektor_inspector());
    g.battlefield_find_mut(d).unwrap().face_down = true;
    let ev = vec![crabomination::game::types::GameEvent::TurnedFaceUp { card_id: d }];
    g.battlefield_find_mut(d).unwrap().face_down = false;
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(pt(&g, e), (2, 2));
}

#[test]
fn mystical_tether_flashes_in_for_two_more() {
    for (mana, ok) in [(5, true), (4, false)] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = 1;
        let t = hand(&mut g, 0, catalog::mystical_tether());
        g.players[0].mana_pool.add(Color::White, mana);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpell { card_id: t, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), ok);
    }
}

/// Conjurer's Ban binds every seat, its caster included, lands and spells alike, until the caster's next turn.
#[test]
fn conjurers_ban_binds_the_table() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Island".into())]);
    cast(&mut g, catalog::conjurers_ban(), &[]);
    for seat in 0..2 {
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        for (def, ok) in [(catalog::island(), false), (catalog::forest(), true)] {
            let mut g = g.clone();
            let id = hand(&mut g, seat, def);
            let r = g.perform_action(GameAction::PlayLand(id));
            assert_eq!(r.is_ok(), ok, "seat {seat}: {r:?}");
        }
    }
    g.active_player_idx = 0;
    g.do_untap();
    g.priority.player_with_priority = 0;
    let id = hand(&mut g, 0, catalog::island());
    assert!(g.perform_action(GameAction::PlayLand(id)).is_ok());
    // A spell, for its caster's side too.
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Grizzly Bears".into())]);
    cast(&mut g, catalog::conjurers_ban(), &[]);
    assert!(!legal(&g, catalog::grizzly_bears(), &[]) && legal(&g, catalog::hill_giant(), &[]));
}

/// "Target creature of an opponent's choice they control": they give up the worst one.
#[test]
fn preacher_takes_what_they_offer() {
    let mut g = pod(2);
    let p = ready(&mut g, 0, catalog::preacher());
    let [best, worst] = [catalog::craw_wurm(), catalog::llanowar_elves()].map(|d| ready(&mut g, 1, d));
    assert!(activate(&mut g, p, 0, &[]));
    let c = |id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((c(best), c(worst)), (1, 0));
}

/// "Discard up to two cards, then draw that many."
#[test]
fn obsessive_astronomer_stops_at_two() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::obsessive_astronomer());
    let held = [(); 3].map(|_| hand(&mut g, 0, catalog::forest()));
    script(&mut g, [DecisionAnswer::Discard(held.to_vec())]);
    g.dispatch_triggers_for_events(&[crabomination::game::types::GameEvent::DayNightChanged {
        day_night: crabomination::game::types::DayNight::Night,
        was_transition: true,
    }]);
    drain_stack(&mut g);
    assert_eq!((g.players[0].graveyard.len(), cards(&g, 0)), (2, 3));
}

/// "You may have target land become a Plains until this creature leaves the battlefield."
#[test]
fn graceful_antelope_may_and_lets_go() {
    for take in [true, false] {
        let mut g = pod(2);
        let a = ready(&mut g, 0, catalog::graceful_antelope());
        let land = ready(&mut g, 1, catalog::island());
        script(&mut g, [DecisionAnswer::Bool(take)]);
        assert!(attack(&mut g, a, 1));
        combat(&mut g);
        let plains = |g: &GameState| {
            g.computed_permanent(land).unwrap().subtypes().land_types.contains(&crabomination::card::LandType::Plains)
        };
        assert_eq!(plains(&g), take);
        destroy(&mut g, a);
        assert!(!plains(&g));
    }
}

/// Beck reads "a creature": an opponent's counts.
#[test]
fn beck_draws_off_anyones_creature() {
    let mut g = pod(2);
    cast(&mut g, catalog::beck_call(), &[]);
    script(&mut g, [yes()]);
    let theirs = g.move_card_to_battlefield_for_test(1, catalog::grizzly_bears());
    g.dispatch_triggers_for_events(&[crabomination::game::types::GameEvent::PermanentEntered { card_id: theirs }]);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn lullmages_domination_is_cheap_against_a_full_graveyard() {
    for (dead, ok) in [(8, true), (7, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        for _ in 0..dead {
            bury(&mut g, 1, catalog::island());
        }
        let l = hand(&mut g, 0, catalog::lullmages_domination());
        // {2}{U}{U}{U}, less {3} of which only the {2} is generic.
        g.players[0].mana_pool.add(Color::Blue, 3);
        let act = GameAction::CastSpell { card_id: l, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: Some(2) };
        assert_eq!(g.perform_action(act).is_ok(), ok);
    }
}

/// Answering the Torch itself costs {2} more.
#[test]
fn kaerveks_torch_taxes_its_answers() {
    for (def, mana, ok) in [
        (catalog::kaerveks_torch as Factory, 2, false),
        (catalog::kaerveks_torch, 4, true),
        (catalog::fireball, 2, true),
    ] {
        let mut g = pod(2);
        let torch = hand(&mut g, 0, def());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell {
            card_id: torch,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: Some(1),
        })
        .unwrap();
        let answer = hand(&mut g, 1, catalog::counterspell());
        g.players[1].mana_pool.add(Color::Blue, mana);
        g.priority.player_with_priority = 1;
        let act = GameAction::CastSpell { card_id: answer, target: Some(perm(torch)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), ok, "{} at {mana}", def().name);
    }
}

/// CR 708.7 — turned up any time its controller has priority, but not on the Watchdog's turn.
#[test]
fn karlov_watchdog_keeps_the_masks_on() {
    for (turn, ok) in [(0, false), (1, true)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::karlov_watchdog());
        let m = hand(&mut g, 1, catalog::shaleskin_plower());
        flood(&mut g, 1);
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastFaceDown { card_id: m }).unwrap();
        drain_stack(&mut g);
        g.active_player_idx = turn;
        g.priority.player_with_priority = 1;
        flood(&mut g, 1);
        assert_eq!(g.perform_action(GameAction::TurnFaceUp { card_id: m }).is_ok(), ok);
    }
}
