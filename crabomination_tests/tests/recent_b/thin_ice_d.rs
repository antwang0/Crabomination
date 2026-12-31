//! Every way a permanent becomes tapped, or untapped, is heard, once each (CR 701.26, 603.2f).

use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::card::CardId;

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(action).unwrap_or_else(|e| panic!("{e:?}"));
    drain_stack(g);
}

type Way = (&'static str, fn(&mut GameState, CardId));

fn ways_to_tap() -> Vec<Way> {
    vec![
        ("attacks", |g, id| assert!(attack(g, id, 1))),
        ("its own {T}", |g, id| {
            let it = bury(g, 1, catalog::opt());
            assert!(activate(g, id, 0, &[perm(it)]));
        }),
        ("an effect", |g, id| {
            cast_by(g, 1, catalog::frost_breath(), &[perm(id)]);
        }),
        ("Springleaf Drum", |g, _| {
            let drum = ready(g, 0, catalog::springleaf_drum());
            assert!(activate(g, drum, 0, &[]));
        }),
        ("Opposition", |g, _| {
            let it = ready(g, 0, catalog::opposition());
            let theirs = ready(g, 1, catalog::forest());
            assert!(activate(g, it, 0, &[perm(theirs)]));
        }),
        ("crews", |g, id| {
            let vehicle = ready(g, 0, catalog::smugglers_copter());
            act(g, GameAction::Crew { vehicle, crew_creatures: vec![id] });
        }),
        ("saddles", |g, id| {
            let mount = ready(g, 0, catalog::bridled_bighorn());
            act(g, GameAction::Saddle { mount, creatures: vec![id] });
        }),
        ("convokes", |g, id| {
            let card_id = hand(g, 0, catalog::siege_wurm());
            let cast = GameAction::CastSpellConvoke { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, convoke_creatures: vec![id] };
            act(g, cast);
        }),
        ("Cryptolith Rite", |g, id| {
            ready(g, 0, catalog::cryptolith_rite());
            // After its printed ability.
            script(g, [DecisionAnswer::Color(crabomination::mana::Color::Green)]);
            assert!(activate(g, id, 1, &[]));
        }),
        ("enlisted", |g, id| {
            let berserker = ready(g, 0, catalog::balduvian_berserker());
            script(g, [yes(), DecisionAnswer::Cards(vec![id])]);
            assert!(attack(g, berserker, 1));
        }),
        ("harmonizes", |g, id| {
            let card_id = bury(g, 0, catalog::channeled_dragonfire());
            let cast = GameAction::CastHarmonize { card_id, tap_creature: Some(id), target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
            act(g, cast);
        }),
        ("conspires", |g, id| {
            let other = ready(g, 0, catalog::raging_goblin());
            // A colorless Companion shares no color: painted red.
            g.battlefield_find_mut(id).unwrap().definition_make_mut().color_indicator = vec![crabomination::mana::Color::Red];
            let card_id = hand(g, 0, catalog::burn_trail());
            let cast = GameAction::CastSpellConspire { card_id, conspire_creatures: [other, id], target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
            act(g, cast);
        }),
        ("stationed", |g, _| {
            let ship = ready(g, 0, catalog::uthros_research_craft());
            assert!(activate(g, ship, 0, &[]));
        }),
        ("waterbends", |g, id| {
            let ice = ready(g, 0, catalog::aangs_iceberg());
            let bend = GameAction::ActivateAbilityWaterbend { card_id: ice, ability_index: 0, target: None, additional_targets: vec![], x_value: None, helpers: vec![id] };
            act(g, bend);
        }),
    ]
}

#[test]
fn cr_701_26_every_way_to_become_tapped() {
    let mut wrong = vec![];
    for (how, way) in ways_to_tap() {
        let mut g = pod(2);
        let dog = ready(&mut g, 0, catalog::chrome_companion());
        let was = life(&g, 0);
        way(&mut g, dog);
        let gained = life(&g, 0) - was;
        if !tapped(&g, dog) || gained != 1 {
            wrong.push(format!("{how}: tapped {}, heard {gained} times", tapped(&g, dog)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Its controller's untap step, an effect, and {Q}; not a stun counter that goes instead, nor one untapped already.
#[test]
fn cr_701_26_every_way_to_become_untapped() {
    let mut wrong = vec![];
    let ways: Vec<(&str, i32, fn(&mut GameState, CardId))> = vec![
        ("the untap step", 1, |g, _| until(g, 0, TurnStep::Upkeep)),
        ("Seedborn Muse", 1, |g, _| {
            ready(g, 0, catalog::seedborn_muse());
            until(g, 1, TurnStep::Upkeep);
        }),
        ("an effect", 1, |g, id| {
            cast(g, catalog::twiddle(), &[perm(id)]);
        }),
        ("a stun counter", 0, |g, id| {
            put(g, id, crabomination::card::CounterType::Stun, 1);
            until(g, 0, TurnStep::Upkeep);
        }),
        ("untapped already", 0, |g, id| {
            g.battlefield_find_mut(id).unwrap().tapped = false;
            ready(g, 0, catalog::seedborn_muse());
            until(g, 1, TurnStep::Upkeep);
        }),
        ("Aurelia's attack", 1, |g, _| {
            let it = ready(g, 0, catalog::aurelia_the_warleader());
            g.step = TurnStep::DeclareAttackers;
            g.priority.player_with_priority = 0;
            g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: it, target: AttackTarget::Player(1) }])).unwrap();
            drain_stack(g);
        }),
    ];
    for (how, times, way) in ways {
        let mut g = pod(2);
        g.active_player_idx = usize::from(matches!(how, "the untap step" | "a stun counter"));
        let sage = ready(&mut g, 0, catalog::hollowsage());
        g.battlefield_find_mut(sage).unwrap().tapped = true;
        hand(&mut g, 1, catalog::forest());
        let had = g.players[1].graveyard.len();
        script(&mut g, vec![yes()]);
        way(&mut g, sage);
        let heard = g.players[1].graveyard.len() as i32 - had as i32;
        if heard != times {
            wrong.push(format!("{how}: heard {heard} times, {}", asked(&g)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
