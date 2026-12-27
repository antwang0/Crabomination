//! Judge questions, fifty-eighth part: discarded, milled, sacrificed or destroyed "this way", with a Rest in Peace in play. The card was
//! exiled; it was discarded, milled, sacrificed and destroyed all the same (CR 614.6, 701.9c, 701.17c). What was "put into a graveyard this
//! way", or "died", was not.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// Two seats, seat 1 with a Rest in Peace, and `library` on top of seat 0's.
fn at_peace(library: &[fn() -> CardDefinition]) -> GameState {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rest_in_peace());
    for def in library.iter().rev() {
        on_top(&mut g, 0, def());
    }
    g
}

/// Seat 0 holds these, and nothing else.
fn holds(g: &mut GameState, seat: usize, defs: &[fn() -> CardDefinition]) -> Vec<CardId> {
    g.players[seat].hand.clear();
    defs.iter().map(|d| hand(g, seat, d())).collect()
}

/// (life of seat 0, life of seat 1, cards in seat 0's hand, seat 0's tokens)
type Tally = (i32, i32, usize, usize);

fn tally(g: &GameState) -> Tally {
    (life(g, 0), life(g, 1), cards(g, 0), tokens(g, 0).len())
}

#[test]
fn milled_this_way() {
    type Row = (fn() -> CardDefinition, Tally);
    let rows: [Row; 4] = [
        // A life for each of two creatures.
        (catalog::gorging_vulture, (22, 20, 0, 0)),
        // The Angel is one creature, and makes it four life.
        (catalog::renegade_reaper, (24, 20, 0, 0)),
        // A permanent card in hand.
        (catalog::something_worth_saving, (21, 20, 1, 0)),
        // A creature and a land.
        (catalog::sludge_titan, (20, 20, 2, 0)),
    ];
    for (def, want) in rows {
        let mut g = at_peace(&[catalog::serra_angel, catalog::forest, catalog::grizzly_bears, catalog::opt]);
        holds(&mut g, 0, &[]);
        cast(&mut g, def(), &[]);
        assert_eq!(tally(&g), want, "{}", def().name);
    }
}

/// "For each creature card put into a graveyard this way": none was.
#[test]
fn put_into_a_graveyard_this_way() {
    let mut g = at_peace(&[catalog::serra_angel, catalog::grizzly_bears]);
    let card = hand(&mut g, 0, catalog::dread_summons());
    assert!(cast_x(&mut g, card, &[], Some(2), None));
    assert!(tokens(&g, 0).is_empty());
    let mut g = at_peace(&[catalog::serra_angel, catalog::grizzly_bears]);
    let card = hand(&mut g, 0, catalog::lilianas_indignation());
    assert!(cast_x(&mut g, card, &[Target::Player(1)], Some(2), None));
    assert_eq!(life(&g, 1), 20);
}

/// The Wise Mothman hears the mill, though nothing reached a graveyard; Sidisi, who asks for that, doesn't.
#[test]
fn a_mill_is_heard() {
    let mut g = at_peace(&[catalog::serra_angel, catalog::grizzly_bears]);
    let moth = ready(&mut g, 0, catalog::the_wise_mothman());
    ready(&mut g, 0, catalog::sidisi_brood_tyrant());
    ready(&mut g, 0, catalog::glowing_one());
    resolve(&mut g, &Effect::Mill { who: Selector::You, amount: Value::Const(2) }, CardId(0), 0);
    let counters: u32 = g.battlefield.iter().map(|c| c.counter_count(CounterType::PlusOnePlusOne)).sum();
    assert_eq!((counters, tokens(&g, 0).len(), life(&g, 0)), (2, 0, 22));
    assert!(on_board(&g, moth));
}

/// A spell cast from among the cards milled this way, out of exile.
#[test]
fn a_mindseeker_casts_from_exile() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rest_in_peace());
    let bolt = on_top(&mut g, 1, catalog::lightning_bolt());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::jaces_mindseeker(), &[]);
    assert_eq!((life(&g, 1), exiled(&g, bolt)), (17, true));
}

#[test]
fn discarded_this_way() {
    // Two Elementals for two spells.
    let mut g = at_peace(&[]);
    holds(&mut g, 0, &[catalog::opt, catalog::shock]);
    enters(&mut g, 0, catalog::seasoned_pyromancer());
    assert_eq!(tally(&g), (20, 20, 2, 2));
    // Three life for the land.
    let mut g = at_peace(&[]);
    holds(&mut g, 1, &[catalog::forest, catalog::shock]);
    cast(&mut g, catalog::gerrards_verdict(), &[Target::Player(1)]);
    assert_eq!(life(&g, 0), 23);
    // One creature for the one card.
    let mut g = at_peace(&[]);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    holds(&mut g, 0, &[catalog::opt]);
    enters(&mut g, 0, catalog::malfegor());
    assert!(!on_board(&g, bears));
    // Five power, thrown.
    let mut g = at_peace(&[]);
    holds(&mut g, 0, &[catalog::hill_giant]);
    enters(&mut g, 0, catalog::cragganwick_cremator());
    assert_eq!(life(&g, 1), 17);
}

/// Strongarm Tactics: seat 0 discarded a creature card, seat 1 an instant; a creature card already in a graveyard is no help.
#[test]
fn a_strongarm_tactics() {
    for peace in [true, false] {
        let mut g = pod(2);
        if peace {
            ready(&mut g, 1, catalog::rest_in_peace());
        }
        bury(&mut g, 1, catalog::grizzly_bears());
        holds(&mut g, 0, &[catalog::grizzly_bears]);
        holds(&mut g, 1, &[catalog::opt]);
        let effect = catalog::strongarm_tactics().effect;
        resolve(&mut g, &effect, CardId(0), 0);
        assert_eq!((life(&g, 0), life(&g, 1)), (20, 16), "peace {peace}");
    }
}

/// Each opponent's sacrificed creature is a Food; a card asking "if you discarded a card" is answered yes.
#[test]
fn sacrificed_this_way() {
    let mut g = at_peace(&[]);
    ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::voracious_fell_beast());
    assert_eq!(tokens(&g, 0).len(), 1);
    let mut g = at_peace(&[]);
    let forest = on_top(&mut g, 0, catalog::forest());
    let shock = holds(&mut g, 0, &[catalog::shock])[0];
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![shock]), DecisionAnswer::Search(Some(forest))]);
    enters(&mut g, 0, catalog::gert_and_old_lace_runaways());
    assert!(in_hand(&g, 0, forest));
}

/// March of Souls counts what it destroyed; Terastodon what it buried.
#[test]
fn destroyed_this_way() {
    let mut g = at_peace(&[]);
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::darksteel_myr());
    cast(&mut g, catalog::march_of_souls(), &[]);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 0));
}

/// Hostile Negotiations: the pile for the graveyard was exiled again, and still isn't the pile for the hand.
#[test]
fn a_hostile_negotiation() {
    let mut g = at_peace(&[]);
    holds(&mut g, 0, &[]);
    cast(&mut g, catalog::hostile_negotiations(), &[]);
    assert_eq!((cards(&g, 0), life(&g, 0)), (3, 17));
}

/// An artifact sacrificed into exile left the battlefield all the same; Thragtusk leaves once.
#[test]
fn what_left_the_battlefield() {
    let mut g = at_peace(&[]);
    ready(&mut g, 0, catalog::oni_cult_anvil());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    destroy(&mut g, ring);
    assert!(exiled(&g, ring));
    assert_eq!(tokens(&g, 0).len(), 1);
    for peace in [true, false] {
        let mut g = pod(2);
        if peace {
            ready(&mut g, 1, catalog::rest_in_peace());
        }
        let beast = ready(&mut g, 0, catalog::thragtusk());
        destroy(&mut g, beast);
        assert_eq!(tokens(&g, 0).len(), 1, "peace {peace}");
    }
}

/// Trickster's Talisman, sacrificed into exile, was sacrificed; Trepanation Blade counts what was revealed.
#[test]
fn a_talisman_at_peace() {
    let mut g = at_peace(&[]);
    let talisman = ready(&mut g, 0, catalog::tricksters_talisman());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, talisman, bears));
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(bears, 1)], &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
    let mut g = at_peace(&[]);
    let blade = ready(&mut g, 0, catalog::trepanation_blade());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, blade, bears));
    on_top(&mut g, 1, catalog::opt());
    assert!(attack(&mut g, bears, 1));
    assert_eq!(pt(&g, bears), (4, 2));
}

/// Possibility Storm: the one who cast it exiles and casts anew, though the card was borrowed and has been countered.
#[test]
fn a_storm_over_a_borrowed_spell() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::possibility_storm());
    g.active_player_idx = 1;
    let bears = hand(&mut g, 1, catalog::grizzly_bears());
    let i = g.players[1].hand.iter().position(|c| c.id == bears).unwrap();
    g.players[1].hand[i].owner = 0;
    let found = on_top(&mut g, 1, catalog::hill_giant());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    // Not by a spell from a hand, which the Storm would have too.
    let counter = Effect::CounterSpell { what: Selector::Target(0) };
    g.resolve_effect(&counter, &crabomination::game::effects::EffectContext::for_ability(bears, 0, Some(perm(bears)))).unwrap();
    assert!(in_graveyard(&g, 0, bears));
    script(&mut g, [yes()]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(found).map(|c| c.controller), Some(1));
}

/// "Exiled with this" is this permanent's exile, not another's (CR 607.2a): Free-for-All gone, a Banishing Light keeps what it took.
#[test]
fn an_exile_of_its_own() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let light = cast(&mut g, catalog::banishing_light(), &[]);
    assert!(exiled(&g, angel));
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let brawl = cast(&mut g, catalog::free_for_all(), &[]);
    assert!(exiled(&g, bears));
    destroy(&mut g, brawl);
    assert!(in_graveyard(&g, 0, bears) && exiled(&g, angel));
    destroy(&mut g, light);
    assert!(on_board(&g, angel));
}

/// Hateful Eidolon counts Auras, not Equipment; and those that rode the creature though it is back before the draw (CR 400.7).
#[test]
fn an_eidolon_counts_auras() {
    for (rider, drawn) in [(catalog::bonesplitter as fn() -> CardDefinition, 0), (catalog::pacifism, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::hateful_eidolon());
        let bears = ready(&mut g, 0, catalog::grizzly_bears());
        let on = ready(&mut g, 0, rider());
        g.battlefield_find_mut(on).unwrap().attached_to = Some(bears);
        let had = cards(&g, 0);
        destroy(&mut g, bears);
        assert_eq!(cards(&g, 0), had + drawn, "{}", rider().name);
    }
}

/// Tobias died this turn, raised by an opponent before his trigger resolves or not.
#[test]
fn a_tobias_raised() {
    let mut g = pod(2);
    let tobias = ready(&mut g, 0, catalog::tobias_doomed_conqueror());
    announce(&mut g, 0, catalog::murder(), &[perm(tobias)]);
    while !in_graveyard(&g, 0, tobias) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1);
    let raise = Effect::Move {
        what: Selector::This,
        to: crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::Seat(1), tapped: false },
    };
    g.resolve_effect(&raise, &crabomination::game::effects::EffectContext::for_ability(tobias, 1, None)).unwrap();
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// "Each player who can't": nothing to sacrifice, or a Sigarda who won't have it.
#[test]
fn who_cannot_sacrifice() {
    let shielded = |def: fn() -> CardDefinition| {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::sigarda_host_of_herons());
        holds(&mut g, 0, &[]);
        holds(&mut g, 1, &[catalog::opt]);
        let targets: &[Target] = if def().name == "Invoke Despair" { &[Target::Player(1)] } else { &[] };
        cast(&mut g, def(), targets);
        assert_eq!(of_name(&g, "Sigarda, Host of Herons").len(), 1);
        (life(&g, 1), cards(&g, 1), cards(&g, 0))
    };
    assert_eq!(shielded(catalog::plaguecrafter), (20, 0, 0));
    assert_eq!(shielded(catalog::momentum_breaker), (20, 0, 0));
    assert_eq!(shielded(catalog::skull_storm), (10, 1, 0));
    assert_eq!(shielded(catalog::invoke_despair), (14, 1, 3));
}

/// Shellshock: a Mutagen for each creature dealt damage, and under a Bubble Matrix none is.
#[test]
fn a_shellshock() {
    for bubble in [false, true] {
        let mut g = pod(3);
        if bubble {
            ready(&mut g, 1, catalog::bubble_matrix());
        }
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let bears = ready(&mut g, 2, catalog::grizzly_bears());
        let card = hand(&mut g, 0, catalog::shellshock());
        assert!(cast_x(&mut g, card, &[perm(giant), perm(bears)], Some(2), None));
        assert_eq!(tokens(&g, 0).len(), if bubble { 0 } else { 2 });
    }
}

/// CR 121.3: one who can't draw can't choose to, so "you may draw. If you do, …" does nothing. Omen Machine stops every draw; under a
/// Spirit of the Labyrinth the turn's one draw is spent.
#[test]
fn who_cannot_draw_may_not() {
    type Row = (fn() -> CardDefinition, Tally);
    let rows: [Row; 7] = [
        (catalog::champion_of_wits, (20, 20, 2, 0)),
        (catalog::stadium_tidalmage, (20, 20, 2, 0)),
        (catalog::sage_of_the_falls, (20, 20, 2, 0)),
        (catalog::projektor_inspector, (20, 20, 2, 0)),
        (catalog::transplant_theorist, (20, 20, 2, 0)),
        (catalog::transcendent_archaic, (20, 20, 2, 0)),
        // Nothing drawn, nobody hit.
        (catalog::explosion_of_riches, (20, 20, 2, 0)),
    ];
    for (def, want) in rows {
        for lock in [catalog::omen_machine, catalog::spirit_of_the_labyrinth] {
            let mut g = pod(2);
            ready(&mut g, 1, lock());
            holds(&mut g, 0, &[catalog::opt, catalog::forest]);
            for seat in 0..2 {
                g.players[seat].cards_drawn_this_turn = 1;
            }
            script(&mut g, [DecisionAnswer::Bool(true)]);
            cast(&mut g, def(), &[]);
            assert_eq!(tally(&g), want, "{} under {}", def().name, lock().name);
        }
    }
}

/// Kwain: only one who can draw may, and gains the life. Seat 1's Narset, Parter of Veils stops seat 0 after a card.
#[test]
fn a_kwain_under_a_narset() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::narset_parter_of_veils());
    let kwain = ready(&mut g, 0, catalog::kwain_itinerant_meddler());
    g.players[0].cards_drawn_this_turn = 1;
    script(&mut g, [DecisionAnswer::Bool(true)]);
    assert!(activate_by(&mut g, 0, kwain, 0, &[]));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 21));
}

/// Kuroki: an opponent who can't draw four can't accept, so Kuroki grows. Read the Runes: a discard for each card drawn, and none was.
#[test]
fn an_offer_that_cannot_be_taken() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::omen_machine());
    holds(&mut g, 0, &[catalog::opt, catalog::forest]);
    let card = hand(&mut g, 0, catalog::read_the_runes());
    assert!(cast_x(&mut g, card, &[], Some(2), None));
    assert_eq!(cards(&g, 0), 2);
    let kuroki = ready(&mut g, 0, catalog::kuroki_thief_of_talents());
    let grown = catalog::kuroki_thief_of_talents().triggered_abilities[0].effect.clone();
    script(&mut g, [DecisionAnswer::Bool(true)]);
    g.resolve_effect(
        &grown,
        &crabomination::game::effects::EffectContext::for_ability(kuroki, 0, Some(Target::Player(1))),
    )
    .unwrap();
    assert!(g.battlefield_find(kuroki).unwrap().counter_count(CounterType::PlusOnePlusOne) > 0);
}
