//! Judge questions, twelfth part: drawing and discarding, damage in order, casting from other places.

use crabomination::card::CounterType;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

#[test]
fn cr_614_chains_of_mephistopheles_on_a_divination() {
    // Each draw that isn't the draw step's first: discard, then draw; nothing to discard mills.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::chains_of_mephistopheles());
    let a = hand(&mut g, 0, catalog::forest());
    let deck = g.players[0].library.len();
    cast(&mut g, catalog::divination(), &[]);
    // First: Forest discarded, a card drawn. Second: that card discarded, a card drawn.
    assert!(in_graveyard(&g, 0, a));
    assert_eq!((cards(&g, 0), g.players[0].library.len(), g.players[0].graveyard.len()), (1, deck - 2, 3));
    let mut g = pod(2);
    ready(&mut g, 1, catalog::chains_of_mephistopheles());
    let deck = g.players[0].library.len();
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!((cards(&g, 0), g.players[0].library.len(), g.players[0].graveyard.len()), (0, deck - 2, 3));
}

#[test]
fn cr_701_8_library_of_leng_keeps_a_discard() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::library_of_leng());
    let wurm = hand(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Discard(vec![wurm]), yes()]);
    cast(&mut g, catalog::mind_rot(), &[Target::Player(1)]);
    assert_eq!(g.players[1].library[0].id, wurm, "{}", asked(&g));
}

#[test]
fn cr_614_necropotence_skips_and_exiles() {
    let mut g = pod(2);
    let necro = ready(&mut g, 0, catalog::necropotence());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(0)]);
    assert!(exiled(&g, bear));
    // The card it takes comes at your next end step, not the opponent's.
    let held = cards(&g, 0);
    assert!(activate(&mut g, necro, 0, &[]));
    assert_eq!((life(&g, 0), cards(&g, 0)), (19, held));
    end_step(&mut g, 0);
    assert_eq!(cards(&g, 0), held + 1);
}

#[test]
fn cr_614_a_discarded_baloth() {
    let mut g = pod(2);
    let baloth = hand(&mut g, 1, catalog::obstinate_baloth());
    cast(&mut g, catalog::lilianas_specter(), &[]);
    assert!(on_board(&g, baloth));
    assert_eq!(life(&g, 1), 24);
    // Its own controller's effect puts it in the graveyard.
    let mut g = pod(2);
    let baloth = hand(&mut g, 0, catalog::obstinate_baloth());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(0)]);
    assert!(in_graveyard(&g, 0, baloth));
}

#[test]
fn cr_616_1_the_victim_orders_the_damage() {
    // Furnace of Rath doubles, Torbran adds two: 3 becomes 8 or 10, and the player who takes it picks.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::furnace_of_rath());
    ready(&mut g, 0, catalog::torbran_thane_of_red_fell());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 12);
}

#[test]
fn cr_616_1_doubled_then_halved() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::furnace_of_rath());
    ready(&mut g, 0, catalog::gratuitous_violence());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(life(&g, 1), 12);
}

#[test]
fn cr_121_5_a_sylvan_library_pays_for_what_it_keeps() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sylvan_library());
    let held = cards(&g, 0);
    let deck = g.players[0].library.len();
    script(&mut g, [yes()]);
    g.active_player_idx = 0;
    g.step = TurnStep::Draw;
    draws(&mut g, 0, 1);
    begin(&mut g, 0, TurnStep::Draw);
    let kept = cards(&g, 0) as i32 - held as i32;
    let paid = 20 - life(&g, 0);
    assert_eq!(kept, 1 + paid / 4, "{}", asked(&g));
    assert_eq!(g.players[0].library.len() as i32, deck as i32 - kept);
}

#[test]
fn cr_104_2_a_second_approach_wins_though_the_first_was_countered() {
    let mut g = pod(2);
    let first = announce(&mut g, 0, catalog::approach_of_the_second_sun(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(first)]);
    assert!(!g.is_game_over());
    let second = announce(&mut g, 0, catalog::approach_of_the_second_sun(), &[]);
    let _ = second;
    drain_stack(&mut g);
    assert_eq!(g.game_over, Some(Some(0)));
    // Resolved the first time it goes seventh from the top.
    let mut g = pod(2);
    let first = cast(&mut g, catalog::approach_of_the_second_sun(), &[]);
    assert_eq!(life(&g, 0), 27);
    assert_eq!(g.players[0].library.iter().position(|c| c.id == first), Some(6));
}

#[test]
fn cr_702_split_cards_and_a_scepter() {
    // CR 709.4d — Fire // Ice is mana value 4 off the stack: an Isochron Scepter can't have it.
    let mut g = pod(2);
    let fire = hand(&mut g, 0, catalog::fire_ice());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![fire])]);
    enters(&mut g, 0, catalog::isochron_scepter());
    assert!(in_hand(&g, 0, fire));
}

#[test]
fn cr_712_11_a_crucible_plays_the_land_on_the_back() {
    // "You may play lands from your graveyard": only the face being played counts (2020-09-25).
    let mut g = pod(2);
    ready(&mut g, 0, catalog::crucible_of_worlds());
    let bala = bury(&mut g, 0, catalog::bala_ged_recovery());
    let forest = bury(&mut g, 0, catalog::forest());
    assert!(g.perform_action(GameAction::PlayLandFromGraveyard(bala)).is_err());
    let mut both = g.clone();
    assert!(both.perform_action(GameAction::PlayLandBack(bala)).is_ok());
    assert_eq!(name(&both, bala), "Bala Ged Sanctuary");
    assert!(both.perform_action(GameAction::PlayLandFromGraveyard(forest)).is_err(), "it was the turn's land");
    assert!(g.perform_action(GameAction::PlayLandFromGraveyard(forest)).is_ok());
    // In the graveyard it is still no land card, and without a Crucible it stays there, front up.
    let mut g = pod(2);
    let bala = bury(&mut g, 0, catalog::bala_ged_recovery());
    assert!(g.perform_action(GameAction::PlayLandBack(bala)).is_err());
    assert_eq!(g.players[0].graveyard[0].definition.name, "Bala Ged Recovery");
    // Off the top of the library with an Oracle of Mul Daya, too.
    ready(&mut g, 0, catalog::oracle_of_mul_daya());
    let top = on_top(&mut g, 0, catalog::bala_ged_recovery());
    assert!(g.perform_action(GameAction::PlayLand(top)).is_err());
    assert!(g.perform_action(GameAction::PlayLandBack(top)).is_ok());
}

#[test]
fn cr_712_a_modal_land_returns_as_its_front() {
    let mut g = pod(2);
    let bala = hand(&mut g, 0, catalog::bala_ged_recovery());
    g.perform_action(GameAction::PlayLandBack(bala)).unwrap();
    assert_eq!(name(&g, bala), "Bala Ged Sanctuary");
    // CR 202.3b: mana value is the front face's for a transforming card, but a modal back is its own: 0.
    cast(&mut g, catalog::boomerang(), &[perm(bala)]);
    let card = g.players[0].hand.iter().find(|c| c.id == bala).unwrap();
    assert_eq!(card.definition.name, "Bala Ged Recovery");
}

#[test]
fn cr_118_9_as_foretold_casts_what_has_no_cost() {
    let mut g = pod(2);
    let foretold = ready(&mut g, 0, catalog::as_foretold());
    let vision = hand(&mut g, 0, catalog::ancestral_vision());
    let cast = |id, target| GameAction::CastSpellGrantedAlternative { card_id: id, target, additional_targets: vec![], mode: None, x_value: None };
    let _ = foretold;
    let held = cards(&g, 0);
    g.perform_action(cast(vision, Some(Target::Player(0)))).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 2);
    // Once each turn.
    let again = hand(&mut g, 0, catalog::ancestral_vision());
    assert!(g.perform_action(cast(again, Some(Target::Player(0)))).is_err());
}

#[test]
fn cr_701_a_top_of_the_library_lost_to_an_omen_machine() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::omen_machine());
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    let held = cards(&g, 1);
    draws(&mut g, 1, 1);
    assert_eq!(cards(&g, 1), held);
    begin(&mut g, 1, TurnStep::Draw);
    assert!(on_board(&g, bear));
    let forest = on_top(&mut g, 1, catalog::forest());
    begin(&mut g, 1, TurnStep::Draw);
    assert!(on_board(&g, forest));
}

#[test]
fn cr_603_a_proctor_taxes_what_enters() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::strict_proctor());
    g.players[0].mana_pool.empty();
    let held = cards(&g, 0);
    let elf = enters(&mut g, 0, catalog::elvish_visionary());
    assert!(on_board(&g, elf));
    assert_eq!(cards(&g, 0), held, "nothing to pay two with");
}

#[test]
fn cr_607_2a_a_vat_holds_one() {
    let mut g = pod(2);
    let vat = ready(&mut g, 0, catalog::mimic_vat());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    assert!(exiled(&g, bear), "{}", asked(&g));
    script(&mut g, [yes()]);
    destroy(&mut g, angel);
    assert!(exiled(&g, angel) && in_graveyard(&g, 1, bear));
    assert!(activate(&mut g, vat, 0, &[]));
    assert_eq!(named(&g, "Serra Angel"), 1);
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Serra Angel"), 0);
}

#[test]
fn cr_122_a_constrictor_adds_to_energy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::winding_constrictor());
    let sage = cast(&mut g, catalog::sage_of_shailas_claim(), &[]);
    let _ = sage;
    assert_eq!(g.players[0].energy, 4);
}

#[test]
fn cr_121_maralen_and_no_draws() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::maralen_of_the_mornsong());
    let bolt = g.add_card_to_library(1, catalog::lightning_bolt());
    let held = cards(&g, 1);
    draws(&mut g, 1, 3);
    assert_eq!(cards(&g, 1), held);
    script(&mut g, [DecisionAnswer::Search(Some(bolt))]);
    begin(&mut g, 1, TurnStep::Draw);
    assert!(in_hand(&g, 1, bolt));
    assert_eq!(life(&g, 1), 17);
}

#[test]
fn cr_702_a_wave_exiles_forever() {
    // Parallax Wave: the last exile resolves after the leave trigger, and that creature never comes back.
    let mut g = pod(2);
    let wave = ready(&mut g, 0, catalog::parallax_wave());
    let had = count(&g, wave, CounterType::Fade);
    put(&mut g, wave, CounterType::Fade, 5 - had);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, wave, 0, &[perm(bear)]));
    assert!(exiled(&g, bear));
    assert!(activate_by(&mut g, 0, wave, 0, &[perm(angel)]));
    cast_by(&mut g, 1, catalog::disenchant(), &[perm(wave)]);
    assert!(on_board(&g, bear));
    assert!(exiled(&g, angel));
}

#[test]
fn cr_502_7_phasing_brings_everything_along() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 2);
    let aura = ready(&mut g, 1, catalog::rancor());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    let visits = ready(&mut g, 0, catalog::soul_warden());
    let _ = visits;
    cast(&mut g, catalog::reality_ripple(), &[perm(bear)]);
    assert!(!on_board(&g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, bear), (6, 4), "the counters and the Rancor came back with it");
    assert_eq!(life(&g, 0), 20, "nothing entered");
}

#[test]
fn cr_603_a_hushbringer_hushes_deaths_too() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::hushbringer());
    let held = cards(&g, 0);
    let elf = cast(&mut g, catalog::elvish_visionary(), &[]);
    let _ = elf;
    assert_eq!(cards(&g, 0), held);
    ready(&mut g, 0, catalog::blood_artist());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_712_8a_a_modal_card_is_its_front_everywhere_else() {
    // Destroyed, a Malakir Mire is an instant card, no land card.
    let mut g = pod(2);
    let mire = hand(&mut g, 0, catalog::malakir_rebirth());
    g.perform_action(GameAction::PlayLandBack(mire)).unwrap();
    destroy(&mut g, mire);
    let card = g.players[0].graveyard.iter().find(|c| c.id == mire).unwrap();
    assert!(card.definition.is_instant() && !card.definition.is_land());
    // Flickered, its front face is no permanent: it stays in exile.
    let mut g = pod(2);
    let mire = hand(&mut g, 0, catalog::malakir_rebirth());
    g.perform_action(GameAction::PlayLandBack(mire)).unwrap();
    let ring = ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::ghostly_flicker(), &[perm(mire), perm(ring)]);
    assert!(exiled(&g, mire));
    // Tibalt, countered or killed, is Valki again.
    let mut g = pod(2);
    let valki = hand(&mut g, 0, catalog::valki_god_of_lies());
    flood(&mut g, 0);
    let back = GameAction::CastSpellBack { card_id: valki, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(back).unwrap();
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(valki)]);
    let card = g.players[0].graveyard.iter().find(|c| c.id == valki).unwrap();
    assert_eq!(card.definition.name, "Valki, God of Lies");
}

/// A seat short of lands plays the one on a modal card's back.
#[test]
fn a_bot_plays_the_land_on_the_back() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = pod(2);
    g.players[0].mana_pool.empty();
    let bala = hand(&mut g, 0, catalog::bala_ged_recovery());
    let action = HeuristicBot::new().next_action(&g, 0);
    assert!(matches!(action, Some(GameAction::PlayLandBack(id)) if id == bala), "{action:?}");
    // A real land goes first.
    let forest = hand(&mut g, 0, catalog::forest());
    let action = HeuristicBot::new().next_action(&g, 0);
    assert!(matches!(action, Some(GameAction::PlayLand(id)) if id == forest), "{action:?}");
}

#[test]
fn cr_712_11_a_permission_covers_either_face() {
    // "You may play that card": Valki off a Light Up the Stage is Tibalt for Tibalt's cost.
    let mut g = pod(2);
    let bala = on_top(&mut g, 0, catalog::bala_ged_recovery());
    let valki = on_top(&mut g, 0, catalog::valki_god_of_lies());
    cast(&mut g, catalog::light_up_the_stage(), &[]);
    assert!(exiled(&g, valki) && exiled(&g, bala));
    let back = GameAction::CastSpellBack { card_id: valki, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(g.perform_action(back.clone()).is_err(), "Valki's two mana don't buy Tibalt");
    assert!(g.exile.iter().any(|c| c.id == valki && c.definition.name == "Valki, God of Lies"));
    flood(&mut g, 0);
    g.perform_action(back).unwrap();
    drain_stack(&mut g);
    assert_eq!(name(&g, valki), "Tibalt, Cosmic Impostor");
    g.perform_action(GameAction::PlayLandBack(bala)).unwrap();
    assert_eq!(name(&g, bala), "Bala Ged Sanctuary");
    // Off the top of the library, if the face is what may be cast from there.
    for (seer, tibalt) in [(catalog::future_sight as fn() -> _, true), (catalog::vivien_champion_of_the_wilds, false), (catalog::garruks_horde, false)] {
        let mut g = pod(2);
        ready(&mut g, 0, seer());
        let valki = on_top(&mut g, 0, catalog::valki_god_of_lies());
        flood(&mut g, 0);
        let back = GameAction::CastSpellBack { card_id: valki, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(back).is_ok(), tibalt, "{}", seer().name);
    }
}
