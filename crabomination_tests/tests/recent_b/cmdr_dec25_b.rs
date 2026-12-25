//! The unseated catalog against each card's own rulings (two-hundred-twenty-fifth).

use crabomination::card::{CardDefinition, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// Seat 1 puts `def` on the stack and leaves it there.
fn their_spell(g: &mut GameState, def: CardDefinition) -> crabomination::card::CardId {
    let id = hand(g, 1, def);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    flood(g, 1);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    id
}

/// CR 701.21a — a player can sacrifice only what they control: a source stolen in response stays.
#[test]
fn cr_701_21a_a_stolen_source_is_not_sacrificed() {
    for stolen in [false, true] {
        let mut g = pod(2);
        let it = ready(&mut g, 0, bear());
        g.battlefield_find_mut(it).unwrap().controller = stolen as usize;
        resolve(&mut g, &Effect::SacrificeSource, it, 0);
        assert_eq!(on_board(&g, it), stolen);
    }
}

/// CR 613.11 — maximum-hand-size effects apply in timestamp order.
#[test]
fn cr_613_11_hand_size_effects_go_in_timestamp_order() {
    let size = |defs: [CardDefinition; 2]| {
        let mut g = pod(2);
        for d in defs {
            ready(&mut g, 0, d);
        }
        g.effective_max_hand_size(0)
    };
    assert_eq!(size([catalog::spellbook(), catalog::null_profusion()]), Some(2));
    assert_eq!(size([catalog::null_profusion(), catalog::spellbook()]), None);
    // "Increased by one" counts only what was set before it.
    assert_eq!(size([catalog::null_profusion(), catalog::minamo_scrollkeeper()]), Some(3));
    assert_eq!(size([catalog::minamo_scrollkeeper(), catalog::null_profusion()]), Some(2));
}

/// "Can't be countered" keeps the spell, and saves none of its namesakes (Counterbore, Quash);
/// Ashiok's Erasure exiles, and never counters.
#[test]
fn an_uncounterable_spell_still_loses_its_namesakes() {
    let mut g = pod(2);
    let kept = hand(&mut g, 1, catalog::carnage_tyrant());
    let buried = bury(&mut g, 1, catalog::carnage_tyrant());
    let spell = their_spell(&mut g, catalog::carnage_tyrant());
    let in_hand = cards(&g, 1);
    cast(&mut g, catalog::counterbore(), &[perm(spell)]);
    assert!(on_board(&g, spell));
    assert!(exiled(&g, kept) && exiled(&g, buried));
    assert_eq!(cards(&g, 1), in_hand - 1, "no card back for it");

    let mut g = pod(2);
    let spell = their_spell(&mut g, catalog::carnage_tyrant());
    hand(&mut g, 0, bear());
    cast(&mut g, catalog::ashioks_erasure(), &[perm(spell)]);
    assert!(exiled(&g, spell));
}

/// Test of Talents does pay the hand back.
#[test]
fn test_of_talents_draws_for_the_hand() {
    let mut g = pod(2);
    let kept = hand(&mut g, 1, catalog::divination());
    let spell = their_spell(&mut g, catalog::divination());
    let in_hand = cards(&g, 1);
    cast(&mut g, catalog::test_of_talents(), &[perm(spell)]);
    assert!(exiled(&g, kept));
    assert_eq!(cards(&g, 1), in_hand);
}

/// Angel of Grace holds a life total up; it doesn't keep anyone from losing.
#[test]
fn angel_of_grace_is_only_a_floor() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::angel_of_grace());
    assert!(g.players[0].damage_floor_this_turn);
    g.players[0].poison_counters = 10;
    g.check_state_based_actions();
    assert!(!g.players[0].is_alive());
}

/// "Can't block this turn" for a player's creatures reaches the ones that come later (Ember Gale).
#[test]
fn ember_gale_reaches_later_arrivals() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, bear());
    cast(&mut g, catalog::ember_gale(), &[Target::Player(1)]);
    let late = ready(&mut g, 1, bear());
    assert!(attack(&mut g, mine, 1));
    assert!(!block(&mut g, &[(late, mine)]));
}

/// The bloodlord looks at the other creature as blocks are declared.
#[test]
fn arrogant_bloodlord_reads_power_at_the_block() {
    for power in [1, 2] {
        let mut g = pod(2);
        let mut small = bear();
        small.power = power;
        small.toughness = 9;
        let foe = ready(&mut g, 1, small);
        let lord = ready(&mut g, 0, catalog::arrogant_bloodlord());
        g.active_player_idx = 1;
        assert!(attack(&mut g, foe, 0));
        assert!(block(&mut g, &[(lord, foe)]));
        combat(&mut g);
        begin(&mut g, 1, TurnStep::EndCombat);
        drain_stack(&mut g);
        assert_eq!(on_board(&g, lord), power == 2);
    }
}

/// Both colors spent is one gain of twice X, not two.
#[test]
fn dawnglow_infusion_is_one_gain() {
    let mut g = pod(2);
    let mate = ready(&mut g, 0, catalog::ajanis_pridemate());
    let spell = hand(&mut g, 0, catalog::dawnglow_infusion());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: Some(2) })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 24);
    assert_eq!(count(&g, mate, CounterType::PlusOnePlusOne), 1);
}

/// "Gets +X/+0, where X is its power": a negative power adds nothing.
#[test]
fn feral_animist_never_shrinks_itself() {
    let mut g = pod(2);
    let it = ready(&mut g, 0, catalog::feral_animist());
    g.battlefield_find_mut(it).unwrap().power_bonus = -5;
    flood(&mut g, 0);
    assert!(activate(&mut g, it, 0, &[]));
    assert_eq!(pt(&g, it).0, -3);
}

/// "The damage already dealt to it this turn", healed or not.
#[test]
fn whipkeeper_counts_the_turns_damage() {
    let mut g = pod(2);
    let keeper = ready(&mut g, 0, catalog::whipkeeper());
    let spider = ready(&mut g, 1, catalog::giant_spider());
    let hurt = g.battlefield_find_mut(spider).unwrap();
    hurt.damage = 0;
    hurt.damage_dealt_to_this_turn = 3;
    assert!(activate(&mut g, keeper, 0, &[perm(spider)]));
    assert_eq!(g.battlefield_find(spider).unwrap().damage, 3);
}

/// Pyretic Rebirth's card gone in response: no mana value, no damage.
#[test]
fn pyretic_rebirth_needs_its_card() {
    for gone in [false, true] {
        let mut g = pod(2);
        let card = bury(&mut g, 0, bear());
        let foe = ready(&mut g, 1, bear());
        let spell = hand(&mut g, 0, catalog::pyretic_rebirth());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(perm(card)),
            additional_targets: vec![perm(foe)],
            mode: None,
            x_value: None,
        })
        .unwrap();
        if gone {
            g.players[0].graveyard.retain(|c| c.id != card);
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, foe), gone);
        assert_eq!(in_hand(&g, 0, card), !gone);
    }
}

/// CR 601.2c — Memory's Journey targets the player, and the cards are in that player's graveyard.
#[test]
fn memorys_journey_targets_a_player_and_their_cards() {
    let mut g = pod(2);
    let theirs = bury(&mut g, 1, bear());
    let mine = bury(&mut g, 0, bear());
    assert!(!legal(&g, catalog::memorys_journey(), &[Target::Player(1), perm(mine)]));
    assert!(legal(&g, catalog::memorys_journey(), &[Target::Player(1)]), "up to three");
    cast(&mut g, catalog::memorys_journey(), &[Target::Player(1), perm(theirs)]);
    assert!(g.players[1].library.iter().any(|c| c.id == theirs));
    assert!(in_graveyard(&g, 0, mine));
}

/// "If you don't" is a card left behind by choice as well.
#[test]
fn tomakul_scrapsmith_grows_when_the_artifact_stays() {
    for take in [true, false] {
        let mut g = pod(2);
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let rock = on_top(&mut g, 0, catalog::sol_ring());
        script(&mut g, [DecisionAnswer::Cards(if take { vec![rock] } else { vec![] })]);
        let smith = enters(&mut g, 0, catalog::tomakul_scrapsmith());
        assert_eq!(in_hand(&g, 0, rock), take);
        assert_eq!(count(&g, smith, CounterType::PlusOnePlusOne), !take as u32);
    }
}

/// CR 603.4 — "if this has loyalty counters on it" is asked again as the trigger resolves.
#[test]
fn cr_603_4_an_event_triggers_if_is_asked_twice() {
    let mut g = pod(2);
    let gremlin = ready(&mut g, 0, catalog::gatewatch_beacon());
    let t = &g.battlefield_find(gremlin).unwrap().definition.triggered_abilities[0];
    let Effect::If { cond, .. } = &t.effect else { panic!("no second check") };
    assert!(!format!("{cond:?}").contains("TriggerSource"), "the event itself isn't asked again");
}

/// CR 614.9 — with its new recipient gone, a redirection shield lets the damage through.
#[test]
fn harms_way_needs_somewhere_to_send_it() {
    for gone in [false, true] {
        let mut g = pod(2);
        let shooter = ready(&mut g, 1, catalog::prodigal_sorcerer());
        let foe = ready(&mut g, 1, bear());
        script(&mut g, [DecisionAnswer::Target(perm(shooter))]);
        cast(&mut g, catalog::harms_way(), &[perm(foe)]);
        if gone {
            destroy(&mut g, foe);
        }
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::ActivateAbility {
            card_id: shooter,
            ability_index: 0,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!(life(&g, 0), if gone { 19 } else { 20 });
    }
}

/// Unattached to pay for it, the Equipment is still the one the ability means: Shuriken goes to the
/// target's controller unless a Ninja threw it.
#[test]
fn shuriken_changes_hands_once_thrown() {
    let mut g = pod(2);
    let thrower = ready(&mut g, 0, bear());
    let star = ready(&mut g, 0, catalog::shuriken());
    g.battlefield_find_mut(star).unwrap().attached_to = Some(thrower);
    let foe = ready(&mut g, 1, catalog::giant_spider());
    assert!(activate(&mut g, thrower, 0, &[perm(foe)]));
    let star = g.battlefield_find(star).unwrap();
    assert_eq!((star.attached_to, star.controller), (None, 1));
}

/// Time Spiral untaps "up to six lands", anyone's: a bot leaves an opponent's tapped, a person may not.
#[test]
fn time_spiral_untaps_your_own_unless_you_say() {
    for person in [false, true] {
        let mut g = pod(2);
        let theirs = ready(&mut g, 1, catalog::island());
        let mine = ready(&mut g, 0, catalog::island());
        for id in [theirs, mine] {
            g.battlefield_find_mut(id).unwrap().tapped = true;
        }
        for seat in 0..2 {
            for _ in 0..8 {
                on_top(&mut g, seat, bear());
            }
        }
        if person {
            g.players[0].wants_ui = true;
            g.players[0].manual_mana = true;
        }
        let spell = hand(&mut g, 0, catalog::time_spiral());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        while g.pending_decision.is_none() && !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.pending_decision.is_some(), person);
        if person {
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(vec![theirs]))).unwrap();
        }
        assert_eq!((tapped(&g, theirs), tapped(&g, mine)), (!person, person));
    }
}
