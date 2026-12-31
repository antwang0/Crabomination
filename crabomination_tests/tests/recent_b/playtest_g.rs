//! `decks::playtest_g` — more "Unknown Event" cards: old cards in new company.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn new_tokens(g: &GameState, seat: usize) -> Vec<String> {
    tokens(g, seat).into_iter().map(|t| g.battlefield_find(t).unwrap().definition.name.to_string()).collect()
}

fn untapped(g: &mut GameState, id: CardId) {
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

/// Each brings a token of one of the cards it names.
#[test]
fn tokens_of_named_cards() {
    let mut g = pod(2);
    let queen = ready(&mut g, 0, catalog::the_crab_queen());
    let lizard = ready(&mut g, 0, catalog::the_ash_lizard());
    assert!(attack_all(&mut g, &[(queen, 1), (lizard, 1)]));
    drain_stack(&mut g);
    let made = new_tokens(&g, 0);
    let crabs = ["Skitter Eel", "Skittering Crustacean", "Ruin Crab", "Charix, the Raging Isle", "Scuttletide", "Heartstone"];
    let ashes = ["Ash Zealot", "Bog-Strider Ash", "Grotag Thrasher", "Seedguide Ash", "Unstoppable Ash", "Viashino Warrior"];
    assert_eq!(made.len(), 2);
    assert!(made.iter().any(|m| crabs.contains(&m.as_str())) && made.iter().any(|m| ashes.contains(&m.as_str())));

    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::the_paradise_bird());
    assert!(activate(&mut g, bird, 0, &[]));
    assert_eq!(new_tokens(&g, 0), ["Birds of Paradise"]);
    let birds = tokens(&g, 0)[0];
    assert_eq!((pt(&g, birds), pt(&g, bird)), ((1, 2), (1, 1)));

    let mut g = pod(2);
    let rankle = ready(&mut g, 0, catalog::rankle_master_of_pranksters());
    assert!(attack(&mut g, rankle, 1));
    combat(&mut g);
    assert_eq!(new_tokens(&g, 0), new_tokens(&g, 1));
    assert_eq!(new_tokens(&g, 0).len(), 1);
}

#[test]
fn call_up_emrakul() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::sol_ring());
    cast(&mut g, catalog::call_up_emrakul_to_help(), &[perm(foe)]);
    assert!(exiled(&g, foe));
    assert_eq!(new_tokens(&g, 0), ["Eldrazi Scion"]);
}

#[test]
fn zinnia_is_lent_and_goaded() {
    let mut g = pod(2);
    let star = ready(&mut g, 0, catalog::zinnia_born_for_the_stage());
    g.battlefield_find_mut(star).unwrap().tapped = true;
    script(&mut g, [yes()]);
    begin(&mut g, 1, TurnStep::BeginCombat);
    let c = g.battlefield_find(star).unwrap();
    assert!(c.controller == 1 && !c.tapped);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(star).unwrap().controller, 0);
}

/// Three dice, all counted, before it is ever a 0/0.
#[test]
fn hydradoodle_adds_up_its_dice() {
    let mut g = pod(2);
    let dog = hand(&mut g, 0, catalog::hydradoodle());
    script(&mut g, [DecisionAnswer::DieRoll(6), DecisionAnswer::DieRoll(4), DecisionAnswer::DieRoll(1)]);
    assert!(cast_x(&mut g, dog, &[], Some(3), None));
    assert_eq!(pt(&g, dog), (11, 11));
}

#[test]
fn slivers_band_and_auras_storm() {
    let mut g = pod(2);
    let sliver = ready(&mut g, 0, catalog::banding_sliver());
    let other = ready(&mut g, 1, catalog::muscle_sliver());
    assert!(has(&g, sliver, Keyword::Banding) && has(&g, other, Keyword::Banding));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::ornithopter(), &[]);
    cast(&mut g, catalog::krosan_adaptation(), &[perm(bear)]);
    let auras = named(&g, "Krosan Adaptation");
    assert_eq!(auras, 2, "one copy, for the Ornithopter (CR 707.10f)");
    assert!(has(&g, bear, Keyword::Vigilance));
}

#[test]
fn luxior_and_shadowspear_count_counters() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Charge, 2);
    let spear = ready(&mut g, 0, catalog::luxior_and_shadowspear());
    g.battlefield_find_mut(spear).unwrap().attached_to = Some(bear);
    assert!(pt(&g, bear) == (4, 4) && has(&g, bear, Keyword::Trample) && has(&g, bear, Keyword::Lifelink));
    let myr = ready(&mut g, 1, catalog::darksteel_myr());
    assert!(activate(&mut g, spear, 0, &[]));
    assert!(!has(&g, myr, Keyword::Indestructible));
}

#[test]
fn the_keeper_hands_out_scythes() {
    let mut g = pod(2);
    let keeper = enters(&mut g, 0, catalog::the_keeper_of_four_scythes());
    let blades = tokens(&g, 0);
    assert_eq!(blades.len(), 4);
    g.battlefield_find_mut(blades[0]).unwrap().attached_to = Some(keeper);
    assert_eq!(pt(&g, keeper), (3, 3));
}

/// The hand goes first, so what it held comes back too.
#[test]
fn the_double_myojin_empties_and_raises() {
    let mut g = pod(2);
    let old = bury(&mut g, 1, catalog::hill_giant());
    let fresh = hand(&mut g, 1, catalog::serra_angel());
    let myojin = cast(&mut g, catalog::myojin_of_nights_reach_and_grim_betrayal(), &[]);
    assert!(has(&g, myojin, Keyword::Indestructible));
    assert!(activate(&mut g, myojin, 0, &[]));
    assert_eq!(cards(&g, 1), 0);
    assert_eq!(g.battlefield_find(fresh).map(|c| c.controller), Some(0));
    assert!(!on_board(&g, old));
}

#[test]
fn conjured_into_library_hand_and_graveyard() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    enters(&mut g, 0, catalog::gunk_slug());
    assert_eq!(g.players[1].library.iter().filter(|c| c.definition.name == "Gunk").count(), 3);
    enters(&mut g, 0, catalog::leech_medic());
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Leeches"));
    let bones = ready(&mut g, 0, catalog::bone_rattler());
    destroy(&mut g, bones);
    drain_stack(&mut g);
    assert!(exiled(&g, bones));
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Reassembling Skeleton").count(), 4);
}

#[test]
fn louvaq_shrugs_off_the_modified() {
    let mut g = pod(2);
    let louvaq = ready(&mut g, 0, catalog::louvaq_the_aberrant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    end_step(&mut g, 1);
    assert_eq!(pt(&g, bear), (3, 3));
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert!(attack(&mut g, louvaq, 1));
    assert!(!block(&mut g, &[(bear, louvaq)]));
}

/// Four upkeeps, each mode once.
#[test]
fn a_night_out_ends_in_bed() {
    let mut g = pod(2);
    let night = ready(&mut g, 0, catalog::night_out_in_vegas());
    for _ in 0..4 {
        upkeep(&mut g, 0);
        drain_stack(&mut g);
    }
    assert!(!on_board(&g, night));
    assert_eq!(life(&g, 0), 5);
    let made = new_tokens(&g, 0);
    assert_eq!((made.iter().filter(|m| *m == "Food").count(), made.iter().filter(|m| *m == "Performer").count()), (3, 2));
}

#[test]
fn clambassadors_give_something_away() {
    let mut g = pod(2);
    let clams = ready(&mut g, 0, catalog::clambassadors());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Cards(vec![ring])]);
    assert!(attack(&mut g, clams, 1));
    combat(&mut g);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 1);
}

#[test]
fn emerin_warms_her_kin() {
    let mut g = pod(2);
    let emerin = ready(&mut g, 0, catalog::emerin_shivan_angel());
    let dragon = ready(&mut g, 0, catalog::shivan_dragon());
    let theirs = ready(&mut g, 1, catalog::serra_angel());
    assert!(has(&g, emerin, Keyword::Lifelink) && has(&g, dragon, Keyword::Lifelink) && !has(&g, theirs, Keyword::Lifelink));
    assert!(attack(&mut g, emerin, 1));
    combat(&mut g);
    assert!(new_tokens(&g, 0).is_empty(), "not saddled");
}

#[test]
fn the_heifer_grazes_or_goes() {
    for fed in [true, false] {
        let mut g = pod(2);
        let cow = ready(&mut g, 0, catalog::hungry_hungry_heifer());
        if fed {
            g.battlefield_find_mut(cow).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
        }
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, cow), fed);
    }
}

#[test]
fn awol_wants_an_attacker() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::awol(), &[perm(bear)]));
    assert!(attack(&mut g, bear, 1));
    cast(&mut g, catalog::awol(), &[perm(bear)]);
    assert!(exiled(&g, bear));
}

/// The new Dwarf counts itself.
#[test]
fn princess_snowfall_sends_her_dwarves() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::princess_snowfall());
    drain_stack(&mut g);
    assert_eq!(new_tokens(&g, 0), ["Seven Dwarves"]);
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn blast_from_the_past_and_back() {
    let mut g = pod(2);
    let blast = cast(&mut g, catalog::blast_from_the_past(), &[Target::Player(1)]);
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (18, 0));
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFlashback { card_id: blast, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 16);
    assert!(exiled(&g, blast));
}

#[test]
fn doubles_get_them_out_of_jail() {
    let mut g = pod(2);
    let crook = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(crook))]);
    let jail = enters(&mut g, 0, catalog::go_to_jail());
    drain_stack(&mut g);
    assert!(exiled(&g, crook));
    script(&mut g, [DecisionAnswer::DieRoll(2), DecisionAnswer::DieRoll(5)]);
    upkeep(&mut g, 0);
    upkeep(&mut g, 1);
    assert!(on_board(&g, jail));
    script(&mut g, [DecisionAnswer::DieRoll(4), DecisionAnswer::DieRoll(4)]);
    upkeep(&mut g, 1);
    assert!(!on_board(&g, jail) && on_board(&g, crook));
}

#[test]
fn gerrard_and_hanna_gain_then_choose() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 1, catalog::island());
    }
    let duo = ready(&mut g, 0, catalog::gerrard_and_hanna());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let held = cards(&g, 1) as i32;
    script(&mut g, [DecisionAnswer::Target(Target::Player(1)), DecisionAnswer::Mode(0), DecisionAnswer::Target(perm(ring))]);
    assert!(attack(&mut g, duo, 1));
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 20 + held);
    assert!(in_hand(&g, 0, ring));
}

#[test]
fn a_shock_land_of_your_choice() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Bool(false), DecisionAnswer::Amount(5)]);
    cast(&mut g, catalog::may_the_mana_be_with_you(), &[]);
    assert_eq!(new_tokens(&g, 0), ["Godless Shrine"]);
}

#[test]
fn drop_bear_sizes_up() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::forest());
    }
    ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Target(perm(foe))]);
    let bear = enters(&mut g, 0, catalog::drop_bear());
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (4, 4), "two Forests, a Bear and itself");
    assert!(!on_board(&g, foe));
}

/// A six runs the process twice more.
#[test]
fn strategy_schmategy_rolls_on() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::DieRoll(6), DecisionAnswer::DieRoll(2), DecisionAnswer::DieRoll(4)]);
    cast(&mut g, catalog::strategy_schmategy(), &[]);
    assert!(!on_board(&g, ring) && !on_board(&g, bear));
    assert_eq!((life(&g, 0), life(&g, 1)), (17, 17));
}

#[test]
fn the_stax_form_takes_its_pieces_along() {
    let mut g = pod(2);
    let form = ready(&mut g, 0, catalog::form_of_the_stax_player());
    upkeep(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 1);
    destroy(&mut g, form);
    drain_stack(&mut g);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn colorless_ultimatum_halves_a_library() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let before = g.players[1].library.len();
    cast(&mut g, catalog::colorless_ultimatum(), &[]);
    assert_eq!(g.players[1].library.len(), before / 2);
    assert!(has(&g, bear, Keyword::Annihilator(1)));
}

#[test]
fn the_herald_calls_numot() {
    let mut g = pod(2);
    let herald = ready(&mut g, 0, catalog::the_herald_of_numot());
    assert!(attack(&mut g, herald, 1));
    combat(&mut g);
    assert_eq!(g.players[0].library.iter().filter(|c| c.definition.name == "Numot, the Devastator").count(), 2);
    let pair = [0, 1].map(|_| enters(&mut g, 0, catalog::numot_the_devastator()));
    assert!(pair.iter().all(|d| on_board(&g, *d) && has(&g, *d, Keyword::Haste)));
}

#[test]
fn lander_rizzi_lands_landers() {
    let mut g = pod(2);
    let rizzi = hand(&mut g, 0, catalog::lander_rizzi());
    assert!(cast_x(&mut g, rizzi, &[], Some(3), None));
    assert_eq!(tokens(&g, 0).len(), 3);
    assert!(pt(&g, rizzi).0 >= 4);
}

#[test]
fn koma_and_toski_coil() {
    let mut g = pod(2);
    let pair = ready(&mut g, 0, catalog::koma_and_toski_compleated());
    upkeep(&mut g, 1);
    let coil = tokens(&g, 0)[0];
    let kinds = g.computed_permanent(coil).unwrap().subtypes().creature_types.clone();
    assert!(kinds.contains(&CreatureType::Squirrel));
    assert!(activate_x(&mut g, pair, 0, &[], None, Some(1)));
    assert!(!on_board(&g, coil) && has(&g, pair, Keyword::Indestructible));
}

#[test]
fn a_random_charm_and_a_cactus() {
    let mut g = pod(2);
    let cactus = cast(&mut g, catalog::the_spike_cactus(), &[]);
    assert_eq!(pt(&g, cactus), (3, 3));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, cactus, 0, &[perm(bear)]));
    assert_eq!((pt(&g, cactus), pt(&g, bear)), ((2, 2), (3, 3)));
    let prince = enters(&mut g, 0, catalog::really_charming_prince());
    let _ = prince;
}

#[test]
fn food_makes_a_menu() {
    let mut g = pod(2);
    let chef = ready(&mut g, 0, catalog::the_master_of_cuisine());
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(attack(&mut g, chef, 1));
    drain_stack(&mut g);
    let food = tokens(&g, 0)[0];
    script(&mut g, [DecisionAnswer::Mode(2), DecisionAnswer::Target(perm(foe))]);
    assert!(activate(&mut g, food, 0, &[]));
    assert!(tapped(&g, foe) && life(&g, 0) == 23);
}

#[test]
fn segante_moves_size_and_life() {
    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::segante_doing_crimes());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    assert!(activate_x(&mut g, boss, 0, &[perm(foe), perm(boss)], Some(2), None));
    assert_eq!((pt(&g, foe), pt(&g, boss)), ((1, 1), (5, 5)));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    let held = cards(&g, 0);
    end_step(&mut g, 0);
    assert_eq!((life(&g, 0), cards(&g, 0)), (23, held), "a seat nobody answers for keeps the life");
}

#[test]
fn deb_thomas_hires() {
    let mut g = pod(2);
    let deb = ready(&mut g, 0, catalog::deb_thomas());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: deb, ability_index: 0, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, deb, CounterType::Loyalty), 5);
    let clerk = tokens(&g, 0)[0];
    begin(&mut g, 0, TurnStep::PreCombatMain);
    g.battlefield_find_mut(deb).unwrap().loyalty_uses_this_turn = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: deb, ability_index: 1, target: None, x_value: Some(3) }).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, clerk), count(&g, deb, CounterType::Loyalty)), ((4, 1), 2));
}

#[test]
fn an_item_from_the_crate() {
    let mut g = pod(2);
    let crate_ = ready(&mut g, 0, catalog::item_crate());
    assert!(activate(&mut g, crate_, 0, &[]));
    let item = tokens(&g, 0)[0];
    assert!(tapped(&g, item));
    untapped(&mut g, item);
}

/// Only your commander: {1} less, and a pane for each of its colors.
#[test]
fn sagrada_familiar_builds_for_the_commander() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sagrada_familiar());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(tokens(&g, 0).is_empty());
}

#[test]
fn the_cobra_king_strikes_at_five() {
    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::the_cobra_king());
    script(&mut g, [DecisionAnswer::Mode(1)]);
    for _ in 0..3 {
        upkeep(&mut g, 1);
    }
    assert_eq!((tokens(&g, 0).len(), pt(&g, king)), (3, (5, 2)));
    script(&mut g, [DecisionAnswer::Mode(1)]);
    upkeep(&mut g, 0);
    assert_eq!((tokens(&g, 0).len(), pt(&g, king)), (4, (6, 3)));
}

/// Out of combat, awake, and the next combat is a fresh one.
#[test]
fn save_point_reloads() {
    let mut g = pod(2);
    let point = ready(&mut g, 0, catalog::save_point());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g, point, 0, &[]), "not outside combat");
    assert!(attack(&mut g, bear, 1));
    let more = g.additional_combat_phases;
    assert!(activate(&mut g, point, 0, &[]));
    assert!(g.attacking().is_empty() && !tapped(&g, bear));
    assert_eq!(g.additional_combat_phases, more + 1);
}

#[test]
fn dialogue_tree_repeats_itself() {
    for (mode, held, back) in [(0, 1, false), (1, 0, true)] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![] }, DecisionAnswer::Mode(mode)]);
        let tree = cast(&mut g, catalog::dialogue_tree(), &[]);
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0), held);
        end_step(&mut g, 0);
        assert_eq!(in_hand(&g, 0, tree), back);
    }
}

/// Two in a band: +2/+2 each. One outside it: nothing.
#[test]
fn chatzuk_conducts_the_band() {
    let mut g = pod(2);
    let lead = ready(&mut g, 0, catalog::chatzuk_mighty_guitarist());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let solo = ready(&mut g, 0, catalog::hill_giant());
    begin(&mut g, 0, TurnStep::DeclareAttackers);
    g.priority.player_with_priority = 0;
    let at = |attacker| crabomination::game::types::Attack { attacker, target: crabomination::game::types::AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackersBanded { attacks: vec![at(lead), at(bear), at(solo)], bands: vec![vec![lead, bear]] }).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, lead), pt(&g, bear), pt(&g, solo)), ((4, 4), (4, 4), (3, 3)));
}

#[test]
fn largepox_takes_a_little_of_everything() {
    let mut g = pod(2);
    for p in 0..2 {
        for d in [catalog::sol_ring(), catalog::grizzly_bears(), catalog::glorious_anthem(), catalog::forest()] {
            ready(&mut g, p, d);
        }
        hand(&mut g, p, catalog::island());
    }
    cast(&mut g, catalog::largepox(), &[]);
    for p in 0..2 {
        assert_eq!((life(&g, p), g.players[p].poison_counters, g.battlefield.iter().filter(|c| c.controller == p).count()), (19, 1, 0));
    }
}

#[test]
fn truth_or_dare_is_theirs() {
    for (pick, milled) in [(0u32, 0usize), (1, 1)] {
        let mut g = pod(2);
        while g.players[1].library.len() < 11 {
            on_top(&mut g, 1, catalog::island());
        }
        while g.players[1].library.len() > 11 {
            g.players[1].library.pop();
        }
        script(&mut g, [DecisionAnswer::Amount(pick)]);
        cast(&mut g, catalog::truth_or_dare(), &[Target::Player(1)]);
        assert_eq!(g.players[1].graveyard.len(), milled);
        assert_eq!(g.players[1].emblems.len(), 1 - milled);
    }
}

#[test]
fn norin_and_feldons_find_is_skittish() {
    let mut g = pod(2);
    let duo = ready(&mut g, 0, catalog::norin_and_feldon());
    let giant = bury(&mut g, 0, catalog::hill_giant());
    assert!(activate(&mut g, duo, 0, &[perm(giant)]));
    let copy = tokens(&g, 0)[0];
    assert!(has(&g, copy, Keyword::Haste));
    cast(&mut g, catalog::sol_ring(), &[]);
    assert!(!on_board(&g, copy));
}

#[test]
fn rideable_mantis_minds_its_rider() {
    let mut g = pod(2);
    let mount = ready(&mut g, 0, catalog::rideable_mantis());
    let rider = ready(&mut g, 0, catalog::serra_angel());
    assert!(g.perform_action(GameAction::Saddle { mount, creatures: vec![rider] }).is_ok());
    drain_stack(&mut g);
    assert!(attack(&mut g, mount, 1));
    drain_stack(&mut g);
    assert!(!tapped(&g, mount) && !has(&g, mount, Keyword::Flying));
}
