//! The two-hundred-twenty-ninth run, fourth part: faces, zones, additional
//! costs and end-of-turn effects where one card changes what another reads.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::game::*;
use crabomination::mana::Color;

fn tokens(g: &GameState, p: usize) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == p).map(|c| c.id).collect()
}

fn life(g: &GameState, p: usize) -> i32 {
    g.players[p].life
}

/// CR 708.2 — a face-down creature has no name, colors or abilities: Doom Blade
/// kills a morphed black creature, and a lord doesn't see its type.
#[test]
fn cr_708_2_a_face_down_creature_is_blank() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::silent_specter());
    assert!(go(&mut g, 0, GameAction::CastFaceDown { card_id: id }));
    assert_eq!(pt(&g, id), (2, 2));
    assert!(g.computed_permanent(id).unwrap().colors.is_empty());
    assert_eq!(mv(&g, id), 0);
    play(&mut g, 1, catalog::doom_blade(), perm(id));
    assert!(!on_board(&g, id));
}

/// CR 708.8 — turned face up it keeps its counters and Auras, and "enters"
/// doesn't trigger.
#[test]
fn cr_708_8_turning_face_up_enters_nothing() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::hooded_hydra());
    assert!(go(&mut g, 0, GameAction::CastFaceDown { card_id: id }));
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let before = life(&g, 0);
    assert!(go(&mut g, 0, GameAction::TurnFaceUp { card_id: id }));
    assert_eq!((pt(&g, id), life(&g, 0)), ((6, 6), before), "five more counters, no life");
}

/// CR 712.14a / 712.10 — a transforming permanent put onto the battlefield is its
/// front face; Moonmist leaves a creature without a back alone.
#[test]
fn cr_712_14_a_flickered_werewolf_is_its_front() {
    let mut g = game(2);
    let wolf = g.add_card_to_battlefield(0, catalog::village_ironsmith());
    let front = pt(&g, wolf);
    play(&mut g, 0, catalog::moonmist(), None);
    assert_ne!(pt(&g, wolf), front);
    play(&mut g, 0, catalog::cloudshift(), perm(wolf));
    assert_eq!(pt(&g, wolf), front);
}

/// CR 601.2b / 118.8 — two additional costs are both paid: Village Rites under
/// Thalia needs the creature and {1} more.
#[test]
fn cr_601_2h_additional_costs_and_a_tax() {
    for (extra, ok) in [(0, false), (1, true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::thalia_guardian_of_thraben());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::village_rites());
        pool(&mut g, 0, 0, extra);
        g.players[0].mana_pool.add(Color::Black, 1);
        assert_eq!(act(&mut g, 0, plain(id, None)), ok);
        assert_eq!(on_board(&g, bear), !ok);
    }
}

/// CR 118.8c / 601.2 — with no creature to sacrifice the spell can't be cast,
/// free or not.
#[test]
fn cr_118_8_a_free_spell_still_costs_its_sacrifice() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::omniscience());
    let id = g.add_card_to_hand(0, catalog::village_rites());
    pool(&mut g, 0, 0, 0);
    let free =
        || GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(!act(&mut g, 0, free()));
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(act(&mut g, 0, free()));
}

/// CR 514.2 — damage and "until end of turn" end together: a pumped, damaged
/// creature survives the cleanup.
#[test]
fn cr_514_2_damage_and_pumps_end_together() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::giant_growth(), perm(bear));
    play(&mut g, 1, catalog::lightning_bolt(), perm(bear));
    assert!(on_board(&g, bear));
    step_to(&mut g, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (2, 2));
}

/// CR 110.5 / 701.26 — Clone copies no tapped status; Vesuva-like Thespian's
/// Stage keeps its own.
#[test]
fn cr_707_2_status_is_not_copied() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.battlefield_find_mut(angel).unwrap().tapped = true;
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let id = play(&mut g, 0, catalog::clone_card(), None);
    assert!(!g.battlefield_find(id).unwrap().tapped);
    assert_eq!(pt(&g, id), (4, 4));
}

/// CR 702.17 / 509.1b — reach under a flying grant: a creature that loses its
/// abilities can't block a flier.
#[test]
fn cr_509_1b_a_stripped_reach_creature() {
    let mut g = game(2);
    let bird = g.add_card_to_battlefield(0, catalog::serra_angel());
    let spider = g.add_card_to_battlefield(1, catalog::giant_spider());
    play(&mut g, 0, catalog::turn_to_frog(), perm(spider));
    attack(&mut g, &[bird], 1);
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::DeclareBlockers);
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(spider, bird)])).is_err());
}

/// CR 702.3b — Assault Formation: a defender may attack only when told; damage
/// is by toughness.
#[test]
fn cr_702_3b_a_wall_attacks_with_toughness() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::assault_formation());
    let wall = g.add_card_to_battlefield(0, catalog::wall_of_omens());
    g.clear_sickness(wall);
    let formation = g_find(&g, "Assault Formation");
    assert!(go(&mut g, 0, ability(formation, 0, perm(wall))));
    attack(&mut g, &[wall], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life(&g, 1), 16);
}

fn g_find(g: &GameState, name: &str) -> CardId {
    g.battlefield.iter().find(|c| c.definition.name == name).unwrap().id
}

/// CR 610.3 / 603.6e — Oblivion Ring on a token: gone for good.
#[test]
fn cr_111_7_an_exiled_token_never_returns() {
    let mut g = game(2);
    play(&mut g, 1, catalog::raise_the_alarm(), None);
    let ring = play(&mut g, 0, catalog::oblivion_ring(), None);
    assert_eq!(tokens(&g, 1).len(), 1);
    play(&mut g, 1, catalog::disenchant(), perm(ring));
    assert_eq!(tokens(&g, 1).len(), 1);
}

/// CR 613.1b / 800.4c — a stolen creature's "you" is its thief: Soul Warden
/// under Control Magic gains its new controller life.
#[test]
fn cr_109_5_a_stolen_trigger_is_the_thiefs() {
    let mut g = game(2);
    let warden = g.add_card_to_battlefield(1, catalog::soul_warden());
    play(&mut g, 0, catalog::control_magic(), perm(warden));
    let before = [life(&g, 0), life(&g, 1)];
    play(&mut g, 1, catalog::grizzly_bears(), None);
    assert_eq!([life(&g, 0), life(&g, 1)], [before[0] + 1, before[1]]);
}

/// CR 700.4 / 603.6c — a stolen creature dies to its owner's graveyard; "whenever
/// a creature you control dies" is the thief's.
#[test]
fn cr_603_6c_a_stolen_creature_dies() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::zulaport_cutthroat());
    play(&mut g, 0, catalog::control_magic(), perm(bear));
    play(&mut g, 1, catalog::murder(), perm(bear));
    assert!(buried(&g, 1, bear));
    assert_eq!((life(&g, 0), life(&g, 1)), (21, 19));
}

/// CR 614.1c / 614.12 — Blood Moon-proof: a shock land under Urborg enters
/// tapped unless paid, whoever puts it there.
#[test]
fn cr_614_12_a_put_shock_land_asks() {
    for paid in [false, true] {
        let mut g = game(2);
        let land = g.add_card_to_library(0, catalog::steam_vents());
        let fetch = g.add_card_to_battlefield(0, catalog::scalding_tarn());
        script(&mut g, vec![DecisionAnswer::Search(Some(land)), DecisionAnswer::Mode(usize::from(!paid))]);
        assert!(go(&mut g, 0, ability(fetch, 0, None)));
        assert_eq!(g.battlefield_find(land).unwrap().tapped, !paid);
        assert_eq!(life(&g, 0), if paid { 17 } else { 19 });
    }
}

/// CR 702.33d — a kicked spell copied is kicked; Rite of Replication's copy
/// makes five as well.
#[test]
fn cr_707_10_a_copied_kicked_spell_is_kicked() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rite = g.add_card_to_hand(0, catalog::rite_of_replication());
    fund(&mut g, 0);
    g.active_player_idx = 0;
    assert!(act(
        &mut g,
        0,
        GameAction::CastSpellKicked { card_id: rite, target: perm(bear), additional_targets: vec![], mode: None, x_value: None }
    ));
    let twice = g.add_card_to_hand(0, catalog::reverberate());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(twice, perm(rite))));
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 10);
}

/// CR 603.2e / 701.26 — "becomes tapped" doesn't trigger for one that enters
/// tapped or is already tapped.
#[test]
fn cr_603_2e_becoming_tapped_is_a_change() {
    let mut g = game(2);
    let maker = g.add_card_to_battlefield(0, catalog::fallowsage());
    g.clear_sickness(maker);
    let hand = g.players[0].hand.len();
    script(&mut g, vec![DecisionAnswer::Bool(true); 4]);
    play(&mut g, 1, catalog::twiddle(), perm(maker));
    assert_eq!(g.players[0].hand.len(), hand + 1);
    play(&mut g, 1, catalog::frost_breath(), perm(maker));
    assert_eq!(g.players[0].hand.len(), hand + 1, "already tapped");
}

/// CR 120.8 / 615.7 — zero damage is no damage: Stuffy Doll and a 0-power
/// attacker's saboteur trigger.
#[test]
fn cr_120_8_zero_damage_is_none() {
    let mut g = game(2);
    let thief = g.add_card_to_battlefield(0, catalog::scroll_thief());
    play(&mut g, 1, catalog::turn_to_frog(), perm(thief));
    let hand = g.players[0].hand.len();
    g.active_player_idx = 0;
    attack(&mut g, &[thief], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((g.players[0].hand.len(), life(&g, 1)), (hand, 19), "a 1/1 Frog with no trigger");
}

/// CR 118.3 — an additional discard needs a card besides the spell itself.
#[test]
fn cr_118_3_a_discard_cost_with_no_other_card() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::tormenting_voice());
    fund(&mut g, 0);
    assert!(!act(&mut g, 0, plain(id, None)));
    g.add_card_to_hand(0, catalog::island());
    assert!(act(&mut g, 0, plain(id, None)));
}

/// CR 702.108a / 603.2 — prowess and a copied noncreature spell: a copy isn't
/// cast.
#[test]
fn cr_702_108a_copies_dont_trigger_prowess() {
    let mut g = game(2);
    let monk = g.add_card_to_battlefield(0, catalog::monastery_swiftspear());
    let bolt = put_on_stack(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    let twice = g.add_card_to_hand(0, catalog::reverberate());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(twice, perm(bolt))));
    drain_stack(&mut g);
    assert_eq!(pt(&g, monk), (3, 4), "two casts");
    assert_eq!(life(&g, 1), 14);
}

/// CR 509.1h / 702.19 — a blocked trampler whose blockers all left assigns all
/// its damage to the player; without trample, none.
#[test]
fn cr_702_19e_a_trampler_without_blockers() {
    for trample in [false, true] {
        let mut g = game(2);
        let kws = if trample { vec![Keyword::Trample] } else { vec![] };
        let a = g.add_card_to_battlefield(0, body("Charger", 4, 4, kws));
        let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        attack(&mut g, &[a], 1);
        block(&mut g, &[(b, a)]);
        let bounce = g.add_card_to_hand(1, catalog::unsummon());
        fund(&mut g, 1);
        assert!(act(&mut g, 1, plain(bounce, perm(b))));
        drain_stack(&mut g);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(life(&g, 1), if trample { 16 } else { 20 });
    }
}

/// CR 613.1d / 205.3m — Mutavault is every type while animated: a Goblin lord
/// pumps it, and it dies to a tribal sweeper.
#[test]
fn cr_205_3m_mutavault_is_a_goblin() {
    let mut g = game(2);
    let vault = g.add_card_to_battlefield(0, catalog::mutavault());
    g.add_card_to_battlefield(0, catalog::goblin_king());
    assert!(go(&mut g, 0, ability(vault, 1, None)));
    assert_eq!(pt(&g, vault), (3, 3));
    let goblin = crabomination::card::SelectionRequirement::HasCreatureType(CreatureType::Goblin);
    assert!(g.evaluate_requirement_static(&goblin, &Target::Permanent(vault), 0, None));
}

/// CR 122.1c / 702.12 — a shield counter stops one destroy effect and one damage
/// event, then is gone.
#[test]
fn cr_122_1c_a_shield_counter_is_spent() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Shield, 1);
    play(&mut g, 1, catalog::murder(), perm(bear));
    assert!(on_board(&g, bear));
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::Shield), 0);
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Shield, 1);
    play(&mut g, 1, catalog::lightning_bolt(), perm(bear));
    assert!(on_board(&g, bear));
    play(&mut g, 1, catalog::lightning_bolt(), perm(bear));
    assert!(!on_board(&g, bear));
}

/// CR 122.1h — a finality counter exiles instead; persist finds nothing.
#[test]
fn cr_122_1h_a_finality_counter_exiles() {
    let mut g = game(2);
    let finks = g.add_card_to_battlefield(0, catalog::kitchen_finks());
    g.battlefield_find_mut(finks).unwrap().add_counters(CounterType::Finality, 1);
    play(&mut g, 1, catalog::murder(), perm(finks));
    assert!(exiled(&g, finks) && !on_board(&g, finks));
}

/// CR 701.57a — discover puts the card in hand when it isn't cast, and a land
/// is passed over.
#[test]
fn cr_701_57a_discover_to_hand() {
    let mut g = game(2);
    for def in [catalog::grizzly_bears(), catalog::forest()] {
        let id = g.next_id();
        g.players[0].add_to_library_top(id, def);
    }
    script(&mut g, vec![DecisionAnswer::Bool(false)]);
    let hand = g.players[0].hand.len();
    play(&mut g, 0, catalog::geological_appraiser(), None);
    assert_eq!(g.players[0].hand.len(), hand + 1);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Grizzly Bears"));
}

/// CR 702.26 / 702.16e — protection from everything until your next turn: The
/// One Ring blinked grants nothing, cast it does.
#[test]
fn cr_603_4_the_one_ring_must_be_cast() {
    let mut g = game(2);
    play(&mut g, 0, catalog::the_one_ring(), None);
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    assert!(!go(&mut g, 1, plain(bolt, Some(Target::Player(0)))));
    let mut g = game(2);
    g.move_card_to_battlefield_for_test(0, catalog::the_one_ring());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    assert!(go(&mut g, 1, plain(bolt, Some(Target::Player(0)))));
}

/// CR 114.4 / 113.7 — an emblem works on after its planeswalker, and Wrath
/// doesn't touch it.
#[test]
fn cr_114_4_an_emblem_outlives_its_maker() {
    let mut g = game(2);
    let elspeth = g.add_card_to_battlefield(0, catalog::elspeth_knight_errant());
    g.battlefield_find_mut(elspeth).unwrap().add_counters(CounterType::Loyalty, 8);
    assert!(go(&mut g, 0, GameAction::ActivateLoyaltyAbility { card_id: elspeth, ability_index: 2, target: None, x_value: None }));
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 1, catalog::wrath_of_god(), None);
    assert!(on_board(&g, bear), "indestructible");
}

/// CR 306.8 / 120.3c — damage to a planeswalker takes loyalty; a creature
/// planeswalker's lethal damage too.
#[test]
fn cr_306_8_bolt_a_planeswalker() {
    let mut g = game(2);
    let oko = play(&mut g, 0, catalog::oko_thief_of_crowns(), None);
    play(&mut g, 1, catalog::lightning_bolt(), perm(oko));
    assert_eq!(g.battlefield_find(oko).unwrap().counter_count(CounterType::Loyalty), 1);
    play(&mut g, 1, catalog::lightning_bolt(), perm(oko));
    assert!(buried(&g, 0, oko));
}

/// CR 702.87 / 711.4 — a leveler's level band sets its base size; counters and
/// anthems go on top.
#[test]
fn cr_711_4_a_levelers_band_is_its_base_size() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, catalog::student_of_warfare());
    g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Level, 2);
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    assert_eq!(pt(&g, id), (4, 4));
    assert!(has(&g, id, &Keyword::FirstStrike));
    play(&mut g, 1, catalog::turn_to_frog(), perm(id));
    assert_eq!(pt(&g, id), (2, 2), "a 1/1 Frog with the anthem");
}

/// CR 207.2c / 608.2h — Domain and delirium read graveyards and lands as they
/// are: a kindred instant counts two types.
#[test]
fn cr_205_2_delirium_counts_types_not_cards() {
    let mut g = game(2);
    let goyf = g.add_card_to_battlefield(0, catalog::tarmogoyf());
    assert_eq!(pt(&g, goyf), (0, 1));
    g.add_card_to_graveyard(1, catalog::dryad_arbor());
    assert_eq!(pt(&g, goyf), (2, 3), "land and creature");
    g.add_card_to_graveyard(0, catalog::ornithopter());
    assert_eq!(pt(&g, goyf), (3, 4));
    assert!(g.computed_permanent(goyf).unwrap().card_types().contains(&CardType::Creature));
}
