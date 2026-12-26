//! Judge questions, eighth part: what a spell costs, and what pays it.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::{Color, SpendRestriction};

use super::cmdr_kit::*;

fn now(def: CardDefinition) -> CardDefinition {
    catalog::commander_text(&def).unwrap_or(def)
}

/// A card cast where a permission found it.
fn again(g: &mut GameState, card: CardId, target: Option<Target>) -> bool {
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastFromZoneWithoutPaying { card_id: card, target, additional_targets: vec![], mode: None, x_value: None };
    let ok = g.perform_action(cast).is_ok();
    drain_stack(g);
    ok
}

/// A cast off the pool as it stands.
fn plain(g: &mut GameState, card: CardId, targets: &[Target]) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastSpell {
            card_id: card,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            mode: None,
            x_value: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn flashback(g: &mut GameState, card: CardId) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastFlashback { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None })
        .is_ok();
    drain_stack(g);
    ok
}

fn float(g: &mut GameState, color: Color, n: u32) {
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(color, n);
}

#[test]
fn cr_601_2f_flashback_is_taxed_and_discounted() {
    // Think Twice: {2}{U} from the graveyard.
    for (def, need) in [
        (catalog::goblin_electromancer as fn() -> CardDefinition, 2),
        (catalog::thalia_guardian_of_thraben, 4),
        (catalog::sphere_of_resistance, 4),
        (catalog::helm_of_awakening, 2),
    ] {
        let mut g = pod(2);
        ready(&mut g, 0, def());
        let card = bury(&mut g, 0, catalog::think_twice());
        float(&mut g, Color::Blue, need - 1);
        assert!(!flashback(&mut g.clone(), card), "{}", def().name);
        float(&mut g, Color::Blue, need);
        assert!(flashback(&mut g, card), "{}", def().name);
        assert!(exiled(&g, card));
    }
}

#[test]
fn cr_118_9d_a_free_spell_is_kicked_for_mana() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::omniscience());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let rite = hand(&mut g, 0, catalog::rite_of_replication());
    float(&mut g, Color::Blue, 5);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: rite, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0).len(), 5);
}

#[test]
fn cr_702_66_delve_pays_generic_only() {
    let mut g = pod(2);
    let dead: Vec<_> = (0..8).map(|_| bury(&mut g, 0, catalog::forest())).collect();
    let cruise = hand(&mut g, 0, catalog::treasure_cruise());
    let delve = |g: &mut GameState, cards: &[CardId]| {
        g.perform_action(GameAction::CastSpellDelve {
            card_id: cruise, target: None, additional_targets: vec![], mode: None, x_value: None, delve_cards: cards.to_vec(),
        })
        .is_ok()
    };
    float(&mut g, Color::Green, 1);
    assert!(!delve(&mut g.clone(), &dead[..7]), "the {{U}} stays blue");
    float(&mut g, Color::Blue, 1);
    assert!(delve(&mut g, &dead[..7]));
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 3);
}

#[test]
fn cr_702_85_an_x_spell_cascades_to_nothing() {
    // CR 107.3b — X is 0 in a library, so a Walking Ballista is a hit, and dies.
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::walking_ballista());
    script(&mut g, [yes()]);
    let elf = cast(&mut g, catalog::bloodbraid_elf(), &[]);
    assert!(on_board(&g, elf));
    assert_eq!(named(&g, "Walking Ballista"), 0);
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Walking Ballista"));
}

#[test]
fn cr_702_62_a_suspended_creature_has_haste() {
    let mut g = pod(2);
    let fatty = hand(&mut g, 0, catalog::greater_gargadon());
    float(&mut g, Color::Red, 1);
    g.perform_action(GameAction::Suspend { card_id: fatty }).unwrap();
    for _ in 0..9 {
        let c = g.exile.iter_mut().find(|c| c.id == fatty).unwrap();
        c.remove_counters(CounterType::Time, 1);
    }
    script(&mut g, [yes()]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(on_board(&g, fatty));
    assert!(attack(&mut g, fatty, 1));
}

#[test]
fn cr_119_4_phyrexian_mana_wants_the_life() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let blade = hand(&mut g, 0, catalog::dismember());
    float(&mut g, Color::Green, 1);
    g.players[0].life = 3;
    assert!(!plain(&mut g.clone(), blade, &[perm(bear)]), "four life from three");
    g.players[0].life = 5;
    assert!(plain(&mut g, blade, &[perm(bear)]));
    assert_eq!((life(&g, 0), on_board(&g, bear)), (1, false));
}

#[test]
fn cr_702_34_a_snapcast_spell() {
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [DecisionAnswer::Target(perm(bolt))]);
    cast(&mut g, catalog::snapcaster_mage(), &[]);
    float(&mut g, Color::Red, 1);
    g.priority.player_with_priority = 0;
    let again = GameAction::CastFromZoneWithoutPaying {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    };
    // CR 702.34a — countered, returned or resolved, it is exiled.
    let mut h = g.clone();
    h.perform_action(again.clone()).unwrap();
    let no = hand(&mut h, 1, now(catalog::remand()));
    flood(&mut h, 1);
    h.priority.player_with_priority = 1;
    h.perform_action(GameAction::CastSpell { card_id: no, target: Some(perm(bolt)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut h);
    assert_eq!((life(&h, 1), exiled(&h, bolt)), (20, true));
    g.perform_action(again).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), exiled(&g, bolt)), (17, true));
}

#[test]
fn cr_702_34_a_forgotten_flashback() {
    // Given until end of turn: gone the next.
    let mut g = pod(2);
    let bolt = bury(&mut g, 0, catalog::think_twice());
    let shock = bury(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::past_in_flames(), &[]);
    until(&mut g, 1, TurnStep::Upkeep);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    assert!(!flashback(&mut g.clone(), shock));
    assert!(flashback(&mut g, bolt), "it has its own");
}

#[test]
fn cr_614_yawgmoths_will_exiles_what_it_casts() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let will = cast(&mut g, catalog::yawgmoths_will(), &[]);
    assert!(exiled(&g, will), "Yawgmoth's Will itself goes with them");
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    assert!(again(&mut g, bolt, Some(Target::Player(1))) && exiled(&g, bolt));
    assert!(again(&mut g, bear, None) && on_board(&g, bear));
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
}

#[test]
fn cr_118_9_one_alternative_cost_at_a_time() {
    let mut g = pod(2);
    let force = hand(&mut g, 0, catalog::force_of_will());
    let pitch = hand(&mut g, 0, catalog::ponder());
    let green = hand(&mut g, 0, catalog::grizzly_bears());
    let theirs = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: theirs, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    g.priority.player_with_priority = 0;
    let pay = |g: &mut GameState, card| {
        g.perform_action(GameAction::CastSpellAlternative {
            card_id: force, pitch_card: Some(card), target: Some(perm(theirs)), additional_targets: vec![], mode: None, x_value: None,
        })
        .is_ok()
    };
    assert!(!pay(&mut g.clone(), green), "a blue card");
    assert!(pay(&mut g, pitch));
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), exiled(&g, pitch)), (19, true));
}

#[test]
fn cr_106_6_what_restricted_mana_may_pay_with_a_tax() {
    // Mana for creature spells pays a creature spell's tax as well.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sphere_of_resistance());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_restricted(Color::Green, 3, SpendRestriction::CreatureOnly);
    assert!(plain(&mut g, bear, &[]));
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    g.players[0].mana_pool.add_restricted(Color::Red, 2, SpendRestriction::CreatureOnly);
    assert!(!plain(&mut g, bolt, &[Target::Player(1)]));
}

#[test]
fn cr_702_27_a_capsize_comes_back() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wave = hand(&mut g, 0, catalog::capsize());
    let buyback = |g: &mut GameState, at: CardId| {
        flood(g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpellBuyback {
            card_id: wave, target: Some(perm(at)), additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap();
    };
    buyback(&mut g, bear);
    drain_stack(&mut g);
    assert!(in_hand(&g, 1, bear) && in_hand(&g, 0, wave));
    // CR 608.2b — with its target gone it doesn't resolve, and buyback does nothing.
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    buyback(&mut g, bear);
    destroy(&mut g, bear);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, wave));
}

#[test]
fn cr_601_2h_the_mana_a_madness_or_escape_cast_took() {
    // Lavinia counters only what no mana was spent on; madness was paid for.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::lavinia_azorius_renegade());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::mountain());
    }
    let temper = hand(&mut g, 0, catalog::fiery_temper());
    float(&mut g, Color::Red, 1);
    let discard = crabomination::effect::Effect::Discard {
        who: crabomination::effect::Selector::You,
        amount: crabomination::effect::Value::Const(1),
        random: false,
    };
    resolve(&mut g, &discard, CardId(0), 0);
    assert_eq!(life(&g, 1), 17);
    assert!(!in_hand(&g, 0, temper));
}

#[test]
fn cr_601_2h_colors_spent_on_a_foretold_spell() {
    // Dream Devourer foretells any card; Radiant Flames still counts the colors.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dream_devourer());
    let ox = ready(&mut g, 1, catalog::trained_armodon());
    let flames = hand(&mut g, 0, catalog::radiant_flames());
    float(&mut g, Color::Green, 2);
    g.perform_action(GameAction::Foretell { card_id: flames }).unwrap();
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    float(&mut g, Color::Red, 1);
    // {2}{R} less {2}.
    g.perform_action(GameAction::CastForetold { card_id: flames, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ox).unwrap().damage, 1, "one color");
}
