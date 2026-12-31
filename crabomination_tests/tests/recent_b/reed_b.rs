//! Comprehensive Rules subrules no test had named, continued: turning things up, timing in combat, more than one defender.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn pay(g: &mut GameState, colors: &[Color], generic: u32) {
    g.players[0].mana_pool.empty();
    for c in colors {
        g.players[0].mana_pool.add(*c, 1);
    }
    g.players[0].mana_pool.add_colorless(generic);
}

fn turn_up(g: &mut GameState, id: CardId) -> bool {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::TurnFaceUp { card_id: id }).is_ok()
}

/// CR 307.5a — "any time a sorcery couldn't have been cast" is what was so as it was cast.
#[test]
fn cr_307_5a_thorns_out_of_time() {
    for in_response in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if in_response {
            announce(&mut g, 0, catalog::shock(), &[face(1)]);
        }
        let thorns = cast(&mut g, catalog::armor_of_thorns(), &[perm(bear)]);
        settle(&mut g);
        assert!(on_board(&g, thorns));
        until(&mut g, 1, TurnStep::PreCombatMain);
        assert_eq!(on_board(&g, thorns), !in_response);
    }
}

/// CR 506.8e — "only before the combat damage step" of a combat with no attackers ends with that combat.
#[test]
fn cr_506_8e_no_berserk_after_combat() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(may_cast(&g, 0, catalog::berserk(), &[perm(bear)]));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert!(!may_cast(&g, 0, catalog::berserk(), &[perm(bear)]));
    assert!(!may_cast(&g, 0, catalog::rapid_fire(), &[perm(bear)]));
}

/// CR 614.1e — "as this is turned face up" happens as it turns: nobody gets to respond to a 0/0.
#[test]
fn cr_614_1e_a_hydra_unhooded() {
    let mut g = pod(2);
    flood(&mut g, 0);
    let hydra = hand(&mut g, 0, catalog::hooded_hydra());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFaceDown { card_id: hydra }).unwrap();
    drain_stack(&mut g);
    flood(&mut g, 0);
    assert!(turn_up(&mut g, hydra));
    assert!(g.stack.is_empty());
    assert_eq!((count(&g, hydra, PLUS), pt(&g, hydra)), (5, (5, 5)));
}

/// CR 701.40c-d, 701.58c-d — a manifested or cloaked card with morph or disguise turns up for that cost too.
#[test]
fn cr_701_58c_an_angel_under_a_cloak() {
    // Exalted Angel: {4}{W}{W}, morph {2}{W}{W}. Defenestrated Phantom: {4}{W}{W}, disguise {4}{W}.
    for (def, white, generic) in [(catalog::exalted_angel as Card, 2, 2), (catalog::defenestrated_phantom, 1, 4)] {
        for cloaked in [false, true] {
            let mut g = pod(2);
            let card = on_top(&mut g, 0, def());
            if cloaked {
                cast(&mut g, catalog::cryptic_coat(), &[]);
            } else {
                cast(&mut g, catalog::soul_summons(), &[]);
            }
            settle(&mut g);
            assert!(g.battlefield_find(card).unwrap().face_down);
            pay(&mut g, &vec![Color::White; white], generic - 1);
            assert!(!turn_up(&mut g, card), "{} short", def().name);
            pay(&mut g, &vec![Color::White; white], generic);
            assert!(turn_up(&mut g, card), "{} {cloaked}", def().name);
            assert_eq!(name(&g, card), def().name);
        }
    }
}

/// CR 702.33f — "kicked with its {W} kicker" is about that one.
#[test]
fn cr_702_33f_a_battlemage_kicked_once() {
    for (kickers, gained, killed) in [(vec![0], 3, false), (vec![1], 0, true), (vec![0, 1], 3, true)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        flood(&mut g, 0);
        let mage = hand(&mut g, 0, catalog::stormscape_battlemage());
        let was = life(&g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellKickers { card_id: mage, kickers: kickers.clone(), target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(act).unwrap();
        drain_stack(&mut g);
        settle(&mut g);
        assert_eq!((life(&g, 0) - was, !on_board(&g, bear)), (gained, killed), "{kickers:?}");
    }
}

/// CR 702.47d — a spell whose one target came with a splice doesn't resolve without it.
#[test]
fn cr_702_47d_a_ritual_with_a_ray_in_it() {
    for gone in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let ritual = hand(&mut g, 0, catalog::desperate_ritual());
        let ray = hand(&mut g, 0, catalog::glacial_ray());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellSpliced {
            card_id: ritual,
            splice_cards: vec![ray],
            target: None,
            additional_targets: vec![perm(bear)],
            mode: None,
            x_value: None,
        };
        g.perform_action(act).unwrap();
        if gone {
            g.remove_from_battlefield_to_exile(bear);
        }
        g.players[0].mana_pool.empty();
        drain_stack(&mut g);
        assert_eq!(g.players[0].mana_pool.amount(Color::Red), if gone { 0 } else { 3 });
        assert!(!on_board(&g, bear));
    }
}

/// CR 709.5b — both halves of a Room are copied, and neither is unlocked by it.
#[test]
fn cr_709_5b_a_room_copied() {
    let mut g = pod(2);
    let room = hand(&mut g, 0, catalog::glassworks_shattered_yard());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastRoomDoor { card_id: room, right: false }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(room).unwrap().unlocked_doors, 1);
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), room);
    assert_eq!(g.battlefield_find(copy).unwrap().unlocked_doors, 0);
}

/// CR 702.113b — a spell with awaken has the land for a target only for its awaken cost.
#[test]
fn cr_702_113b_not_awakened() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::clutch_of_currents(), &[perm(bear)]);
    assert!(in_hand(&g, 1, bear));
}

/// CR 732.1a — day from neither is no "night becomes day".
#[test]
fn cr_732_1a_the_first_dawn() {
    let mut g = pod(2);
    let sage = ready(&mut g, 0, catalog::firmament_sage());
    assert!(g.day_night.is_none());
    resolve(&mut g, &Effect::BecomeDay, sage, 0);
    assert_eq!(cards(&g, 0), 0);
    // A turn with no spells: night falls.
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(cards(&g, 0) >= 1);
}

/// CR 802.2a — "defending player" is the one that creature attacks.
#[test]
fn cr_802_2a_a_wraith_in_one_swamp() {
    for (whom, blockable) in [(1, false), (2, true)] {
        let mut g = pod(3);
        let wraith = ready(&mut g, 0, catalog::dirtwater_wraith());
        ready(&mut g, 1, catalog::swamp());
        let wall = ready(&mut g, whom, catalog::wall_of_omens());
        assert!(attack(&mut g, wraith, whom));
        assert_eq!(block(&mut g, &[(wall, wraith)]), blockable, "seat {whom}");
    }
}

/// CR 310.9c — a battle's protector blocks for it, and nobody else does.
#[test]
fn cr_310_9c_the_protector_blocks() {
    for (who, ok) in [(1, true), (2, false)] {
        let mut g = pod(3);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let siege = enters(&mut g, 0, catalog::invasion_of_zendikar());
        let guard = g.battlefield_find(siege).unwrap().protected_by;
        assert!(guard.is_some());
        g.battlefield_find_mut(siege).unwrap().protected_by = Some(1);
        let wall = ready(&mut g, who, catalog::wall_of_omens());
        assert!(swing_at(&mut g, bear, crabomination::game::types::AttackTarget::Battle(siege)));
        assert_eq!(block(&mut g, &[(wall, bear)]), ok, "seat {who}");
    }
}

/// CR 701.50d — connive 2: two drawn, two discarded, a counter for each that wasn't a land.
#[test]
fn cr_701_50d_connive_two() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let deck = [on_top(&mut g, 0, catalog::forest()), on_top(&mut g, 0, catalog::shock())];
    script(&mut g, [DecisionAnswer::Discard(deck.to_vec())]);
    resolve(&mut g, &Effect::Connive { what: Selector::This, amount: Value::Const(2) }, bear, 0);
    settle(&mut g);
    assert_eq!((count(&g, bear, PLUS), g.players[0].graveyard.len(), cards(&g, 0)), (1, 2, 0));
}

/// CR 702.26k — a phased-out permanent leaves with its owner, and nothing hears it go.
#[test]
fn cr_702_26k_gone_while_away() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::blood_artist());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    resolve(&mut g, &Effect::PhaseOut { what: Selector::This, until_source_leaves: false }, bear, 1);
    let was = life(&g, 0);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::Concede).unwrap();
    settle(&mut g);
    assert!(g.find_card_anywhere(bear).is_none());
    assert_eq!(life(&g, 0), was);
}

/// CR 713.8e — a melded permanent that dies is one creature that died, and two cards.
#[test]
fn cr_713_8e_one_host_of_two() {
    let mut g = pod(2);
    let (rats, other) = (ready(&mut g, 0, catalog::graf_rats()), ready(&mut g, 0, catalog::midnight_scavengers()));
    begin(&mut g, 0, TurnStep::BeginCombat);
    settle(&mut g);
    let host = of_name(&g, "Chittering Host");
    assert_eq!(host.len(), 1);
    ready(&mut g, 0, catalog::blood_artist());
    script(&mut g, [DecisionAnswer::Target(face(1)), DecisionAnswer::Target(face(1))]);
    let was = life(&g, 1);
    destroy(&mut g, host[0]);
    assert_eq!(was - life(&g, 1), 1);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| [rats, other].contains(&c.id) || c.definition.name != "").count(), 2);
}

/// CR 707.2b — a copy keeps what it copied when that becomes something else.
#[test]
fn cr_707_2b_a_clone_of_what_was() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::craw_wurm()));
    let clone = cast_copy(&mut g, catalog::clone_card(), bear);
    let turn = Effect::BecomeCopyOf {
        what: Selector::This,
        source: Selector::ExactObjects(vec![wurm]),
        extra_creature_types: vec![],
        keep_own_triggered: false,
        keep_own_activated: false,
        keep_name: false,
    };
    resolve(&mut g, &turn, bear, 0);
    assert_eq!((name(&g, bear), name(&g, clone)), ("Craw Wurm", "Grizzly Bears"));
}

/// CR 701.17d — a replacement that mills more, asked about "the milled card", answers with all of them.
#[test]
fn cr_701_17d_more_than_one_milled() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bruvac_the_grandiloquent());
    let had = g.players[1].library.len();
    resolve(&mut g, &Effect::Mill { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE }, CardId(0), 0);
    assert_eq!(had - g.players[1].library.len(), 2);
}

/// CR 702.14d — landwalk stops no landwalk: a Wraith with swampwalk can't block one.
#[test]
fn cr_702_14d_landwalks_dont_cancel() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::dirtwater_wraith()), ready(&mut g, 1, catalog::dirtwater_wraith()));
    ready(&mut g, 1, catalog::swamp());
    ready(&mut g, 0, catalog::swamp());
    assert!(attack(&mut g, a, 1));
    assert!(!block(&mut g, &[(b, a)]));
}

/// CR 903.3e — "your commander" is seen as it is, wherever it is: a bigger one on the battlefield.
#[test]
fn cr_903_3e_the_commander_as_it_is() {
    let mut g = pod(2);
    let hound = g.players[0].commanders[0];
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromCommandZone { card_id: hound, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None })
        .unwrap();
    drain_stack(&mut g);
    plus(&mut g, hound, 3);
    assert_eq!(pt(&g, hound), (5, 5));
    assert!(!has(&g, hound, Keyword::Flying));
}
