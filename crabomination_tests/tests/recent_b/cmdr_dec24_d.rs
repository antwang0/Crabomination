//! The two-hundred-fifteenth Commander run: what a seat is asked to pay as
//! something resolves is what it can really pay.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::GameState;

use super::cmdr_kit::*;

fn person(g: &mut GameState, seat: usize) {
    g.players[seat].wants_ui = true;
    g.players[seat].manual_mana = true;
}

/// Seat 0 casts `card` off the mana it has.
fn play(g: &mut GameState, card: CardId) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    settle(g);
}

/// Everyone passes until the stack is empty or a question is open.
fn settle(g: &mut GameState) {
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

fn asked_amount(g: &GameState) -> Option<u32> {
    match g.pending_decision.as_ref().map(|p| &p.decision) {
        Some(Decision::ChooseAmount { max, .. }) => Some(*max),
        other => panic!("not an amount: {other:?}"),
    }
}

/// CR 107.3f — "you may pay {X}{R}": a Sol Ring is two of the X, and without red
/// there is nothing to offer.
#[test]
fn cr_107_3f_may_pay_x_offers_what_the_sources_make() {
    let mut g = pod(2);
    person(&mut g, 0);
    let dragon = ready(&mut g, 0, catalog::flameblast_dragon());
    let rings: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::sol_ring())).collect();
    ready(&mut g, 0, catalog::mountain());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: dragon, target: AttackTarget::Player(1) }])).unwrap();
    settle(&mut g);
    if matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseTarget { .. })) {
        g.submit_decision(DecisionAnswer::Target(Target::Player(1))).unwrap();
        settle(&mut g);
    }
    assert_eq!(asked_amount(&g), Some(4), "two Sol Rings; the Mountain is the {{R}}");
    let before = life(&g, 1);
    g.submit_decision(DecisionAnswer::Amount(4)).unwrap();
    settle(&mut g);
    assert_eq!(life(&g, 1), before - 4);
    assert!(rings.iter().all(|&r| tapped(&g, r)));
}

/// CR 207.2c / 601.2h — join forces: a bot pledges all its sources make, and a
/// person's pledge is paid though which land to tap was a choice.
#[test]
fn cr_207_2c_join_forces_pledges_are_what_can_be_paid() {
    let mut g = edh(2);
    g.players[1].manual_mana = true;
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    for land in [catalog::forest(), catalog::mountain(), catalog::island()] {
        ready(&mut g, 1, land);
    }
    for seat in 0..2 {
        for _ in 0..8 {
            on_top(&mut g, seat, catalog::plains());
        }
    }
    script(&mut g, [DecisionAnswer::Amount(9), DecisionAnswer::Amount(2)]);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    let spell = hand(&mut g, 0, catalog::alliance_of_arms());
    play(&mut g, spell);
    assert_eq!(tokens(&g, 0).len(), 6, "four from the Rings, two from the lands");
}

/// Leonin Arbiter's ruling: {2} any time that player has priority. A pod seat
/// that searches paid it, off its lands.
#[test]
fn a_pod_seat_pays_leonin_arbiter_off_its_lands() {
    let mut g = edh(2);
    ready(&mut g, 1, catalog::leonin_arbiter());
    on_top(&mut g, 0, catalog::forest());
    let lands: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::wastes())).collect();
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 2);
    let spell = hand(&mut g, 0, catalog::rampant_growth());
    play(&mut g, spell);
    assert!(lands.iter().all(|&l| tapped(&g, l)), "the {{2}} is paid");
    assert_eq!(named(&g, "Forest"), 1);
}

/// CR 603.2d / 603.10a — "a triggered ability of a [Shaman / Ally / legendary
/// creature / permanent] you control triggers an additional time" looks back at a
/// permanent that died, so its own dies trigger is doubled too.
#[test]
fn cr_603_10a_a_doubler_reads_a_permanent_that_just_died() {
    use crabomination::card::{CreatureType, Supertype};
    for (doubler, twice) in [
        (catalog::harmonic_prodigy(), true),
        (catalog::katara_the_fearless(), true),
        (catalog::annie_joins_up(), true),
        (realm(), true),
        (catalog::sol_ring(), false),
    ] {
        let name = doubler.name;
        let mut g = edh(2);
        ready(&mut g, 0, doubler);
        let mut traveler = catalog::doomed_traveler();
        traveler.subtypes.creature_types = vec![CreatureType::Shaman, CreatureType::Ally];
        traveler.supertypes = vec![Supertype::Legendary];
        let id = ready(&mut g, 0, traveler);
        destroy(&mut g, id);
        assert_eq!(tokens(&g, 0).len(), 1 + usize::from(twice), "{name}");
    }
}

/// Teysa Karlov's and Drivnod's rulings (2019-01-25, 2023-02-04), CR 603.10a: a
/// creature dying at the same time as the doubler has its own dies trigger
/// doubled, whichever of them the engine moves first.
#[test]
fn cr_603_10a_a_doubler_that_dies_with_a_creature_doubles_its_trigger() {
    use crabomination::card::{CreatureType, Supertype};
    for doubler in [catalog::teysa_karlov, catalog::drivnod_carnage_dominus, catalog::harmonic_prodigy, catalog::katara_the_fearless, catalog::gandalf_the_white] {
        for doubler_first in [true, false] {
            let name = doubler().name;
            let mut g = edh(2);
            let mut traveler = catalog::doomed_traveler();
            traveler.subtypes.creature_types = vec![CreatureType::Shaman, CreatureType::Ally];
            traveler.supertypes = vec![Supertype::Legendary];
            if doubler_first {
                ready(&mut g, 0, doubler());
                ready(&mut g, 0, traveler);
            } else {
                ready(&mut g, 0, traveler);
                ready(&mut g, 0, doubler());
            }
            cast(&mut g, catalog::day_of_judgment(), &[]);
            assert_eq!(tokens(&g, 0).len(), 2, "{name}, first: {doubler_first}");
        }
    }
}

/// "Including Teysa itself dying": Skullclamp on a dying Teysa draws four, and a
/// creature that dies later, in the next step, has no Teysa.
#[test]
fn cr_603_10a_a_doubler_doubles_the_trigger_of_its_own_death_and_no_later_one() {
    let mut g = edh(2);
    let teysa = ready(&mut g, 0, catalog::teysa_karlov());
    let clamp = ready(&mut g, 0, catalog::skullclamp());
    g.battlefield_find_mut(clamp).unwrap().attached_to = Some(teysa);
    let traveler = ready(&mut g, 0, catalog::doomed_traveler());
    let before = g.players[0].hand.len();
    destroy(&mut g, teysa);
    assert_eq!(g.players[0].hand.len(), before + 4);
    destroy(&mut g, traveler);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// CR 603.2d / 614.12 — what doubles or stops enters triggers and enters at the
/// same time as a permanent governs that permanent's trigger, whichever the engine
/// puts down first (Yarok 2019-07-12, Panharmonicon 2021-03-19, Hushwing Gryff
/// 2014-07-18, Torpor Orb 2024-04-12, Elesh Norn 2023-02-04).
#[test]
fn cr_603_2d_an_entry_governor_that_enters_with_a_permanent_counts() {
    // (governor, its owner, draws).
    for (governor, seat, draws) in [
        (catalog::yarok_the_desecrated(), 0, 2),
        (catalog::elesh_norn_mother_of_machines(), 0, 2),
        (catalog::elesh_norn_mother_of_machines(), 1, 0),
        (catalog::hushbringer(), 1, 0),
        (catalog::hushwing_gryff(), 0, 0),
        (catalog::grizzly_bears(), 0, 1),
    ] {
        for first in [true, false] {
            let name = governor.name;
            let mut g = edh(2);
            if first {
                bury(&mut g, seat, governor.clone());
                bury(&mut g, 0, catalog::elvish_visionary());
            } else {
                bury(&mut g, 0, catalog::elvish_visionary());
                bury(&mut g, seat, governor.clone());
            }
            cast(&mut g, catalog::living_death(), &[]);
            assert_eq!(cards(&g, 0), draws, "{name} of seat {seat}, first: {first}");
        }
    }
    for (governor, draws) in [(catalog::panharmonicon(), 2), (catalog::torpor_orb(), 1)] {
        for first in [true, false] {
            let name = governor.name;
            let mut g = edh(2);
            let mut both = [governor.clone(), catalog::ichor_wellspring()];
            if !first {
                both.reverse();
            }
            for card in both {
                bury(&mut g, 0, card);
            }
            cast(&mut g, catalog::open_the_vaults(), &[]);
            assert_eq!(cards(&g, 0), draws, "{name}, first: {first}");
        }
    }
}

/// A permanent whose static doubles every trigger of a permanent its controller
/// controls (Fractured Realm's unlocked half).
fn realm() -> crabomination::card::CardDefinition {
    crabomination::card::CardDefinition {
        static_abilities: vec![crabomination::card::StaticAbility {
            description: "",
            effect: crabomination::effect::StaticEffect::DoubleControllerPermanentTriggers,
        }],
        activated_abilities: vec![],
        ..catalog::sol_ring()
    }
}

/// CR 603.2d — a damage trigger triggers an additional time too: it asked only
/// Felix's static, so Delney, Roaming Throne, Harmonic Prodigy and Katara did
/// nothing for "deals combat damage to a player".
#[test]
fn cr_603_2d_a_damage_trigger_triggers_an_additional_time() {
    // (listener, its attackers, cards drawn).
    for (listener, attackers, draws) in [
        (catalog::scroll_thief(), vec![], 2),
        (catalog::toski_bearer_of_secrets(), vec![], 2),
        (catalog::coastal_piracy(), vec![catalog::grizzly_bears(), catalog::grizzly_bears()], 4),
    ] {
        let name = listener.name;
        let mut g = edh(3);
        ready(&mut g, 0, realm());
        let me = ready(&mut g, 0, listener);
        let mut list: Vec<(CardId, usize)> = attackers.into_iter().map(|d| (ready(&mut g, 0, d), 1)).collect();
        if g.battlefield_find(me).unwrap().definition.is_creature() {
            list.push((me, 1));
        }
        script(&mut g, vec![yes(); 8]);
        assert!(attack_all(&mut g, &list), "{name}");
        combat(&mut g);
        assert_eq!(cards(&g, 0), draws, "{name}");
    }
}

/// CR 603.2c / 603.2d — "one or more creatures": the batch is one trigger, and it
/// triggers an additional time as one.
#[test]
fn cr_603_2c_a_doubled_damage_batch_is_two_triggers_whatever_hits() {
    let mut g = edh(2);
    ready(&mut g, 0, realm());
    ready(&mut g, 0, catalog::professional_face_breaker());
    let bears: Vec<(CardId, usize)> = (0..3).map(|_| (ready(&mut g, 0, catalog::grizzly_bears()), 1)).collect();
    assert!(attack_all(&mut g, &bears));
    combat(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Isshin's ruling (2022-02-18) and CR 508: every trigger a creature attacking
/// caused, the defending player's and "whenever you attack a player" included; each
/// fire chooses its own target.
#[test]
fn cr_603_2d_isshin_doubles_what_any_attack_triggers() {
    let mut g = edh(2);
    ready(&mut g, 1, catalog::isshin_two_heavens_as_one());
    ready(&mut g, 1, catalog::blood_reckoning());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let before = life(&g, 0);
    assert!(attack_all(&mut g, &[(bear, 1)]));
    assert_eq!(life(&g, 0), before - 2, "the defending player's Blood Reckoning");

    let mut g = edh(2);
    ready(&mut g, 0, catalog::isshin_two_heavens_as_one());
    let karazikar = ready(&mut g, 0, catalog::karazikar_the_eye_tyrant());
    let foes: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    assert!(attack_all(&mut g, &[(karazikar, 1)]));
    assert!(foes.iter().all(|&f| tapped(&g, f)), "one each");

    let mut g = edh(2);
    ready(&mut g, 0, catalog::isshin_two_heavens_as_one());
    let bishop = ready(&mut g, 0, catalog::bishop_of_rebirth());
    let dead: Vec<CardId> = (0..2).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
    script(&mut g, vec![yes(); 4]);
    assert!(attack_all(&mut g, &[(bishop, 1)]));
    assert!(dead.iter().all(|&d| on_board(&g, d)), "each fire returns its own card");
}

/// CR 603.2d — the funnels beside the dispatcher: a spell's damage, a Saga's
/// chapter (CR 715.2), "deals combat damage to you".
#[test]
fn cr_603_2d_spell_damage_chapters_and_damage_to_you_are_doubled() {
    let mut g = edh(2);
    ready(&mut g, 0, realm());
    ready(&mut g, 0, catalog::blaze_commando());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(tokens(&g, 0).len(), 4);

    let mut g = edh(2);
    ready(&mut g, 0, realm());
    cast(&mut g, catalog::history_of_benalia(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2, "chapter I twice");
}

/// CR 120.3 / 704.3 — "X damage to each creature without flying and each player" is
/// one event: a Fire Servant that dies of it still doubled all of it, whichever
/// creature the engine hits first.
#[test]
fn cr_704_3_nothing_dies_until_all_of_an_earthquake_is_dealt() {
    for servant_first in [true, false] {
        let mut g = edh(2);
        let servant = |g: &mut GameState| ready(g, 0, catalog::fire_servant());
        let mut fire = None;
        if servant_first {
            fire = Some(servant(&mut g));
        }
        let giant = ready(&mut g, 1, catalog::hill_giant());
        let fire = fire.unwrap_or_else(|| servant(&mut g));
        let before = life(&g, 1);
        let quake = hand(&mut g, 0, catalog::earthquake());
        assert!(cast_x(&mut g, quake, &[], Some(2), None));
        assert!(!on_board(&g, fire) && !on_board(&g, giant), "four to each, first: {servant_first}");
        assert_eq!(life(&g, 1), before - 4, "and to each player, first: {servant_first}");
    }
}

/// CR 700.4 / 701.8 — what one effect destroys dies at once: the others' deaths
/// don't make Gimli indestructible in time, and Ravenous Slime grows too late.
#[test]
fn cr_701_8_a_wrath_asks_who_is_indestructible_before_anything_dies() {
    let mut g = edh(2);
    for _ in 0..3 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    let gimli = ready(&mut g, 0, catalog::gimli_mournful_avenger());
    cast(&mut g, catalog::day_of_judgment(), &[]);
    assert!(in_graveyard(&g, 0, gimli));

    let mut g = edh(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let slime = ready(&mut g, 0, catalog::ravenous_slime());
    let quake = hand(&mut g, 0, catalog::earthquake());
    assert!(cast_x(&mut g, quake, &[], Some(2), None));
    assert!(in_graveyard(&g, 0, slime), "it had one toughness as the damage was dealt");
    assert!(exiled(&g, bear), "and still replaced the death beside its own");
}

/// CR 603.3d / 603.10a — a dies trigger chooses its targets once everything that
/// died with the creature has left.
#[test]
fn cr_603_3d_a_wrathed_creatures_trigger_can_target_what_died_with_it() {
    let mut g = edh(2);
    ready(&mut g, 0, catalog::reveillark());
    let bears: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    script(&mut g, vec![yes(); 4]);
    cast(&mut g, catalog::day_of_judgment(), &[]);
    assert!(bears.iter().all(|&b| on_board(&g, b)), "Reveillark left first in battlefield order");

    let mut g = edh(2);
    ready(&mut g, 0, catalog::careless_celebrant());
    ready(&mut g, 1, catalog::grizzly_bears());
    let jace = ready(&mut g, 1, catalog::jace_beleren());
    g.battlefield_find_mut(jace).unwrap().add_counters(CounterType::Loyalty, 5);
    let before = count(&g, jace, CounterType::Loyalty);
    cast(&mut g, catalog::day_of_judgment(), &[]);
    assert_eq!(count(&g, jace, CounterType::Loyalty), before - 2, "the Bear is dead: the planeswalker takes it");
}

/// CR 616.1 — two Bloodletters of Aclazotz multiply by four.
#[test]
fn cr_616_1_two_bloodletters_quadruple_a_loss() {
    let mut g = edh(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::bloodletter_of_aclazotz());
    }
    let before = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), before - 12);
}

/// CR 603.10a / 608.2h — a permanent that left is known as it was before the event:
/// an anthem or a lord that left with it still counted, whichever went first.
#[test]
fn cr_603_10a_an_anthem_that_leaves_with_a_creature_counted_for_it() {
    for anthem_first in [true, false] {
        // Rapacious Guest: "leaves the battlefield, target opponent loses life equal to its power".
        for sweep in [catalog::upheaval(), catalog::planar_cleansing()] {
            let name = sweep.name;
            let mut g = edh(2);
            if anthem_first {
                ready(&mut g, 0, catalog::glorious_anthem());
            }
            ready(&mut g, 0, catalog::rapacious_guest());
            if !anthem_first {
                ready(&mut g, 0, catalog::glorious_anthem());
            }
            let before = life(&g, 1);
            cast(&mut g, sweep, &[]);
            assert_eq!(life(&g, 1), before - 3, "{name}, anthem first: {anthem_first}");
        }
    }
}

/// CR 603.2d / 702.32a / 702.24a — a keyword's upkeep trigger is doubled like a printed one: two fade counters go, two age
/// counters come.
#[test]
fn cr_603_2d_keyword_upkeep_triggers_are_doubled() {
    for doubled in [false, true] {
        let mut g = edh(2);
        if doubled {
            ready(&mut g, 0, realm());
        }
        let fader = enters(&mut g, 0, catalog::jolting_merfolk());
        let remora = enters(&mut g, 0, catalog::mystic_remora());
        let before = count(&g, fader, CounterType::Fade);
        until(&mut g, 1, TurnStep::PreCombatMain);
        flood(&mut g, 0);
        until(&mut g, 0, TurnStep::Upkeep);
        settle(&mut g);
        let n = 1 + u32::from(doubled);
        assert_eq!(before - count(&g, fader, CounterType::Fade), n);
        if let Some(c) = g.battlefield_find(remora) {
            assert_eq!(c.counter_count(CounterType::Age), n);
        }
    }
}

/// CR 614.12 — a lock that enters with other permanents wasn't there as what may
/// enter was settled: Weathered Runestone put down first keeps none of them out.
#[test]
fn cr_614_12_a_lock_that_enters_in_the_same_event_locks_out_nothing() {
    for lock_first in [true, false] {
        let mut g = edh(2);
        let mut cards = [catalog::weathered_runestone(), catalog::sol_ring()];
        if !lock_first {
            cards.reverse();
        }
        let ids: Vec<CardId> = cards.into_iter().map(|c| bury(&mut g, 0, c)).collect();
        cast(&mut g, catalog::open_the_vaults(), &[]);
        assert!(ids.iter().all(|&c| on_board(&g, c)), "lock first: {lock_first}");
        // It locks from then on.
        let ring = bury(&mut g, 0, catalog::sol_ring());
        cast(&mut g, catalog::open_the_vaults(), &[]);
        assert!(in_graveyard(&g, 0, ring));
    }
}

/// Each additional time chooses its own target (every doubler's ruling): Deathbringer
/// Liege's black-spell trigger, doubled, takes two creatures.
#[test]
fn a_doubled_cast_trigger_takes_two_targets() {
    let mut g = edh(2);
    ready(&mut g, 0, realm());
    ready(&mut g, 0, catalog::deathbringer_liege());
    let foes: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    for &f in &foes {
        g.battlefield_find_mut(f).unwrap().tapped = true;
    }
    script(&mut g, vec![yes(); 4]);
    cast(&mut g, catalog::dark_ritual(), &[]);
    assert!(foes.iter().all(|&f| in_graveyard(&g, 1, f)));
}

/// CR 800.4a — a player leaves while another is choosing what to sacrifice: what they own is no longer offered,
/// and with nothing left the resolution goes on. (Every answer naming one was refused, for ever.)
#[test]
fn cr_800_4a_an_open_sacrifice_stops_offering_what_left() {
    for own in [2, 0] {
        let mut g = pod(3);
        let lent: Vec<CardId> = (0..3).map(|_| ready(&mut g, 2, catalog::grizzly_bears())).collect();
        for &c in &lent {
            g.battlefield_find_mut(c).unwrap().controller = 1;
        }
        let mine: Vec<CardId> = (0..own).map(|_| ready(&mut g, 1, catalog::hill_giant())).collect();
        g.players[1].wants_ui = true;
        let ballad = hand(&mut g, 0, catalog::mycelic_ballad());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell {
            card_id: ballad,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.concede(2);
        if own > 0 {
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(mine.clone()))).unwrap();
        }
        assert!(g.pending_decision.is_none());
        assert!(mine.iter().all(|&c| in_graveyard(&g, 1, c)));
        assert_eq!(life(&g, 0), 22, "the rest of the spell resolved");
    }
}

/// CR 603.3d / 608.2b — the same for a trigger's target: the defending player leaves while the attacker aims at them.
#[test]
fn cr_800_4a_a_trigger_aimed_at_who_left_goes_on() {
    let mut g = pod(3);
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    let dwarf = ready(&mut g, 0, catalog::moradins_disciples());
    g.players[0].wants_ui = true;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let strike = Attack { attacker: dwarf, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![strike])).unwrap();
    while !matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::ChooseTarget { .. })) {
        let answer = DecisionAnswer::TriggerOrder(vec![]);
        g.perform_action(GameAction::SubmitDecision(answer)).unwrap();
    }
    g.concede(1);
    assert!(g.pending_decision.is_none());
    until(&mut g, 0, TurnStep::PostCombatMain);
}
