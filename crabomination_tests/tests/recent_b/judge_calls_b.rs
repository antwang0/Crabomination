//! More judge questions: locks, replacements, cascades and copies that meet. The first half is `judge_calls`.

use crabomination::card::{CardId, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn suspended(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_exile(seat, def);
    if let Some(c) = g.exile.iter_mut().find(|c| c.id == id) {
        c.add_counters(CounterType::Time, 1);
    }
    id
}

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: None }).unwrap();
    drain_stack(g);
}

#[test]
fn cr_614_12_scales_and_doublers_in_the_better_order() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hardened_scales());
    ready(&mut g, 0, catalog::corpsejack_menace());
    let ballista = hand(&mut g, 0, catalog::walking_ballista());
    assert!(cast_x(&mut g, ballista, &[], Some(1), None));
    assert_eq!(count(&g, ballista, CounterType::PlusOnePlusOne), 4);
}

#[test]
fn cr_602_devoted_druid_beside_vizier_and_season() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vizier_of_remedies());
    let druid = ready(&mut g, 0, catalog::devoted_druid());
    for _ in 0..3 {
        g.battlefield_find_mut(druid).unwrap().tapped = true;
        assert!(activate(&mut g, druid, 1, &[]));
        assert!(!tapped(&g, druid));
    }
    assert_eq!(count(&g, druid, CounterType::MinusOneMinusOne), 0);
    // A cost is no effect: Doubling Season doesn't kill it.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let druid = ready(&mut g, 0, catalog::devoted_druid());
    cast(&mut g, catalog::giant_growth(), &[perm(druid)]);
    g.battlefield_find_mut(druid).unwrap().tapped = true;
    assert!(activate(&mut g, druid, 1, &[]));
    assert_eq!(count(&g, druid, CounterType::MinusOneMinusOne), 1);
}

#[test]
fn cr_606_4_opponents_vorinclex_halves_a_plus() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::vorinclex_monstrous_raider());
    let jace = ready(&mut g, 0, catalog::jace_beleren());
    let start = count(&g, jace, CounterType::Loyalty);
    loyalty(&mut g, jace, 0, None);
    assert_eq!(count(&g, jace, CounterType::Loyalty), start + 1, "+2, halved");
    // Pir: that many plus one.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::pir_imaginative_rascal());
    let jace = ready(&mut g, 0, catalog::jace_beleren());
    let start = count(&g, jace, CounterType::Loyalty);
    loyalty(&mut g, jace, 0, None);
    assert_eq!(count(&g, jace, CounterType::Loyalty), start + 3);
}

#[test]
fn cr_714_4_urzas_saga_under_blood_moon_stays() {
    let mut g = pod(2);
    let saga = ready(&mut g, 0, catalog::urzas_saga());
    g.battlefield_find_mut(saga).unwrap().add_counters(CounterType::Lore, 1);
    ready(&mut g, 1, catalog::blood_moon());
    cast(&mut g, catalog::fog(), &[]);
    assert!(on_board(&g, saga), "no chapter abilities, nothing to finish");
    assert_eq!(g.computed_permanent(saga).unwrap().subtypes().land_types, vec![LandType::Mountain]);
}

#[test]
fn cr_613_7_dryad_and_blood_moon_by_timestamp() {
    for moon_last in [true, false] {
        let mut g = pod(2);
        if !moon_last {
            ready(&mut g, 1, catalog::blood_moon());
        }
        let grove = ready(&mut g, 0, catalog::cabal_coffers());
        ready(&mut g, 0, catalog::dryad_of_the_ilysian_grove());
        if moon_last {
            ready(&mut g, 1, catalog::blood_moon());
        }
        let types = g.computed_permanent(grove).unwrap().subtypes().land_types.len();
        assert_eq!(types, if moon_last { 1 } else { 5 });
    }
}

#[test]
fn cr_603_6a_scapeshift_sees_its_own_mountains() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::valakut_the_molten_pinnacle());
    for _ in 0..6 {
        ready(&mut g, 0, catalog::forest());
    }
    let mountains: Vec<CardId> = (0..6).map(|_| on_top(&mut g, 0, catalog::mountain())).collect();
    let lands: Vec<CardId> = g.battlefield.iter().filter(|c| c.definition.name == "Forest").map(|c| c.id).collect();
    let finds = mountains.into_iter().map(|id| DecisionAnswer::Search(Some(id)));
    script(&mut g, std::iter::once(DecisionAnswer::Cards(lands)).chain(finds).chain(std::iter::repeat_n(yes(), 6)));
    cast(&mut g, catalog::commander_text(&catalog::scapeshift()).unwrap(), &[]);
    assert_eq!(named(&g, "Mountain"), 6);
    assert_eq!(life(&g, 1), 2, "six Mountains, each with five others: 18");
}

#[test]
fn cr_101_2_a_suspended_spell_under_teferi() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::teferi_time_raveler());
    let vision = suspended(&mut g, 0, catalog::ancestral_vision());
    let held = cards(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!(cards(&g, 0), held, "not a time to cast a sorcery");
    assert!(exiled(&g, vision));
}

#[test]
fn cr_702_85_cascade_under_a_one_spell_rule() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rule_of_law());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::bloodbraid_elf(), &[]);
    assert!(!on_board(&g, bear));
    assert!(g.players[0].library.iter().any(|c| c.id == bear), "to the bottom");
    // Drannith Magistrate: not from exile.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::drannith_magistrate());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::bloodbraid_elf(), &[]);
    assert!(!on_board(&g, bear));
}

#[test]
fn cr_702_85_a_cascaded_face_must_fit_too() {
    // Valki is {1}{B}; Tibalt, at seven, is no answer to a cascade for three.
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::valki_god_of_lies());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::shardless_agent(), &[]);
    assert_eq!(named(&g, "Tibalt, Cosmic Impostor"), 0);
    assert_eq!(named(&g, "Valki, God of Lies"), 1);
}

#[test]
fn cr_614_kalitas_and_the_opponents_dead() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kalitas_traitor_of_ghet());
    let finks = ready(&mut g, 1, catalog::kitchen_finks());
    destroy(&mut g, finks);
    assert!(exiled(&g, finks), "no persist");
    assert_eq!(named(&g, "Zombie"), 1);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear));
}

#[test]
fn cr_122_nine_lives_under_solemnity() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::nine_lives());
    ready(&mut g, 1, catalog::solemnity());
    for _ in 0..10 {
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    }
    assert_eq!(life(&g, 1), 20);
    assert!(!g.is_game_over());
}

#[test]
fn cr_120_pariah_on_an_indestructible_and_a_doll() {
    let mut g = pod(2);
    let doll = enters(&mut g, 1, catalog::stuffy_doll());
    drain_stack(&mut g);
    let aura = g.add_card_to_battlefield(1, catalog::pariah());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(doll);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!((life(&g, 0), life(&g, 1)), (17, 20));
    assert!(on_board(&g, doll));
}

#[test]
fn cr_603_2_entry_triggers_doubled_and_silenced() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::panharmonicon());
    ready(&mut g, 0, catalog::elesh_norn_mother_of_machines());
    let held = cards(&g, 0);
    cast(&mut g, catalog::mulldrifter(), &[]);
    assert_eq!(cards(&g, 0) - held, 6);
    let mut g = pod(2);
    ready(&mut g, 1, catalog::elesh_norn_mother_of_machines());
    let held = cards(&g, 0);
    cast(&mut g, catalog::mulldrifter(), &[]);
    assert_eq!(cards(&g, 0), held);
    // Torpor Orb leaves an evoked creature on the board.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::torpor_orb());
    let id = hand(&mut g, 0, catalog::mulldrifter());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative { card_id: id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

#[test]
fn cr_707_a_copy_of_a_metamorph_is_an_artifact_too() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let meta = hand(&mut g, 0, catalog::phyrexian_metamorph());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    assert!(cast_x(&mut g, meta, &[], None, None));
    assert!(g.computed_permanent(meta).unwrap().card_types().contains(&crabomination::card::CardType::Artifact), "itself");
    let image = hand(&mut g, 0, catalog::phantasmal_image());
    script(&mut g, [DecisionAnswer::Cards(vec![meta])]);
    assert!(cast_x(&mut g, image, &[], None, None));
    let types = g.computed_permanent(image).unwrap().card_types().to_vec();
    assert!(types.contains(&crabomination::card::CardType::Artifact), "{types:?}");
}

#[test]
fn cr_701_12_gilded_drake_and_no_creature() {
    let mut g = pod(2);
    let drake = cast(&mut g, catalog::gilded_drake(), &[]);
    assert!(in_graveyard(&g, 0, drake), "no exchange, so sacrificed");
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let drake = cast(&mut g, catalog::gilded_drake(), &[]);
    let of = |g: &GameState, id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((of(&g, drake), of(&g, angel)), (1, 0));
}

#[test]
fn cr_508_1g_taxes_add_up() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::propaganda());
    ready(&mut g, 1, catalog::ghostly_prison());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(3);
    assert!(!attack(&mut g, bear, 1));
    g.players[0].mana_pool.add_colorless(1);
    assert!(attack(&mut g, bear, 1));
}

#[test]
fn cr_702_26_a_phased_out_board_is_untouched() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::rancor(), &[perm(bear)]);
    cast(&mut g, catalog::teferis_protection(), &[]);
    cast(&mut g, catalog::wrath_of_god(), &[]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, bear) && on_board(&g, aura));
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(bear));
}

#[test]
fn cr_724_sundial_ends_the_sneak_attack_trigger() {
    let mut g = pod(2);
    let sneak = ready(&mut g, 0, catalog::sneak_attack());
    let sundial = ready(&mut g, 0, catalog::sundial_of_the_infinite());
    let angel = hand(&mut g, 0, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Cards(vec![angel])]);
    assert!(activate(&mut g, sneak, 0, &[]));
    assert!(on_board(&g, angel));
    until(&mut g, 0, TurnStep::PostCombatMain);
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.step, TurnStep::End);
    assert!(activate(&mut g, sundial, 0, &[]));
    assert!(on_board(&g, angel), "the sacrifice was exiled from the stack");
    until(&mut g, 1, TurnStep::PostCombatMain);
    assert!(on_board(&g, angel));
}

#[test]
fn cr_702_61_split_second_lets_a_morph_turn() {
    let mut g = pod(2);
    let rod = ready(&mut g, 1, catalog::null_rod());
    let bend = ready(&mut g, 1, catalog::willbender());
    g.battlefield_find_mut(bend).unwrap().turn_face_down();
    flood(&mut g, 0);
    let grip = hand(&mut g, 0, catalog::krosan_grip());
    g.perform_action(GameAction::CastSpell { card_id: grip, target: Some(perm(rod)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    let shoot = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(shoot).is_err());
    g.perform_action(GameAction::TurnFaceUp { card_id: bend }).unwrap();
}

#[test]
fn cr_707_kiki_and_the_conscripts() {
    let mut g = pod(2);
    let kiki = ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker());
    let cons = ready(&mut g, 0, catalog::zealous_conscripts());
    script(&mut g, [DecisionAnswer::Target(perm(kiki))]);
    assert!(activate(&mut g, kiki, 0, &[perm(cons)]));
    assert_eq!(named(&g, "Zealous Conscripts"), 2);
    assert!(!tapped(&g, kiki), "untapped by the copy");
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Zealous Conscripts"), 1);
}

#[test]
fn cr_121_alms_collector_and_a_big_draw() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::alms_collector());
    let held = (cards(&g, 0), cards(&g, 1));
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!((cards(&g, 0) - held.0, cards(&g, 1) - held.1), (1, 1));
}

#[test]
fn cr_702_52_dredge_replaces_one_draw_at_a_time() {
    let mut g = pod(2);
    let loam = bury(&mut g, 0, catalog::life_from_the_loam());
    script(&mut g, [yes(), DecisionAnswer::Bool(false)]);
    let held = cards(&g, 0);
    let deck = g.players[0].library.len();
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0) - held, 2);
    assert!(in_hand(&g, 0, loam));
    assert_eq!(deck - g.players[0].library.len(), 4, "three milled, one drawn");
}

#[test]
fn cr_605_1a_mana_doublers_reach_a_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mana_reflection());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::swamp());
    }
    let coffers = ready(&mut g, 0, catalog::cabal_coffers());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility { card_id: coffers, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Black), 6);
}

#[test]
fn cr_201_3_reflector_mage_names_the_card() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::reflector_mage(), &[perm(bear)]);
    assert!(in_hand(&g, 1, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let again = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(again).is_err());
    let bear2 = hand(&mut g, 1, catalog::grizzly_bears());
    let other = GameAction::CastSpell { card_id: bear2, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(other).is_err(), "the name, not the card");
}

#[test]
fn cr_702_140_an_exalted_angel_keeps_lifelink_through_a_stolen_turn() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::exalted_angel());
    cast(&mut g, catalog::insurrection(), &[]);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
    assert!(has(&g, angel, Keyword::Haste));
    attack(&mut g, angel, 1);
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (24, 16));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 1);
}
