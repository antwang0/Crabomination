//! CR 601.2c / 608.2d — a spell cast as an effect resolves is its caster's: a
//! prompting seat says whether to cast it and names its target, wherever the
//! card is cast from (`game/effects/immediate_cast.rs`).

use crabomination::card::{CardDefinition, CardId, CardType, SelectionRequirement as R, Zone};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Three seats, seat 0 at a UI and about to act.
fn table() -> GameState {
    let mut g = multi_player_game(3);
    g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].wants_ui = true;
    g
}

/// Seat 0 casts a free sorcery reading `effect`, up to its first question.
fn resolve(g: &mut GameState, effect: Effect) {
    let def = CardDefinition {
        name: "Test Rite",
        card_types: vec![CardType::Sorcery],
        effect,
        ..Default::default()
    };
    let card_id = g.add_card_to_hand(0, def);
    let cast = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).expect("the rite");
    drain_stack(g);
}

fn answer(g: &mut GameState, answers: &[DecisionAnswer]) {
    for a in answers {
        g.submit_decision(a.clone()).unwrap_or_else(|e| panic!("{a:?}: {e:?}"));
    }
}

fn yes() -> DecisionAnswer {
    DecisionAnswer::Bool(true)
}

fn at(seat: usize) -> DecisionAnswer {
    DecisionAnswer::Target(Target::Player(seat))
}

fn pick(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Cards(vec![id])
}

fn lives(g: &GameState) -> [i32; 3] {
    [g.players[0].life, g.players[1].life, g.players[2].life]
}

fn cast_free(what: Selector, source_zone: Zone) -> Effect {
    Effect::CastWithoutPayingImmediate {
        what,
        source_zone,
        exile_after: false,
        copy: false,
        reduce_generic: 0,
        pay_own_cost: false,
    }
}

fn in_graveyard(filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter }
}

/// CR 608.2d — each card a loop offers is accepted or declined, and aimed, on
/// its own; the offers after a pause aren't lost.
#[test]
fn cr_608_2d_each_offered_spell_is_accepted_and_aimed() {
    let mut g = table();
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    let offers = Effect::ForEach {
        selector: in_graveyard(R::HasCardType(CardType::Instant)),
        body: Box::new(cast_free(Selector::TriggerSource, Zone::Graveyard)),
    };
    resolve(&mut g, offers);
    answer(&mut g, &[yes(), at(1), DecisionAnswer::Bool(false), yes(), at(2)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 17, 17]);
}

/// The same offers to a seat nobody plays: every one is taken, unasked.
#[test]
fn a_headless_seat_takes_every_offer() {
    let mut g = table();
    g.players[0].wants_ui = false;
    for _ in 0..3 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    let offers = Effect::ForEach {
        selector: in_graveyard(R::HasCardType(CardType::Instant)),
        body: Box::new(cast_free(Selector::TriggerSource, Zone::Graveyard)),
    };
    resolve(&mut g, offers);
    assert_eq!(lives(&g).iter().sum::<i32>(), 60 - 9);
}

/// A duel's bot seat prompts too, and keeps the engine's pick its nets were
/// trained on; a player tapping their own mana is asked there as well.
#[test]
fn a_duels_bot_seat_is_not_asked() {
    for human in [false, true] {
        let mut g = two_player_game();
        g.step = TurnStep::PreCombatMain;
        g.players[0].wants_ui = true;
        g.players[0].manual_mana = human;
        let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
        resolve(&mut g, cast_free(Selector::ExactObjects(vec![bolt]), Zone::Graveyard));
        assert_eq!(g.pending_decision.is_some(), human);
    }
}

/// CR 601.2c — "cast any number of them in any order": the caster picks the
/// order, the budget shrinks with each cast, and stopping early is allowed.
#[test]
fn cr_601_2c_any_number_in_any_order_is_the_casters() {
    let mut g = table();
    let bolts: Vec<CardId> = (0..3).map(|_| g.add_card_to_graveyard(0, catalog::lightning_bolt())).collect();
    let rite = |cap| Effect::CastAnyOrderWithoutPaying {
        what: in_graveyard(R::HasCardType(CardType::Instant)),
        source_zone: Zone::Graveyard,
        filter: None,
        cap,
        total_mana_value: None,
        exile_after: true,
    };
    resolve(&mut g, rite(Some(Value::Const(2))));
    answer(&mut g, &[pick(bolts[2]), at(2), pick(bolts[0]), at(1)]);
    assert!(g.pending_decision.is_none(), "two were the cap");
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 17, 17]);
    assert!(g.exile.iter().any(|c| c.id == bolts[2]) && g.exile.iter().any(|c| c.id == bolts[0]));
    resolve(&mut g, rite(None));
    answer(&mut g, &[DecisionAnswer::Cards(vec![])]);
    assert!(g.pending_decision.is_none());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolts[1]));
}

/// CR 401.4 — the cards revealed on the way go to the bottom once the cast is
/// settled, not while its target is being named.
#[test]
fn cr_401_4_the_rest_are_bottomed_after_the_revealed_cast() {
    let mut g = table();
    for def in [catalog::island(), catalog::lightning_bolt(), catalog::swamp()] {
        g.add_card_to_library(0, def);
    }
    let bolt = g.players[0].library[1].id;
    resolve(&mut g, Effect::RevealUntilMayCastFree { max_mv: Value::Const(3), filter: None });
    answer(&mut g, &[pick(bolt), at(2)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 20, 17]);
    let library: Vec<&str> = g.players[0].library.iter().map(|c| c.definition.name).collect();
    assert_eq!(library, ["Swamp", "Island"]);
}

/// CR 601.2c — a graveyard card is as much a target as a permanent is.
#[test]
fn cr_601_2c_a_free_reanimation_names_its_graveyard_card() {
    let mut g = table();
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.add_card_to_graveyard(2, catalog::craw_wurm());
    let spell = g.add_card_to_hand(0, catalog::reanimate());
    resolve(&mut g, Effect::CastFromHandWithoutPaying { filter: None });
    answer(&mut g, &[pick(spell), DecisionAnswer::Target(Target::Permanent(bear))]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some_and(|c| c.controller == 0));
}

/// CR 704.5e — a declined copy ceases to exist.
#[test]
fn cr_704_5e_a_declined_copy_ceases_to_exist() {
    let mut g = table();
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let copy = Effect::CastWithoutPayingImmediate {
        what: Selector::ExactObjects(vec![bolt]),
        source_zone: Zone::Graveyard,
        exile_after: false,
        copy: true,
        reduce_generic: 0,
        pay_own_cost: false,
    };
    resolve(&mut g, copy.clone());
    answer(&mut g, &[DecisionAnswer::Bool(false)]);
    assert!(g.players[0].hand.is_empty() && g.exile.is_empty());
    resolve(&mut g, copy);
    answer(&mut g, &[yes(), at(1)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 17, 20]);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "the card itself stays");
}

/// Offer `id`, in seat 0's hand, as a free cast.
fn offer(g: &mut GameState, id: CardId) {
    resolve(g, cast_free(Selector::ExactObjects(vec![id]), Zone::Hand));
}

/// CR 601.2c — a free cast is a cast: every slot is aimed and a mode is chosen,
/// by a seat nobody plays too. The engine named slot 0 alone and ran mode 0.
#[test]
fn cr_601_2c_a_headless_free_cast_fills_every_slot() {
    let mut g = table();
    g.players[0].wants_ui = false;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let prey = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bite = g.add_card_to_hand(0, catalog::rabid_bite());
    offer(&mut g, bite);
    assert!(g.battlefield_find(bear).is_some());
    assert!(g.battlefield_find(prey).is_none(), "the bite's second target");
    // Two modes of Cryptic Command: there is no spell to counter.
    let theirs = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let command = g.add_card_to_hand(0, catalog::cryptic_command());
    offer(&mut g, command);
    assert!(g.battlefield_find(theirs).is_none(), "returned to hand");
    assert_eq!(g.stack.len(), 0);
}

/// CR 700.2a — a mode with no legal target can't be chosen.
#[test]
fn cr_700_2a_a_free_modal_cast_skips_a_mode_with_no_target() {
    let mut g = table();
    g.players[0].wants_ui = false;
    let mut spell = catalog::boros_charm();
    let Effect::ChooseMode(modes) = &mut spell.effect else { panic!("a charm") };
    modes.swap(0, 2);
    let charm = g.add_card_to_hand(0, spell);
    offer(&mut g, charm);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == charm), "cast with a mode it could take");
    let mut only = catalog::boros_charm();
    let Effect::ChooseMode(modes) = &mut only.effect else { panic!("a charm") };
    modes.drain(..2);
    let stuck = g.add_card_to_hand(0, only);
    offer(&mut g, stuck);
    assert!(g.players[0].hand.iter().any(|c| c.id == stuck), "no creature: it can't be cast");
}

/// CR 601.2b-c — a prompting caster names the mode and each target in turn.
#[test]
fn cr_601_2b_a_prompted_free_cast_names_modes_and_every_target() {
    let mut g = table();
    let mine = [g.add_card_to_battlefield(0, catalog::grizzly_bears()), g.add_card_to_battlefield(0, catalog::llanowar_elves())];
    let prey = [g.add_card_to_battlefield(1, catalog::grizzly_bears()), g.add_card_to_battlefield(2, catalog::llanowar_elves())];
    let bite = g.add_card_to_hand(0, catalog::rabid_bite());
    offer(&mut g, bite);
    answer(
        &mut g,
        &[yes(), DecisionAnswer::Target(Target::Permanent(mine[1])), DecisionAnswer::Target(Target::Permanent(prey[1]))],
    );
    drain_stack(&mut g);
    assert!(g.battlefield_find(prey[0]).is_some() && g.battlefield_find(prey[1]).is_none());

    let charm = g.add_card_to_hand(0, catalog::boros_charm());
    offer(&mut g, charm);
    answer(&mut g, &[yes()]);
    let Some(crabomination::decision::Decision::ChooseOption { options, .. }) = g.pending_decision.as_ref().map(|p| &p.decision)
    else {
        panic!("the mode first: {:?}", g.pending_decision)
    };
    assert_eq!(options.len(), 3);
    answer(&mut g, &[DecisionAnswer::Amount(0), at(2)]);
    drain_stack(&mut g);
    assert_eq!(lives(&g), [20, 20, 16]);
}

/// CR 107.3a — an effect's cast that pays for {X} lets its caster choose it.
#[test]
fn cr_107_3a_a_paid_immediate_cast_chooses_x() {
    for ui in [false, true] {
        let mut g = table();
        g.players[0].wants_ui = ui;
        for _ in 0..4 {
            g.add_card_to_battlefield(0, catalog::mountain());
        }
        let blaze = g.add_card_to_hand(0, catalog::blaze());
        let Effect::CastWithoutPayingImmediate { what, source_zone, exile_after, copy, .. } =
            cast_free(Selector::ExactObjects(vec![blaze]), Zone::Hand)
        else {
            unreachable!()
        };
        resolve(
            &mut g,
            Effect::CastWithoutPayingImmediate { what, source_zone, exile_after, copy, reduce_generic: 0, pay_own_cost: true },
        );
        if ui {
            answer(&mut g, &[yes(), DecisionAnswer::Amount(2), at(1)]);
            drain_stack(&mut g);
        }
        assert_eq!(60 - lives(&g).iter().sum::<i32>(), if ui { 2 } else { 3 });
    }
}

/// CR 118.8d / 702.172a — a Spree spell cast without paying its mana cost still
/// takes a mode or more and pays for each: Explosive Derailment's cost {2}
/// apiece. With too little mana for one, it can't be cast.
#[test]
fn cr_702_172a_a_free_spree_cast_pays_for_its_modes() {
    for (lands, bear_dies, ring_dies) in [(1, false, false), (2, true, false), (5, true, true)] {
        for ui in [false, true] {
            let mut g = table();
            g.players[0].wants_ui = ui;
            let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
            let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
            for _ in 0..lands {
                g.add_card_to_battlefield(0, catalog::mountain());
            }
            let spell = g.add_card_to_hand(0, catalog::explosive_derailment());
            offer(&mut g, spell);
            if ui {
                answer(&mut g, &[yes()]);
                while g.pending_decision.is_some() {
                    let first = g.pending_decision.as_ref().map(|p| match &p.decision {
                        crabomination::decision::Decision::ChooseTarget { legal, .. } => DecisionAnswer::Target(legal[0].clone()),
                        _ => DecisionAnswer::Amount(0),
                    });
                    answer(&mut g, &[first.unwrap()]);
                }
                drain_stack(&mut g);
            }
            let at = format!("{lands} lands, ui {ui}");
            assert_eq!(g.battlefield_find(bear).is_none(), bear_dies, "{at}");
            assert_eq!(g.battlefield_find(ring).is_none(), ring_dies, "{at}");
            assert_eq!(g.players[0].hand.iter().any(|c| c.id == spell), !bear_dies, "{at}: uncast");
            let paid = 2 * (usize::from(bear_dies) + usize::from(ring_dies));
            assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.tapped).count(), paid, "{at}");
        }
    }
}

// ── CR 601.2 / 118.8 — a cast from exile is a whole cast ─────────────────────

fn bot_table() -> GameState {
    let mut g = table();
    g.players[0].wants_ui = false;
    g
}

/// `def` in exile with permission for seat 0 to cast it: for its own cost,
/// for that much mana of any type, or without paying its mana cost.
fn exiled_with_permission(g: &mut GameState, def: CardDefinition, pay: bool, any: bool) -> CardId {
    use crabomination::card::MayPlayDuration;
    use crabomination::effect::{Selector, ZoneDest};
    let id = g.add_card_to_hand(0, def);
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let what = || Selector::ExactObjects(vec![id]);
    g.resolve_effect(&Effect::Move { what: what(), to: ZoneDest::Exile }, &ctx).unwrap();
    let may = Effect::GrantMayPlay {
        what: what(),
        duration: MayPlayDuration::EndOfThisTurn,
        to_owner: false,
        exile_after: false,
        pay_own_cost: pay,
        any_color: any,
    };
    g.resolve_effect(&may, &ctx).unwrap();
    id
}

/// CR 601.2b / 601.2h / 118.9d — additional costs are owed by a spell cast from
/// exile whatever stands in for its mana cost: Fling was free of its sacrifice.
/// One that can't pay them isn't cast, and stays castable.
#[test]
fn cr_118_9d_a_cast_from_exile_owes_its_additional_costs() {
    for (pay, any) in [(true, false), (true, true), (false, false)] {
        for fodder in [true, false] {
            let mut g = bot_table();
            let bear = fodder.then(|| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
            let fling = exiled_with_permission(&mut g, catalog::fling(), pay, any);
            g.players[0].mana_pool.add(Color::Red, 2);
            let life = g.players[1].life;
            let cast = GameAction::CastFromZoneWithoutPaying {
                card_id: fling,
                target: Some(Target::Player(1)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            };
            let r = g.perform_action(cast.clone());
            assert_eq!(r.is_ok(), fodder, "{pay} {any}: {r:?}");
            let left = if fodder && pay { 0 } else { 2 };
            assert_eq!(g.players[0].mana_pool.total(), left, "{pay} {any}");
            if let Some(bear) = bear {
                assert!(g.battlefield_find(bear).is_none(), "sacrificed");
                while !g.stack.is_empty() {
                    g.perform_action(GameAction::PassPriority).unwrap();
                }
                assert_eq!(g.players[1].life, life - 2);
            } else {
                g.add_card_to_battlefield(0, catalog::grizzly_bears());
                g.perform_action(cast).expect("the permission is still there");
            }
        }
    }
}

/// CR 107.3a / 107.3b — {X} is paid from exile as from the hand, and is 0 when
/// the mana cost isn't paid. CR 702.114a — converge counts the colors spent.
#[test]
fn cr_107_3_x_and_colors_spent_on_a_cast_from_exile() {
    // (paid, mana left of ten): X = 3 and {G}{U}, or nothing — a 0/0 then.
    for (pay, left) in [(true, 5), (false, 10)] {
        let mut g = bot_table();
        let elf = exiled_with_permission(&mut g, catalog::skyrider_elf(), pay, false);
        for c in Color::ALL {
            g.players[0].mana_pool.add(c, 2);
        }
        g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: elf,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: Some(3),
        })
        .expect("cast");
        assert_eq!(g.players[0].mana_pool.total(), left, "{pay}");
        while !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.battlefield_find(elf).is_some_and(|c| c.power() >= 3), pay, "colors spent");
    }
}

/// CR 702.33a — a kicker may be paid on a spell cast from exile.
#[test]
fn cr_702_33a_a_card_cast_from_exile_can_be_kicked() {
    let mut g = bot_table();
    let titan = exiled_with_permission(&mut g, catalog::kavu_titan(), true, false);
    g.players[0].mana_pool.add(Color::Green, 5);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: titan,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked");
    while !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.battlefield_find(titan).unwrap().power(), 5);
    assert!(g.exile.iter().all(|c| c.id != titan));
}

/// CR 903.8 / 118.8 — a commander cast from the command zone owes its printed
/// additional cost and gets what it buys (Dargo's {2} less per sacrifice), and
/// the colors spent on it are counted. It hops through the hand cast pipeline.
#[test]
fn cr_903_8_a_commander_pays_its_additional_cost_from_the_command_zone() {
    let mut g = table();
    g.players[0].wants_ui = false;
    let dargo = g.seat_commanders(0, vec![catalog::dargo_the_shipwrecker()])[0];
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Red, 5);
    let cast = |x| GameAction::CastFromCommandZone {
        card_id: dargo,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(x),
        alternative: false,
        pitch_card: None,
    };
    g.perform_action(cast(0)).expect_err("{6}{R} with five mana");
    assert!(g.players[0].command.iter().any(|c| c.id == dargo), "a refused cast leaves it there");
    g.perform_action(cast(1)).expect("{4}{R} for one sacrifice");
    assert!(g.battlefield_find(bear).is_none(), "sacrificed as a cost");
    assert_eq!(g.commander_cast_count.get(&dargo), Some(&1));
    drain_stack(&mut g);
    let c = g.battlefield_find(dargo).expect("resolved");
    assert!(c.cast_mana_spent_by_color.contains(&(Color::Red, 5)), "five red spent");
}

/// CR 107.3a / 903.8 — a seat that pays by hand names X for a commander, up to
/// what the tax leaves.
#[test]
fn cr_903_8_the_x_of_a_taxed_commander_is_asked_net_of_the_tax() {
    let mut g = table();
    g.players[0].manual_mana = true;
    let grenzo = g.seat_commanders(0, vec![catalog::grenzo_dungeon_warden()])[0];
    g.commander_cast_count.insert(grenzo, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Red, 6);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: grenzo,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("asks for X");
    let max = match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(crabomination::decision::Decision::ChooseAmount { max, .. }) => *max,
        other => panic!("X expected: {other:?}"),
    };
    assert_eq!(max, 3, "seven mana, two pips and a tax of two");
    g.submit_decision(DecisionAnswer::Amount(max)).expect("payable");
    while g.pending_decision.is_some() {
        g.submit_decision(yes()).expect("spend the float");
    }
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(grenzo).expect("resolved").power, 3 + 2);
}

/// CR 107.3a / 601.2f — a source that makes no mana (Gyre Sage, no counters)
/// is none: X stops at what the lands pay, and the offer is honoured.
#[test]
fn cr_107_3a_a_source_that_makes_nothing_raises_no_x() {
    let mut g = table();
    g.players[0].manual_mana = true;
    let dyadrine = g.seat_commanders(0, vec![catalog::dyadrine_synthesis_amalgam()])[0];
    for def in [catalog::forest(), catalog::forest(), catalog::plains(), catalog::gyre_sage()] {
        let id = g.add_card_to_battlefield(0, def);
        g.clear_sickness(id);
    }
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: dyadrine,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("asks for X");
    let max = match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(crabomination::decision::Decision::ChooseAmount { max, .. }) => *max,
        other => panic!("X expected: {other:?}"),
    };
    assert_eq!(max, 1, "three lands, two pips");
}

/// CR 601.2c / 107.3a — of "X target creatures" the ones a hand-paying seat
/// names are X: it was asked for one, and any but their number refused.
#[test]
fn cr_107_3a_the_targets_named_are_the_x_of_x_target_creatures() {
    let mut g = table();
    g.players[0].manual_mana = true;
    let arch = g.add_card_to_battlefield(0, catalog::runed_arch());
    g.clear_sickness(arch);
    let bears = [(); 2].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: arch,
        ability_index: 0,
        target: Some(Target::Permanent(bears[0])),
        additional_targets: vec![Target::Permanent(bears[1])],
        x_value: None,
        mode: None,
    })
    .expect("X is two");
    assert!(g.pending_decision.is_none(), "nothing left to ask");
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 0, "two paid");
    for b in bears {
        assert!(g.computed_permanent(b).unwrap().keywords().contains(&crabomination::card::Keyword::Unblockable));
    }
}

/// CR 608.2d — the cards an opponent left are still there when the pick among them
/// is answered (Plargg and Nassari cast nothing for a seat that was asked).
#[test]
fn plargg_and_nassari_casts_what_a_player_picks() {
    let mut g = table();
    g.add_card_to_battlefield(0, catalog::plargg_and_nassari());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let giant = g.add_card_to_library(1, catalog::hill_giant());
    let elf = g.add_card_to_library(2, catalog::llanowar_elves());
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    while g.pending_decision.is_some() || !g.stack.is_empty() {
        let Some(ask) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else {
            g.perform_action(GameAction::PassPriority).unwrap();
            continue;
        };
        let a = match &ask {
            crabomination::decision::Decision::ChooseCards { candidates, .. } => pick(candidates.last().unwrap().0),
            other => crabomination::decision::Decider::decide(&mut crabomination::decision::AutoDecider, other),
        };
        g.submit_decision(a).unwrap();
    }
    let on = |id| g.battlefield_find(id).is_some_and(|c| c.controller == 0);
    assert_eq!([on(bear), on(giant), on(elf)], [true, false, true]);
}

/// CR 608.2h — the number chosen is still the number once "have that player lose
/// that much life?" is answered (it had gone back to 0).
#[test]
fn choice_of_damnations_remembers_the_number() {
    for drains in [true, false] {
        let mut g = table();
        for _ in 0..6 {
            g.add_card_to_battlefield(1, catalog::swamp());
        }
        g.players[0].mana_pool.add(Color::Black, 6);
        let card_id = g.add_card_to_hand(0, catalog::choice_of_damnations());
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([DecisionAnswer::Amount(4)]));
        let cast = GameAction::CastSpell { card_id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).unwrap();
        drain_stack(&mut g);
        answer(&mut g, &[DecisionAnswer::Bool(drains)]);
        drain_stack(&mut g);
        let theirs = g.battlefield.iter().filter(|c| c.controller == 1).count();
        assert_eq!((g.players[1].life, theirs), if drains { (16, 6) } else { (20, 4) });
    }
}
