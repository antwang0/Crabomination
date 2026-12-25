//! INCOMPLETE_CARDS' open rows, closed (two-hundred-thirty-second).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn holder(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

fn no() -> DecisionAnswer {
    DecisionAnswer::Bool(false)
}

/// An Aura of `seat`'s on `host`.
fn enchant(g: &mut GameState, seat: usize, aura: crabomination::card::CardDefinition, host: CardId) -> CardId {
    let id = ready(g, seat, aura);
    g.battlefield_find_mut(id).unwrap().attached_to = Some(host);
    id
}

/// "You may search": a person may decline, and then nothing shuffles.
#[test]
fn a_person_may_decline_to_search() {
    let person = |g: &mut GameState, seat: usize| {
        g.players[seat].wants_ui = true;
        g.players[seat].manual_mana = true;
    };
    let order = |g: &GameState, seat: usize| g.players[seat].library.iter().map(|c| c.id).collect::<Vec<CardId>>();
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::darksteel_ingot());
    let (deck, _) = (order(&g, 0), person(&mut g, 0));
    enters(&mut g, 0, catalog::trophy_mage());
    assert!(matches!(g.pending_decision.as_ref().unwrap().decision, Decision::OptionalTrigger { .. }));
    g.submit_decision(no()).unwrap();
    assert!(g.pending_decision.is_none() && order(&g, 0) == deck);

    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::wastes());
    let (deck, _) = (order(&g, 1), person(&mut g, 1));
    cast(&mut g, catalog::cleansing_wildfire(), &[perm(land)]);
    g.submit_decision(no()).unwrap();
    assert!(order(&g, 1) == deck && !on_board(&g, land));
}

/// Rulings (Leonin Arbiter, Stranglehold): a player who can't search still does "then shuffle", unless they "may
/// search": then they can't choose to, and nothing shuffles.
#[test]
fn a_locked_search_still_shuffles_unless_it_was_a_may() {
    for (spell, shuffles) in [(catalog::rampant_growth(), true), (catalog::trophy_mage(), false)] {
        let mut g = pod(2);
        for i in 0..20 {
            on_top(&mut g, 0, if i % 2 == 0 { catalog::forest() } else { catalog::darksteel_ingot() });
        }
        ready(&mut g, 1, catalog::stranglehold());
        let order = |g: &GameState| g.players[0].library.iter().map(|c| c.id).collect::<Vec<CardId>>();
        let (deck, name) = (order(&g), spell.name);
        cast(&mut g, spell, &[]);
        assert_eq!(order(&g) != deck, shuffles, "{name}");
        assert_eq!(order(&g).len(), deck.len(), "{name}");
    }
}

/// "Deals damage to an opponent": its own controller isn't one.
#[test]
fn thalakos_dreamsower_ignores_its_controller() {
    let mut g = pod(2);
    let thalakos = ready(&mut g, 0, catalog::thalakos_dreamsower());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let hit = |seat| Effect::DealDamageFrom {
        source: Selector::This,
        to: Selector::Player(PlayerRef::Seat(seat)),
        amount: Value::ONE,
    };
    resolve(&mut g, &hit(0), thalakos, 0);
    assert!(!tapped(&g, bear));
    resolve(&mut g, &hit(1), thalakos, 0);
    assert!(tapped(&g, bear));
}

/// CR 601.2c — "two target creatures controlled by different players".
#[test]
fn run_away_together_wants_two_controllers() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::craw_wurm());
    assert!(!legal(&g, catalog::run_away_together(), &[perm(a), perm(b)]));
    cast(&mut g, catalog::run_away_together(), &[perm(mine), perm(b)]);
    assert!(in_hand(&g, 0, mine) && in_hand(&g, 1, b) && on_board(&g, a));
}

/// The loser of the flip chooses who takes the Festival.
#[test]
fn goblin_festival_goes_where_you_send_it() {
    let mut sent = std::collections::HashSet::new();
    for seed in 0..2 {
        let mut g = pod(3);
        let festival = ready(&mut g, 0, catalog::goblin_festival());
        script(&mut g, [DecisionAnswer::Bool(seed % 2 == 0), DecisionAnswer::Amount(1)]);
        assert!(activate(&mut g, festival, 0, &[Target::Player(1)]));
        sent.insert(holder(&g, festival));
    }
    assert_eq!(sent, [0, 2].into(), "kept, or given to the second opponent named");
}

/// "Any number of cards of that type": some may stay.
#[test]
fn grave_sifter_may_leave_some_behind() {
    let mut g = pod(2);
    let bears = [bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::grizzly_bears())];
    script(&mut g, [
        DecisionAnswer::CreatureType(crabomination::card::CreatureType::Bear),
        DecisionAnswer::CreatureType(crabomination::card::CreatureType::Elf),
        DecisionAnswer::Cards(vec![bears[1]]),
    ]);
    enters(&mut g, 0, catalog::grave_sifter());
    assert!(in_graveyard(&g, 0, bears[0]) && in_hand(&g, 0, bears[1]));
}

/// Only the delay counters come off the Shield.
#[test]
fn delaying_shield_keeps_other_counters() {
    let mut g = pod(2);
    let shield = ready(&mut g, 0, catalog::delaying_shield());
    let card = g.battlefield_find_mut(shield).unwrap();
    card.add_counters(CounterType::Delay, 2);
    card.add_counters(CounterType::Charge, 1);
    g.players[0].mana_pool.empty();
    upkeep(&mut g, 0);
    assert_eq!((count(&g, shield, CounterType::Delay), count(&g, shield, CounterType::Charge)), (0, 1));
    assert_eq!(life(&g, 0), 18);
}

/// Each creature goes to its owner's library, whoever controls it.
#[test]
fn gomazoa_shuffles_the_owners() {
    let mut g = pod(3);
    let jelly = ready(&mut g, 0, catalog::gomazoa());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().owner = 2;
    let decks: Vec<usize> = g.players.iter().map(|p| p.library.len()).collect();
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0) && block(&mut g, &[(jelly, bear)]));
    g.priority.player_with_priority = 0;
    assert!(activate(&mut g, jelly, 0, &[]));
    let now: Vec<usize> = g.players.iter().map(|p| p.library.len()).collect();
    assert_eq!(now, [decks[0] + 1, decks[1], decks[2] + 1]);
}

/// "To another creature" names no target (CR 115.10): hexproof doesn't stop it, and an illegal host isn't offered.
#[test]
fn auras_move_to_a_chosen_host() {
    for (mover, index) in [(catalog::crown_of_the_ages(), 0), (catalog::kitsune_mystic(), 0)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let sage = ready(&mut g, 1, catalog::gladecover_scout());
        let knight = ready(&mut g, 1, catalog::white_knight());
        let aura = enchant(&mut g, 0, catalog::unholy_strength(), bear);
        let flips = mover.flip_face.clone();
        let by = ready(&mut g, 0, flips.map_or(mover, |face| *face));
        script(&mut g, [DecisionAnswer::Cards(vec![sage])]);
        assert!(activate(&mut g, by, index, &[perm(aura)]));
        assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(sage), "hexproof");
        // Protection from black: the Knight can't take it.
        g.battlefield_find_mut(by).unwrap().tapped = false;
        script(&mut g, [DecisionAnswer::Cards(vec![knight])]);
        assert!(activate(&mut g, by, index, &[perm(aura)]));
        assert_ne!(g.battlefield_find(aura).unwrap().attached_to, Some(knight));
    }
}

#[test]
fn enchantment_alteration_chooses_a_host_of_the_type() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    ready(&mut g, 1, catalog::island());
    let aura = enchant(&mut g, 0, catalog::weakness(), bear);
    cast(&mut g, catalog::enchantment_alteration(), &[perm(aura)]);
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(wurm));
}

/// CR 701.23 — one search for the lot, and they enter together.
#[test]
fn doubling_chant_searches_once() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    ready(&mut g, 0, catalog::craw_wurm());
    let deck = [catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::grizzly_bears(), catalog::craw_wurm()];
    let ids = deck.map(|d| on_top(&mut g, 0, d));
    cast(&mut g, catalog::doubling_chant(), &[]);
    assert_eq!((named(&g, "Grizzly Bears"), named(&g, "Craw Wurm")), (4, 2));

    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let twin = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![])]);
    cast(&mut g, catalog::doubling_chant(), &[]);
    assert!(!on_board(&g, twin), "you may search: {ids:?}");
}

/// Each kind is a choice of its own: that counter, a +1/+1 counter, or none.
#[test]
fn bribe_taker_asks_for_each_kind() {
    let set_up = || {
        let mut g = pod(2);
        let relic = ready(&mut g, 0, catalog::darksteel_ingot());
        g.battlefield_find_mut(relic).unwrap().add_counters(CounterType::Charge, 1);
        g
    };
    let taker = |g: &mut GameState| enters(g, 0, catalog::bribe_taker());
    let mut g = set_up();
    let rhino = taker(&mut g);
    assert_eq!(count(&g, rhino, CounterType::PlusOnePlusOne), 1, "the engine's own pick");
    let mut g = set_up();
    script(&mut g, [DecisionAnswer::Amount(1)]);
    let rhino = taker(&mut g);
    assert_eq!((count(&g, rhino, CounterType::Charge), count(&g, rhino, CounterType::PlusOnePlusOne)), (1, 0));
    let mut g = set_up();
    script(&mut g, [DecisionAnswer::Amount(2)]);
    let rhino = taker(&mut g);
    assert_eq!(pt(&g, rhino), (6, 6));
}

/// "On either of those tokens": both kinds may go on one Fish.
#[test]
fn exotic_pets_may_stack_the_counters() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let card = g.battlefield_find_mut(bear).unwrap();
    card.add_counters(CounterType::PlusOnePlusOne, 1);
    card.add_counters(CounterType::Shield, 1);
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(1)]);
    cast(&mut g, catalog::exotic_pets(), &[]);
    let fish = tokens(&g, 0);
    let on = |id| count(&g, id, CounterType::PlusOnePlusOne) + count(&g, id, CounterType::Shield);
    assert_eq!((on(fish[0]), on(fish[1])), (2, 0));
}

/// CR 613.4b — base toughness alone is set: a later base power still counts.
#[test]
fn chariot_of_the_sun_leaves_the_power() {
    let mut g = pod(2);
    let chariot = ready(&mut g, 0, catalog::chariot_of_the_sun());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let bigger = Effect::SetBasePower {
        what: Selector::ExactObjects(vec![bear]),
        power: Value::Const(5),
        duration: crabomination::effect::Duration::EndOfTurn,
    };
    resolve(&mut g, &bigger, chariot, 0);
    assert!(activate(&mut g, chariot, 0, &[perm(bear)]));
    assert!(pt(&g, bear) == (5, 1) && has(&g, bear, Keyword::Flying));
}

/// CR 614.12a — undergrowth counts the Raiders themselves, returned from the graveyard.
#[test]
fn golgari_raiders_count_themselves_out() {
    let mut g = pod(2);
    let raiders = enters(&mut g, 0, catalog::golgari_raiders());
    assert_eq!(pt(&g, raiders), (1, 1));
    let horde = enters(&mut g, 0, catalog::unbreathing_horde());
    assert_eq!(pt(&g, horde), (1, 1));
}

/// The controller takes 3 though the blocker is gone, and once for each blocker.
#[test]
fn assembled_alphas_reach_past_the_blocker() {
    let mut g = pod(2);
    let wolves = ready(&mut g, 0, catalog::assembled_alphas());
    let walls = [ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::craw_wurm())];
    assert!(attack(&mut g, wolves, 1) && block(&mut g, &[(walls[0], wolves), (walls[1], wolves)]));
    combat(&mut g);
    assert_eq!(life(&g, 1), 14);
}

/// CR 603.4 — the "if" is asked again as the trigger resolves.
#[test]
fn an_if_that_stopped_holding_does_nothing() {
    // Nissa's seventh land, one of them gone in response.
    let mut g = pod(2);
    let nissa = ready(&mut g, 0, catalog::nissa_vastwood_seer());
    let lands: Vec<CardId> = (0..6).map(|_| ready(&mut g, 0, catalog::forest())).collect();
    let seventh = hand(&mut g, 0, catalog::forest());
    g.perform_action(GameAction::PlayLand(seventh)).unwrap();
    assert_eq!(g.stack.len(), 1);
    destroy(&mut g, lands[0]);
    assert_eq!(g.battlefield_find(nissa).unwrap().definition.name, "Nissa, Vastwood Seer");

    // Rufus, whose Darkstar turned up in response.
    let mut g = pod(2);
    let rufus = ready(&mut g, 0, catalog::rufus_shinra());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let swing = Attack { attacker: rufus, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![swing])).unwrap();
    let mut dog = catalog::grizzly_bears();
    dog.name = "Darkstar".into();
    ready(&mut g, 0, dog);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Darkstar"), 1);
}

/// Pelt Collector beside two 2/2s at once: the second is no bigger than it has become (CR 603.4).
#[test]
fn pelt_collector_compares_again() {
    let mut g = pod(2);
    let def = catalog::pelt_collector();
    let elf = ready(&mut g, 0, catalog::commander_text(&def).unwrap());
    let bears = [bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::grizzly_bears())];
    let both = Effect::Move {
        what: Selector::ExactObjects(bears.to_vec()),
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    resolve(&mut g, &both, elf, 0);
    assert_eq!(count(&g, elf, CounterType::PlusOnePlusOne), 1);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    destroy(&mut g, wurm);
    assert_eq!(count(&g, elf, CounterType::PlusOnePlusOne), 2, "a dead one's last known power");
}

/// CR 603.4 — with the "if" false as the step begins there is no trigger to respond to.
#[test]
fn a_false_if_never_triggers() {
    for (def, step) in [
        (catalog::improvising_aerialist(), TurnStep::PostCombatMain),
        (catalog::landlore_navigator(), TurnStep::End),
        (catalog::spectacle_of_destruction(), TurnStep::Upkeep),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        g.battlefield_find_mut(id).unwrap().counters.clear();
        g.step = step;
        g.fire_step_triggers(step);
        assert!(g.stack.is_empty(), "{name}");
    }
}

/// Rain of Gore turns what a spell or ability gives its own controller; combat lifelink isn't one (ruling).
#[test]
fn rain_of_gore_spares_lifelink_and_gifts() {
    let mut g = pod(2);
    let rain = ready(&mut g, 1, catalog::rain_of_gore());
    let gain = |who| Effect::GainLife { who: Selector::Player(who), amount: Value::Const(3) };
    resolve(&mut g, &gain(PlayerRef::You), rain, 0);
    assert_eq!(life(&g, 0), 17);
    resolve(&mut g, &gain(PlayerRef::Seat(1)), rain, 0);
    assert_eq!(life(&g, 1), 23, "a spell of someone else's");
    let cleric = ready(&mut g, 0, catalog::child_of_night());
    assert!(attack(&mut g, cleric, 1));
    combat(&mut g);
    assert_eq!(life(&g, 0), 19, "lifelink");
}

/// "A creature at random this Aura can enchant": never the one with protection from red.
#[test]
fn infectious_rage_finds_a_host_it_can_enchant() {
    for seed in 0..6 {
        let mut g = pod(2);
        g.rng.reseed(seed);
        let host = ready(&mut g, 0, catalog::craw_wurm());
        ready(&mut g, 1, catalog::silver_knight());
        ready(&mut g, 1, catalog::silver_knight());
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        let rage = enchant(&mut g, 0, catalog::infectious_rage(), host);
        cast(&mut g, catalog::doom_blade(), &[perm(host)]);
        assert_eq!(g.battlefield_find(rage).and_then(|c| c.attached_to), Some(wurm));
    }
}

/// CR 611.2c — a rule for the turn, not a set of objects: what arrives after the spell answers to it too (rulings).
#[test]
fn rules_for_the_turn_bind_later_arrivals() {
    let mut g = pod(2);
    cast(&mut g, catalog::predatory_rampage(), &[]);
    let late = ready(&mut g, 1, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, late, Keyword::MustBlock) && !has(&g, mine, Keyword::MustBlock));

    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::display_of_dominance());
    assert!(cast_x(&mut g, spell, &[], None, Some(1)));
    let late = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[1].hand.clear();
    let blade = hand(&mut g, 1, catalog::doom_blade());
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    let mut shoot = |card| {
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        let cast = GameAction::CastSpell {
            card_id: card,
            target: Some(perm(late)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.perform_action(cast).is_ok()
    };
    assert!(!shoot(blade) && shoot(bolt), "black, then red");

    let mut g = pod(2);
    enters(&mut g, 0, catalog::ethersworn_shieldmage());
    let late = ready(&mut g, 0, catalog::ornithopter());
    let hit = Effect::DealDamage { to: Selector::ExactObjects(vec![late]), amount: Value::Const(5) };
    resolve(&mut g, &hit, late, 1);
    assert!(on_board(&g, late));

    let mut g = pod(3);
    cast(&mut g, catalog::encircling_fissure(), &[Target::Player(1)]);
    for (seat, taken) in [(1, 0), (2, 2)] {
        let late = ready(&mut g, seat, catalog::grizzly_bears());
        g.active_player_idx = seat;
        let before = life(&g, 0);
        assert!(attack(&mut g, late, 0));
        combat(&mut g);
        assert_eq!(before - life(&g, 0), taken, "seat {seat}");
    }
}
