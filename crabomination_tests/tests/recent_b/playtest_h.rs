//! `decks::playtest_h` — the Pride secret lair and more playtest and un-set cards.

use crabomination::card::{CardId, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::decision::DecisionAnswer;
use crabomination::format::{Deck, commanders_may_pair, validate_commander_deck};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn loyalty(g: &GameState, id: CardId) -> u32 {
    count(g, id, CounterType::Loyalty)
}

fn put(g: &mut GameState, id: CardId, kind: CounterType, n: u32) {
    g.battlefield_find_mut(id).unwrap().add_counters(kind, n);
}

fn walk(g: &mut GameState, id: CardId, index: usize, target: Option<Target>, x: Option<u32>) -> bool {
    g.battlefield_find_mut(id).unwrap().loyalty_uses_this_turn = 0;
    let ok = g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: x }).is_ok();
    drain_stack(g);
    ok
}

/// "A Chandra card can also be your commander": the pair stands, and only with her.
#[test]
fn the_pride_pairs_share_a_command_zone() {
    let pairs = [
        (catalog::nissa_pride_of_zendikar(), catalog::chandra_pride_of_avishkar()),
        (catalog::huatli_inventors_inspiration(), catalog::saheeli_poets_muse()),
        (catalog::tomik_devoted_to_chaos(), catalog::ral_izzet_viceroy()),
    ];
    for (a, b) in &pairs {
        assert!(commanders_may_pair(a, b) && commanders_may_pair(b, a), "{} + {}", a.name, b.name);
        assert!(!commanders_may_pair(a, &catalog::isamaru_hound_of_konda()), "{}", a.name);
    }
    // Ral, Izzet Viceroy leads only beside Tomik.
    let illegal = |commanders| {
        let errs = validate_commander_deck(&Deck { commanders, main: vec![], sideboard: vec![] }).unwrap_err();
        format!("{errs:?}").contains("IllegalCommander")
    };
    assert!(!illegal(vec![catalog::tomik_devoted_to_chaos(), catalog::ral_izzet_viceroy()]));
    assert!(illegal(vec![catalog::ral_izzet_viceroy()]));
}

#[test]
fn nissa_and_chandra() {
    let mut g = pod(2);
    let nissa = ready(&mut g, 0, catalog::nissa_pride_of_zendikar());
    let chandra = ready(&mut g, 0, catalog::chandra_pride_of_avishkar());
    assert!(walk(&mut g, nissa, 1, None, None));
    assert!(walk(&mut g, chandra, 0, None, None));
    let made = tokens(&g, 0);
    assert_eq!(made.iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(2, 2), (3, 1)]);
    assert!(made.iter().all(|&t| has(&g, t, Keyword::Haste)));
    let before = loyalty(&g, chandra);
    assert!(walk(&mut g, nissa, 2, None, Some(2)));
    assert_eq!((pt(&g, made[0]), pt(&g, made[1]), loyalty(&g, chandra) - before), ((4, 4), (5, 3), 2));

    put(&mut g, chandra, CounterType::Loyalty, 7);
    assert!(walk(&mut g, chandra, 2, None, None));
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    g.players[0].mana_pool = Default::default();
    let free = g.perform_action(GameAction::CastSpellAlternative {
        card_id: wurm,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(free.is_ok(), "{free:?}");
}

/// A Note that leaves feeds the other half of the pair; "sacrifice a Note. If you do" does nothing without one.
#[test]
fn huatli_and_saheeli_trade_notes() {
    let mut g = pod(2);
    let huatli = ready(&mut g, 0, catalog::huatli_inventors_inspiration());
    let saheeli = ready(&mut g, 0, catalog::saheeli_poets_muse());
    let held = cards(&g, 0);
    assert!(walk(&mut g, saheeli, 1, None, None));
    assert_eq!((cards(&g, 0), loyalty(&g, saheeli)), (held, 2));
    assert!(walk(&mut g, huatli, 0, None, None));
    assert_eq!(named(&g, "Note"), 1);
    // The Note is Saheeli's to burn and hers to be fed by: -1, +2.
    assert!(walk(&mut g, saheeli, 1, None, None));
    assert_eq!((cards(&g, 0) - held, loyalty(&g, saheeli), named(&g, "Note")), (2, 3, 0));

    put(&mut g, saheeli, CounterType::Loyalty, 8);
    assert!(walk(&mut g, saheeli, 2, None, None));
    put(&mut g, huatli, CounterType::Loyalty, 7);
    assert!(walk(&mut g, huatli, 2, None, None));
    assert_eq!(named(&g, "Dinosaur"), 10);
}

/// A Ral's abilities cost one more loyalty the good way; no other planeswalker's do.
#[test]
fn tomik_helps_ral_alone() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tomik_devoted_to_chaos());
    let ral = ready(&mut g, 0, catalog::ral_izzet_viceroy());
    let nissa = ready(&mut g, 0, catalog::nissa_pride_of_zendikar());
    let (r, n) = (loyalty(&g, ral), loyalty(&g, nissa));
    assert!(walk(&mut g, ral, 0, None, None) && walk(&mut g, nissa, 0, None, None));
    assert_eq!((loyalty(&g, ral) - r, loyalty(&g, nissa) - n), (2, 1));
}

/// "The number of times players have gained life this turn", not how much.
#[test]
fn rocco_counts_the_times() {
    let mut g = pod(3);
    let rocco = enters(&mut g, 0, catalog::rocco_snack_supplier());
    drain_stack(&mut g);
    assert_eq!(named(&g, "Food"), 2);
    let food = tokens(&g, 0)[0];
    flood(&mut g, 0);
    assert!(activate(&mut g, food, 0, &[]));
    // Rocco's opponents gained 3 each, then you did.
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (23, 23, 23));
    g.players[0].library.clear();
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    let ogre = on_top(&mut g, 0, catalog::gray_ogre());
    g.clear_sickness(rocco);
    assert!(activate(&mut g, rocco, 0, &[]));
    assert!(on_board(&g, ogre) && !on_board(&g, wurm));
}

#[test]
fn niko_exiles_until_the_shard_goes() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    let niko = enters(&mut g, 0, catalog::niko_spark_of_victory());
    drain_stack(&mut g);
    assert_eq!(named(&g, "Shard"), 2);
    let shard = tokens(&g, 0)[0];
    let foe = ready(&mut g, 1, catalog::serra_angel());
    g.clear_sickness(niko);
    flood(&mut g, 0);
    assert!(activate(&mut g, niko, 0, &[perm(foe), perm(shard)]));
    assert!(exiled(&g, foe));
    flood(&mut g, 0);
    assert!(activate(&mut g, shard, 0, &[]));
    assert!(on_board(&g, foe));

    // {3} less aimed at your own.
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let other = tokens(&g, 0)[0];
    g.battlefield_find_mut(niko).unwrap().tapped = false;
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add_colorless(1);
    assert!(activate(&mut g, niko, 0, &[perm(mine), perm(other)]));
}

#[test]
fn yuma_shares_with_kirri() {
    let mut g = pod(2);
    let yuma = enters(&mut g, 0, catalog::yuma_plant_parent());
    drain_stack(&mut g);
    let kirri = tokens(&g, 0)[0];
    assert_eq!(pt(&g, kirri), (4, 2));
    let grown = Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: Value::Const(3) };
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, Some(perm(yuma)), 0, 0);
    let events = g.resolve_effect(&grown, &ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert_eq!((pt(&g, yuma), pt(&g, kirri)), ((6, 7), (7, 5)));
}

#[test]
fn mr_monopoly_rolls_heists_and_passes_go() {
    let mut g = pod(2);
    let boss = ready(&mut g, 0, catalog::mr_monopoly_on_the_go());
    let was = loyalty(&g, boss);
    script(&mut g, [DecisionAnswer::DieRoll(4)]);
    assert!(walk(&mut g, boss, 0, None, None));
    assert_eq!(loyalty(&g, boss) - was, 4);
    let bolt = on_top(&mut g, 1, catalog::lightning_bolt());
    assert!(walk(&mut g, boss, 1, Some(Target::Player(1)), None));
    assert!(exiled(&g, bolt));
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 17);
    put(&mut g, boss, CounterType::Loyalty, 40);
    assert!(walk(&mut g, boss, 3, None, None));
    assert_eq!(named(&g, "Treasure"), 200);
}

#[test]
fn spaghetti_junction_wakes_atlantakul() {
    let mut g = pod(2);
    let junction = ready(&mut g, 0, catalog::spaghetti_junction());
    flood(&mut g, 0);
    assert!(activate(&mut g, junction, 1, &[]));
    let car = tokens(&g, 0)[0];
    assert_eq!(pt(&g, car), (3, 2));
    put(&mut g, junction, CounterType::Traffic, 7);
    let driver = ready(&mut g, 0, catalog::grizzly_bears());
    g.clear_sickness(car);
    g.perform_action(GameAction::Crew { vehicle: car, crew_creatures: vec![driver] }).unwrap();
    drain_stack(&mut g);
    attack(&mut g, car, 1);
    drain_stack(&mut g);
    assert!(!on_board(&g, junction));
    let atlantakul = *tokens(&g, 0).last().unwrap();
    assert_eq!(pt(&g, atlantakul), (20, 20));
}

/// "All modes reset": the night begins again.
#[test]
fn yet_another_night_goes_again() {
    let mut g = pod(2);
    let night = ready(&mut g, 0, catalog::yet_another_night_in_vegas());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Mode(2)]);
    upkeep(&mut g, 0);
    assert!(exiled(&g, bear) && exiled(&g, foe));
    let chosen = |g: &GameState| g.battlefield_find(night).unwrap().modes_chosen.to_vec();
    assert_eq!(chosen(&g), [2]);
    resolve(&mut g, &Effect::ForgetChosenModes, night, 0);
    assert!(chosen(&g).is_empty());
    destroy(&mut g, night);
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && on_board(&g, foe));
}

/// "A card that creates a token", read off what the card does.
#[test]
fn the_brewing_chef_and_the_waffle_restaurant() {
    use crabomination::color_identity::creates_token;
    for (def, makes, food) in [
        (catalog::raise_the_alarm(), true, false),
        (catalog::gilded_goose(), true, true),
        (catalog::grizzly_bears(), false, false),
        (catalog::lightning_bolt(), false, false),
    ] {
        assert_eq!((creates_token(&def, None), creates_token(&def, Some("Food"))), (makes, food), "{}", def.name);
    }

    let mut g = pod(2);
    g.players[0].library.clear();
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    let alarm = on_top(&mut g, 0, catalog::raise_the_alarm());
    cast(&mut g, catalog::the_brewing_chef(), &[]);
    assert!(in_hand(&g, 0, alarm));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (2, 2));

    let mut g = pod(2);
    let diner = ready(&mut g, 0, catalog::the_waffle_restaurant());
    let food = Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::Const(3),
        definition: std::sync::Arc::new(crabomination_base::tokens::food_token()),
    };
    resolve(&mut g, &food, diner, 0);
    let foods = tokens(&g, 0);
    let held = cards(&g, 0);
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Cards(foods[..2].to_vec())]);
    assert!(activate(&mut g, diner, 1, &[Target::Player(1)]));
    assert_eq!((cards(&g, 0) - held, named(&g, "Treasure"), tokens(&g, 1).len()), (2, 2, 2));
}

/// CR 702.129a with "loses all other card types": the token is a tapped creature, not a land.
#[test]
fn lazotep_archway_rises() {
    let mut g = pod(2);
    let arch = bury(&mut g, 0, catalog::lazotep_archway());
    flood(&mut g, 0);
    assert!(activate(&mut g, arch, 2, &[]));
    let zombie = tokens(&g, 0)[0];
    let cp = g.computed_permanent(zombie).unwrap();
    assert_eq!((cp.power, cp.toughness, cp.card_types().to_vec()), (4, 4, vec![crabomination::card::CardType::Creature]));
    assert!(tapped(&g, zombie));
}

#[test]
fn the_dice_creatures() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::DieRoll(3)]);
    let jammer = enters(&mut g, 0, catalog::hammer_jammer());
    assert_eq!(pt(&g, jammer), (3, 3));
    script(&mut g, [DecisionAnswer::DieRoll(6), DecisionAnswer::DieRoll(6)]);
    let imp = enters(&mut g, 0, catalog::jumbo_imp());
    drain_stack(&mut g);
    assert_eq!((pt(&g, imp), pt(&g, jammer)), ((6, 6), (6, 6)));

    let mut g = pod(2);
    let chicken = ready(&mut g, 0, catalog::chicken_a_la_king());
    let bird = ready(&mut g, 1, catalog::birds_of_paradise());
    script(&mut g, [DecisionAnswer::DieRoll(6)]);
    assert!(activate(&mut g, chicken, 0, &[]));
    assert_eq!((pt(&g, chicken), pt(&g, bird)), ((3, 3), (1, 2)));
}

#[test]
fn omniclown_colossus_and_its_pie() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::changeling_outcast());
    let clown = hand(&mut g, 0, catalog::omniclown_colossus());
    g.players[0].mana_pool.add_colorless(7);
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 2);
    g.perform_action(GameAction::CastSpell { card_id: clown, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
}

/// Each player's vote counts; a type named twice is gained once.
#[test]
fn mana_conference_gains_what_was_named() {
    let mut g = pod(3);
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(3), DecisionAnswer::Amount(3)]);
    let land = enters(&mut g, 0, catalog::mana_conference());
    drain_stack(&mut g);
    let mut types = g.computed_permanent(land).unwrap().subtypes().land_types.to_vec();
    types.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(types, [LandType::Mountain, LandType::Plains]);
}

/// CR 903.10a's tally alone triples: 3 damage, 9 commander damage.
#[test]
fn triple_threat_triples_the_tally() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::triple_threat());
    let hound = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.players[0].commanders.push(hound);
    attack(&mut g, hound, 1);
    combat(&mut g);
    assert_eq!((life(&g, 1), g.commander_damage.get(&(1, hound)).copied()), (18, Some(6)));
    // Not against its own controller.
    g.record_commander_damage(0, hound, 2);
    assert_eq!(g.commander_damage.get(&(0, hound)).copied(), Some(2));
}

/// Coststorm: one copy a different mana value, lands' 0 among them, itself not.
#[test]
fn friarball_counts_the_costs() {
    let mut g = pod(2);
    let land = hand(&mut g, 0, catalog::plains());
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    cast(&mut g, catalog::grizzly_bears(), &[]);
    cast(&mut g, catalog::runeclaw_bear(), &[]);
    cast(&mut g, catalog::friarball(), &[]);
    // 0, 2, and the spell itself.
    assert_eq!(named(&g, "Monk"), 3);
}

#[test]
fn mijo_rounds_up_from_downtown() {
    let mut g = pod(2);
    let mijo = enters(&mut g, 0, catalog::mijo_the_bull());
    drain_stack(&mut g);
    let rock = tokens(&g, 0)[0];
    g.clear_sickness(mijo);
    flood(&mut g, 0);
    g.perform_action(GameAction::Equip { equipment: rock, target: mijo }).unwrap();
    drain_stack(&mut g);
    flood(&mut g, 0);
    assert!(activate(&mut g, mijo, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), named(&g, "Rock")), (17, 0));
    // Exactly 2, no more: a Bolt is still 3, a Shock is 3.
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 11);
}

#[test]
fn the_keeper_of_dark_pacts_doubles_down() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_keeper_of_dark_pacts());
    for _ in 0..12 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    let held = cards(&g, 0);
    let mut lost = vec![];
    for _ in 0..3 {
        let was = life(&g, 0);
        upkeep(&mut g, 0);
        lost.push(was - life(&g, 0));
        until(&mut g, 1, TurnStep::End);
    }
    assert_eq!(lost, [1, 2, 4]);
    assert!(cards(&g, 0) > held);
}

#[test]
fn the_inspector_inspector_deputizes() {
    let mut g = pod(2);
    let chief = ready(&mut g, 0, catalog::the_inspector_inspector());
    cast(&mut g, catalog::craw_wurm(), &[]);
    assert_eq!((named(&g, "Thraben Inspector"), named(&g, "Clue"), named(&g, "Craw Wurm")), (1, 1, 0));
    let held = cards(&g, 0);
    flood(&mut g, 0);
    assert!(activate(&mut g, chief, 0, &[]));
    assert_eq!(cards(&g, 0) - held, 1);
}
