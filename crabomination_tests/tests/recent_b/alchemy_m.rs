//! `decks::alchemy_m` — the last of Arena's own cards: the ones that needed a rule of their own.

use crabomination::card::{ArtifactSubtype, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{DayNight, Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

/// `seat` takes `a` with exactly this mana.
fn act_with(g: &mut GameState, seat: usize, a: GameAction, mana: &[Color], colorless: u32) -> bool {
    g.players[seat].mana_pool.empty();
    mana.iter().for_each(|&c| g.players[seat].mana_pool.add(c, 1));
    g.players[seat].mana_pool.add_colorless(colorless);
    g.priority.player_with_priority = seat;
    let done = g.perform_action(a);
    drain_stack(g);
    done.is_ok()
}

fn act(g: &mut GameState, seat: usize, a: GameAction) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let done = g.perform_action(a);
    drain_stack(g);
    done.inspect_err(|e| eprintln!("{e:?}")).is_ok()
}

fn spell(id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn kicked(id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpellKicked { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn loyalty(g: &mut GameState, id: CardId, ability_index: usize, target: Option<Target>) -> bool {
    act(g, 0, GameAction::ActivateLoyaltyAbility { card_id: id, ability_index, target, x_value: None })
}

fn draws(g: &mut GameState, seat: usize, n: i32) {
    let draw = Effect::Draw { who: Selector::You, amount: Value::Const(n) };
    let source = bury(g, seat, catalog::island());
    resolve(g, &draw, source, seat);
}

fn exile(g: &mut GameState, id: CardId) {
    resolve(g, &Effect::Exile { what: Selector::This }, id, 0);
}

fn anywhere(g: &GameState, id: CardId) -> &crabomination::card::CardInstance {
    g.find_card_anywhere(id).unwrap()
}

/// Day for good, and nothing dearer than the turns begun.
#[test]
fn angel_of_eternal_dawn_holds_the_day() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::angel_of_eternal_dawn());
    assert_eq!(g.day_night, Some(DayNight::Day));
    g.set_day_night(DayNight::Night, &mut vec![]);
    assert_eq!(g.day_night, Some(DayNight::Day));
    g.players[1].turns_begun = 1;
    g.active_player_idx = 1;
    let (elf, bear) = (hand(&mut g, 1, catalog::llanowar_elves()), hand(&mut g, 1, catalog::grizzly_bears()));
    assert!(!act(&mut g, 1, spell(bear, None)));
    assert!(act(&mut g, 1, spell(elf, None)));
    g.players[1].turns_begun = 2;
    assert!(act(&mut g, 1, spell(bear, None)));
}

/// Three fliers make a swan, and later cygnets keep the intensity.
#[test]
fn awestruck_cygnet_grows_up() {
    let mut g = pod(2);
    let cygnet = enters(&mut g, 0, catalog::awestruck_cygnet());
    let next = hand(&mut g, 0, catalog::awestruck_cygnet());
    for _ in 0..3 {
        assert_eq!(pt(&g, cygnet), (2, 1));
        enters(&mut g, 0, catalog::serra_angel());
    }
    assert_eq!((pt(&g, cygnet), has(&g, cygnet, Keyword::Flying)), ((4, 4), true));
    assert_eq!(anywhere(&g, cygnet).definition.name, "Radiant Swan");
    assert_eq!(anywhere(&g, next).definition.intensity, 3);
}

/// CR 701.68 — "Blight X", X at most the greatest toughness.
#[test]
fn blighted_nightmare_blights_x() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let dream = enters(&mut g, 0, catalog::blighted_nightmare());
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    assert!(!activate_x(&mut g, dream, 0, &[perm(bear)], Some(7), None));
    assert!(!activate_x(&mut g, dream, 0, &[perm(bear)], Some(1), None));
    assert!(activate_x(&mut g, dream, 0, &[perm(bear)], Some(2), None));
    assert_eq!((pt(&g, bear), pt(&g, maw), in_hand(&g, 0, dream)), ((3, 3), (4, 4), true));
}

/// "One that wasn't chosen during your last combat": two combats back is free again.
#[test]
fn modes_rest_for_a_combat() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::by_elspeths_command());
    for made in [1, 1, 2] {
        g.players[0].combats_begun += 1;
        script(&mut g, [DecisionAnswer::Mode(2)]);
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!(tokens(&g, 0).len(), made);
    }

    let mut g = pod(2);
    let courier = ready(&mut g, 0, catalog::yotian_courier());
    let ring = on_top(&mut g, 0, catalog::sol_ring());
    assert!(attack(&mut g, courier, 1));
    assert_eq!(named(&g, "Powerstone"), 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let before = named(&g, "Powerstone");
    until(&mut g, 0, TurnStep::BeginCombat);
    assert!(attack(&mut g, courier, 1));
    assert_eq!((named(&g, "Powerstone"), in_hand(&g, 0, ring)), (before, true));
}

/// Drawn this turn, before or after the captain: cheaper for you, dearer for them.
#[test]
fn captain_eberhart_prices_fresh_cards() {
    let mut g = pod(2);
    let old = hand(&mut g, 0, catalog::grizzly_bears());
    let first = on_top(&mut g, 0, catalog::grizzly_bears());
    draws(&mut g, 0, 1);
    enters(&mut g, 0, catalog::captain_eberhart());
    let second = on_top(&mut g, 0, catalog::grizzly_bears());
    draws(&mut g, 0, 1);
    assert!(!act_with(&mut g, 0, spell(old, None), &[Color::Green], 0));
    for id in [first, second] {
        assert!(act_with(&mut g, 0, spell(id, None), &[Color::Green], 0));
    }
    let theirs = on_top(&mut g, 1, catalog::grizzly_bears());
    draws(&mut g, 1, 1);
    g.active_player_idx = 1;
    assert!(!act_with(&mut g, 1, spell(theirs, None), &[Color::Green], 1));
    assert!(act_with(&mut g, 1, spell(theirs, None), &[Color::Green], 2));
}

/// Any way into the hand counts.
#[test]
fn quicksilver_servitor_likes_new_arrivals() {
    let mut g = pod(2);
    let held = hand(&mut g, 0, catalog::llanowar_elves());
    let servitor = enters(&mut g, 0, catalog::quicksilver_servitor());
    let source = ready(&mut g, 0, catalog::sol_ring());
    let back = bury(&mut g, 0, catalog::llanowar_elves());
    g.battlefield_find_mut(servitor).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let fetch = Effect::Move {
        what: Selector::ExactObjects(vec![back]),
        to: crabomination::effect::ZoneDest::Hand(PlayerRef::You),
    };
    resolve(&mut g, &fetch, source, 0);
    script(&mut g, [DecisionAnswer::Cards(vec![servitor])]);
    assert!(act(&mut g, 0, spell(held, None)));
    assert_eq!(count(&g, servitor, CounterType::PlusOnePlusOne), 1);
    assert!(act(&mut g, 0, spell(back, None)));
    assert_eq!(count(&g, servitor, CounterType::PlusOnePlusOne), 2);
}

/// CR 401.6 — off the top by its own word, then others by its.
#[test]
fn chittering_illuminator_casts_itself() {
    let mut g = pod(2);
    let top = on_top(&mut g, 0, catalog::chittering_illuminator());
    assert!(act(&mut g, 0, spell(top, None)) && on_board(&g, top));
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    assert!(act(&mut g, 0, spell(bear, None)) && on_board(&g, bear));
}

/// Losing a counter pays a card.
#[test]
fn cloudsculpt_armorer_minds_counters() {
    let mut g = pod(2);
    let ring = on_top(&mut g, 0, catalog::sol_ring());
    let armorer = enters(&mut g, 0, catalog::cloudsculpt_armorer());
    let shielded = g.battlefield.iter().find(|c| c.counter_count(CounterType::Shield) == 1).unwrap().id;
    assert_eq!(shielded, armorer);
    destroy(&mut g, armorer);
    assert!(on_board(&g, armorer) && in_hand(&g, 0, ring));
}

/// Counted from the start of your last turn.
#[test]
fn concert_kaboomist_counts_back_a_turn() {
    let mut g = pod(2);
    g.players[0].noncreature_spells_cast_this_game = 5;
    g.players[0].noncreature_spells_at_turns = [2, 4];
    let before = life(&g, 1);
    enters(&mut g, 0, catalog::concert_kaboomist());
    assert_eq!(before - life(&g, 1), 3);
}

/// The charged bolt deals 5.
#[test]
fn conductive_current_charges_a_spell() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::conductive_current(), &[]);
    assert!(in_graveyard(&g, 1, bear));
    let before = life(&g, 1);
    assert!(cast_x(&mut g, bolt, &[Target::Player(1)], None, None));
    assert_eq!(before - life(&g, 1), 5);
}

fn davriels_options(which: usize) -> Vec<Effect> {
    let Effect::Seq(steps) = &catalog::davriel_soul_broker().loyalty_abilities[1].effect else { panic!() };
    let Effect::ChooseAmongRandom { options, .. } = &steps[which] else { panic!() };
    options.iter().map(|o| o.effect.clone()).collect()
}

/// Each offer.
#[test]
fn davriel_offers() {
    let offers = davriels_options(0);
    assert_eq!(offers.len(), 8);
    for (i, offer) in offers.iter().enumerate() {
        let mut g = pod(2);
        let davriel = ready(&mut g, 0, catalog::davriel_soul_broker());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let maw = bury(&mut g, 0, catalog::colossal_dreadmaw());
        let rat = hand(&mut g, 0, catalog::typhoid_rats());
        let hand_before = cards(&g, 0);
        resolve(&mut g, offer, davriel, 0);
        match i {
            0 => assert_eq!(cards(&g, 0), hand_before + 3),
            1 => assert!(held(&g, 0).contains(&"Manor Guardian")),
            2 => assert!(in_hand(&g, 0, maw) && anywhere(&g, maw).definition.power == 7),
            3 => assert!(on_board(&g, maw)),
            4 => assert_eq!(pt(&g, bear), (4, 2)),
            5 => assert!(act_with(&mut g, 0, spell(rat, None), &[], 0)),
            6 => {
                assert!(loyalty(&mut g, davriel, 3, None));
                assert_eq!(cards(&g, 0), hand_before + 1);
                assert_eq!(count(&g, davriel, CounterType::Loyalty), 6);
            }
            _ => {
                draws(&mut g, 0, 1);
                assert_eq!(life(&g, 0), 22);
            }
        }
    }
}

/// Each condition.
#[test]
fn davriel_conditions() {
    let conditions = davriels_options(1);
    assert_eq!(conditions.len(), 8);
    for (i, price) in conditions.iter().enumerate() {
        let mut g = pod(2);
        let davriel = ready(&mut g, 0, catalog::davriel_soul_broker());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let foe = ready(&mut g, 1, catalog::grizzly_bears());
        let rat = hand(&mut g, 0, catalog::typhoid_rats());
        resolve(&mut g, price, davriel, 0);
        match i {
            0 => assert_eq!(life(&g, 0), 14),
            1 => assert!(exiled(&g, rat) && cards(&g, 1) == 1, "one card short: each opponent draws one"),
            2 => assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 0),
            3 => assert_eq!((pt(&g, foe), pt(&g, bear)), ((3, 3), (2, 2))),
            4 => assert_eq!(pt(&g, bear), (1, 2)),
            5 => {
                assert!(!act_with(&mut g, 0, spell(rat, None), &[Color::Black], 0));
                assert!(act_with(&mut g, 0, spell(rat, None), &[Color::Black; 2], 0));
            }
            6 => {
                draws(&mut g, 0, 1);
                assert_eq!(g.exile.len(), 2);
            }
            _ => {
                upkeep(&mut g, 0);
                assert_eq!(life(&g, 0), 19);
            }
        }
    }
}

/// Once a declaration: a card, or with an empty hand an attacker.
#[test]
fn davriels_toll_is_per_attack() {
    for held in [1, 0] {
        let mut g = pod(2);
        let davriel = ready(&mut g, 0, catalog::davriel_soul_broker());
        assert!(loyalty(&mut g, davriel, 0, None));
        until(&mut g, 1, TurnStep::BeginCombat);
        g.players[1].hand.truncate(held);
        let bears = [0, 1].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
        assert!(attack_all(&mut g, &bears.map(|b| (b, 0))));
        assert_eq!((cards(&g, 1), named(&g, "Grizzly Bears")), (0, 1 + held));
    }
}

/// The deal is struck through the loyalty ability; the −3 shrinks for good.
#[test]
fn davriel_deals() {
    let mut g = pod(2);
    let davriel = ready(&mut g, 0, catalog::davriel_soul_broker());
    let maw = ready(&mut g, 1, catalog::colossal_dreadmaw());
    assert!(loyalty(&mut g, davriel, 2, Some(perm(maw))));
    assert_eq!(pt(&g, maw), (3, 3));
    let davriel = ready(&mut g, 0, catalog::davriel_soul_broker());
    g.battlefield_find_mut(davriel).unwrap().add_counters(CounterType::Loyalty, 1);
    assert!(loyalty(&mut g, davriel, 1, None));
}

/// Up to two colors from hand, and tapped for the starting player.
#[test]
fn desert_cenote_reads_the_hand() {
    for (start, tap) in [(0, true), (1, false)] {
        let mut g = pod(2);
        g.starting_player = start;
        let cenote = hand(&mut g, 0, catalog::desert_cenote());
        hand(&mut g, 0, catalog::grizzly_bears());
        hand(&mut g, 0, catalog::lightning_bolt());
        script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(0)]);
        assert!(act(&mut g, 0, GameAction::PlayLand(cenote)));
        assert_eq!((tapped(&g, cenote), anywhere(&g, cenote).definition.activated_abilities.len()), (tap, 3));
        g.battlefield_find_mut(cenote).unwrap().tapped = false;
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        let tap = GameAction::ActivateAbility {
            card_id: cenote, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
        };
        g.perform_action(tap).unwrap();
        assert_eq!(g.players[0].mana_pool.total(), 1);
    }
}

/// The dearest that left sets the size.
#[test]
fn diabolic_formula_brews() {
    some_stream(|g| {
        ready(g, 0, catalog::diabolic_formula());
        let (opt, divination) = (bury(g, 0, catalog::opt()), bury(g, 0, catalog::divination()));
        let both = Effect::Exile { what: Selector::ExactObjects(vec![opt, divination]) };
        let source = ready(g, 0, catalog::island());
        resolve(g, &both, source, 0);
        g.battlefield.iter().any(|c| c.definition.is_creature() && c.definition.cost.cmc() == 3)
    });
}

/// "The next … spell costs less / more", whenever it comes, once.
#[test]
fn the_next_such_spell() {
    let mut g = pod(2);
    let debut = hand(&mut g, 0, catalog::draconic_debut());
    assert!(cast_x(&mut g, debut, &[Target::Player(1)], Some(3), None));
    assert_eq!(life(&g, 1), 17);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let dragons = [0, 1].map(|_| hand(&mut g, 0, catalog::shivan_dragon()));
    assert!(act_with(&mut g, 0, spell(dragons[0], None), &[Color::Red; 2], 1));
    assert!(!act_with(&mut g, 0, spell(dragons[1], None), &[Color::Red; 2], 1));

    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::sparks_ablaze(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    assert_eq!(g.players[0].next_spell_costs.len(), 1);

    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    enters(&mut g, 0, catalog::stalwart_realmwarden());
    g.active_player_idx = 1;
    let rings = [0, 1].map(|_| hand(&mut g, 1, catalog::sol_ring()));
    assert!(!act_with(&mut g, 1, spell(rings[0], None), &[], 2));
    assert!(act_with(&mut g, 1, spell(rings[0], None), &[], 3));
    assert!(act_with(&mut g, 1, spell(rings[1], None), &[], 1));
}

/// Two spells in, a creature blinks.
#[test]
fn xho_cai_flickers() {
    let mut g = pod(2);
    let xho = enters(&mut g, 0, catalog::xho_cai_flickering_talon());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let rings = [0, 1].map(|_| hand(&mut g, 0, catalog::sol_ring()));
    assert!(act_with(&mut g, 0, spell(rings[0], None), &[], 0), "{{1}} less");
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(act(&mut g, 0, spell(rings[1], None)));
    assert!(on_board(&g, xho) && on_board(&g, bear));
}

/// CR 701.4 — beheld or not.
#[test]
fn draconic_fealty_and_territorial_strike_behold() {
    for beheld in [false, true] {
        let mut g = pod(2);
        let fealty = hand(&mut g, 0, catalog::draconic_fealty());
        hand(&mut g, 0, catalog::shivan_dragon());
        let (maw, elf) = (hand(&mut g, 1, catalog::colossal_dreadmaw()), hand(&mut g, 1, catalog::llanowar_elves()));
        let cast = if beheld { kicked } else { spell };
        assert!(act(&mut g, 0, cast(fealty, Some(Target::Player(1)))));
        assert!(in_hand(&g, 1, elf) && !in_hand(&g, 1, maw));
        assert_eq!(exiled(&g, maw), beheld);

        let mut g = pod(2);
        let strike = hand(&mut g, 0, catalog::territorial_strike());
        let dragon = ready(&mut g, 0, catalog::shivan_dragon());
        let ring = ready(&mut g, 1, catalog::sol_ring());
        assert!(act(&mut g, 0, cast(strike, Some(perm(ring)))));
        assert_eq!((on_board(&g, ring), pt(&g, dragon)), (false, if beheld { (7, 7) } else { (5, 5) }));
    }
}

/// CR 701.61 — the forage kicker.
#[test]
fn traverse_valley_forages() {
    for foraged in [false, true] {
        let mut g = pod(2);
        let tower = on_top(&mut g, 0, catalog::evolving_wilds());
        (0..3).for_each(|_| {
            bury(&mut g, 0, catalog::opt());
        });
        let valley = hand(&mut g, 0, catalog::traverse_valley());
        let cast = if foraged { kicked } else { spell };
        assert!(act(&mut g, 0, cast(valley, None)));
        assert_eq!((in_hand(&g, 0, tower), on_board(&g, tower)), (!foraged, foraged));
        assert_eq!(g.exile.len(), if foraged { 3 } else { 0 });
    }
}

/// A legendary planeswalker of its name, colors and power.
#[test]
fn enter_the_eternities_forges_a_walker() {
    let mut g = pod(2);
    let maw = ready(&mut g, 0, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::enter_the_eternities(), &[perm(maw)]);
    assert!(exiled(&g, maw));
    let walker = g.battlefield_find(tokens(&g, 0)[0]).unwrap();
    let def = &walker.definition;
    assert_eq!((def.name, def.loyalty_abilities.len()), ("Colossal Dreadmaw", 3));
    assert_eq!(walker.counter_count(CounterType::Loyalty), 6);
    assert_eq!(def.loyalty_abilities.iter().map(|a| a.loyalty_cost).collect::<Vec<_>>(), [1, -2, -8]);
    assert!(def.printed_colors().contains(&Color::Green) && !def.is_creature());
}

/// Every ability in the pools resolves, and the emblem's works from the command zone.
#[test]
fn enter_the_eternities_pools_resolve() {
    let Effect::ForgePlaneswalker { pools, .. } = &catalog::enter_the_eternities().effect else { panic!() };
    assert_eq!(pools.iter().map(Vec::len).collect::<Vec<_>>(), [10, 10, 10]);
    for a in pools.iter().flatten() {
        let mut g = pod(2);
        let walker = ready(&mut g, 0, catalog::jace_beleren());
        ready(&mut g, 0, catalog::grizzly_bears());
        ready(&mut g, 1, catalog::grizzly_bears());
        ready(&mut g, 1, catalog::sol_ring());
        bury(&mut g, 0, catalog::opt());
        let hits = [Target::Permanent(g.battlefield[1].id), Target::Permanent(g.battlefield[2].id)];
        let mut ctx = crabomination::game::effects::EffectContext::for_ability(walker, 0, Some(hits[0].clone()));
        ctx.targets = hits.to_vec();
        g.resolve_effect(&a.effect, &ctx).unwrap();
        drain_stack(&mut g);
        if let Some(emblem) = g.players[0].command.first().map(|c| c.id) {
            let before = cards(&g, 0);
            assert!(activate(&mut g, emblem, 0, &[]));
            assert_eq!(cards(&g, 0), before + 1);
        }
    }
}

/// One Cadet, and one per 3 life this game.
#[test]
fn flourishing_forces_remembers_the_life() {
    let mut g = pod(2);
    let source = ready(&mut g, 0, catalog::sol_ring());
    resolve(&mut g, &Effect::GainLife { who: Selector::You, amount: Value::Const(7) }, source, 0);
    cast(&mut g, catalog::flourishing_forces(), &[]);
    assert_eq!(named(&g, "Cadet"), 3);
}

/// CR 702.185 — warp {0}, this turn only.
#[test]
fn gravitic_herald_lends_warp() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::gravitic_herald());
    assert!(in_hand(&g, 0, bear) && life(&g, 0) == 18);
    let warp = GameAction::CastSpellAlternative {
        card_id: bear, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act_with(&mut g, 0, warp, &[], 0) && on_board(&g, bear));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(exiled(&g, bear));
}

/// One cheap stolen spell a turn is free.
#[test]
fn grenzo_fences_the_goods() {
    let mut g = pod(2);
    let bears = [0, 1].map(|_| on_top(&mut g, 1, catalog::grizzly_bears()));
    g.players[1].library.truncate(2);
    script(&mut g, [DecisionAnswer::Cards(vec![bears[0]]), DecisionAnswer::Cards(vec![bears[1]])]);
    enters(&mut g, 0, catalog::grenzo_crooked_jailer());
    upkeep(&mut g, 0);
    g.step = TurnStep::PreCombatMain;
    let cast = |g: &mut GameState, id| {
        let play = GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        act_with(g, 0, play, &[], 0)
    };
    assert!(bears.iter().all(|&b| exiled(&g, b)));
    assert!(cast(&mut g, bears[0]) && !cast(&mut g, bears[1]));
}

/// "For each card exiled from your hand this way."
#[test]
fn namesakes_are_exiled_for_new_ones() {
    let mut g = pod(2);
    let elves = [0, 1].map(|_| hand(&mut g, 0, catalog::llanowar_elves()));
    let deep = on_top(&mut g, 0, catalog::llanowar_elves());
    g.add_card_to_sideboard(0, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Cards(vec![elves[0]]), DecisionAnswer::Cards(vec![deep])]);
    enters(&mut g, 0, catalog::grizzled_huntmaster());
    assert!(elves.iter().chain([&deep]).all(|&e| exiled(&g, e)));
    assert_eq!(held(&g, 0), ["Colossal Dreadmaw"; 2]);

    let mut g = pod(2);
    g.players[0].library.clear();
    let sought = on_top(&mut g, 0, catalog::divination());
    on_top(&mut g, 0, catalog::island());
    on_top(&mut g, 0, catalog::island());
    let opt = hand(&mut g, 0, catalog::opt());
    script(&mut g, [DecisionAnswer::Cards(vec![opt])]);
    cast(&mut g, catalog::unexpected_conversion(), &[]);
    assert!(exiled(&g, opt) && in_hand(&g, 0, sought));
}

/// Last turn's attacker, and everything named like it.
#[test]
fn herald_of_vengeance_names_names() {
    let mut g = pod(2);
    let bears = [0, 1].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    let (elf, mine) = (ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 0, catalog::grizzly_bears()));
    until(&mut g, 1, TurnStep::BeginCombat);
    assert!(attack(&mut g, bears[0], 0));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(life(&g, 0), 18);
    enters(&mut g, 0, catalog::herald_of_vengeance());
    assert!(bears.iter().all(|&b| !on_board(&g, b)));
    assert!(on_board(&g, elf) && on_board(&g, mine));
}

/// Drawn or fetched, a card from the library.
#[test]
fn cards_off_the_library_are_noticed() {
    let mut g = pod(2);
    let kin = on_top(&mut g, 0, catalog::kithkin_brinefarer());
    enters(&mut g, 0, catalog::kithkin_brinefarer());
    draws(&mut g, 0, 1);
    assert!(in_hand(&g, 0, kin));
    assert_eq!(held(&g, 0), ["Kithkin Brinefarer"; 2]);

    let mut g = pod(2);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::volatile_rift());
    let elf = bury(&mut g, 0, catalog::llanowar_elves());
    draws(&mut g, 0, 1);
    let source = ready(&mut g, 0, catalog::sol_ring());
    let fetch = Effect::Move {
        what: Selector::ExactObjects(vec![elf]),
        to: crabomination::effect::ZoneDest::Hand(PlayerRef::You),
    };
    resolve(&mut g, &fetch, source, 0);
    assert_eq!((anywhere(&g, bear).definition.power, anywhere(&g, elf).definition.power), (4, 1));
}

/// CR 702.143 — a counter for each turn begun since it was foretold.
#[test]
fn lupine_harbingers_wait() {
    let mut g = pod(2);
    let wolves = hand(&mut g, 0, catalog::lupine_harbingers());
    assert!(act(&mut g, 0, GameAction::Foretell { card_id: wolves }));
    for _ in 0..2 {
        until(&mut g, 1, TurnStep::PreCombatMain);
        until(&mut g, 0, TurnStep::PreCombatMain);
    }
    let later = GameAction::CastForetold { card_id: wolves, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, 0, later));
    assert_eq!(pt(&g, wolves), (6, 6));
    let plain = cast(&mut g, catalog::lupine_harbingers(), &[]);
    assert_eq!(pt(&g, plain), (4, 4));
}

/// CR 701.40 — what you seek surfaces twice.
#[test]
fn lurker_in_the_deep_manifests_what_it_finds() {
    let mut g = pod(2);
    let maw = on_top(&mut g, 0, catalog::colossal_dreadmaw());
    enters(&mut g, 0, catalog::lurker_in_the_deep());
    assert!(in_hand(&g, 0, maw) && cards(&g, 0) == 1);
    assert_eq!(g.battlefield.iter().filter(|c| c.face_down).count(), 1);
}

/// Trash becomes a Rat, for good, once a turn.
#[test]
fn mischievous_lookout_fishes_trash() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mischievous_lookout());
    let rings = [0, 1].map(|_| bury(&mut g, 0, catalog::sol_ring()));
    assert!(act(&mut g, 0, spell(rings[0], None)));
    let ring = g.computed_permanent(rings[0]).unwrap();
    assert!((ring.power, ring.toughness) == (2, 1) && ring.subtypes().creature_types.contains(&CreatureType::Rat));
    assert!(g.battlefield_find(rings[0]).unwrap().definition.is_artifact());
    assert!(!act(&mut g, 0, spell(rings[1], None)));
}

/// A token of something at random, X its mana value.
#[test]
fn pool_of_vigorous_growth_grows() {
    some_stream(|g| {
        let pool = ready(g, 0, catalog::pool_of_vigorous_growth());
        hand(g, 0, catalog::island());
        assert!(activate_x(g, pool, 0, &[], Some(4), None));
        g.battlefield.iter().any(|c| c.is_token && c.definition.is_creature() && c.definition.cost.cmc() == 4)
    });
}

/// Dormant until a Wolf or Werewolf of yours attacks.
#[test]
fn rahilda_robs() {
    let mut g = pod(2);
    let rahilda = ready(&mut g, 0, catalog::rahilda_wanted_cutthroat());
    let ring = on_top(&mut g, 1, catalog::sol_ring());
    assert!(attack(&mut g, rahilda, 1));
    combat(&mut g);
    assert!(exiled(&g, ring));
    let play = |id| GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!g.would_accept(play(ring)));
    until(&mut g, 0, TurnStep::BeginCombat);
    assert!(attack(&mut g, rahilda, 1));
    combat(&mut g);
    assert!(act_with(&mut g, 0, play(ring), &[], 1));
}

/// "You may instead put that many loyalty counters on a Jace you control."
#[test]
fn remnants_of_beleren_empower_any_jace() {
    for (pick, grown) in [(0, 4), (1, 3)] {
        let mut g = pod(2);
        let remnants = ready(&mut g, 0, catalog::remnants_of_beleren());
        let jace = enters(&mut g, 0, catalog::jace_beleren());
        script(&mut g, [DecisionAnswer::Amount(pick)]);
        assert!(activate(&mut g, remnants, 0, &[]));
        assert_eq!(count(&g, jace, CounterType::Loyalty), grown);
        assert_eq!(tokens(&g, 0).len(), pick as usize);
    }
}

/// Paying {X} cloaks a card that {G/U} turns up.
#[test]
fn roalesk_hatches() {
    some_stream(|g| {
        let roalesk = hand(g, 0, catalog::roalesk_prime_specimen());
        assert!(act(g, 0, GameAction::CastFaceDown { card_id: roalesk }));
        script(g, [DecisionAnswer::Amount(3)]);
        assert!(act(g, 0, GameAction::TurnFaceUp { card_id: roalesk }));
        let egg = g.battlefield.iter().find(|c| c.face_down).unwrap().id;
        script(g, [DecisionAnswer::Amount(0)]);
        assert!(activate(g, egg, 0, &[]));
        g.battlefield_find(egg).is_some_and(|c| c.definition.is_creature() && c.definition.cost.cmc() == 3)
    });
}

/// {G}, then {G}{G}.
#[test]
fn runaway_growth_runs_away() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let growth = cast(&mut g, catalog::runaway_growth(), &[perm(forest)]);
    for total in [2, 3] {
        g.players[0].mana_pool.empty();
        g.battlefield_find_mut(forest).unwrap().tapped = false;
        g.priority.player_with_priority = 0;
        let tap = GameAction::ActivateAbility {
            card_id: forest, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
        };
        g.perform_action(tap).unwrap();
        assert_eq!(g.players[0].mana_pool.total(), total);
    }
    assert_eq!(anywhere(&g, growth).definition.intensity, 3);
}

/// CR 702.62 — only what left your graveyard this turn.
#[test]
fn soovril_restores() {
    let mut g = pod(2);
    let soovril = ready(&mut g, 0, catalog::soovril_patient_antiquarian());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let other = g.add_card_to_exile(0, catalog::sol_ring());
    exile(&mut g, ring);
    assert!(!activate(&mut g, soovril, 0, &[perm(other)]));
    assert!(activate(&mut g, soovril, 0, &[perm(ring)]));
    assert_eq!(anywhere(&g, ring).counter_count(CounterType::Time), 2);
}

/// Theirs, then the marked one.
#[test]
fn speedbrood_stalker_marks_in_secret() {
    let mut g = pod(2);
    let (elf, maw, bear) = (
        ready(&mut g, 1, catalog::llanowar_elves()),
        ready(&mut g, 1, catalog::colossal_dreadmaw()),
        ready(&mut g, 1, catalog::grizzly_bears()),
    );
    script(&mut g, [DecisionAnswer::Cards(vec![maw]), DecisionAnswer::Cards(vec![elf])]);
    enters(&mut g, 0, catalog::speedbrood_stalker());
    assert!(!on_board(&g, maw));
    assert_eq!([elf, bear].iter().filter(|&&c| on_board(&g, c)).count(), 1);
}

/// CR 702.122 / 702.184 — 2 greater for both.
#[test]
fn stoic_star_captain_drills_the_crew() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::stoic_star_captain());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert_eq!(g.crew_power_of(&g.computed_permanent(elf).unwrap(), false), 3);
    assert_eq!(g.crew_power_of(&g.computed_permanent(elf).unwrap(), true), 1);
}

/// Five mana on an instant or sorcery, in hand or in the graveyard.
#[test]
fn summitfest_closing_ceremony_covercasts() {
    let mut g = pod(2);
    let ids = [hand(&mut g, 0, catalog::summitfest_closing_ceremony()), bury(&mut g, 0, catalog::summitfest_closing_ceremony())];
    cast(&mut g, catalog::opt(), &[]);
    assert!(ids.iter().all(|&i| anywhere(&g, i).definition.intensity == 3));
    let blaze = hand(&mut g, 0, catalog::draconic_debut());
    assert!(cast_x(&mut g, blaze, &[Target::Player(1)], Some(4), None));
    assert!(ids.iter().all(|&i| anywhere(&g, i).definition.intensity == 4));
    g.players[0].mana_pool.empty();
    let before = cards(&g, 0);
    assert!(act_with(&mut g, 0, spell(ids[0], None), &[Color::Blue, Color::Red], 4));
    assert_eq!((g.players[0].mana_pool.total(), cards(&g, 0)), (8, before));
}

/// Its book by mana value.
#[test]
fn tajic_calls_the_legion() {
    let mut g = pod(2);
    let tajic = ready(&mut g, 0, catalog::tajic_legions_valor());
    g.battlefield_find_mut(tajic).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(count(&g, tajic, CounterType::PlusOnePlusOne), 2);
    let called = g.battlefield.iter().find(|c| c.id != tajic).unwrap();
    assert_eq!(called.definition.cost.cmc(), 2);
    assert!(has(&g, called.id, Keyword::Haste) && has(&g, called.id, Keyword::MustAttack));
}

/// Bounced for good measure, dearer when bargained.
#[test]
fn talions_throneguard_bargains() {
    let mut g = pod(2);
    let guard = hand(&mut g, 0, catalog::talions_throneguard());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Target(perm(ring))]);
    assert!(act(&mut g, 0, spell(guard, None)));
    assert!(in_hand(&g, 1, ring));
    g.active_player_idx = 1;
    assert!(act_with(&mut g, 1, spell(ring, None), &[], 1));
}

/// Double team for an animated relic.
#[test]
fn tan_jolom_wakes_a_relic() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    ready(&mut g, 0, catalog::tan_jolom_the_worldwalker());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((pt(&g, ring), has(&g, ring, Keyword::Vigilance)), ((3, 3), true));
    assert!(attack(&mut g, ring, 1));
    assert_eq!(held(&g, 0), ["Sol Ring"]);
}

/// Attackers shrink; the tokens are all vampires' work.
#[test]
fn tashas_loyalty_runs() {
    let mut g = pod(2);
    let tasha = catalog::tasha_unholy_archmage();
    for i in 0..tasha.loyalty_abilities.len() {
        let id = ready(&mut g, 0, tasha.clone());
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::Loyalty, 6);
        assert!(loyalty(&mut g, id, i, tasha.loyalty_abilities[i].effect.requires_target().then_some(Target::Player(1))));
        destroy(&mut g, id);
    }
}

/// Bigger each upkeep it waits.
#[test]
fn tawnos_endures_in_exile() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::tawnos_endures(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Bool(false), yes()]);
    upkeep(&mut g, 0);
    assert!(exiled(&g, bear));
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, bear), (4, 4));
}

/// Every copy costs {2} more, the countered one too.
#[test]
fn teferis_contingency_taxes_the_namesakes() {
    let mut g = pod(2);
    let bears = [0, 1].map(|_| hand(&mut g, 1, catalog::grizzly_bears()));
    let deep = on_top(&mut g, 1, catalog::grizzly_bears());
    let contingency = hand(&mut g, 0, catalog::teferis_contingency());
    g.active_player_idx = 1;
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(spell(bears[0], None)).unwrap();
    assert!(cast_x(&mut g, contingency, &[perm(bears[0])], None, None));
    assert!(in_graveyard(&g, 1, bears[0]));
    for id in bears.into_iter().chain([deep]) {
        let card = g.players[1].library.iter().find(|c| c.id == id).cloned().unwrap_or_else(|| anywhere(&g, id).clone());
        assert_eq!(card.definition.perpetual_changes.len(), 1);
    }
}

/// Every third Elemental spell.
#[test]
fn tend_to_the_kiln_fires() {
    let mut g = pod(2);
    let opts = [0, 1, 2].map(|_| hand(&mut g, 0, catalog::opt()));
    enters(&mut g, 0, catalog::tend_to_the_kiln());
    for opt in opts {
        assert_eq!(named(&g, "Flamebraider"), 0);
        assert!(act(&mut g, 0, spell(opt, None)));
    }
    assert_eq!(named(&g, "Flamebraider"), 1);
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Flamebraider"), 0);
}

/// Three look alike; one may be played.
#[test]
fn tezzerets_reckoning_hides_three() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let rings = [0, 1, 2].map(|_| on_top(&mut g, 0, catalog::sol_ring()));
    cast(&mut g, catalog::tezzerets_reckoning(), &[]);
    assert!(rings.iter().all(|&r| exiled(&g, r) && anywhere(&g, r).face_down));
    let play = |id| GameAction::CastFromZoneWithoutPaying { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act_with(&mut g, 0, play(rings[0]), &[], 1));
    assert!(!act_with(&mut g, 0, play(rings[1]), &[], 1));
}

/// Everyone's creatures are Bloods.
#[test]
fn the_bloodbile_swarm_drinks() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_bloodbile_swarm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let blood = g.computed_permanent(bear).unwrap();
    assert!(blood.subtypes().artifact_subtypes.contains(&ArtifactSubtype::Blood));
    hand(&mut g, 1, catalog::island());
    let sip = GameAction::ActivateAbility {
        card_id: bear, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    };
    g.active_player_idx = 1;
    assert!(act(&mut g, 1, sip));
    assert!(exiled(&g, bear) && anywhere(&g, bear).may_play_until.is_some_and(|m| m.player == 0));
}

/// The shelved card, its mana, and the loan.
#[test]
fn the_mystical_archive_lends() {
    let mut g = pod(2);
    let archive = hand(&mut g, 0, catalog::the_mystical_archive());
    assert!(act(&mut g, 0, GameAction::PlayLand(archive)));
    let shelved = g.exile[0].id;
    assert!(g.exile[0].face_down);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    let lend = GameAction::ActivateAbility {
        card_id: archive, ability_index: 2, target: None, additional_targets: vec![], x_value: None, mode: None,
    };
    g.perform_action(lend).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, shelved) && !g.exile.iter().any(|c| c.id == shelved));
}

/// The real one and its 1/1 double.
#[test]
fn three_tree_battalion_musters() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    cast(&mut g, catalog::three_tree_battalion(), &[]);
    let mut sizes: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").map(|c| pt(&g, c.id)).collect();
    sizes.sort();
    assert_eq!(sizes, [(1, 1), (2, 2)]);
}

/// Tokens enter as the vanguard.
#[test]
fn thunderbond_vanguard_leads_tokens() {
    let mut g = pod(2);
    let lead = ready(&mut g, 0, catalog::thunderbond_vanguard());
    cast(&mut g, catalog::flourishing_forces(), &[]);
    assert_eq!((named(&g, "Thunderbond Vanguard"), pt(&g, lead)), (2, (2, 2)));
}

/// CR 702.122 — crewed by a legend.
#[test]
fn tiana_tunes_the_engine() {
    let mut g = pod(2);
    let tiana = ready(&mut g, 0, catalog::tiana_angelic_mechanic());
    let express = ready(&mut g, 0, catalog::smugglers_copter());
    let power = pt(&g, express).0;
    assert!(act(&mut g, 0, GameAction::Crew { vehicle: express, crew_creatures: vec![tiana] }));
    assert_eq!(pt(&g, express).0, power + 1);
}

/// Mana and a drafted card; Devils for X.
#[test]
fn tibalt_torments() {
    let mut g = pod(2);
    let tibalt = enters(&mut g, 0, catalog::tibalt_wicked_tormentor());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let plus = GameAction::ActivateLoyaltyAbility { card_id: tibalt, ability_index: 0, target: None, x_value: None };
    g.perform_action(plus).unwrap();
    drain_stack(&mut g);
    assert_eq!((g.players[0].mana_pool.total(), g.exile.len()), (2, 1));
    assert!(g.exile[0].may_play_until.is_some());

    let tibalt = enters(&mut g, 0, catalog::tibalt_wicked_tormentor());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Bool(false)]);
    assert!(loyalty(&mut g, tibalt, 1, Some(perm(bear))));
    assert!(in_graveyard(&g, 1, bear));

    let tibalt = enters(&mut g, 0, catalog::tibalt_wicked_tormentor());
    let minus = GameAction::ActivateLoyaltyAbility { card_id: tibalt, ability_index: 2, target: None, x_value: Some(2) };
    assert!(act(&mut g, 0, minus));
    assert_eq!(named(&g, "Devil"), 2);
}

/// {X}{R}, X its power as it lies there.
#[test]
fn tomakul_phoenix_rises() {
    let mut g = pod(2);
    let phoenix = ready(&mut g, 0, catalog::tomakul_phoenix());
    destroy(&mut g, phoenix);
    for (mana, back) in [(3, false), (4, true)] {
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Red, 1);
        g.players[0].mana_pool.add_colorless(mana);
        script(&mut g, [yes()]);
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!(on_board(&g, phoenix), back);
    }
    assert_eq!(pt(&g, phoenix), (4, 4));
}

/// Mana abilities stay, the rest burns.
#[test]
fn town_razer_tyrant_razes() {
    let mut g = pod(2);
    let factory = ready(&mut g, 1, catalog::mishras_factory());
    enters(&mut g, 0, catalog::town_razer_tyrant());
    let left = &g.battlefield_find(factory).unwrap().definition;
    assert_eq!((left.activated_abilities.len(), left.triggered_abilities.len()), (1, 1));
    script(&mut g, [DecisionAnswer::Bool(false)]);
    upkeep(&mut g, 1);
    assert_eq!(life(&g, 1), 18);
    script(&mut g, [yes()]);
    upkeep(&mut g, 1);
    assert!(!on_board(&g, factory) && life(&g, 1) == 18);
}

/// CR 603.2d — valiant is caused by the targeting; heroic by the cast.
#[test]
fn valiant_emberkin_doubles_valiants() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::valiant_emberkin());
    for (hero, grown) in [(catalog::heartfire_hero(), 2), (catalog::favored_hoplite(), 1)] {
        let hero = ready(&mut g, 0, hero);
        cast(&mut g, catalog::giant_growth(), &[perm(hero)]);
        assert_eq!(count(&g, hero, CounterType::PlusOnePlusOne), grown);
    }
}

/// A chosen Planet, and Landers with wings.
#[test]
fn vvviza_launches() {
    let mut g = pod(2);
    let v = enters(&mut g, 0, catalog::vvviza_orbital_overseer());
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.is_land()).count(), 1);
    g.clear_sickness(v);
    assert!(attack(&mut g, v, 1));
    let lander = tokens(&g, 0)[0];
    assert_eq!((pt(&g, lander), has(&g, lander, Keyword::Flying)), ((2, 1), true));
    assert!(g.battlefield_find(lander).unwrap().definition.card_types.contains(&CardType::Artifact));
}

/// Milled into readiness, and -1 hits for 1.
#[test]
fn zimone_calculates() {
    let mut g = pod(2);
    let zimone = ready(&mut g, 0, catalog::zimone_the_calculating());
    assert!(attack(&mut g, zimone, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 19);
    let mill = Effect::Mill { who: Selector::You, amount: Value::Const(2) };
    resolve(&mut g, &mill, zimone, 0);
    assert_eq!(count(&g, zimone, CounterType::Prepared), 1);
}
