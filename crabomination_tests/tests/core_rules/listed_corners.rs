//! The two-hundred-thirty-first run: the last lists of INCOMPLETE_CARDS, and
//! the rule each row hung on.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::*;

fn run(g: &mut GameState, p: usize, targets: Vec<Target>, e: Effect) {
    let mut ctx = EffectContext::for_ability(CardId(0), p, targets.first().cloned());
    ctx.targets = targets.into();
    let ev = g.resolve_effect(&e, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn named(g: &GameState, p: usize, name: &str) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.controller == p && c.definition.name == name).map(|c| c.id).collect()
}

fn buried_named(g: &GameState, p: usize, name: &str) -> usize {
    g.players[p].graveyard.iter().filter(|c| c.definition.name == name).count()
}

fn stock(g: &mut GameState, p: usize, name_from: fn() -> crabomination::card::CardDefinition) -> [CardId; 3] {
    let gy = g.add_card_to_graveyard(p, name_from());
    let hand = g.add_card_to_hand(p, name_from());
    let lib = g.add_card_to_library(p, name_from());
    [gy, hand, lib]
}

/// CR 611.2c — "can't block this turn", "blocks if able" and a group's damage
/// prevention change no characteristic: what arrives later is bound too.
#[test]
fn a_rule_for_the_turn_reaches_later_arrivals() {
    let mut g = game(2);
    play(&mut g, 0, catalog::predatory_rampage(), None);
    let late = g.add_card_to_battlefield(1, body("Late", 2, 2, vec![]));
    let mine = g.add_card_to_battlefield(0, body("Mine", 2, 2, vec![]));
    assert!(has(&g, late, &Keyword::MustBlock) && !has(&g, mine, &Keyword::MustBlock));
    // The +3/+3 is locked in with the creatures that were there.
    assert_eq!(pt(&g, mine), (2, 2));

    let mut g = game(2);
    play(&mut g, 0, catalog::incite_war(), Some(Target::Player(1)));
    let late = g.add_card_to_battlefield(1, body("Late", 2, 2, vec![]));
    let mine = g.add_card_to_battlefield(0, body("Mine", 2, 2, vec![]));
    assert!(has(&g, late, &Keyword::MustAttack) && !has(&g, mine, &Keyword::MustAttack));

    let mut g = game(2);
    play(&mut g, 0, catalog::ethersworn_shieldmage(), None);
    let late = g.add_card_to_battlefield(1, catalog::ornithopter());
    let plain = g.add_card_to_battlefield(1, body("Plain", 2, 2, vec![]));
    play(&mut g, 1, catalog::lightning_bolt(), perm(late));
    play(&mut g, 1, catalog::lightning_bolt(), perm(plain));
    assert!(on_board(&g, late) && !on_board(&g, plain));
}

/// CR 615.1 — a second fog of a turn adds to the first: a narrower one doesn't
/// let through what Fog stops.
#[test]
fn two_fogs_stop_what_either_stops() {
    use crabomination::card::SelectionRequirement as R;
    let swing = |fogs: Vec<Effect>| {
        let mut g = game(2);
        let foe = g.add_card_to_battlefield(1, body("Foe", 3, 3, vec![]));
        fogs.into_iter().for_each(|f| run(&mut g, 0, vec![], f));
        g.active_player_idx = 1;
        attack(&mut g, &[foe], 0);
        step_to(&mut g, TurnStep::PostCombatMain);
        g.players[0].life
    };
    let whole = swing(vec![Effect::PreventAllCombatDamageThisTurn]);
    let narrow = Effect::PreventAllCombatDamageByMatchingThisTurn { filter: R::ControlledByYou };
    assert_eq!(swing(vec![narrow.clone()]), whole - 3);
    assert_eq!(swing(vec![Effect::PreventAllCombatDamageThisTurn, narrow.clone()]), whole);
    let theirs = Effect::PreventAllCombatDamageByMatchingThisTurn { filter: R::ControlledByOpponent };
    assert_eq!(swing(vec![theirs, narrow]), whole);
}

/// CR 701.23 — a barred search takes nothing out of the library, and still
/// takes the namesakes out of the graveyard and the hand.
#[test]
fn a_barred_search_strips_the_other_zones() {
    for spell in [catalog::surgical_extraction as fn() -> _, catalog::extirpate] {
        for locked in [false, true] {
            let mut g = game(2);
            if locked {
                g.add_card_to_battlefield(0, catalog::mindlock_orb());
            }
            let [gy, hand, lib] = stock(&mut g, 1, catalog::shock);
            play(&mut g, 0, spell(), perm(gy));
            assert!(exiled(&g, gy) && exiled(&g, hand));
            assert_eq!(exiled(&g, lib), !locked, "{}", spell().name);
        }
    }
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::mindlock_orb());
    let [gy, hand, lib] = stock(&mut g, 1, catalog::shock);
    script(&mut g, vec![DecisionAnswer::NamedCard("Shock".into())]);
    play(&mut g, 0, catalog::memoricide(), Some(Target::Player(1)));
    assert!(exiled(&g, gy) && exiled(&g, hand) && !exiled(&g, lib));
}

/// "That player draws a card for each card exiled from their hand this way."
#[test]
fn stripped_hand_cards_are_redrawn() {
    let mut g = game(2);
    let bolt = put_on_stack(&mut g, 1, catalog::shock(), Some(Target::Player(0)));
    let _ = stock(&mut g, 1, catalog::shock);
    let hand = g.players[1].hand.len();
    play(&mut g, 0, catalog::test_of_talents(), perm(bolt));
    assert!(exiled(&g, bolt));
    assert_eq!((g.players[1].hand.len(), buried_named(&g, 1, "Shock")), (hand, 0));
}

/// Invasive Surgery's ruling — delirium is asked once the sorcery is countered.
#[test]
fn invasive_surgery_counts_the_countered_sorcery() {
    let mut g = game(2);
    for c in [catalog::ornithopter(), catalog::mountain(), catalog::shock()] {
        g.add_card_to_graveyard(0, c);
    }
    let twin = g.add_card_to_library(0, catalog::divination());
    let mine = put_on_stack(&mut g, 0, catalog::divination(), None);
    play(&mut g, 0, catalog::invasive_surgery(), perm(mine));
    assert!(exiled(&g, mine) && exiled(&g, twin));
}

/// CR 701.43a — "it won't untap during *your* next untap step": stolen, it
/// untaps in its new controller's.
#[test]
fn an_exerted_creature_wakes_for_another_controller() {
    let mut g = game(2);
    let reveka = g.add_card_to_battlefield(0, catalog::reveka_wizard_savant());
    g.clear_sickness(reveka);
    assert!(go(&mut g, 0, ability(reveka, 0, Some(Target::Player(1)))));
    assert!(g.untap_prevented_by_static(reveka));
    g.battlefield_find_mut(reveka).unwrap().controller = 1;
    assert!(!g.untap_prevented_by_static(reveka));
    main_of(&mut g, 1);
    assert!(!g.battlefield_find(reveka).unwrap().tapped);
    // Your untap step passed all the same.
    main_of(&mut g, 0);
    let c = g.battlefield_find_mut(reveka).unwrap();
    assert!(!c.skip_next_untap);
}

/// The next untap step it names is skipped once, under its own controller.
#[test]
fn reveka_sleeps_through_one_untap_step() {
    let mut g = game(2);
    let reveka = g.add_card_to_battlefield(0, catalog::reveka_wizard_savant());
    g.clear_sickness(reveka);
    assert!(go(&mut g, 0, ability(reveka, 0, Some(Target::Player(1)))));
    main_of(&mut g, 1);
    main_of(&mut g, 0);
    assert!(g.battlefield_find(reveka).unwrap().tapped);
    main_of(&mut g, 1);
    main_of(&mut g, 0);
    assert!(!g.battlefield_find(reveka).unwrap().tapped);
}

/// CR 609.7 — Eye for an Eye watches one chosen source, and deals the damage
/// itself; Dark Sphere halves only the chosen one's.
#[test]
fn the_chosen_source_is_the_one_answered() {
    let mut g = game(2);
    let bolt = put_on_stack(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    let before = [g.players[0].life, g.players[1].life];
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(bolt))]);
    play(&mut g, 0, catalog::eye_for_an_eye(), None);
    assert_eq!([g.players[0].life, g.players[1].life], [before[0] - 3, before[1] - 3]);

    let mut g = game(2);
    let sphere = g.add_card_to_battlefield(0, catalog::dark_sphere());
    let bolt = put_on_stack(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(bolt))]);
    let before = g.players[0].life;
    assert!(act(&mut g, 0, ability(sphere, 0, None)));
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, before - 2);
    play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    assert_eq!(g.players[0].life, before - 5);
}

/// CR 701.21 / 101.4 — "an artifact and a land": never one permanent for both,
/// and an artifact land is spared for the half nothing else can fill.
#[test]
fn an_artifact_and_a_land_are_two_permanents() {
    let mut g = game(2);
    let seat = g.add_card_to_battlefield(1, catalog::seat_of_the_synod());
    let island = g.add_card_to_battlefield(1, catalog::island());
    let kept = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::structural_collapse(), Some(Target::Player(1)));
    assert!(buried(&g, 1, seat) && buried(&g, 1, island) && on_board(&g, kept));

    let mut g = game(2);
    let thopter = g.add_card_to_battlefield(1, catalog::ornithopter());
    let seat = g.add_card_to_battlefield(1, catalog::seat_of_the_synod());
    play(&mut g, 0, catalog::structural_collapse(), Some(Target::Player(1)));
    assert!(buried(&g, 1, seat) && buried(&g, 1, thopter), "the only land goes as the land");
}

/// CR 101.4 — in an edict on everyone each player chooses, then all of it is
/// sacrificed at once: the first player's Blood Artist sees the others' die.
#[test]
fn an_edict_on_everyone_is_one_event() {
    let mut g = game(3);
    for p in 0..3 {
        g.seat_commanders(p, vec![catalog::isamaru_hound_of_konda()]);
    }
    let artist = g.add_card_to_battlefield(0, catalog::blood_artist());
    let mut others = Vec::new();
    for p in 1..3 {
        g.players[p].wants_ui = true;
        others.push(g.add_card_to_battlefield(p, catalog::grizzly_bears()));
        others.push(g.add_card_to_battlefield(p, catalog::elvish_mystic()));
    }
    let before = g.players[0].life;
    let me = g.add_card_to_hand(0, catalog::innocent_blood());
    fund(&mut g, 0);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(plain(me, None)).unwrap();
    g.resolve_top_of_stack().unwrap();
    for pick in [others[1], others[3]] {
        assert!(on_board(&g, artist), "nothing goes before everybody has chosen");
        g.submit_decision(DecisionAnswer::Cards(vec![pick])).unwrap();
    }
    drain_stack(&mut g);
    assert!(!on_board(&g, artist) && !on_board(&g, others[1]) && !on_board(&g, others[3]));
    assert!(on_board(&g, others[0]) && on_board(&g, others[2]));
    assert_eq!(g.players[0].life, before + 3);
}

/// "You may search": taking nothing is not searching, so nothing is shuffled.
#[test]
fn a_declined_may_search_keeps_the_library_in_order() {
    let mut g = game(2);
    g.players[0].library.clear();
    let order: Vec<CardId> = (0..12).map(|_| g.add_card_to_library(0, catalog::forest())).collect();
    let before: Vec<CardId> = g.players[0].library.iter().map(|c| c.id).collect();
    script(&mut g, vec![DecisionAnswer::Search(None)]);
    let land = g.add_card_to_battlefield(1, catalog::island());
    let ghost = g.add_card_to_battlefield(0, catalog::kor_cartographer());
    let _ = (land, ghost, order);
    run(
        &mut g,
        0,
        vec![],
        Effect::MaySearch {
            who: PlayerRef::You,
            filter: crabomination::card::SelectionRequirement::IsBasicLand,
            to: crabomination::effect::ZoneDest::Hand(PlayerRef::You),
        },
    );
    assert_eq!(g.players[0].library.iter().map(|c| c.id).collect::<Vec<_>>(), before);
}

/// Enchantment Alteration's and Autumn-Tail's rulings — only the Aura is
/// targeted; the new host is of the old one's type.
#[test]
fn a_moved_aura_goes_to_a_permanent_of_that_type() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = play(&mut g, 0, catalog::holy_strength(), perm(bear));
    let _land = g.add_card_to_battlefield(0, catalog::forest());
    let shrouded = g.add_card_to_battlefield(1, body("Shrouded", 1, 1, vec![Keyword::Shroud]));
    play(&mut g, 0, catalog::enchantment_alteration(), perm(aura));
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(shrouded));
}

/// CR 701.12 / 119.7 — Mister Negative draws for the life lost, so for nothing
/// when nothing could be exchanged.
#[test]
fn mister_negative_draws_for_life_lost() {
    for (locked, draws) in [(false, 5), (true, 0)] {
        let mut g = game(2);
        g.players[1].life = g.players[0].life - 5;
        if locked {
            run(&mut g, 0, vec![], Effect::LifeGainLockThisTurn { who: Selector::Player(PlayerRef::EachPlayer) });
        }
        let hand = g.players[0].hand.len();
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        play(&mut g, 0, catalog::mister_negative(), None);
        assert_eq!(g.players[0].hand.len(), hand + draws, "locked: {locked}");
    }
}

/// Agadeem Occultist's ruling — any creature card can be targeted; the Allies
/// are counted as the ability resolves.
#[test]
fn agadeem_occultist_counts_on_resolution() {
    let mut g = game(2);
    let occultist = g.add_card_to_battlefield(0, catalog::agadeem_occultist());
    g.clear_sickness(occultist);
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    assert!(act(&mut g, 0, ability(occultist, 0, perm(bear))));
    drain_stack(&mut g);
    assert!(buried(&g, 1, bear), "one Ally against mana value 2");
    g.battlefield_find_mut(occultist).unwrap().tapped = false;
    assert!(act(&mut g, 0, ability(occultist, 0, perm(bear))));
    g.add_card_to_battlefield(0, catalog::agadeem_occultist());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(0));
}

/// Moment of Truth's ruling — the instructions are followed in order: with two
/// cards left the second is binned, not put on the bottom.
#[test]
fn moment_of_truth_on_a_short_library() {
    let mut g = game(2);
    g.players[0].library.clear();
    let cards = [(); 2].map(|_| g.add_card_to_library(0, catalog::shock()));
    play(&mut g, 0, catalog::moment_of_truth(), None);
    assert_eq!(cards.iter().filter(|&&c| held(&g, 0, c)).count(), 1);
    assert_eq!(cards.iter().filter(|&&c| buried(&g, 0, c)).count(), 1);
}

/// CR 107.1b / 701.10d — double a negative life total and it is twice as far below 0.
#[test]
fn doubling_a_negative_life_total() {
    let mut g = game(2);
    g.players[0].life = -4;
    let mut ev = vec![];
    let ctx = EffectContext::for_ability(CardId(0), 0, None);
    g.players[0].cant_lose_this_turn = true;
    ev.extend(g.resolve_effect(&Effect::DoubleLife { who: Selector::You }, &ctx).unwrap());
    assert_eq!(g.players[0].life, -8);
}

/// Chariot of the Sun — only the base toughness is set.
#[test]
fn chariot_of_the_sun_leaves_power_alone() {
    let mut g = game(2);
    let chariot = g.add_card_to_battlefield(0, catalog::chariot_of_the_sun());
    let bear = g.add_card_to_battlefield(0, body("Big", 5, 5, vec![]));
    assert!(go(&mut g, 0, ability(chariot, 0, perm(bear))));
    assert_eq!(pt(&g, bear), (5, 1));
    // A later base-power effect isn't undone by the Chariot's.
    run(
        &mut g,
        0,
        vec![Target::Permanent(bear)],
        Effect::SetBasePower { what: Selector::Target(0), power: Value::Const(1), duration: Duration::EndOfTurn },
    );
    assert_eq!(pt(&g, bear), (1, 1));
}

/// CR 615.5 — Acolyte's Reward deals the prevented damage itself.
#[test]
fn acolytes_reward_is_the_source_of_its_damage() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::savannah_lions());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // A white-protected creature can't be hit by the white Reward.
    let foe = g.add_card_to_battlefield(1, body("Foe", 1, 1, vec![Keyword::Protection(crabomination::mana::Color::White)]));
    let _ = foe;
    let id = g.add_card_to_hand(0, catalog::acolytes_reward());
    fund(&mut g, 0);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: perm(bear),
        additional_targets: vec![Target::Player(1)],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let before = g.players[1].life;
    play(&mut g, 1, catalog::shock(), perm(bear));
    assert_eq!(g.players[1].life, before - 1, "one white pip prevented one");
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 1);
}

/// Stormfront Riders returns two creatures at once; both are heard.
#[test]
fn stormfront_riders_returns_two_together() {
    let mut g = game(2);
    let bears = [(); 2].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    let riders = play(&mut g, 0, catalog::stormfront_riders(), None);
    let left = bears.iter().filter(|&&b| on_board(&g, b)).count() + usize::from(on_board(&g, riders));
    assert_eq!(left, 1);
    assert_eq!(named(&g, 0, "Soldier").len(), 2);
}

/// "When you do" is a trigger of its own: the counters wait for a response.
#[test]
fn when_you_do_leaves_a_window() {
    let mut g = game(2);
    let friend = g.add_card_to_battlefield(0, catalog::serra_angel());
    let _fuel = g.add_card_to_graveyard(0, catalog::serra_angel());
    let _marshal = put_on_stack(&mut g, 0, catalog::resplendent_marshal(), None);
    resolve_top(&mut g);
    resolve_top(&mut g);
    let grown = |g: &GameState| g.battlefield_find(friend).unwrap().counter_count(CounterType::PlusOnePlusOne);
    assert_eq!((grown(&g), g.stack.len()), (0, 1));
    drain_stack(&mut g);
    assert_eq!(grown(&g), 1);
}

/// Station's ruling (CR 702.184a) — the tapped creature's power as the ability
/// resolves, or as it last was; Impelled Giant's reads the same.
#[test]
fn a_tapped_creatures_power_is_read_on_resolution() {
    for dies in [false, true] {
        let mut g = game(2);
        let ship = g.add_card_to_battlefield(0, catalog::galvanizing_sawship());
        let crew = g.add_card_to_battlefield(0, body("Crew", 2, 2, vec![]));
        g.clear_sickness(crew);
        let i = station_index(&g, ship);
        assert!(go_only(&mut g, 0, ability(ship, i, None)));
        assert!(g.battlefield_find(crew).unwrap().tapped);
        if dies {
            put_on_stack(&mut g, 1, catalog::shock(), perm(crew));
        } else {
            put_on_stack(&mut g, 0, catalog::giant_growth(), perm(crew));
        }
        drain_stack(&mut g);
        let charge = g.battlefield_find(ship).unwrap().counter_count(CounterType::Charge);
        assert_eq!((charge, on_board(&g, crew)), if dies { (2, false) } else { (5, true) });
    }
}

fn station_index(g: &GameState, ship: CardId) -> usize {
    let def = &g.battlefield_find(ship).unwrap().definition;
    def.activated_abilities.iter().position(|a| a.tap_other_filter.is_some()).expect("station")
}

fn go_only(g: &mut GameState, p: usize, action: GameAction) -> bool {
    fund(g, p);
    g.active_player_idx = p;
    act(g, p, action)
}

/// Close Encounter's ruling — the chosen creature's power as the spell resolves.
#[test]
fn a_chosen_creatures_power_is_read_on_resolution() {
    for spell in [catalog::close_encounter as fn() -> _, catalog::monstrous_emergence] {
        let mut g = game(2);
        let mine = g.add_card_to_battlefield(0, body("Mine", 2, 2, vec![]));
        let foe = g.add_card_to_battlefield(1, body("Foe", 0, 9, vec![]));
        put_on_stack(&mut g, 0, spell(), perm(foe));
        put_on_stack(&mut g, 0, catalog::giant_growth(), perm(mine));
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(foe).unwrap().damage, 5, "{}", spell().name);
    }
}

/// "Destroy each … with mana value X or less" is one event: Blood Artist sees
/// everything that goes with it.
#[test]
fn a_judged_sweep_is_one_event() {
    let mut g = game(2);
    for p in 0..2 {
        g.seat_commanders(p, vec![catalog::isamaru_hound_of_konda()]);
    }
    let deed = g.add_card_to_battlefield(0, catalog::pernicious_deed());
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let _ = [(); 3].map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears()));
    let big = g.add_card_to_battlefield(1, catalog::serra_angel());
    let before = g.players[0].life;
    fund(&mut g, 0);
    assert!(act(&mut g, 0, GameAction::ActivateAbility {
        card_id: deed,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: Some(2),
        mode: None,
    }));
    drain_stack(&mut g);
    assert!(on_board(&g, big) && named(&g, 1, "Grizzly Bears").is_empty());
    assert_eq!(g.players[0].life, before + 4);
}

/// Case of the Burning Masks exiles all three cards; one of them may be played.
#[test]
fn case_of_the_burning_masks_exiles_three() {
    let mut g = game(2);
    let case = g.add_card_to_battlefield(0, catalog::case_of_the_burning_masks());
    assert!(g.battlefield_find_mut(case).unwrap().solve_case());
    let top: Vec<CardId> = g.players[0].library.iter().take(3).map(|c| c.id).collect();
    assert!(go(&mut g, 0, ability(case, 0, None)));
    assert!(top.iter().all(|&c| exiled(&g, c)));
    assert_eq!(g.exile.iter().filter(|c| c.may_play_until.is_some()).count(), 1);
}

/// Fight or Flight's ruling — a creature in neither pile can't attack.
#[test]
fn fight_or_flight_bars_later_arrivals() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::fight_or_flight());
    let first = g.add_card_to_battlefield(0, body("First", 2, 2, vec![]));
    step_to(&mut g, TurnStep::BeginCombat);
    drain_stack(&mut g);
    let late = g.add_card_to_battlefield(0, body("Late", 2, 2, vec![Keyword::Haste]));
    g.clear_sickness(first);
    g.clear_sickness(late);
    step_to(&mut g, TurnStep::DeclareAttackers);
    let swing = |c| {
        GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
            attacker: c,
            target: crabomination::game::types::AttackTarget::Player(1),
        }])
    };
    assert!(g.perform_action(swing(late)).is_err());
}

/// Bleeding Effect (ruling): a variant of a listed keyword is given as printed.
#[test]
fn bleeding_effect_gives_the_variants() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, body("Bear", 2, 2, vec![]));
    let white = Keyword::HexproofFromColor(crabomination::mana::Color::White);
    g.add_card_to_graveyard(0, body("Dead", 1, 1, vec![white.clone(), Keyword::Reach]));
    let e = catalog::bleeding_effect().triggered_abilities[0].effect.clone();
    run(&mut g, 0, vec![], e);
    assert!(has(&g, bear, &white) && has(&g, bear, &Keyword::Reach) && !has(&g, bear, &Keyword::Hexproof));
}

/// Laquatus's Champion (ruling): gone with its first trigger still on the
/// stack, it refunds that trigger's target.
#[test]
fn a_life_swing_refunds_the_player_still_targeted() {
    let mut g = game(2);
    let champ = put_on_stack(&mut g, 0, catalog::laquatuss_champion(), None);
    script(&mut g, vec![DecisionAnswer::Target(Target::Player(1))]);
    resolve_top(&mut g);
    assert!(on_board(&g, champ) && !g.stack.is_empty(), "the trigger waits");
    let ev = g.resolve_effect(&Effect::Exile { what: Selector::Target(0) }, &EffectContext::for_ability(CardId(0), 1, Some(Target::Permanent(champ)))).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, g.players[0].life);
}
