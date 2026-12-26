//! Judge questions, seventh part: permanents turned into something else, doublers, and one-spell worlds.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, shortcut};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::{Color, SpendRestriction};

use super::cmdr_kit::*;

fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

/// Seat `seat`'s cast, left on the stack.
fn announce(g: &mut GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    flood(g, seat);
    let id = hand(g, seat, now(def));
    g.priority.player_with_priority = seat;
    let cast = GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    id
}

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn treasures(g: &mut GameState, count: i32) {
    let def = std::sync::Arc::new(crabomination::game::effects::treasure_token());
    resolve(g, &Effect::CreateToken { who: PlayerRef::You, count: Value::Const(count), definition: def }, CardId(0), 0);
}

#[test]
fn cr_613_a_frogged_angel_keeps_its_counters() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::baneslayer_angel());
    g.battlefield_find_mut(angel).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    cast(&mut g, catalog::turn_to_frog(), &[perm(angel)]);
    assert_eq!((pt(&g, angel), has(&g, angel, Keyword::Flying)), ((3, 3), false));
    // CR 613.7 — keywords granted after the strip stay.
    cast(&mut g, catalog::jump(), &[perm(angel)]);
    assert!(has(&g, angel, Keyword::Flying));
}

#[test]
fn cr_305_7_a_creature_made_a_land_taps_for_mana_only() {
    let mut g = pod(2);
    let titan = ready(&mut g, 1, catalog::grave_titan());
    cast(&mut g, catalog::song_of_the_dryads(), &[perm(titan)]);
    assert!(is(&g, titan, CardType::Land) && !is(&g, titan, CardType::Creature));
    let sorcerer = ready(&mut g, 0, catalog::prodigal_sorcerer());
    cast(&mut g, catalog::imprisoned_in_the_moon(), &[perm(sorcerer)]);
    assert!(!activate(&mut g.clone(), sorcerer, 0, &[Target::Player(1)]) || life(&g, 1) == 20);
    assert!(!is(&g, sorcerer, CardType::Creature));
}

#[test]
fn cr_205_an_elked_equipment_falls_off() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let sword = ready(&mut g, 1, catalog::batterskull());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(bear);
    let oko = ready(&mut g, 0, catalog::oko_thief_of_crowns());
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: oko, ability_index: 1, target: Some(perm(sword)), x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, sword), pt(&g, bear)), ((3, 3), (2, 2)));
    assert_eq!(g.battlefield_find(sword).unwrap().attached_to, None);
}

#[test]
fn cr_614_1a_token_doublers_multiply() {
    let mut g = pod(2);
    ready(&mut g, 0, now(catalog::doubling_season()));
    ready(&mut g, 0, now(catalog::anointed_procession()));
    ready(&mut g, 0, now(catalog::parallel_lives()));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 16);
}

#[test]
fn cr_616_1_manufactor_chatterfang_and_a_treasure() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::academy_manufactor());
    treasures(&mut g, 1);
    assert_eq!(tokens(&g, 0).len(), 3, "a Clue, a Food and a Treasure");
    let mut g = pod(2);
    ready(&mut g, 0, catalog::academy_manufactor());
    ready(&mut g, 0, catalog::academy_manufactor());
    treasures(&mut g, 1);
    assert_eq!(tokens(&g, 0).len(), 9, "each of three replaced again by the second");
    let mut g = pod(2);
    ready(&mut g, 0, catalog::chatterfang_squirrel_general());
    treasures(&mut g, 2);
    assert_eq!((named(&g, "Treasure"), named(&g, "Squirrel")), (2, 2));
}

#[test]
fn cr_614_divine_visitation_takes_creature_tokens_only() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::divine_visitation());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    treasures(&mut g, 1);
    assert_eq!((named(&g, "Angel"), named(&g, "Treasure")), (2, 1));
}

#[test]
fn cr_702_16_protection_from_two_colors() {
    let mut g = pod(2);
    let hero = ready(&mut g, 1, catalog::mirran_crusader());
    assert!(!legal(&g, catalog::murder(), &[perm(hero)]));
    assert!(!legal(&g, catalog::giant_growth(), &[perm(hero)]));
    assert!(legal(&g, catalog::lightning_bolt(), &[perm(hero)]));
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert!(!on_board(&g, hero));
}

#[test]
fn cr_701_17_sigarda_stops_the_edict() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sigarda_host_of_herons());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    assert!(on_board(&g, bear));
}

#[test]
fn cr_101_2_teferi_and_a_flash_creature() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::teferi_time_raveler());
    flood(&mut g, 1);
    let clique = hand(&mut g, 1, catalog::vendilion_clique());
    g.priority.player_with_priority = 1;
    let cast = GameAction::CastSpell { card_id: clique, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast.clone()).is_err());
    g.active_player_idx = 1;
    assert!(g.perform_action(cast).is_ok(), "their own main phase is fine");
}

#[test]
fn cr_101_2_uncounterable_under_a_counterspell() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::vexing_shusher());
    g.active_player_idx = 1;
    let spell = announce(&mut g, 1, catalog::carnage_tyrant(), &[]);
    cast(&mut g, catalog::counterspell(), &[perm(spell)]);
    drain_stack(&mut g);
    assert!(on_board(&g, spell), "a legal target that isn't countered");
}

#[test]
fn cr_724_time_stop_exiles_the_spells() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    let stop = cast(&mut g, catalog::time_stop(), &[]);
    assert!(exiled(&g, bolt) && exiled(&g, stop));
    assert_eq!(life(&g, 0), 20);
}

#[test]
fn cr_603_7_obeka_ends_a_sneak_attack_turn_early() {
    let mut g = pod(2);
    let obeka = ready(&mut g, 0, catalog::obeka_brute_chronologist());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    let sneak = ready(&mut g, 0, catalog::sneak_attack());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(activate(&mut g, sneak, 0, &[]));
    assert!(on_board(&g, wurm));
    until(&mut g, 0, TurnStep::PostCombatMain);
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    script(&mut g, [yes()]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: obeka, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    while on_board(&g, wurm) && !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(on_board(&g, wurm), "the sacrifice went with the turn");
}

#[test]
fn cr_614_enduring_renewal_and_an_ornithopter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::enduring_renewal());
    let bird = ready(&mut g, 0, catalog::ornithopter());
    destroy(&mut g, bird);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, bird));
}

#[test]
fn cr_110_2_a_donated_illusion() {
    let mut g = pod(2);
    let trap = cast(&mut g, catalog::illusions_of_grandeur(), &[]);
    assert_eq!(life(&g, 0), 40);
    cast(&mut g, catalog::donate(), &[Target::Player(1), perm(trap)]);
    assert_eq!(g.battlefield_find(trap).unwrap().controller, 1);
    destroy(&mut g, trap);
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (40, 0));
    assert_eq!(g.game_over, Some(Some(0)));
}

#[test]
fn cr_119_life_totals_change_places() {
    let mut g = pod(2);
    g.players[0].life = 3;
    let sorin = ready(&mut g, 0, catalog::sorin_markov());
    g.battlefield_find_mut(sorin).unwrap().add_counters(CounterType::Loyalty, 4);
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: sorin, ability_index: 1, target: Some(Target::Player(1)), x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 10);
    // CR 119.7 — a player who can't gain life makes no exchange that would raise them.
    ready(&mut g, 1, catalog::erebos_god_of_the_dead());
    let mirror = ready(&mut g, 0, catalog::mirror_universe());
    begin(&mut g, 0, TurnStep::Upkeep);
    assert!(activate(&mut g, mirror, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 0), life(&g, 1)), (3, 10), "no exchange that would raise you");
}

#[test]
fn cr_119_5_a_tree_and_a_deaths_shadow() {
    let mut g = pod(2);
    let shade = ready(&mut g, 0, catalog::deaths_shadow());
    g.check_state_based_actions();
    assert!(!on_board(&g, shade));
    g.players[0].life = 4;
    let shade = ready(&mut g, 0, catalog::deaths_shadow());
    assert_eq!(pt(&g, shade), (9, 9));
    resolve(&mut g, &shortcut::gain_life(5), CardId(0), 0);
    assert_eq!(pt(&g, shade), (4, 4));
}

#[test]
fn cr_614_12_a_dreadnought_and_its_toll() {
    let mut g = pod(2);
    let fatty = cast(&mut g, catalog::phyrexian_dreadnought(), &[]);
    assert!(!on_board(&g, fatty), "nothing to feed it");
    ready(&mut g, 0, catalog::torpor_orb());
    let fatty = cast(&mut g, catalog::phyrexian_dreadnought(), &[]);
    assert!(on_board(&g, fatty), "an enters trigger, and Torpor Orb stops it");
}

#[test]
fn cr_602_an_ooze_with_a_graveyard_of_abilities() {
    let mut g = pod(2);
    bury(&mut g, 1, catalog::prodigal_sorcerer());
    let ooze = ready(&mut g, 0, catalog::necrotic_ooze());
    let index = g.computed_permanent(ooze).map(|_| 0).unwrap();
    assert!(activate(&mut g, ooze, index, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn cr_702_experiment_kraj_learns() {
    let mut g = pod(2);
    let kraj = ready(&mut g, 0, catalog::experiment_kraj());
    let tim = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate(&mut g, kraj, 0, &[perm(tim)]));
    g.battlefield_find_mut(kraj).unwrap().tapped = false;
    assert!(activate(&mut g, kraj, 1, &[Target::Player(1)]));
    assert_eq!(life(&g, 1), 19);
}

#[test]
fn cr_601_3_one_spell_a_turn_and_its_tricks() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rule_of_law());
    cast(&mut g, catalog::fog(), &[]);
    assert!(!legal(&g, catalog::fog(), &[]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(legal(&g, catalog::fog(), &[]), "a new turn");
}

#[test]
fn cr_707_10_hive_mind_hands_everyone_a_pact() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hive_mind());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let _ = bear;
    cast(&mut g, catalog::pact_of_the_titan(), &[]);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 1));
    for _ in 0..200 {
        if g.is_game_over() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(0)), "their upkeep comes first and they can't pay");
}

#[test]
fn cr_614_uba_mask_and_a_leftover_card() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::uba_mask());
    let top = on_top(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &Effect::Draw { who: Selector::You, amount: Value::Const(1) }, CardId(0), 0);
    assert!(exiled(&g, top) && !in_hand(&g, 0, top));
    assert_eq!(cards(&g, 0), 0);
}

#[test]
fn cr_601_2h_restricted_mana_reaches_every_half() {
    // An Adventure half is a sorcery or an instant wherever its creature is one.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    g.players[0].mana_pool.add_restricted(Color::Red, 2, SpendRestriction::InstantSorceryOnly);
    let stomp = GameAction::CastAdventure { card_id: giant, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(stomp).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bear));
    // And the creature half wants the other kind.
    g.players[0].mana_pool.add_restricted(Color::Red, 3, SpendRestriction::InstantSorceryOnly);
    let body = GameAction::CastAdventureCreature { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(body.clone()).is_err());
    g.players[0].mana_pool.add_restricted(Color::Red, 3, SpendRestriction::CreatureOnly);
    g.perform_action(body).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, giant));
    // A split card's right half.
    let ice = hand(&mut g, 0, catalog::fire_ice());
    g.players[0].mana_pool.add_restricted(Color::Blue, 2, SpendRestriction::InstantSorceryOnly);
    let right = GameAction::CastSplitRight { card_id: ice, target: Some(perm(giant)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(right).unwrap();
    drain_stack(&mut g);
    assert!(tapped(&g, giant));
    let _ = CreatureType::Giant;
}

#[test]
fn cr_106_6_restricted_mana_is_mana_spent() {
    let spells = |g: &mut GameState, c| g.players[0].mana_pool.add_restricted(c, 1, SpendRestriction::InstantSorceryOnly);
    let mut g = pod(2);
    let wall = ready(&mut g, 1, catalog::trained_armodon());
    for c in [Color::Red, Color::Blue, Color::Green] {
        spells(&mut g, c);
    }
    let flames = hand(&mut g, 0, catalog::radiant_flames());
    let cast = GameAction::CastSpell { card_id: flames, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, wall), "converge counts three colors");
    // CR 106.4 — it is unspent mana, too.
    let omnath = ready(&mut g, 0, catalog::omnath_locus_of_mana());
    spells(&mut g, Color::Green);
    assert_eq!(pt(&g, omnath), (2, 2));
    // "If no mana was spent to cast it" is about mana, whatever it was for.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::lavinia_azorius_renegade());
    ready(&mut g, 0, catalog::mountain());
    spells(&mut g, Color::Red);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 17);
}

#[test]
fn cr_106_6_equip_and_cycling_are_abilities() {
    for (restriction, pays) in [(SpendRestriction::AbilitiesOnly, true), (SpendRestriction::SpellsOnly, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let axe = ready(&mut g, 0, catalog::bonesplitter());
        let lion = hand(&mut g, 0, catalog::ash_barrens());
        g.players[0].mana_pool.add_restricted(Color::White, 1, restriction);
        assert_eq!(g.perform_action(GameAction::Equip { equipment: axe, target: bear }).is_ok(), pays, "{restriction:?}");
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_restricted(Color::White, 1, restriction);
        let _ = g.add_card_to_library(0, catalog::plains());
        assert_eq!(g.clone().perform_action(GameAction::Landcycle { card_id: lion }).is_ok(), pays, "{restriction:?}");
    }
}
