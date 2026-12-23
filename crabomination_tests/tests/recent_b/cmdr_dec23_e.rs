//! `decks::cmdr_dec23_e` — the last Commander-legal cards, each with a primitive of its own.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::drain_stack;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::GameState;
use crabomination::mana::Color;

use super::cmdr_kit::*;

const AGE: CounterType = CounterType::Age;

fn draw(g: &mut GameState, seat: usize) {
    let source = g.battlefield.first().map_or(CardId(0), |c| c.id);
    resolve(g, &Effect::Draw { who: Selector::You, amount: Value::ONE }, source, seat);
}

fn library(g: &GameState, seat: usize) -> usize {
    g.players[seat].library.len()
}

/// Both players pass until the combat in progress is over.
fn finish_combat(g: &mut GameState) {
    let seat = g.active_player_idx;
    until(g, seat, TurnStep::PostCombatMain);
}

/// CR 601.2c — "entered since your last turn ended" counts the turns between, not only this one.
#[test]
fn premature_burial_reaches_back_to_your_last_turn() {
    let mut g = pod(3);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let old = enters(&mut g, 1, catalog::grizzly_bears());
    until(&mut g, 0, TurnStep::PreCombatMain);
    let black = enters(&mut g, 1, catalog::black_knight());
    assert!(!legal(&g, catalog::premature_burial(), &[perm(black)]));
    assert!(legal(&g, catalog::premature_burial(), &[perm(old)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!legal(&g, catalog::premature_burial(), &[perm(old)]), "it was there when your turn ended");
}

#[test]
fn second_guess_answers_only_the_second_spell() {
    for (before, ok) in [(0, false), (1, true), (2, false)] {
        let mut g = pod(3);
        for _ in 0..before {
            cast(&mut g, catalog::shock(), &[Target::Player(2)]);
        }
        flood(&mut g, 0);
        let bolt = hand(&mut g, 0, catalog::lightning_bolt());
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(2)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        let guess = hand(&mut g, 0, catalog::second_guess());
        assert_eq!(cast_x(&mut g, guess, &[perm(bolt)], None, None), ok, "{before} spells before");
    }
}

#[test]
fn dread_wight_paralyzes_what_it_fought() {
    let mut g = pod(2);
    let wight = ready(&mut g, 0, catalog::dread_wight());
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let idle = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, wight, 1));
    assert!(block(&mut g, &[(wall, wight)]));
    finish_combat(&mut g);
    assert!(tapped(&g, wall) && !tapped(&g, idle));
    assert_eq!(count(&g, wall, CounterType::Paralyzation), 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, wall), "held through its controller's untap step");
    flood(&mut g, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: wall,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, wall, CounterType::Paralyzation), 0);
}

/// The opponent gives up the least; each {G} has them choose again among what is left.
#[test]
fn the_lores_dig_one_card_per_payment() {
    for (paid, want) in [(0, 0), (1, 1), (2, 2)] {
        let mut g = pod(2);
        let cards = [catalog::llanowar_elves(), catalog::grizzly_bears(), catalog::serra_angel()]
            .map(|d| bury(&mut g, 0, d));
        let mut answers = Vec::new();
        for (i, c) in cards.iter().enumerate().take(paid + 1) {
            answers.push(DecisionAnswer::Cards(vec![*c]));
            if i < 2 {
                answers.push(DecisionAnswer::Bool(i < paid));
            }
        }
        script(&mut g, answers);
        let green = g.players[0].mana_pool.amount(Color::Green);
        cast(&mut g, catalog::forgotten_lore(), &[Target::Player(1)]);
        assert_eq!(green, 0);
        let kept: Vec<usize> = (0..3).filter(|&i| in_hand(&g, 0, cards[i])).collect();
        assert_eq!(kept, [want], "{paid} payments");
        assert_eq!(g.players[0].mana_pool.amount(Color::Green), 5 - 1 - paid as u32);
    }
}

/// CR 404.3 — the graveyard lies as its owner puts it, the first named on top.
#[test]
fn fossil_find_reorders_what_is_left() {
    let mut g = pod(2);
    let laid = [catalog::shock(), catalog::grizzly_bears(), catalog::island()].map(|d| bury(&mut g, 0, d));
    let find = hand(&mut g, 0, catalog::fossil_find());
    script(&mut g, [DecisionAnswer::Cards(laid.to_vec())]);
    assert!(cast_x(&mut g, find, &[], None, None));
    // The top is the end of the pile, under the spell that did it.
    let want: Vec<CardId> = laid.iter().rev().copied().filter(|&c| !in_hand(&g, 0, c)).chain([find]).collect();
    let left: Vec<CardId> = g.players[0].graveyard.iter().map(|c| c.id).collect();
    assert_eq!((want.len(), left), (3, want));
}

/// CR 614.9 — only the unblocked creature's damage turns aside.
#[test]
fn kjeldoran_royal_guard_takes_what_was_not_blocked() {
    let mut g = pod(2);
    let guard = ready(&mut g, 0, catalog::kjeldoran_royal_guard());
    let wall = ready(&mut g, 0, catalog::wall_of_stone());
    let [loose, held] = [catalog::hill_giant(), catalog::craw_wurm()].map(|d| ready(&mut g, 1, d));
    assert!(activate(&mut g, guard, 0, &[]));
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(loose, 0), (held, 0)]));
    assert!(block(&mut g, &[(wall, held)]));
    finish_combat(&mut g);
    assert_eq!(life(&g, 0), 20);
    assert_eq!(g.battlefield_find(guard).unwrap().damage, 3);
}

/// CR 702.30b — the echo is two lands, all or nothing.
#[test]
fn skizzik_surger_echoes_for_two_lands() {
    for lands in [1, 2, 3] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::mountain());
        }
        let surger = ready(&mut g, 0, catalog::skizzik_surger());
        until(&mut g, 0, TurnStep::Draw);
        let kept = lands >= 2;
        assert_eq!(on_board(&g, surger), kept, "{lands} lands");
        assert_eq!(named(&g, "Mountain"), if kept { lands - 2 } else { lands });
    }
}

/// CR 614.6 — nothing else ever dies, and what it ate feeds it.
#[test]
fn void_maw_swallows_the_dead_and_spits_them_out() {
    let mut g = pod(3);
    let maw = ready(&mut g, 0, catalog::void_maw());
    let [mine, theirs] = [(0, catalog::doomed_traveler()), (2, catalog::grizzly_bears())]
        .map(|(seat, d)| ready(&mut g, seat, d));
    destroy(&mut g, mine);
    destroy(&mut g, theirs);
    assert!(exiled(&g, mine) && exiled(&g, theirs));
    assert!(tokens(&g, 0).is_empty(), "the Traveler never died");
    assert!(activate(&mut g, maw, 0, &[]) && activate(&mut g, maw, 0, &[]));
    assert!(!activate(&mut g, maw, 0, &[]), "nothing left to spit out");
    assert_eq!(pt(&g, maw), (8, 9));
    assert!(in_graveyard(&g, 0, mine) && in_graveyard(&g, 2, theirs));
    destroy(&mut g, maw);
    assert!(in_graveyard(&g, 0, maw), "it doesn't replace its own death");
}

#[test]
fn hibernations_end_fetches_by_age() {
    let mut g = pod(2);
    let end = ready(&mut g, 0, catalog::hibernations_end());
    let [elf, bear] = [catalog::llanowar_elves(), catalog::grizzly_bears()].map(|d| g.add_card_to_library(0, d));
    for _ in 0..3 {
        ready(&mut g, 0, catalog::forest());
    }
    for (age, found) in [(1, elf), (2, bear)] {
        script(&mut g, [yes(), DecisionAnswer::Search(Some(found))]);
        until(&mut g, 0, TurnStep::Draw);
        assert_eq!(count(&g, end, AGE), age);
        assert!(on_board(&g, found), "mana value {age}");
        until(&mut g, 1, TurnStep::Draw);
    }
}

/// CR 121.2a — each draw is its own reveal, and an empty library decks no one.
#[test]
fn sages_of_the_anima_reveal_instead_of_drawing() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sages_of_the_anima());
    let elf = on_top(&mut g, 0, catalog::llanowar_elves());
    let before = library(&g, 0);
    draw(&mut g, 0);
    assert_eq!((cards(&g, 0), library(&g, 0)), (1, before - 1));
    assert!(in_hand(&g, 0, elf));
    g.players[0].library.clear();
    draw(&mut g, 0);
    g.check_state_based_actions();
    assert!(g.players[0].is_alive());
}

#[test]
fn gloom_surgeon_pays_in_cards() {
    let mut g = pod(2);
    let surgeon = ready(&mut g, 0, catalog::gloom_surgeon());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let before = library(&g, 0);
    assert!(attack(&mut g, surgeon, 1));
    assert!(block(&mut g, &[(giant, surgeon)]));
    finish_combat(&mut g);
    assert!(on_board(&g, surgeon));
    assert_eq!(library(&g, 0), before - 3);
    cast(&mut g, catalog::shock(), &[perm(surgeon)]);
    assert!(!on_board(&g, surgeon), "only combat damage");
}

#[test]
fn eelectrocute_returns_on_a_six() {
    for (face, ok) in [(5, false), (6, true)] {
        let mut g = pod(2);
        let eel = bury(&mut g, 0, catalog::eelectrocute());
        let source = ready(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::DieRoll(face)]);
        resolve(&mut g, &Effect::RollDie {
            sides: 6,
            count: Value::ONE,
            modifier: Value::ZERO,
            reroll_at_most: 0,
            ignore_lowest: 0,
            results: vec![],
            on_doubles: None,
        }, source, 0);
        flood(&mut g, 0);
        let again = GameAction::CastFlashback {
            card_id: eel,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.perform_action(again).is_ok(), ok, "a {face}");
        drain_stack(&mut g);
        assert_eq!((life(&g, 1), exiled(&g, eel)), if ok { (18, true) } else { (20, false) });
    }
}

/// "Previously dealt damage by it": in a pod only the players it has bitten.
#[test]
fn diseased_vermin_hunts_whom_it_has_bitten() {
    let mut g = pod(3);
    let rat = ready(&mut g, 0, catalog::diseased_vermin());
    upkeep(&mut g, 0);
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 20), "no one yet");
    g.step = TurnStep::PreCombatMain;
    assert!(attack(&mut g, rat, 2));
    finish_combat(&mut g);
    assert_eq!(count(&g, rat, CounterType::Infection), 1);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!((life(&g, 1), life(&g, 2)), (20, 18));
}

/// Everyone chooses, then everything goes at once.
#[test]
fn descent_into_madness_takes_from_board_and_hand() {
    let mut g = pod(3);
    let descent = ready(&mut g, 0, catalog::descent_into_madness());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let card = hand(&mut g, 1, catalog::serra_angel());
    let spare = hand(&mut g, 2, catalog::shock());
    let land = ready(&mut g, 0, catalog::island());
    script(&mut g, [DecisionAnswer::Cards(vec![land]), DecisionAnswer::Cards(vec![card])]);
    upkeep(&mut g, 0);
    assert_eq!(count(&g, descent, CounterType::Despair), 1);
    assert!(exiled(&g, land) && exiled(&g, card) && exiled(&g, spare));
    assert!(on_board(&g, bear));
    upkeep(&mut g, 0);
    assert!(!on_board(&g, descent), "two counters, and it was all its controller had left");
}

#[test]
fn call_to_the_void_dooms_two_a_player() {
    let mut g = pod(3);
    let mine = [catalog::llanowar_elves(), catalog::serra_angel()].map(|d| ready(&mut g, 0, d));
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [
        DecisionAnswer::Cards(vec![mine[0]]),
        DecisionAnswer::Cards(vec![theirs]),
        DecisionAnswer::Cards(vec![theirs]),
        DecisionAnswer::Cards(vec![mine[0]]),
        DecisionAnswer::Cards(vec![mine[0]]),
    ]);
    cast(&mut g, catalog::call_to_the_void(), &[]);
    assert!(!on_board(&g, mine[0]) && !on_board(&g, theirs) && on_board(&g, mine[1]));
}

#[test]
fn march_of_burgeoning_life_doubles_a_smaller_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let twin = g.add_card_to_library(0, catalog::grizzly_bears());
    let march = hand(&mut g, 0, catalog::march_of_burgeoning_life());
    assert!(!cast_x(&mut g.clone(), march, &[perm(bear)], Some(2), None), "not less than X");
    script(&mut g, [DecisionAnswer::Search(Some(twin))]);
    assert!(cast_x(&mut g, march, &[perm(bear)], Some(3), None));
    assert!(on_board(&g, twin) && tapped(&g, twin));
}

/// CR 607 — one of the two, not both.
#[test]
fn flameskull_lets_you_play_it_or_the_card_beneath() {
    let mut g = pod(2);
    let skull = ready(&mut g, 0, catalog::flameskull());
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    destroy(&mut g, skull);
    assert!(exiled(&g, skull) && exiled(&g, bolt));
    let play = |g: &mut GameState, id, target| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastFromZoneWithoutPaying {
                card_id: id,
                target,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(play(&mut g, skull, None) && on_board(&g, skull));
    assert!(!play(&mut g, bolt, Some(Target::Player(1))), "and vice versa");
}

#[test]
fn grinning_totem_bins_what_you_did_not_play() {
    let mut g = pod(3);
    let totem = ready(&mut g, 0, catalog::grinning_totem());
    let angel = g.add_card_to_library(2, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Search(Some(angel))]);
    assert!(activate(&mut g, totem, 0, &[Target::Player(2)]));
    assert!(exiled(&g, angel));
    let may = |g: &GameState| g.exile.iter().find(|c| c.id == angel).is_some_and(|c| c.may_play_until.is_some());
    assert!(may(&g));
    until(&mut g, 2, TurnStep::PostCombatMain);
    assert!(may(&g));
    until(&mut g, 0, TurnStep::Draw);
    assert!(in_graveyard(&g, 2, angel));
}

/// CR 400.7 — it comes back face down, a new 2/2, and its megamorph turns it up.
#[test]
fn shorecrasher_elemental_goes_under() {
    let mut g = pod(2);
    let crasher = ready(&mut g, 0, catalog::shorecrasher_elemental());
    assert!(activate_x(&mut g, crasher, 1, &[], None, Some(0)));
    assert_eq!(pt(&g, crasher), (4, 2));
    assert!(activate(&mut g, crasher, 0, &[]));
    assert!(g.battlefield_find(crasher).unwrap().face_down);
    assert_eq!(pt(&g, crasher), (2, 2));
}

/// The one who pays is the one it spares, whoever controls it.
#[test]
fn mercenaries_can_be_bought_off_by_anyone() {
    let mut g = pod(2);
    let men = ready(&mut g, 1, catalog::mercenaries());
    assert!(activate(&mut g, men, 0, &[]));
    g.active_player_idx = 1;
    assert!(attack(&mut g, men, 0));
    finish_combat(&mut g);
    assert_eq!(life(&g, 0), 20);
    assert!(!activate(&mut g.clone(), men, 1, &[]));
}

#[test]
fn quenchable_fire_burns_twice_unless_paid() {
    for pays in [false, true] {
        let mut g = pod(3);
        cast(&mut g, catalog::quenchable_fire(), &[Target::Player(1)]);
        assert_eq!(life(&g, 1), 17);
        until(&mut g, 2, TurnStep::End);
        ready(&mut g, 1, catalog::island());
        script(&mut g, [DecisionAnswer::Bool(pays)]);
        until(&mut g, 0, TurnStep::Draw);
        assert_eq!(life(&g, 1), if pays { 17 } else { 14 });
    }
}

/// The caster declares the blocks; whoever gets through is untapped and out of combat.
#[test]
fn melee_pulls_the_unblocked_back() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    ready(&mut g, 1, catalog::grizzly_bears());
    g.step = TurnStep::BeginCombat;
    cast(&mut g, catalog::melee(), &[]);
    assert!(attack(&mut g, giant, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap();
    drain_stack(&mut g);
    assert!(!tapped(&g, giant));
    finish_combat(&mut g);
    assert_eq!(life(&g, 1), 20);
    assert!(!legal(&g, catalog::melee(), &[]), "only during combat");
}

#[test]
fn sarpadian_empires_makes_the_chosen_people() {
    for (mode, name, color) in [(0, "Citizen", Color::White), (3, "Goblin", Color::Red)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Mode(mode)]);
        let book = enters(&mut g, 0, catalog::sarpadian_empires_vol_vii());
        g.clear_sickness(book);
        assert!(activate(&mut g, book, 0, &[]));
        let made = tokens(&g, 0);
        assert_eq!((made.len(), named(&g, name)), (1, 1));
        assert!(g.computed_permanent(made[0]).unwrap().colors.contains(color));
    }
}

#[test]
fn mangaras_tome_deals_from_its_pile() {
    let mut g = pod(2);
    let tome = enters(&mut g, 0, catalog::mangaras_tome());
    let pile: Vec<CardId> = g.exile.iter().map(|c| c.id).collect();
    assert_eq!(pile.len(), 5);
    let before = library(&g, 0);
    assert!(activate(&mut g, tome, 0, &[]));
    draw(&mut g, 0);
    assert_eq!((cards(&g, 0), library(&g, 0), g.exile.len()), (1, before, 4));
    assert!(pile.iter().any(|&id| in_hand(&g, 0, id)));
}

#[test]
fn meeting_of_the_five_pays_for_three_colors_only() {
    let mut g = pod(2);
    let three = on_top(&mut g, 0, catalog::woolly_thoctar());
    let two = on_top(&mut g, 0, catalog::watchwolf());
    let meeting = hand(&mut g, 0, catalog::meeting_of_the_five());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: meeting,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    g.players[0].mana_pool.empty();
    drain_stack(&mut g);
    let play = |g: &mut GameState, id| {
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastFromZoneWithoutPaying {
                card_id: id,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!play(&mut g, two));
    assert!(play(&mut g, three) && on_board(&g, three));
}

#[test]
fn fae_of_wishes_flits_home_for_two_cards() {
    let mut g = pod(2);
    let fae = ready(&mut g, 0, catalog::fae_of_wishes());
    hand(&mut g, 0, catalog::island());
    assert!(!activate(&mut g, fae, 0, &[]), "one card isn't two");
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, fae, 0, &[]));
    assert!(in_hand(&g, 0, fae) && cards(&g, 0) == 1);
}

/// CR 509.1h — what only it blocked is unblocked; it may be sent at another.
#[test]
fn false_orders_moves_a_blocker() {
    for resend in [false, true] {
        let mut g = pod(2);
        let [giant, wurm] = [catalog::hill_giant(), catalog::craw_wurm()].map(|d| ready(&mut g, 0, d));
        let wall = ready(&mut g, 1, catalog::wall_of_stone());
        assert!(attack_all(&mut g, &[(giant, 1), (wurm, 1)]));
        assert!(block(&mut g, &[(wall, wurm)]));
        script(&mut g, [DecisionAnswer::Cards(if resend { vec![giant] } else { vec![] })]);
        cast(&mut g, catalog::false_orders(), &[perm(wall)]);
        finish_combat(&mut g);
        assert_eq!(life(&g, 1), if resend { 14 } else { 11 });
    }
}

#[test]
fn grimoire_thief_names_what_it_stole() {
    let mut g = pod(3);
    let thief = ready(&mut g, 0, catalog::grimoire_thief());
    for d in [catalog::shock(), catalog::lightning_bolt(), catalog::island()] {
        on_top(&mut g, 1, d);
    }
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, thief, 2));
    assert_eq!(g.exile.iter().filter(|c| c.face_down && c.owner == 1).count(), 3);
    let [bolt, growth] = [catalog::lightning_bolt(), catalog::healing_salve()].map(|d| hand(&mut g, 1, d));
    for (id, mode) in [(growth, Some(0)), (bolt, None)] {
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode,
            x_value: None,
        })
        .unwrap();
    }
    assert!(activate(&mut g, thief, 0, &[]));
    assert_eq!(life(&g, 1), 23, "the Bolt was countered, the Salve wasn't");
}

/// CR 107.3 — suspended for X, and it bites each time a counter comes off.
#[test]
fn roiling_horror_is_the_gap_in_life() {
    let mut g = pod(3);
    g.players[0].life = 27;
    g.players[2].life = 22;
    let horror = enters(&mut g, 0, catalog::roiling_horror());
    assert_eq!(pt(&g, horror), (5, 5));
}

#[test]
fn war_historian_is_safe_after_a_siege() {
    let mut g = pod(2);
    let monk = ready(&mut g, 0, catalog::war_historian());
    let siege = enters(&mut g, 0, catalog::invasion_of_zendikar());
    assert!(!has(&g, monk, Keyword::Indestructible));
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: monk,
        target: AttackTarget::Battle(siege),
    }]))
    .unwrap();
    assert!(has(&g, monk, Keyword::Indestructible));
}

#[test]
fn glass_asp_bites_again_at_the_draw() {
    let mut g = pod(2);
    let asp = ready(&mut g, 0, catalog::glass_asp());
    assert!(attack(&mut g, asp, 1));
    finish_combat(&mut g);
    assert_eq!(life(&g, 1), 18);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(life(&g, 1), 16);
}

/// CR 613.1f — a card arriving under the Jailer, and one there before it, does nothing from the graveyard; what died
/// still died, and what leaves is itself again.
#[test]
fn yixlid_jailer_takes_graveyard_abilities() {
    let mut g = pod(2);
    let old = bury(&mut g, 0, catalog::deep_analysis());
    let flashback = |g: &GameState, id| {
        let mut g = g.clone();
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastFlashback {
            card_id: id,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(flashback(&g, old));
    let jailer = enters(&mut g, 0, catalog::yixlid_jailer());
    g.check_state_based_actions();
    let new = bury(&mut g, 0, catalog::deep_analysis());
    assert!(!flashback(&g, old) && !flashback(&g, new));
    // A death trigger looks back (CR 603.10a).
    let traveler = ready(&mut g, 0, catalog::doomed_traveler());
    destroy(&mut g, traveler);
    assert_eq!(tokens(&g, 0).len(), 1);
    // "From anywhere" doesn't.
    let titan = hand(&mut g, 1, catalog::emrakul_the_aeons_torn());
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }, jailer, 1);
    assert!(in_graveyard(&g, 1, titan));
    // Out of the graveyard it is itself.
    let anger = bury(&mut g, 0, catalog::serra_angel());
    let back = Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) };
    resolve(&mut g, &back, anger, 0);
    assert!(g.players[0].hand.iter().any(|c| c.id == anger && !c.definition.keywords.is_empty()));
    destroy(&mut g, jailer);
    assert!(flashback(&g, old) && flashback(&g, new));
}

/// A spell cast out of a muted graveyard by something else is the spell it always was.
#[test]
fn a_muted_card_is_whole_again_on_the_stack() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yixlid_jailer());
    g.check_state_based_actions();
    let angel = bury(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::reanimate(), &[perm(angel)]);
    assert!(has(&g, angel, Keyword::Flying));
}

#[test]
fn dormant_gomazoa_wakes_when_you_are_targeted() {
    let mut g = pod(3);
    let jelly = enters(&mut g, 0, catalog::dormant_gomazoa());
    assert!(tapped(&g, jelly));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, jelly));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert!(tapped(&g, jelly), "someone else");
    script(&mut g, [yes()]);
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    assert!(!tapped(&g, jelly));
}

/// Their hand is yours for the turn; each card you use is a card for them, and the rest goes home.
#[test]
fn apple_of_eden_borrows_a_hand() {
    let mut g = pod(3);
    let apple = ready(&mut g, 0, catalog::apple_of_eden_isu_relic());
    let [bear, angel] = [catalog::grizzly_bears(), catalog::serra_angel()].map(|d| hand(&mut g, 1, d));
    assert!(activate(&mut g, apple, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 0), cards(&g, 1)), (16, 0));
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    assert_eq!(cards(&g, 1), 1, "its owner drew");
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(in_hand(&g, 1, angel) && cards(&g, 1) == 2);
}

#[test]
fn drain_power_taps_them_out_for_you() {
    let mut g = pod(3);
    let lands = [catalog::forest(), catalog::island()].map(|d| ready(&mut g, 1, d));
    let spent = ready(&mut g, 1, catalog::swamp());
    g.battlefield_find_mut(spent).unwrap().tapped = true;
    let drain = hand(&mut g, 0, catalog::drain_power());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: drain,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(lands.iter().all(|&l| tapped(&g, l)));
    let pool = &g.players[0].mana_pool;
    assert_eq!((pool.total(), pool.amount(Color::Green), pool.amount(Color::Blue)), (2, 1, 1));
    assert_eq!(g.players[1].mana_pool.total(), 0);
}

/// CR 106.6 — the mana pays an upkeep and nothing else.
#[test]
fn snowfall_pays_for_itself() {
    let mut g = pod(2);
    let snow = ready(&mut g, 0, catalog::snowfall());
    let island = ready(&mut g, 0, catalog::island());
    assert!(activate(&mut g.clone(), island, 0, &[]));
    for age in 1..=2 {
        until(&mut g, 1, TurnStep::Draw);
        until(&mut g, 0, TurnStep::Draw);
        assert!(on_board(&g, snow), "{age} counters");
        assert_eq!(count(&g, snow, AGE), age);
    }
    let unicorn = ready(&mut g, 0, catalog::adarkar_unicorn());
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::ActivateAbility {
        card_id: unicorn,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    let opt = hand(&mut g, 0, catalog::opt());
    let cast = GameAction::CastSpell {
        card_id: opt,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.battlefield_find_mut(island).unwrap().tapped = true;
    assert!(g.perform_action(cast).is_err());
}

#[test]
fn evershrike_needs_an_aura_to_stay() {
    for (x, stays) in [(0, false), (1, true)] {
        let mut g = pod(2);
        let shrike = bury(&mut g, 0, catalog::evershrike());
        let aura = hand(&mut g, 0, catalog::holy_strength());
        script(&mut g, [DecisionAnswer::Cards(vec![aura])]);
        assert!(activate_x(&mut g, shrike, 0, &[], Some(x), None));
        assert_eq!((on_board(&g, shrike), exiled(&g, shrike)), (stays, !stays), "X = {x}");
        if stays {
            assert_eq!(pt(&g, shrike), (5, 6));
        }
    }
}

/// CR 115.7 — the spell is turned on the captive, if it may be.
#[test]
fn captured_by_the_consulate_draws_fire() {
    let mut g = pod(3);
    let captive = ready(&mut g, 1, catalog::craw_wurm());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::captured_by_the_consulate(), &[perm(captive)]);
    let bolt = hand(&mut g, 2, catalog::lightning_bolt());
    flood(&mut g, 2);
    g.priority.player_with_priority = 2;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(perm(mine)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, mine));
    assert_eq!(g.battlefield_find(captive).unwrap().damage, 3);
    g.active_player_idx = 1;
    assert!(!attack(&mut g, captive, 0));
}

#[test]
fn long_list_of_the_ents_grows_the_next_of_its_kind() {
    let mut g = pod(2);
    for _ in 0..3 {
        bury(&mut g, 0, catalog::grizzly_bears());
    }
    let list = enters(&mut g, 0, catalog::long_list_of_the_ents());
    let noted = g.battlefield_find(list).unwrap().noted_creature_types.clone();
    assert_eq!(noted, [crabomination::card::CreatureType::Bear]);
    let elf = cast(&mut g, catalog::llanowar_elves(), &[]);
    let [first, second] = [(); 2].map(|()| cast(&mut g, catalog::grizzly_bears(), &[]));
    assert_eq!([elf, first, second].map(|c| pt(&g, c)), [(1, 1), (3, 3), (2, 2)]);
}

/// CR 708.2 — whatever they are, they are 5/5 artifact creatures.
#[test]
fn tezzeret_cruel_machinist_builds_with_his_hand() {
    let mut g = pod(2);
    let tez = ready(&mut g, 0, catalog::tezzeret_cruel_machinist());
    g.battlefield_find_mut(tez).unwrap().add_counters(CounterType::Loyalty, 7);
    let ids = [catalog::island(), catalog::shock()].map(|d| hand(&mut g, 0, d));
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: tez,
        ability_index: 2,
        target: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    for id in ids {
        assert_eq!(pt(&g, id), (5, 5));
        assert!(g.battlefield_find(id).unwrap().face_down);
    }
}

/// The two sets that pay for being together: each piece alone, then complete.
#[test]
fn the_urza_workers_and_the_crown_want_their_set() {
    let mut g = pod(2);
    let tower = ready(&mut g, 0, catalog::tower_worker());
    let plant = ready(&mut g, 0, catalog::power_plant_worker());
    let tap = |g: &GameState| {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        g.perform_action(GameAction::ActivateAbility {
            card_id: tower,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        g.players[0].mana_pool.colorless_amount()
    };
    assert_eq!(tap(&g), 1);
    let mut alone = g.clone();
    assert!(activate(&mut alone, plant, 0, &[]));
    assert_eq!((pt(&alone, plant), count(&alone, plant, CounterType::PlusOnePlusOne)), ((6, 6), 0));
    ready(&mut g, 0, catalog::mine_worker());
    assert_eq!(tap(&g), 3);
    assert!(activate(&mut g, plant, 0, &[]) && !activate(&mut g, plant, 0, &[]));
    assert_eq!(count(&g, plant, CounterType::PlusOnePlusOne), 2);
    for whole in [false, true] {
        let mut g = pod(2);
        let crown = ready(&mut g, 0, catalog::crown_of_empires());
        ready(&mut g, 0, catalog::throne_of_empires());
        if whole {
            ready(&mut g, 0, catalog::scepter_of_empires());
        }
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        assert!(activate(&mut g, crown, 0, &[perm(bear)]));
        let bear = g.battlefield_find(bear).unwrap();
        assert_eq!((bear.controller, bear.tapped), if whole { (0, false) } else { (1, true) });
    }
}

#[test]
fn plain_spells_and_activations_long_missing() {
    let mut g = pod(2);
    let stream = hand(&mut g, 0, catalog::stream_of_life());
    assert!(cast_x(&mut g, stream, &[Target::Player(1)], Some(4), None));
    assert_eq!(life(&g, 1), 24);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::jump(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Flying));
    let worker = ready(&mut g, 0, catalog::assembly_worker());
    assert!(!activate(&mut g.clone(), worker, 0, &[perm(bear)]));
    assert!(activate(&mut g, worker, 0, &[perm(worker)]));
    assert_eq!(pt(&g, worker), (3, 3));
    let weaver = ready(&mut g, 0, catalog::lore_weaver());
    assert!(activate(&mut g, weaver, 0, &[Target::Player(1)]));
    assert_eq!(cards(&g, 1), 2);
    let witch = ready(&mut g, 0, catalog::bogbrew_witch());
    let newt = g.add_card_to_library(0, catalog::festering_newt());
    script(&mut g, [DecisionAnswer::Search(Some(newt))]);
    assert!(activate(&mut g, witch, 0, &[]));
    assert!(tapped(&g, newt));
}

#[test]
fn attackers_and_blockers_long_missing() {
    let mut g = pod(3);
    let captain = ready(&mut g, 0, catalog::blaring_captain());
    ready(&mut g, 0, catalog::soulblade_corrupter());
    let [ogre, grown] = [catalog::ogre_warrior(), catalog::serra_angel()].map(|d| ready(&mut g, 0, d));
    g.battlefield_find_mut(grown).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let badger = ready(&mut g, 1, catalog::giant_badger());
    assert!(attack_all(&mut g, &[(captain, 1), (ogre, 1), (grown, 2)]));
    assert_eq!([captain, ogre, grown].map(|c| pt(&g, c)), [(3, 3), (4, 4), (5, 5)]);
    assert!(has(&g, grown, Keyword::Deathtouch) && !has(&g, ogre, Keyword::Deathtouch));
    assert!(block(&mut g, &[(badger, ogre)]));
    assert_eq!(pt(&g, badger), (4, 4));
    assert!(legal(&g, catalog::exile(), &[perm(ogre)]) && !legal(&g, catalog::exile(), &[perm(grown)]));
    cast(&mut g, catalog::exile(), &[perm(ogre)]);
    assert_eq!((exiled(&g, ogre), life(&g, 0)), (true, 24));
}

#[test]
fn dovin_and_domri_spend_their_loyalty() {
    let use_it = |g: &mut GameState, id, ability_index, target| {
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 9);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index, target, x_value: None }).unwrap();
        drain_stack(g);
    };
    let mut g = pod(3);
    let dovin = ready(&mut g, 0, catalog::dovin_architect_of_law());
    let [land, other] = [1, 2].map(|seat| ready(&mut g, seat, catalog::island()));
    use_it(&mut g, dovin, 2, Some(Target::Player(1)));
    assert!(tapped(&g, land) && !tapped(&g, other));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, land), "the untap step was skipped");
    let mut g = pod(2);
    let domri = ready(&mut g, 0, catalog::domri_city_smasher());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    use_it(&mut g, domri, 2, None);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample)), ((5, 5), true));
}

#[test]
fn shapeshifter_is_seven_split_two_ways() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(3), yes(), DecisionAnswer::Amount(6)]);
    let shifter = enters(&mut g, 0, catalog::shapeshifter());
    assert_eq!(pt(&g, shifter), (3, 4));
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, shifter), (6, 1));
}

// ── `decks::cmdr_dec23_f` ───────────────────────────────────────────────────

/// `amount` damage from `source`, dealt by its controller to `to`.
fn hit(g: &mut GameState, source: CardId, to: Selector, amount: i32) {
    let seat = g.battlefield_find(source).unwrap().controller;
    let from = Selector::ExactObjects(vec![source]);
    resolve(g, &Effect::DealDamageFrom { source: from, to, amount: Value::Const(amount) }, source, seat);
}

fn at(seat: usize) -> Selector {
    Selector::Player(PlayerRef::Seat(seat))
}

fn onto(id: CardId) -> Selector {
    Selector::ExactObjects(vec![id])
}

fn damage(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().damage
}

/// CR 615 — the shield asks what the source is as it deals the damage.
#[test]
fn scarecrow_minds_only_flyers() {
    let mut g = pod(3);
    let crow = ready(&mut g, 0, catalog::scarecrow());
    let bird = ready(&mut g, 1, catalog::storm_crow());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, crow, 0, &[]));
    hit(&mut g, bird, at(0), 3);
    assert_eq!(life(&g, 0), 20);
    hit(&mut g, bird, onto(crow), 1);
    assert_eq!(damage(&g, crow), 1, "it guards you, not your creatures");
    hit(&mut g, bear, at(0), 3);
    assert_eq!(life(&g, 0), 17);
}

/// CR 603.2 / 615.5 — the answer is a trigger, one per creature's damage; a commander strikes with its power, and a
/// source with no body is only prevented.
#[test]
fn judgment_of_alexander_sends_the_commander() {
    let mut g = pod(3);
    let general = ready(&mut g, 0, catalog::serra_angel());
    g.players[0].commanders.push(general);
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::judgment_of_alexander(), &[]);
    hit(&mut g, other, at(0), 1);
    assert_eq!(life(&g, 0), 19, "your own sources aren't stopped");
    let altar = ready(&mut g, 1, catalog::ornithopter());
    hit(&mut g, altar, onto(general), 1);
    assert!(on_board(&g, altar), "damage to a creature isn't prevented");
    hit(&mut g, giant, at(0), 3);
    assert_eq!(life(&g, 0), 19);
    assert!(!on_board(&g, giant), "the commander dealt it 4");
}

/// CR 615.7 — one pool for you and what you control; what it soaks, the spell deals.
#[test]
fn divine_deflection_hands_it_back() {
    for aim_player in [true, false] {
        let mut g = pod(3);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let wall = ready(&mut g, 2, catalog::wall_of_stone());
        flood(&mut g, 0);
        let spell = hand(&mut g, 0, catalog::divine_deflection());
        let aim = if aim_player { Target::Player(2) } else { perm(wall) };
        assert!(cast_x(&mut g, spell, &[aim], Some(4), None));
        hit(&mut g, giant, onto(bear), 3);
        hit(&mut g, giant, at(0), 3);
        assert_eq!((damage(&g, bear), life(&g, 0)), (0, 18), "four in all");
        let dealt = if aim_player { 20 - life(&g, 2) as u32 } else { damage(&g, wall) };
        assert_eq!(dealt, 4, "aimed at a player: {aim_player}");
    }
}

/// CR 614.9 — combat and other damage alike, to creatures only, until your next turn or while the hero stands.
#[test]
fn ascent_of_the_worthy_puts_one_in_front() {
    let mut g = pod(2);
    let angel = bury(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 0, catalog::wall_of_stone());
    let bear = ready(&mut g, 0, catalog::hill_giant());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![wall]), DecisionAnswer::Cards(vec![wall])]);
    cast(&mut g, catalog::ascent_of_the_worthy(), &[]);
    assert_eq!(g.players[0].creature_damage_bearer, Some(wall));
    hit(&mut g, foe, onto(bear), 3);
    assert_eq!((damage(&g, bear), damage(&g, wall)), (0, 3));
    hit(&mut g, foe, at(0), 1);
    assert_eq!(life(&g, 0), 19);
    destroy(&mut g, wall);
    hit(&mut g, foe, onto(bear), 1);
    assert_eq!(damage(&g, bear), 1, "with the hero gone it lands where it was aimed");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    drain_stack(&mut g);
    let back = [angel, wall].into_iter().find(|&c| on_board(&g, c)).expect("the third chapter");
    assert!(has(&g, back, Keyword::Flying));
    let card = g.computed_permanent(back).unwrap();
    let own = if back == wall { CreatureType::Wall } else { CreatureType::Bear };
    for t in [own, CreatureType::Angel, CreatureType::Warrior] {
        assert!(card.subtypes().creature_types.contains(&t), "{t:?}");
    }
}

/// Only the counters it put come off, at cleanup, and only while the creature is the same object (CR 400.7).
#[test]
fn bounty_of_the_hunt_is_for_a_turn() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    cast(&mut g, catalog::bounty_of_the_hunt(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (7, 7));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, bear), (4, 4));
    // For a green card.
    g.priority.player_with_priority = 0;
    let bounty = hand(&mut g, 0, catalog::bounty_of_the_hunt());
    let green = hand(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.empty();
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: bounty,
        pitch_card: Some(green),
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("for a green card");
    drain_stack(&mut g);
    assert!(exiled(&g, green));
    assert_eq!(pt(&g, bear), (7, 7));
}

/// CR 118.6 / 707.2 — each creature card at its own mana cost, as a sorcery.
#[test]
fn back_from_the_brink_copies_the_dead() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let arbor = bury(&mut g, 0, catalog::dryad_arbor());
    let theirs = bury(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate(&mut g, bear, 0, &[]));
    let brink = ready(&mut g, 0, catalog::back_from_the_brink());
    assert!(!activate(&mut g, theirs, 0, &[]));
    assert!(!activate(&mut g, arbor, 1, &[]), "no mana cost can't be paid");
    let before = g.players[0].mana_pool.total();
    assert!(activate(&mut g, bear, 0, &[]));
    assert!(before == 0 || g.players[0].mana_pool.total() != before);
    assert!(exiled(&g, bear));
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 1);
    assert_eq!(pt(&g, made[0]), (2, 2));
    assert!(on_board(&g, brink));
}

/// CR 614 / 502.3 — the untap itself is replaced.
#[test]
fn untaps_are_bought_with_counters() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::bewitching_leechcraft(), &[perm(bear)]);
    assert!(tapped(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear), "no counter to remove");
    until(&mut g, 0, TurnStep::PreCombatMain);
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, bear));
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 1);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::freyalises_winds());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let source = bear;
    resolve(&mut g, &Effect::Tap { what: onto(bear) }, source, 1);
    assert_eq!(count(&g, bear, CounterType::Wind), 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear));
    assert_eq!(count(&g, bear, CounterType::Wind), 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, bear), "every other turn");
}

#[test]
fn swindlers_scheme_swaps_a_spell() {
    for (top, swapped) in [(catalog::hill_giant(), true), (catalog::shock(), false)] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::swindlers_scheme());
        let revealed = on_top(&mut g, 0, top);
        begin(&mut g, 1, TurnStep::PreCombatMain);
        flood(&mut g, 1);
        let bear = hand(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [yes(), yes()]);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bear,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, bear), !swapped);
        assert_eq!(in_graveyard(&g, 1, bear), swapped);
        assert_eq!(g.battlefield_find(revealed).map(|c| c.controller), swapped.then_some(1));
    }
}

/// CR 105.3 — a spell takes the colour too; the right half is its own card.
#[test]
fn illusion_recolors_and_reality_breaks() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    cast(&mut g, catalog::illusion_reality(), &[perm(bear)]);
    assert_eq!(g.computed_permanent(bear).unwrap().colors.to_vec(), vec![Color::Red]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.computed_permanent(bear).unwrap().colors.to_vec(), vec![Color::Green]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    let rock = ready(&mut g, 1, catalog::sol_ring());
    g.priority.player_with_priority = 0;
    let card = hand(&mut g, 0, catalog::illusion_reality());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSplitRight {
        card_id: card,
        target: Some(perm(rock)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Reality");
    drain_stack(&mut g);
    assert!(!on_board(&g, rock));
}

#[test]
fn delifs_cube_banks_an_unblocked_attack() {
    let mut g = pod(2);
    let cube = ready(&mut g, 0, catalog::delifs_cube());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, cube, 1, &[perm(bear)]), "no cube counter yet");
    assert!(activate(&mut g, cube, 0, &[perm(bear)]));
    assert!(attack(&mut g, bear, 1));
    finish_combat(&mut g);
    assert_eq!((life(&g, 1), count(&g, cube, CounterType::Cube)), (20, 1));
    assert!(activate(&mut g, cube, 1, &[perm(bear)]));
    destroy(&mut g, bear);
    assert!(on_board(&g, bear));
}

/// CR 702.119 — the token is for a sacrifice that paid for emerge, not any other.
#[test]
fn foul_emissary_feeds_an_emergence() {
    let mut g = pod(2);
    let emissary = ready(&mut g, 0, catalog::foul_emissary());
    resolve(&mut g, &Effect::SacrificeSource, emissary, 0);
    assert!(in_graveyard(&g, 0, emissary) && tokens(&g, 0).is_empty());

    let mut g = pod(2);
    let emissary = ready(&mut g, 0, catalog::foul_emissary());
    flood(&mut g, 0);
    let gryff = hand(&mut g, 0, catalog::wretched_gryff());
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: gryff,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("emerge");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, emissary) && on_board(&g, gryff));
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 1);
    assert_eq!(pt(&g, made[0]), (3, 2));
}

/// "Its controller's next untap step", not the Farmer's.
#[test]
fn orcish_farmer_floods_a_field_until_its_owner_untaps() {
    let mut g = pod(3);
    let farmer = ready(&mut g, 0, catalog::orcish_farmer());
    let forest = ready(&mut g, 2, catalog::forest());
    let swamp = |g: &GameState| g.computed_permanent(forest).unwrap().subtypes().land_types.contains(&LandType::Swamp);
    assert!(activate(&mut g, farmer, 0, &[perm(forest)]));
    assert!(swamp(&g));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(swamp(&g), "another player's untap step");
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert!(!swamp(&g));
}

/// CR 702.33d — an additional cost that isn't a kicker doesn't make a kicked spell.
#[test]
fn additional_costs_paid_are_not_kickers() {
    for times in [1, 2] {
        let mut g = pod(2);
        flood(&mut g, 0);
        let taste = hand(&mut g, 0, catalog::taste_of_paradise());
        g.perform_action(GameAction::CastSpellMultikicked {
            card_id: taste,
            times,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        assert_eq!(g.players[0].kicked_spells_cast_this_turn, 0);
        drain_stack(&mut g);
        assert_eq!(life(&g, 0), 23 + 3 * times as i32);
    }
    let mut g = pod(2);
    cast(&mut g, catalog::taste_of_paradise(), &[]);
    assert_eq!(life(&g, 0), 23);
    assert!(!catalog::undergrowth().has_kicker_ability() && !catalog::taste_of_paradise().has_kicker_ability());

    for paid in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let giant = ready(&mut g, 0, catalog::hill_giant());
        flood(&mut g, 0);
        let fog = hand(&mut g, 0, catalog::undergrowth());
        let (target, additional_targets, mode, x_value) = (None, vec![], None, None);
        let action = if paid {
            GameAction::CastSpellKicked { card_id: fog, target, additional_targets, mode, x_value }
        } else {
            GameAction::CastSpell { card_id: fog, target, additional_targets, mode, x_value }
        };
        g.perform_action(action).unwrap();
        drain_stack(&mut g);
        assert!(attack_all(&mut g, &[(bear, 1), (giant, 1)]));
        finish_combat(&mut g);
        assert_eq!(life(&g, 1), if paid { 17 } else { 20 }, "the red giant gets through: {paid}");
    }
}

/// CR 702.145 / 303.4 — it turns into a creature by night and back onto a player by day.
#[test]
fn curse_of_leeches_drains_by_day_and_bites_by_night() {
    use crabomination::game::types::DayNight;
    let mut g = pod(3);
    let curse = cast(&mut g, catalog::curse_of_leeches(), &[Target::Player(2)]);
    let on = |g: &GameState| g.battlefield_find(curse).unwrap().attached_to_player;
    assert_eq!((on(&g), g.day_night), (Some(2), Some(DayNight::Day)));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(life(&g, 2), 20);
    let turn = |g: &mut GameState, to: DayNight| {
        let mut events = vec![];
        g.set_day_night(to, &mut events);
        g.check_state_based_actions();
    };
    turn(&mut g, DayNight::Night);
    assert_eq!(on(&g), None);
    assert_eq!(pt(&g, curse), (4, 4));
    assert!(has(&g, curse, Keyword::Lifelink));
    turn(&mut g, DayNight::Day);
    let host = on(&g).expect("attached as it transforms");
    assert_ne!(host, 0);
    let before = life(&g, host);
    upkeep(&mut g, host);
    assert_eq!((life(&g, host), life(&g, 0)), (before - 1, 21));
}
