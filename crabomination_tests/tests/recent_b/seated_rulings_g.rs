//! Cards outside the pod decks read against their own rulings.

use crabomination::card::{CardType, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::drain_stack;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

/// CR 603.8 — "when you control no Islands, sacrifice this" is a state trigger: it waits on the stack.
#[test]
fn a_state_trigger_can_be_answered() {
    let mut g = pod(2);
    let island = ready(&mut g, 0, catalog::island());
    let fish = ready(&mut g, 0, catalog::dandan());
    let ev = g.remove_to_graveyard_with_triggers(island);
    g.dispatch_triggers_for_events(&ev);
    g.check_state_based_actions();
    assert!(on_board(&g, fish), "it triggers; nothing has resolved");
    assert_eq!(g.stack.len(), 1);
    drain_stack(&mut g);
    assert!(!on_board(&g, fish));
}

/// CR 305.7 — a land given a basic type keeps its card types and its colors.
#[test]
fn a_creature_land_made_a_swamp_is_a_creature() {
    let mut g = pod(2);
    let arbor = ready(&mut g, 0, catalog::dryad_arbor());
    cast(&mut g, catalog::nightcreep(), &[]);
    let cp = g.computed_permanent(arbor).unwrap();
    assert!(cp.card_types().contains(&CardType::Creature) && cp.card_types().contains(&CardType::Land));
    assert!(cp.colors.contains(&crabomination::mana::Color::Black));
}

/// Underworld Cerberus is exiled as every creature card goes home.
#[test]
fn underworld_cerberus_goes_to_exile() {
    let mut g = pod(2);
    let dog = ready(&mut g, 0, catalog::underworld_cerberus());
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, dog);
    assert!(exiled(&g, dog));
    assert!(in_hand(&g, 1, bear));
}

/// The Fallen burns opponents only: one that changed sides spares its new controller.
#[test]
fn the_fallen_spares_its_controller() {
    let mut g = pod(2);
    let fallen = ready(&mut g, 0, catalog::the_fallen());
    fight_out(&mut g, &[(fallen, 1)], &[]);
    let life = [g.players[0].life, g.players[1].life];
    g.battlefield_find_mut(fallen).unwrap().controller = 1;
    begin(&mut g, 1, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!([g.players[0].life, g.players[1].life], life);
}

/// Grenzo's Rebuttal: an artifact creature may be both choices.
#[test]
fn grenzos_rebuttal_takes_one_for_two() {
    let mut g = pod(2);
    let myr = ready(&mut g, 1, catalog::ornithopter());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let pick = || DecisionAnswer::Target(perm(myr));
    script(&mut g, [pick(), pick()]);
    cast(&mut g, catalog::grenzos_rebuttal(), &[]);
    assert!(!on_board(&g, myr) && on_board(&g, bear));
}

/// CR 702.37b — a megamorph creature turned up for free gets no counter.
#[test]
fn a_free_turn_up_pays_no_megamorph() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::hidden_dragonslayer());
    flood(&mut g, 0);
    g.perform_action(crabomination::game::types::GameAction::CastFaceDown { card_id: id }).expect("face down");
    drain_stack(&mut g);
    resolve(&mut g, &Effect::TurnFaceUpFree { what: Selector::This, if_cant: None }, id, 0);
    let c = g.battlefield_find(id).unwrap();
    assert!(!c.face_down);
    assert_eq!(c.counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Worms of the Earth: two lands or none; a player with one can't buy it off.
#[test]
fn worms_of_the_earth_want_both_lands() {
    let mut g = pod(2);
    let worms = ready(&mut g, 0, catalog::worms_of_the_earth());
    let land = ready(&mut g, 1, catalog::forest());
    script(&mut g, [DecisionAnswer::Bool(false), DecisionAnswer::Bool(false)]);
    begin(&mut g, 1, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(on_board(&g, worms) && on_board(&g, land));
}

/// Essence of the Wild has the last word over a Clone's own copying.
#[test]
fn a_clone_beside_an_essence_of_the_wild() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::essence_of_the_wild());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let clone = cast_copy(&mut g, catalog::clone_card(), bear);
    assert_eq!(name(&g, clone), "Essence of the Wild");
}

/// Processing is the controller's pick of the exiled cards.
#[test]
fn a_processor_picks_its_card() {
    let mut g = pod(2);
    g.add_card_to_exile(1, catalog::forest());
    let second = g.add_card_to_exile(1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Bool(true), DecisionAnswer::Cards(vec![second])]);
    cast(&mut g, catalog::ruin_processor(), &[]);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == second));
}

/// Unexpected Results: the land may stay on top, and then the spell isn't returned.
#[test]
fn unexpected_results_land_may_stay() {
    for yes in [true, false] {
        let mut g = pod(2);
        script(&mut g, [DecisionAnswer::Bool(yes)]);
        let id = cast(&mut g, catalog::unexpected_results(), &[]);
        assert_eq!(in_hand(&g, 0, id), yes);
        assert_eq!(g.players[0].library.len(), 10 - usize::from(yes));
    }
}

/// Development asks each opponent: the second may let you draw when the first won't.
#[test]
fn development_asks_the_whole_table() {
    let mut g = pod(3);
    let ask = |b| DecisionAnswer::Bool(b);
    script(&mut g, [ask(false), ask(true), ask(false), ask(false), ask(true)]);
    let cards = g.players[0].hand.len();
    let e = Effect::TokenUnlessOpponentLetsYouDraw {
        token: std::sync::Arc::new(crabomination::card::TokenDefinition { name: "Elemental".into(), power: 3, toughness: 1, ..Default::default() }),
        times: 3,
    };
    resolve(&mut g, &e, crabomination::card::CardId(0), 0);
    assert_eq!(g.players[0].hand.len() - cards, 2);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// CR 603.4: "if this permanent is an enchantment" is asked again as the trigger resolves.
#[test]
fn cr_603_4_a_sleeper_that_is_no_enchantment_stays_asleep() {
    let sleepers = [
        catalog::opal_acrolith(),
        catalog::opal_archangel(),
        catalog::opal_caryatid(),
        catalog::opal_champion(),
        catalog::opal_gargoyle(),
        catalog::opal_titan(),
        catalog::hidden_guerrillas(),
        catalog::hidden_spider(),
        catalog::veil_of_birds(),
        catalog::veiled_apparition(),
        catalog::veiled_serpent(),
    ];
    for def in sleepers {
        for blanked in [false, true] {
            let name = def.name;
            let mut g = pod(2);
            let sleeper = ready(&mut g, 1, def.clone());
            let bird = hand(&mut g, 0, catalog::ornithopter());
            g.perform_action(GameAction::CastSpell { card_id: bird, target: None, additional_targets: vec![], mode: None, x_value: None })
                .expect("cast");
            assert_eq!(g.stack.len(), 2, "{name} triggers");
            if blanked {
                let land = Effect::SetCardTypesTo { what: Selector::This, card_types: vec![CardType::Land] };
                resolve(&mut g, &land, sleeper, 1);
            }
            drain_stack(&mut g);
            let woke = g.computed_permanent(sleeper).is_some_and(|c| c.card_types().contains(&CardType::Creature));
            assert_eq!(woke, !blanked, "{name}");
        }
    }
}

/// CR 603.4: Eminence asks where the commander is again as it resolves.
#[test]
fn cr_603_4_eminence_wants_its_commander_there() {
    for gone in [false, true] {
        let mut g = pod(2);
        let edgar = ready(&mut g, 0, catalog::edgar_markov());
        let vampire = hand(&mut g, 0, catalog::vampire_nighthawk());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpell { card_id: vampire, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        if gone {
            g.remove_to_graveyard_with_triggers(edgar);
        }
        drain_stack(&mut g);
        assert_eq!(named(&g, "Vampire"), usize::from(!gone));
    }
    // From the command zone it works as ever.
    let mut g = pod(2);
    let edgar = g.add_card_to_hand(0, catalog::edgar_markov());
    let pos = g.players[0].hand.iter().position(|c| c.id == edgar).unwrap();
    let card = g.players[0].hand.remove(pos);
    g.players[0].command.push(card);
    cast(&mut g, catalog::vampire_nighthawk(), &[]);
    assert_eq!(named(&g, "Vampire"), 1);
}

/// Reservoir Kraken: each opponent is asked, and there is one Fish at most (2022-04-29).
#[test]
fn reservoir_kraken_makes_one_fish() {
    let mut g = pod(3);
    let kraken = ready(&mut g, 0, catalog::reservoir_kraken());
    let bears = [1, 2].map(|p| ready(&mut g, p, catalog::grizzly_bears()));
    script(&mut g, [yes(), yes()]);
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert!(bears.iter().all(|b| tapped(&g, *b)) && tapped(&g, kraken));
    assert_eq!(named(&g, "Fish"), 1);
}

/// CR 114.4: an emblem hears combat damage (Kaito Shizuki's -7), and a "this turn, whenever you attack" hears the
/// attack (Roads Go Ever, Ever On's last chapter).
#[test]
fn cr_114_4_emblems_hear_combat() {
    let mut g = pod(2);
    let kaito = ready(&mut g, 0, catalog::kaito_shizuki());
    let emblem = catalog::kaito_shizuki().loyalty_abilities[2].effect.clone();
    resolve(&mut g, &emblem, kaito, 0);
    for _ in 0..2 {
        on_top(&mut g, 0, catalog::vampire_nighthawk());
    }
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let before = g.battlefield.len();
    fight_out(&mut g, &[(bear, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield.len(), before + 1, "one fetched for the one hit");

    let mut g = pod(2);
    let saga = ready(&mut g, 0, catalog::roads_go_ever_ever_on());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::plains());
    }
    let last = catalog::roads_go_ever_ever_on().saga_chapters.last().unwrap().1.clone();
    resolve(&mut g, &last, saga, 0);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (5, 5), "+1/+1 for each Plains");
}

/// CR 114.4: an emblem's static is read where a permanent's is: no maximum hand size, and storm on instants and sorceries.
#[test]
fn cr_114_4_emblem_statics_count() {
    let last = |def: crabomination::card::CardDefinition| def.loyalty_abilities.last().unwrap().effect.clone();
    for def in [catalog::mordenkainen(), catalog::tamiyo_the_moon_sage(), catalog::wrenn_and_seven()] {
        let name = def.name;
        let mut g = pod(2);
        let id = ready(&mut g, 0, def.clone());
        assert_eq!(g.effective_max_hand_size(0), Some(7));
        resolve(&mut g, &last(def), id, 0);
        assert_eq!((g.effective_max_hand_size(0), g.effective_max_hand_size(1)), (None, Some(7)), "{name}");
    }
    let mut g = pod(2);
    let ral = ready(&mut g, 0, catalog::ral_crackling_wit());
    resolve(&mut g, &last(catalog::ral_crackling_wit()), ral, 0);
    cast(&mut g, catalog::ornithopter(), &[]);
    let before = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(before - life(&g, 1), 6, "the Bolt and one storm copy");

    // Shellfish Scholar's "this turn": Think Twice's flashback {2}{U} for {U}.
    let mut g = pod(2);
    let scholar = ready(&mut g, 0, catalog::shellfish_scholar());
    let thought = bury(&mut g, 0, catalog::think_twice());
    let discount = catalog::shellfish_scholar().activated_abilities[0].effect.clone();
    resolve(&mut g, &discount, scholar, 0);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFlashback { card_id: thought, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("for {U}");
}
