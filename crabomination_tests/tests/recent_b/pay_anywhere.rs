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

/// CR 601.3e / 702.85a / 715.3a — a card cast for free is cast by any of its faces the effect allows.
#[test]
fn a_cascade_may_be_the_other_half() {
    use crabomination::decision::{Decision, DecisionAnswer};
    // Seat 0, a person, casts a Bloodbraid Elf (4) or discovers into `top`: what each question offered, answered `say`.
    let run = |caster: fn() -> CardDefinition, top: CardDefinition, say: &str| {
        let (mut g, _) = table();
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let id = g.add_card_to_library(0, top);
        let next = g.add_card_to_library(0, catalog::forest());
        g.players[0].library.retain(|c| c.id == id || c.id == next);
        g.players[0].library.sort_by_key(|c| c.id != id);
        flood(&mut g, 0);
        let mut offered = Vec::new();
        let card_id = hand(&mut g, 0, caster());
        g.perform_action(A::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        for _ in 0..40 {
            let Some(p) = g.pending_decision.clone() else {
                if g.stack.is_empty() {
                    break;
                }
                g.perform_action(A::PassPriority).unwrap();
                continue;
            };
            let answer = match &p.decision {
                Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
                Decision::ChooseOption { options, .. } => {
                    offered = options.clone();
                    DecisionAnswer::Amount(options.iter().position(|o| o == say).expect(say) as u32)
                }
                Decision::ChooseTarget { .. } => DecisionAnswer::Target(Target::Player(1)),
                d => panic!("{d:?}"),
            };
            g.perform_action(A::SubmitDecision(answer)).unwrap();
        }
        (g, id, offered)
    };
    let name = |g: &GameState, id| g.battlefield_find(id).map(|c| c.definition.name.to_string());
    // An Adventure: Stomp, and the Giant waits in exile.
    let (g, giant, offered) = run(catalog::bloodbraid_elf, catalog::bonecrusher_giant(), "Stomp");
    assert_eq!(offered, ["Bonecrusher Giant", "Stomp"]);
    assert_eq!(g.players[1].life, 18);
    assert!(g.exile.iter().any(|c| c.id == giant && c.on_adventure && c.definition.name == "Bonecrusher Giant"));
    let (g, giant, _) = run(catalog::bloodbraid_elf, catalog::bonecrusher_giant(), "Bonecrusher Giant");
    assert_eq!(name(&g, giant).as_deref(), Some("Bonecrusher Giant"));
    // Tibalt costs seven: more than the Elf, and more than discover 5.
    for caster in [catalog::bloodbraid_elf as fn() -> CardDefinition, catalog::trumpeting_carnosaur] {
        let (g, valki, offered) = run(caster, catalog::valki_god_of_lies(), "");
        assert!(offered.is_empty(), "{offered:?}");
        assert_eq!(name(&g, valki).as_deref(), Some("Valki, God of Lies"));
    }
    // The Bridge is five: discover 5 may be it, and it is that permanent.
    let (g, esika, _) = run(catalog::trumpeting_carnosaur, catalog::esika_god_of_the_tree(), "The Prismatic Bridge");
    assert_eq!(name(&g, esika).as_deref(), Some("The Prismatic Bridge"));
    // Either half of a split card, which is four in all (CR 709.4b).
    let (g, fire, offered) = run(catalog::trumpeting_carnosaur, catalog::fire_ice(), "Ice");
    assert_eq!(offered, ["Fire", "Ice"]);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == fire && c.definition.name == "Fire // Ice"));
    // A bot settles each face and takes one.
    let (mut g, _) = table();
    let esika = g.add_card_to_library(0, catalog::esika_god_of_the_tree());
    g.players[0].library.retain(|c| c.id == esika);
    g.players[0].wants_ui = true;
    announce(&mut g, 0, catalog::trumpeting_carnosaur(), &[]);
    let mut bot = crabomination::server::bot::HeuristicBot::new();
    for _ in 0..30 {
        let act = g.pending_decision.is_some().then(|| crabomination::server::bot::Bot::next_action(&mut bot, &g, 0)).flatten();
        g.perform_action(act.unwrap_or(A::PassPriority)).unwrap();
        if g.battlefield_find(esika).is_some() {
            break;
        }
    }
    assert!(g.battlefield_find(esika).is_some());
}

/// CR 601.3e — what "you may cast any number of [spells] from among them" allows is asked of the face.
#[test]
fn a_free_cast_is_any_face_its_effect_names() {
    use crabomination::card::{CardType, SelectionRequirement as R, Zone};
    use crabomination::decision::{Decision, DecisionAnswer};
    let faces = |def: CardDefinition, filter: Option<R>| {
        let (mut g, _) = table();
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        let id = g.add_card_to_exile(0, def);
        let source = ready(&mut g, 0, catalog::sol_ring());
        let etali = Effect::CastAnyOrderWithoutPaying {
            what: Selector::ExactObjects(vec![id]),
            source_zone: Zone::Exile,
            filter,
            cap: None,
            total_mana_value: None,
            exile_after: false,
        };
        // On the stack, as the trigger it is: its questions park there.
        g.push_stack(crabomination::game::types::TriggerPush::new(source, 0, etali).build());
        g.perform_action(A::PassPriority).unwrap();
        g.perform_action(A::PassPriority).unwrap();
        match &g.pending_decision.as_ref().expect("which card").decision {
            Decision::ChooseCards { .. } => {}
            d => panic!("{d:?}"),
        }
        g.perform_action(A::SubmitDecision(DecisionAnswer::Cards(vec![id]))).unwrap();
        match g.pending_decision.as_ref().map(|p| p.decision.clone()) {
            Some(Decision::ChooseOption { options, .. }) => options,
            _ => Vec::new(),
        }
    };
    assert_eq!(faces(catalog::brazen_borrower(), None), ["Brazen Borrower", "Petty Theft"]);
    assert!(faces(catalog::brazen_borrower(), Some(R::Creature)).is_empty(), "no instant");
    assert!(faces(catalog::fire_ice(), Some(R::HasCardType(CardType::Instant))).len() == 2);
}

/// CR 601.2c — a person names one target at a time: whichever way a spell of two is cast, the second is asked for, and what
/// was chosen for the cast is still so when it is. The client had sent slot 0 alone, and most of these went without.
#[test]
fn every_way_to_cast_asks_for_the_next_target() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::game::types::TurnStep;
    let (target, more, mode, x_value) = (|b: &Board| Some(perm(b.mine[0])), Vec::new, None, None);
    let prey = |g: &mut GameState| bury(g, 0, catalog::prey_upon());
    type Setup<'a> = &'a dyn Fn(&mut GameState) -> CardId;
    type Act<'a> = &'a dyn Fn(CardId, &Board) -> A;
    let cast: Act = &|card_id, b| A::CastSpell { card_id, target: target(b), additional_targets: more(), mode, x_value };
    let rows: [(&str, Setup, Act); 9] = [
        ("the hand", &|g| hand(g, 0, catalog::prey_upon()), cast),
        ("Kess", &|g| (ready(g, 0, catalog::kess_dissident_mage()), prey(g)).1, cast),
        ("Future Sight", &|g| {
            ready(g, 0, catalog::future_sight());
            let id = g.add_card_to_library(0, catalog::prey_upon());
            g.players[0].library.retain(|c| c.id == id);
            id
        }, cast),
        ("a permission", &|g| lent(g, catalog::prey_upon(), true, false), cast),
        ("Underworld Breach", &|g| {
            ready(g, 0, catalog::underworld_breach());
            (0..3).for_each(|_| _ = bury(g, 0, catalog::forest()));
            prey(g)
        }, &|card_id, b| A::CastEscape { card_id, target: target(b), additional_targets: more(), mode, x_value, exile_cards: vec![] }),
        ("a free permission", &|g| lent(g, catalog::prey_upon(), false, false), &|card_id, b| {
            A::CastFromZoneWithoutPaying { card_id, target: target(b), additional_targets: more(), mode, x_value }
        }),
        ("aftermath", &|g| bury(g, 0, catalog::prepare_fight()), &|card_id, b| {
            A::CastAftermath { card_id, target: target(b), additional_targets: more(), mode, x_value }
        }),
        ("a split card's right half", &|g| hand(g, 0, catalog::flesh_blood()), &|card_id, b| {
            A::CastSplitRight { card_id, target: target(b), additional_targets: more(), mode, x_value }
        }),
        ("fuse", &|g| hand(g, 0, catalog::armed_dangerous()), &|card_id, b| {
            A::CastSplitFused { card_id, target: target(b), additional_targets: more(), mode, x_value }
        }),
    ];
    for (from, put, act) in rows {
        let (mut g, b) = table();
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = true;
        g.step = TurnStep::PreCombatMain;
        let id = put(&mut g);
        flood(&mut g, 0);
        g.perform_action(act(id, &b)).unwrap_or_else(|e| panic!("{from}: {e:?}"));
        for _ in 0..6 {
            let Some(p) = g.pending_decision.as_ref() else { break };
            let answer = match &p.decision {
                Decision::ChooseTarget { legal, .. } => {
                    let at = if legal.contains(&perm(b.bear)) { perm(b.bear) } else { legal[0].clone() };
                    DecisionAnswer::Target(at)
                }
                // What an escape exiles.
                Decision::ChooseCards { candidates, min, .. } => {
                    DecisionAnswer::Cards(candidates.iter().take(*min as usize).map(|c| c.0).collect())
                }
                d => panic!("{from}: {d:?}"),
            };
            g.perform_action(A::SubmitDecision(answer)).unwrap_or_else(|e| panic!("{from}: {e:?}"));
        }
        let named = g.stack.iter().find_map(|i| match i {
            crabomination::game::types::StackItem::Spell { target, additional_targets, .. } => {
                Some((target.clone(), additional_targets.clone()))
            }
            _ => None,
        });
        assert_eq!(named, Some((target(&b), vec![perm(b.bear)])), "{from}");
    }
}

/// CR 702.102 — fused, a split card is two spells' worth of targets, each fit for its own half; from the hand alone.
#[test]
fn fuse_is_for_the_hand() {
    let (mut g, b) = table();
    let ward = ready(&mut g, 1, catalog::underworld_breach());
    let id = hand(&mut g, 0, catalog::wear_tear());
    flood(&mut g, 0);
    let both = |card_id, second| A::CastSplitFused { card_id, target: Some(perm(b.rock)), additional_targets: vec![perm(second)], mode: None, x_value: None };
    assert!(g.perform_action(both(id, b.bear)).is_err(), "Tear's target is an enchantment");
    g.perform_action(both(id, ward)).expect("Wear and Tear");
    drain_stack(&mut g);
    assert!(g.battlefield_find(b.rock).is_none() && g.battlefield_find(ward).is_none());
    let (mut g, b) = table();
    let ward = ready(&mut g, 1, catalog::underworld_breach());
    let id = lent(&mut g, catalog::wear_tear(), true, false);
    flood(&mut g, 0);
    let both = A::CastSplitFused { card_id: id, target: Some(perm(b.rock)), additional_targets: vec![perm(ward)], mode: None, x_value: None };
    assert!(g.perform_action(both).is_err());
}

/// CR 601.2c — a cast sent with no target is asked for the first as well, if it can't go without: the client knows only what
/// a card's front aims at.
#[test]
fn a_half_sent_without_a_target_is_asked_for_one() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let rows: [(fn() -> CardDefinition, bool, fn(CardId) -> A); 5] = [
        (catalog::bonecrusher_giant, true, |card_id| A::CastAdventure { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        (catalog::fire_ice, true, |card_id| A::CastSplitRight { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        (catalog::prepare_fight, false, |card_id| A::CastAftermath { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
        (catalog::cyclonic_rift, true, |card_id| A::CastSpellConvoke { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, convoke_creatures: vec![] }),
        (catalog::burst_lightning, true, |card_id| A::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }),
    ];
    for (def, in_hand, act) in rows {
        let (mut g, _) = table();
        (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
        let id = if in_hand { hand(&mut g, 0, def()) } else { bury(&mut g, 0, def()) };
        flood(&mut g, 0);
        g.perform_action(act(id)).unwrap_or_else(|e| panic!("{}: {e:?}", def().name));
        let mut asked = 0;
        while let Some(Decision::ChooseTarget { legal, optional, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) {
            assert!(!optional);
            asked += 1;
            g.perform_action(A::SubmitDecision(DecisionAnswer::Target(legal[0].clone()))).unwrap();
        }
        assert!(asked > 0 && g.stack.len() == 1, "{}: {asked} asks", def().name);
    }
    // A spell on the stack is one of the things to aim at.
    let (mut g, _) = table();
    ready(&mut g, 0, catalog::underworld_breach());
    (0..3).for_each(|_| _ = bury(&mut g, 0, catalog::forest()));
    let counter = bury(&mut g, 0, catalog::counterspell());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(A::CastEscape { card_id: counter, target: None, additional_targets: vec![], mode: None, x_value: None, exile_cards: vec![] }).unwrap();
    if let Decision::ChooseCards { candidates, .. } = g.pending_decision.as_ref().unwrap().decision.clone() {
        let exiled = candidates.iter().take(3).map(|c| c.0).collect();
        g.perform_action(A::SubmitDecision(DecisionAnswer::Cards(exiled))).unwrap();
    }
    let asked = g.pending_decision.as_ref().map(|p| p.decision.clone());
    assert!(matches!(&asked, Some(Decision::ChooseTarget { legal, .. }) if *legal == [perm(bolt)]), "{asked:?}");
    // With nothing to aim at it is refused, as ever.
    let mut g = pod(2);
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    let theft = hand(&mut g, 0, catalog::brazen_borrower());
    flood(&mut g, 0);
    assert!(g.perform_action(A::CastAdventure { card_id: theft, target: None, additional_targets: vec![], mode: None, x_value: None }).is_err());
    assert!(g.pending_decision.is_none());
}

/// The client sends an alternative cost and a spree's modes bare. Each asks for what it aims at as it is cast: a pitched Force
/// of Will, a cleaved Lunar Rejection (any creature, though the printed text wants a Wolf), the modes picked and no others.
#[test]
fn alternative_costs_and_spree_modes_ask_for_their_targets() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let cast = |def: CardDefinition, setup: &dyn Fn(&mut GameState) -> (Option<CardId>, Vec<Target>), act: &dyn Fn(CardId, Option<CardId>) -> A| {
        let name = def.name;
        let (mut g, _) = table();
        let (pitch, want) = setup(&mut g);
        (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
        let id = hand(&mut g, 0, def);
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(act(id, pitch)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        for at in &want {
            let asked = g.pending_decision.as_ref().map(|p| p.decision.clone());
            assert!(matches!(&asked, Some(Decision::ChooseTarget { legal, .. }) if legal.contains(at)), "{name}: {asked:?}");
            g.perform_action(A::SubmitDecision(DecisionAnswer::Target(at.clone()))).unwrap();
        }
        assert!(g.pending_decision.is_none(), "{name}: {:?}", g.pending_decision);
        assert!(!g.players[0].has_in_hand(id), "{name}");
    };
    let instead = |card_id, pitch_card| A::CastSpellAlternative { card_id, pitch_card, target: None, additional_targets: vec![], mode: None, x_value: None };
    cast(catalog::force_of_will(), &|g| {
        let bolt = announce(g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
        (Some(hand(g, 0, catalog::counterspell())), vec![perm(bolt)])
    }, &instead);
    cast(catalog::lunar_rejection(), &|g| {
        let bear = ready(g, 1, catalog::grizzly_bears());
        (None, vec![perm(bear)])
    }, &instead);
    let raid = |modes: &'static [u8]| move |card_id, _| A::CastSpellSpree { card_id, spree_modes: modes.to_vec(), target: None, additional_targets: vec![], x_value: None };
    cast(catalog::requisition_raid(), &|g| {
        let (signet, breach) = (ready(g, 1, catalog::arcane_signet()), ready(g, 1, catalog::underworld_breach()));
        (None, vec![perm(signet), perm(breach)])
    }, &raid(&[0, 1]));
    cast(catalog::requisition_raid(), &|_| (None, vec![Target::Player(0)]), &raid(&[2]));
}

/// CR 702.42a / 601.2c — an entwined spell has every mode's targets, each mode as many as it names: Blinding Beam's two
/// creatures and its player, Barbed Lightning's creature and its player.
#[test]
fn an_entwined_spell_aims_every_mode() {
    use crabomination::decision::{Decision, DecisionAnswer};
    use crabomination::server::bot::{Bot, HeuristicBot};
    let entwine = |card_id, targets: &[Target]| A::CastSpellEntwine {
        card_id, target: targets.first().cloned(), additional_targets: targets.iter().skip(1).cloned().collect(), mode: None, x_value: None,
    };
    let beam = |named: &dyn Fn(&Board) -> Vec<Target>| {
        let (mut g, b) = table();
        let other = ready(&mut g, 1, catalog::hill_giant());
        let id = hand(&mut g, 0, catalog::blinding_beam());
        flood(&mut g, 0);
        let mut at = vec![perm(b.bear), perm(other)];
        at.extend(named(&b));
        let ok = g.perform_action(entwine(id, &at)).is_ok();
        drain_stack(&mut g);
        (ok, [b.bear, other].map(|c| g.battlefield_find(c).unwrap().tapped))
    };
    assert_eq!(beam(&|_| vec![Target::Player(1)]), (true, [true, true]));
    assert_eq!(beam(&|_| vec![]), (false, [false, false]), "and whose creatures stay tapped");
    // A person is asked for each.
    let (mut g, b) = table();
    (g.players[0].wants_ui, g.players[0].manual_mana) = (true, true);
    let id = hand(&mut g, 0, catalog::barbed_lightning());
    flood(&mut g, 0);
    g.perform_action(entwine(id, &[])).unwrap();
    for at in [perm(b.bear), Target::Player(1)] {
        let asked = g.pending_decision.as_ref().map(|p| p.decision.clone());
        assert!(matches!(&asked, Some(Decision::ChooseTarget { legal, .. }) if legal.contains(&at)), "{asked:?}");
        g.perform_action(A::SubmitDecision(DecisionAnswer::Target(at))).unwrap();
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(b.bear).is_none());
    assert_eq!(g.players[1].life, 17);
    // A bot fills both.
    let mut g = super::cmdr_kit::edh(2);
    g.step = crabomination::game::types::TurnStep::PostCombatMain;
    (0..5).for_each(|_| _ = ready(&mut g, 0, catalog::mountain()));
    ready(&mut g, 1, catalog::hill_giant());
    g.players[1].life = 3;
    hand(&mut g, 0, catalog::barbed_lightning());
    let act = HeuristicBot::new().next_action(&g, 0);
    assert!(matches!(&act, Some(A::CastSpellEntwine { target: Some(_), additional_targets, .. }) if additional_targets.len() == 1)
        || matches!(&act, Some(A::CastSpell { target: Some(Target::Player(1)), .. })), "{act:?}");
}
