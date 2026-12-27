//! CR 118.9 / 601.2b — what a card lets its caster pay besides or instead of its mana cost doesn't ask which zone it is cast
//! from: kicker, buyback, overload, convoke, evoke … under every permission that has the mana cost paid.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction as A, Target};
use crabomination::game::{GameState, drain_stack};

struct Board {
    mine: Vec<CardId>,
    bear: CardId,
    rock: CardId,
}

type Way = fn(CardId, &Board) -> A;

fn ways() -> Vec<(&'static str, fn() -> CardDefinition, Way)> {
    vec![
        ("kicker", catalog::burst_lightning, |card_id, _| A::CastSpellKicked { card_id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }),
        ("multikicker", catalog::everflowing_chalice, |card_id, _| A::CastSpellMultikicked { card_id, times: 2, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("buyback", catalog::capsize, |card_id, b| A::CastSpellBuyback { card_id, target: Some(perm(b.bear)), additional_targets: vec![], mode: None, x_value: None }),
        ("entwine", catalog::tooth_and_nail, |card_id, _| A::CastSpellEntwine { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("overload", catalog::cyclonic_rift, |card_id, _| A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("evoke", catalog::mulldrifter, |card_id, _| A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("dash", catalog::goblin_heelcutter, |card_id, _| A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("convoke", catalog::stoke_the_flames, |card_id, b| A::CastSpellConvoke { card_id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None, convoke_creatures: b.mine[..2].to_vec() }),
        ("casualty", catalog::rob_the_archives, |card_id, b| A::CastSpellCasualty { card_id, sacrifice: b.mine[0], target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("bargain", catalog::torch_the_tower, |card_id, b| A::CastSpellBargain { card_id, sacrifice: Some(b.mine[2]), target: Some(perm(b.bear)), additional_targets: vec![], mode: None, x_value: None }),
        ("replicate", catalog::shattering_spree, |card_id, b| A::CastSpellReplicate { card_id, times: 1, target: Some(perm(b.rock)), additional_targets: vec![], mode: None, x_value: None }),
        ("spree", catalog::final_showdown, |card_id, _| A::CastSpellSpree { card_id, spree_modes: vec![0], target: None, additional_targets: vec![], x_value: None }),
        ("bestow", catalog::boon_satyr, |card_id, b| A::CastBestow { card_id, target: Some(perm(b.mine[0])), additional_targets: vec![], mode: None, x_value: None }),
        ("prototype", catalog::phyrexian_fleshgorger, |card_id, _| A::CastPrototype { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        ("fuse", catalog::wear_tear, |card_id, b| A::CastSplitFused { card_id, target: Some(perm(b.rock)), additional_targets: vec![], mode: None, x_value: None }),
        ("door", catalog::bottomless_pool_locker_room, |card_id, _| A::CastRoomDoor { card_id, right: true }),
        ("morph", catalog::exalted_angel, |card_id, _| A::CastFaceDown { card_id }),
        ("mutate", catalog::gemrazer, |card_id, b| A::CastMutate { card_id, target: b.mine[0], on_top: true, x_value: None }),
    ]
}

type Place = fn(&mut GameState, CardDefinition) -> CardId;

fn places() -> Vec<(&'static str, Place)> {
    vec![
        ("exile", |g, def| lent(g, def, true, false)),
        ("Yawgmoth's Will", |g, def| {
            let id = bury(g, 0, def);
            super::cmdr_kit::cast(g, catalog::yawgmoths_will(), &[]);
            id
        }),
        ("Kess", |g, def| {
            ready(g, 0, catalog::kess_dissident_mage());
            bury(g, 0, def)
        }),
        ("Muldrotha", |g, def| {
            ready(g, 0, catalog::muldrotha_the_gravetide());
            bury(g, 0, def)
        }),
        ("Future Sight", |g, def| {
            ready(g, 0, catalog::future_sight());
            super::cmdr_kit::on_top(g, 0, def)
        }),
    ]
}

fn table() -> (GameState, Board) {
    let mut g = pod(2);
    let mine = [catalog::grizzly_bears(), catalog::ornithopter(), catalog::ornithopter()].map(|d| ready(&mut g, 0, d)).to_vec();
    let b = Board { mine, bear: ready(&mut g, 1, catalog::grizzly_bears()), rock: ready(&mut g, 1, catalog::arcane_signet()) };
    (g, b)
}

/// The mana it took, the damage it did, and who is there afterwards.
fn outcome(g: &mut GameState, action: A) -> Result<(u32, i32, Vec<String>), String> {
    flood(g, 0);
    let (mana, life) = (g.players[0].mana_pool.floating(), g.players[1].life);
    g.perform_action(action).map_err(|e| format!("{e:?}"))?;
    let spent = mana - g.players[0].mana_pool.floating();
    drain_stack(g);
    let lenders = ["Kess, Dissident Mage", "Muldrotha, the Gravetide", "Future Sight"];
    let there = g.battlefield.iter().map(|c| c.definition.name).filter(|n| !lenders.contains(n));
    let mut there: Vec<String> = there.map(String::from).collect();
    there.sort();
    Ok((spent, life - g.players[1].life, there))
}

#[test]
fn every_payment_from_every_zone() {
    let mut wrong = Vec::new();
    for (how, def, way) in ways() {
        let (mut g, b) = table();
        let id = hand(&mut g, 0, def());
        let from_hand = outcome(&mut g, way(id, &b)).unwrap_or_else(|e| panic!("{how}: {e}"));
        for (place, put) in places() {
            let spell = def().is_instant() || def().is_sorcery();
            if place == "Kess" && !spell || place == "Muldrotha" && spell {
                continue;
            }
            let (mut g, b) = table();
            let id = put(&mut g, def());
            let got = outcome(&mut g, way(id, &b));
            if got.as_ref() != Ok(&from_hand) {
                wrong.push(format!("{place:16} {how:12} {got:?}, from the hand {from_hand:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn lent(g: &mut GameState, def: CardDefinition, own_cost: bool, any_color: bool) -> CardId {
    let id = g.add_card_to_exile(0, def);
    let lend = Effect::GrantMayPlay {
        what: Selector::Target(0),
        duration: crabomination::card::MayPlayDuration::EndOfThisTurn,
        to_owner: false,
        exile_after: false,
        pay_own_cost: own_cost,
        any_color,
    };
    g.resolve_effect(&lend, &crabomination::game::effects::EffectContext::for_ability(id, 0, Some(perm(id)))).unwrap();
    id
}

/// CR 118.9a / 118.9d — "without paying its mana cost" is an alternative cost: no other goes with it, and a kicker is still
/// owed.
#[test]
fn a_free_cast_may_be_kicked_and_not_overloaded() {
    let run = |def: fn() -> CardDefinition, how: &str| {
        let (mut g, b) = table();
        let id = lent(&mut g, def(), false, false);
        let way = ways().into_iter().find(|w| w.0 == how).unwrap().2;
        outcome(&mut g, way(id, &b)).map(|(mana, harm, _)| (mana, harm))
    };
    assert_eq!(run(catalog::burst_lightning, "kicker"), Ok((4, 4)));
    assert_eq!(run(catalog::capsize, "buyback"), Ok((3, 0)));
    assert_eq!(run(catalog::shattering_spree, "replicate"), Ok((1, 0)));
    for (def, how) in [
        (catalog::cyclonic_rift as fn() -> CardDefinition, "overload"),
        (catalog::mulldrifter, "evoke"),
        (catalog::boon_satyr, "bestow"),
        (catalog::exalted_angel, "morph"),
        (catalog::gemrazer, "mutate"),
    ] {
        assert!(run(def, how).is_err(), "{how}");
    }
}

/// CR 601.3e — the permission is asked about the spell it is: face down it is a creature, bestowed it isn't.
#[test]
fn a_permission_sees_the_spell_as_it_is_cast() {
    let way = |how: &str| ways().into_iter().find(|w| w.0 == how).unwrap().2;
    let under = |lender: CardDefinition, def: CardDefinition, how: &str| {
        let (mut g, b) = table();
        ready(&mut g, 0, lender);
        let id = bury(&mut g, 0, def);
        outcome(&mut g, way(how)(id, &b)).is_ok()
    };
    // Karador: "one creature spell".
    assert!(under(catalog::karador_ghost_chieftain(), catalog::exalted_angel(), "morph"));
    assert!(under(catalog::karador_ghost_chieftain(), catalog::mulldrifter(), "evoke"));
    assert!(!under(catalog::karador_ghost_chieftain(), catalog::boon_satyr(), "bestow"));
    // Lurrus: "a permanent spell with mana value 2 or less" (a prototype's is its own).
    assert!(!under(catalog::lurrus_of_the_dream_den(), catalog::phyrexian_fleshgorger(), "prototype"));
}

/// Kess exiles what she lent, once a turn; Muldrotha is spent by the type the spell is.
#[test]
fn a_lender_is_spent_by_a_kicked_spell_too() {
    let (mut g, _) = table();
    ready(&mut g, 0, catalog::kess_dissident_mage());
    let [first, second] = [0, 1].map(|_| bury(&mut g, 0, catalog::burst_lightning()));
    let kicked = |card_id| A::CastSpellKicked { card_id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(outcome(&mut g, kicked(first)).is_ok());
    assert!(g.exile.iter().any(|c| c.id == first));
    assert!(outcome(&mut g, kicked(second)).is_err());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == second));
    let (mut g, _) = table();
    ready(&mut g, 0, catalog::muldrotha_the_gravetide());
    let [first, second] = [0, 1].map(|_| bury(&mut g, 0, catalog::mulldrifter()));
    let evoked = |card_id| A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(outcome(&mut g, evoked(first)).is_ok());
    assert!(outcome(&mut g, evoked(second)).is_err(), "one creature spell a turn");
}
