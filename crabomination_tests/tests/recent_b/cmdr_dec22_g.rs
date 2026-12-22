//! `decks::cmdr_dec22_g` / `_h` — the best EDHREC-ranked cards still missing.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 5);
    }
    g.players[seat].mana_pool.add_colorless(10);
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target]) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .expect(name);
    drain_stack(g);
    id
}

fn destroy(g: &mut GameState, id: CardId) {
    let ctx = EffectContext::for_ability(id, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn at(g: &mut GameState, step: TurnStep) {
    g.step = step;
    g.fire_step_triggers(step);
    drain_stack(g);
}

fn attack(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(seat) }]))
        .expect("attack");
    drain_stack(g);
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).unwrap();
    (c.power, c.toughness)
}

fn has(g: &GameState, id: CardId, k: Keyword) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&k)
}

fn p1p1(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().counter_count(CounterType::PlusOnePlusOne)
}

/// A pod with a commander seated, which is what `commander_game()` reads.
fn commander_pod(n: usize) -> GameState {
    let mut g = pod(n);
    let id = g.add_card_to_library(0, catalog::colossapede());
    g.players[0].commanders.push(id);
    g
}

fn perm(id: CardId) -> Target {
    Target::Permanent(id)
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn activate(g: &mut GameState, id: CardId, index: usize, targets: &[Target]) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: index,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            x_value: None,
            mode: None,
        })
        .is_ok();
    drain_stack(g);
    ok
}

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: id,
        ability_index: index,
        target,
        x_value: None,
    })
    .expect("loyalty");
    drain_stack(g);
}

fn cast_x(g: &mut GameState, def: CardDefinition, target: Option<Target>, x: u32) -> CardId {
    let name = def.name;
    let id = g.add_card_to_hand(0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: Some(x),
    })
    .expect(name);
    drain_stack(g);
    id
}

/// Seat 1 casts a bear and seat 0 answers it; the stack then resolves.
fn answer_a_bear(g: &mut GameState, answer: CardDefinition, x: Option<u32>) -> CardId {
    g.active_player_idx = 1;
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bear");
    let id = g.add_card_to_hand(0, answer);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: x,
    })
    .expect("answer");
    drain_stack(g);
    bear
}

fn back(def: CardDefinition) -> CardDefinition {
    *def.back_face.expect("two faces")
}

fn in_graveyard(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].graveyard.iter().any(|c| c.id == id)
}

fn in_hand(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].hand.iter().any(|c| c.id == id)
}

fn treasures(g: &GameState, seat: usize) -> usize {
    g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == "Treasure").count()
}

/// A Saproling off Icatian-style spore counters: Mycologist's own ability.
fn saproling_token(g: &mut GameState) -> CardId {
    let source = ready(g, 1, catalog::mycologist());
    let body = catalog::mycologist().activated_abilities[0].effect.clone();
    g.resolve_effect(&body, &EffectContext::for_ability(source, 0, None)).unwrap();
    g.remove_from_battlefield_to_exile(source);
    g.battlefield.iter().find(|c| c.is_token).expect("token").id
}

fn enters(g: &mut GameState, def: CardDefinition) -> CardId {
    cast(g, def, &[])
}

/// CR 118.9: Spinning Darkness costs the top three *black* cards; it asked for
/// a hand card in a graveyard and could never be cast that way.
#[test]
fn spinning_darkness_eats_the_top_three_black_cards() {
    for (black, ok) in [(2, false), (4, true)] {
        let mut g = pod(2);
        let fuel: Vec<CardId> = (0..black).map(|_| g.add_card_to_graveyard(0, catalog::murder())).collect();
        g.add_card_to_graveyard(0, catalog::island());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let id = g.add_card_to_hand(0, catalog::spinning_darkness());
        let cast = g.perform_action(GameAction::CastSpellAlternative {
            card_id: id,
            pitch_card: None,
            target: Some(perm(bear)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), ok, "{black} black cards: {cast:?}");
        if ok {
            let exiled: Vec<bool> = fuel.iter().map(|f| g.exile.iter().any(|c| c.id == *f)).collect();
            assert_eq!(exiled, [false, true, true, true]);
        }
    }
}

/// Power Sink taps the payer's lands and empties their pool only when they
/// don't pay.
#[test]
fn power_sink_strips_the_player_who_does_not_pay() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    let bear = answer_a_bear(&mut g, catalog::power_sink(), Some(3));
    assert!(in_graveyard(&g, 1, bear));
    assert!(g.battlefield_find(land).unwrap().tapped);
}

#[test]
fn mindswipe_burns_the_controller() {
    let mut g = pod(2);
    let life = g.players[1].life;
    let bear = answer_a_bear(&mut g, catalog::mindswipe(), Some(3));
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(g.players[1].life, life - 3);
}

/// Declaration of Naught counters only the name it was given.
#[test]
fn declaration_of_naught_counters_its_name() {
    for (name, countered) in [("Grizzly Bears", true), ("Shock", false)] {
        let mut g = pod(2);
        script(&mut g, vec![DecisionAnswer::NamedCard(name.into())]);
        let naught = enters(&mut g, catalog::declaration_of_naught());
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
        g.players[1].mana_pool.add(Color::Green, 2);
        g.perform_action(GameAction::CastSpell {
            card_id: bear,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bear");
        assert_eq!(activate(&mut g, naught, 0, &[perm(bear)]), countered, "{name}");
        assert_eq!(in_graveyard(&g, 1, bear), countered, "{name}");
    }
}

/// CR 702.16: Runed Halo's controller can't be targeted by the named card and
/// takes no damage from it; another card is unaffected.
#[test]
fn runed_halo_protects_from_the_name() {
    for (name, bolted) in [("Lightning Bolt", false), ("Shock", true)] {
        let mut g = pod(2);
        script(&mut g, vec![DecisionAnswer::NamedCard(name.into())]);
        enters(&mut g, catalog::runed_halo());
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.priority.player_with_priority = 1;
        let ok = g
            .perform_action(GameAction::CastSpell {
                card_id: bolt,
                target: Some(Target::Player(0)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        assert_eq!(ok, bolted, "{name}");
    }
}

/// Mindlock Orb binds its own controller too; without it the fetch lands.
#[test]
fn mindlock_orb_stops_every_search() {
    for orb in [false, true] {
        let mut g = pod(2);
        if orb {
            ready(&mut g, 0, catalog::mindlock_orb());
        }
        let forest = g.add_card_to_library(0, catalog::forest());
        script(&mut g, vec![DecisionAnswer::Search(Some(forest))]);
        cast(&mut g, catalog::rampaging_growth(), &[]);
        assert_eq!(g.battlefield_find(forest).is_some(), !orb);
        if !orb {
            assert_eq!(pt(&g, forest), (4, 3));
            assert!(has(&g, forest, Keyword::Haste) && has(&g, forest, Keyword::Reach));
        }
    }
}

/// CR 614.5: Pyromancer's Swath adds 2 to its controller's instants and
/// sorceries, not to an opponent's, and empties its controller's hand.
#[test]
fn pyromancers_swath_adds_two_and_discards() {
    for (owner, dealt) in [(0, 5), (1, 3)] {
        let mut g = pod(2);
        ready(&mut g, owner, catalog::pyromancers_swath());
        let life = g.players[1].life;
        cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
        assert_eq!(g.players[1].life, life - dealt, "swath of seat {owner}");
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::pyromancers_swath());
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::island());
    }
    g.active_player_idx = 1;
    at(&mut g, TurnStep::End);
    assert!(g.players[0].hand.is_empty());
}

/// Each opponent takes their own surplus; the Treasures count all of it.
#[test]
fn spiteful_repossession_measures_each_opponent() {
    let mut g = pod(4);
    for (seat, lands) in [(0, 2), (1, 5), (2, 3), (3, 1)] {
        for _ in 0..lands {
            ready(&mut g, seat, catalog::island());
        }
    }
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    cast(&mut g, catalog::spiteful_repossession(), &[]);
    let lost: Vec<i32> = g.players.iter().zip(&life).map(|(p, l)| l - p.life).collect();
    assert_eq!(lost, [0, 3, 1, 0]);
    assert_eq!(treasures(&g, 0), 4);
}

/// Moment of Truth sends the three cards to three places.
#[test]
fn moment_of_truth_splits_three_ways() {
    let mut g = pod(2);
    let cards: Vec<CardId> = (0..3).map(|_| g.add_card_to_library(0, catalog::grizzly_bears())).collect();
    g.players[0].library.rotate_right(3);
    let size = g.players[0].library.len();
    cast(&mut g, catalog::moment_of_truth(), &[]);
    assert_eq!(cards.iter().filter(|c| in_hand(&g, 0, **c)).count(), 1);
    assert_eq!(cards.iter().filter(|c| in_graveyard(&g, 0, **c)).count(), 1);
    assert!(cards.contains(&g.players[0].library.last().unwrap().id));
    assert_eq!(g.players[0].library.len(), size - 2);
}

/// Morgul-Knife Wound's toll falls on the creature's controller; at 2 life or
/// more an automatic seat pays, below it the creature is exiled.
#[test]
fn morgul_knife_wound_exiles_the_unpaid() {
    for (life, stays) in [(20, true), (1, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, catalog::morgul_knife_wound(), &[perm(bear)]);
        assert_eq!(pt(&g, bear).0, -1);
        g.players[1].life = life;
        g.active_player_idx = 1;
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        at(&mut g, TurnStep::Upkeep);
        assert_eq!(g.battlefield_find(bear).is_some(), stays, "at {life} life");
        assert_eq!(g.players[1].life, if stays { life - 2 } else { life });
    }
}

/// CR 115.7: Muck Drubb takes over a spell aimed at a single creature.
#[test]
fn muck_drubb_takes_the_bolt() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt");
    let drubb = g.add_card_to_hand(0, catalog::muck_drubb());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: drubb,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("flash");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some());
    assert!(in_graveyard(&g, 0, drubb));
}

/// Riches: each opponent hands over one creature of their choice.
#[test]
fn riches_takes_one_from_each_opponent() {
    let mut g = pod(3);
    for seat in [1, 1, 2] {
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    let id = g.add_card_to_graveyard(0, catalog::rags_riches());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAftermath {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("aftermath");
    drain_stack(&mut g);
    let count = |s| g.battlefield.iter().filter(|c| c.controller == s).count();
    assert_eq!([count(0), count(1), count(2)], [2, 1, 0]);
}

/// Leave returns only what you own, stolen or not.
#[test]
fn leave_returns_permanents_you_own() {
    let mut g = pod(2);
    let lent = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(lent).unwrap().controller = 1;
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::leave_chance());
    flood(&mut g, 0);
    let mut go = |targets: Vec<Target>| {
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: targets.first().cloned(),
            additional_targets: targets.into_iter().skip(1).collect(),
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!go(vec![perm(theirs)]));
    assert!(go(vec![perm(lent)]));
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, lent));
}

/// CR 614.10: with an empty hand Gibbering Descent's controller has no upkeep,
/// so its own trigger never sees them.
#[test]
fn gibbering_descent_skips_a_hellbent_upkeep() {
    for hand in [0, 2] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::gibbering_descent());
        for _ in 0..hand {
            g.add_card_to_hand(0, catalog::island());
        }
        g.active_player_idx = 1;
        g.step = TurnStep::End;
        let life = g.players[0].life;
        while !(g.active_player_idx == 0 && g.step == TurnStep::PreCombatMain) {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        assert_eq!(g.players[0].life, life - i32::from(hand > 0), "hand of {hand}");
    }
}

/// Lat-Nam's Legacy draws only if a card went back.
#[test]
fn lat_nams_legacy_needs_a_card_to_shuffle() {
    for hand in [0usize, 1] {
        let mut g = pod(2);
        for _ in 0..hand {
            g.add_card_to_hand(0, catalog::forest());
        }
        cast(&mut g, catalog::lat_nams_legacy(), &[]);
        assert!(g.players[0].hand.is_empty());
        g.active_player_idx = 1;
        g.turn_number += 1;
        at(&mut g, TurnStep::Upkeep);
        assert_eq!(g.players[0].hand.len(), 2 * hand);
    }
}

/// Covetous Elegy counts the creatures left after the sacrifices.
#[test]
fn covetous_elegy_counts_survivors() {
    let mut g = pod(3);
    for (seat, n) in [(0, 3), (1, 4), (2, 1)] {
        for _ in 0..n {
            ready(&mut g, seat, catalog::grizzly_bears());
        }
    }
    cast(&mut g, catalog::covetous_elegy(), &[]);
    assert_eq!(treasures(&g, 0), 3);
    assert!(g.battlefield.iter().filter(|c| c.definition.name == "Treasure").all(|c| c.tapped));
}

/// Banishment sweeps every opponent's copy, spares yours, and gives them back.
#[test]
fn banishment_takes_every_namesake() {
    let mut g = pod(3);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 2, catalog::grizzly_bears());
    let other = ready(&mut g, 2, catalog::hill_giant());
    script(&mut g, vec![DecisionAnswer::Target(perm(a))]);
    let id = enters(&mut g, catalog::banishment());
    let exiled = |g: &GameState, c| g.exile.iter().any(|x| x.id == c);
    assert!(exiled(&g, a) && exiled(&g, b));
    assert!(g.battlefield_find(mine).is_some() && g.battlefield_find(other).is_some());
    destroy(&mut g, id);
    assert!(g.battlefield_find(a).is_some_and(|c| c.controller == 1));
    assert!(g.battlefield_find(b).is_some_and(|c| c.controller == 2));
}

/// Aura shells that switch a creature off.
#[test]
fn arrest_auras_shut_a_creature_down() {
    for (def, mana_ok) in [
        (catalog::intercessors_arrest(), true),
        (catalog::trapped_in_the_tower(), false),
        (catalog::detainment_spell(), false),
    ] {
        let name = def.name;
        let mut g = pod(2);
        let elf = ready(&mut g, 0, catalog::llanowar_elves());
        cast(&mut g, def, &[perm(elf)]);
        assert_eq!(activate(&mut g, elf, 0, &[]), mana_ok, "{name}");
    }
    let mut g = pod(2);
    let flier = ready(&mut g, 1, catalog::serra_angel());
    let id = g.add_card_to_hand(0, catalog::trapped_in_the_tower());
    flood(&mut g, 0);
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(perm(flier)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err()
    );
}

/// Detainment Spell moves for {1}{W}.
#[test]
fn detainment_spell_moves() {
    let mut g = pod(2);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::detainment_spell(), &[perm(a)]);
    assert!(activate(&mut g, aura, 0, &[perm(b)]));
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(b));
}

/// CR 613: each half of Scourge of the Nobilis reads the host's own colors.
#[test]
fn scourge_of_the_nobilis_reads_colors() {
    for (def, size, lifelink, firebreathing) in [
        (catalog::hill_giant(), (4, 4), false, true),
        (catalog::savannah_lions(), (3, 2), true, false),
        (catalog::grizzly_bears(), (2, 2), false, false),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let host = ready(&mut g, 0, def);
        cast(&mut g, catalog::scourge_of_the_nobilis(), &[perm(host)]);
        assert_eq!(pt(&g, host), size, "{name}");
        assert_eq!(has(&g, host, Keyword::Lifelink), lifelink, "{name}");
        assert_eq!(activate(&mut g, host, 0, &[]), firebreathing, "{name}");
    }
}

#[test]
fn abzan_runemark_wants_black_or_green() {
    let mut g = pod(2);
    let lion = ready(&mut g, 0, catalog::savannah_lions());
    cast(&mut g, catalog::abzan_runemark(), &[perm(lion)]);
    assert!(!has(&g, lion, Keyword::Vigilance));
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, lion, Keyword::Vigilance));
}

/// CR 702.33b: three life for each kicker paid.
#[test]
fn stronghold_arena_counts_its_kickers() {
    for kickers in [vec![], vec![1u8], vec![0, 1]] {
        let mut g = pod(2);
        let id = g.add_card_to_hand(0, catalog::stronghold_arena());
        flood(&mut g, 0);
        let life = g.players[0].life;
        let n = kickers.len() as i32;
        g.perform_action(GameAction::CastSpellKickers {
            card_id: id,
            kickers,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("arena");
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, life + 3 * n);
    }
}

/// CR 702.33b: Urborg Lhurgoyf mills as it enters, so it arrives sized.
#[test]
fn urborg_lhurgoyf_mills_per_kick() {
    let mut g = pod(2);
    for _ in 0..8 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    g.players[0].library.rotate_right(8);
    let id = g.add_card_to_hand(0, catalog::urborg_lhurgoyf());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKickers {
        card_id: id,
        kickers: vec![0, 1],
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("lhurgoyf");
    drain_stack(&mut g);
    assert_eq!(pt(&g, id), (6, 7));
}

#[test]
fn thallid_omnivore_likes_saprolings() {
    for (saproling, life) in [(true, 2), (false, 0)] {
        let mut g = pod(2);
        let thallid = ready(&mut g, 0, catalog::thallid_omnivore());
        if saproling {
            saproling_token(&mut g);
        } else {
            ready(&mut g, 0, catalog::grizzly_bears());
        }
        let before = g.players[0].life;
        assert!(activate(&mut g, thallid, 0, &[]));
        assert_eq!(pt(&g, thallid), (5, 5));
        assert_eq!(g.players[0].life, before + life);
    }
}

/// CR 702.93 / 603.6: cast, it stays; back from undying, a target opponent
/// gets it.
#[test]
fn treacherous_pit_dweller_defects_from_the_graveyard() {
    let mut g = commander_pod(2);
    let demon = enters(&mut g, catalog::treacherous_pit_dweller());
    assert_eq!(g.battlefield_find(demon).unwrap().controller, 0);
    destroy(&mut g, demon);
    let c = g.battlefield.iter().find(|c| c.definition.name == "Treacherous Pit-Dweller").expect("undying");
    assert_eq!(c.controller, 1);
}

/// CR 702.165: the backed-up creature, and only it, borrows the abilities.
#[test]
fn backup_lends_a_fling_and_a_legacy() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Target(perm(bear))]);
    let thrill = enters(&mut g, catalog::voldaren_thrillseeker());
    assert_eq!((pt(&g, bear), pt(&g, thrill)), ((4, 4), (1, 1)));
    let life = g.players[1].life;
    assert!(activate(&mut g, bear, 0, &[Target::Player(1)]));
    assert_eq!(g.players[1].life, life - 4);
    assert!(in_graveyard(&g, 0, bear));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    script(&mut g, vec![DecisionAnswer::Target(perm(bear)), DecisionAnswer::Target(perm(giant))]);
    enters(&mut g, catalog::enduring_bondwarden());
    destroy(&mut g, bear);
    assert_eq!(p1p1(&g, giant), 1);
}

/// Blighting two is a payment; without it the life is lost.
#[test]
fn gutsplitter_gang_blights_or_bleeds() {
    let mut g = pod(2);
    let gang = ready(&mut g, 0, catalog::gutsplitter_gang());
    let life = g.players[0].life;
    script(&mut g, vec![DecisionAnswer::Bool(false)]);
    at(&mut g, TurnStep::PreCombatMain);
    let shrunk = pt(&g, gang) == (4, 4);
    assert_eq!(g.players[0].life, if shrunk { life } else { life - 3 });
}

#[test]
fn necrotic_wound_exiles_the_dead() {
    let mut g = pod(2);
    for _ in 0..2 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::necrotic_wound(), &[perm(bear)]);
    assert!(g.exile.iter().any(|c| c.id == bear));
}

/// Portal of Sanctuary brings the Auras along, each to its owner.
#[test]
fn portal_of_sanctuary_returns_auras_too() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::errantry(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (5, 2));
    let portal = ready(&mut g, 0, catalog::portal_of_sanctuary());
    assert!(activate(&mut g, portal, 0, &[perm(bear)]));
    assert!(in_hand(&g, 0, bear) && in_hand(&g, 0, aura));
}

/// CR 508.1c: Errantry's bearer attacks alone or not at all.
#[test]
fn errantry_attacks_alone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::errantry(), &[perm(bear)]);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let hit = |a| Attack { attacker: a, target: AttackTarget::Player(1) };
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![hit(bear), hit(other)])).is_err());
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![hit(bear)])).is_ok());
}

/// Decimator Beetle moves a −1/−1 counter to the player it attacks.
#[test]
fn decimator_beetle_moves_the_rot() {
    let mut g = pod(3);
    let giant = ready(&mut g, 2, catalog::hill_giant());
    script(&mut g, vec![]);
    let beetle = enters(&mut g, catalog::decimator_beetle());
    assert_eq!(pt(&g, beetle), (3, 4));
    g.clear_sickness(beetle);
    script(&mut g, vec![DecisionAnswer::Target(perm(beetle)), DecisionAnswer::Target(perm(giant))]);
    attack(&mut g, beetle, 2);
    assert_eq!((pt(&g, beetle), pt(&g, giant)), ((4, 5), (2, 2)));
}

/// Leech Bonder's {Q} moves any one counter.
#[test]
fn leech_bonder_moves_a_counter() {
    let mut g = pod(2);
    let bonder = enters(&mut g, catalog::leech_bonder());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.clear_sickness(bonder);
    assert_eq!(pt(&g, bonder), (1, 1));
    assert!(!activate(&mut g, bonder, 0, &[perm(bonder), perm(bear)]), "untapped can't pay {{Q}}");
    g.battlefield_find_mut(bonder).unwrap().tapped = true;
    assert!(activate(&mut g, bonder, 0, &[perm(bonder), perm(bear)]));
    assert_eq!((pt(&g, bonder), pt(&g, bear)), ((2, 2), (1, 1)));
}

#[test]
fn spoils_of_evil_counts_artifacts_and_creatures() {
    let mut g = pod(2);
    for def in [catalog::sol_ring(), catalog::grizzly_bears(), catalog::island()] {
        g.add_card_to_graveyard(1, def);
    }
    let life = g.players[0].life;
    cast(&mut g, catalog::spoils_of_evil(), &[Target::Player(1)]);
    assert_eq!(g.players[0].life, life + 2);
}

/// Clinging Mists' fateful hour pins the attackers.
#[test]
fn clinging_mists_pins_attackers_at_five_life() {
    for (life, tapped) in [(5, true), (6, false)] {
        let mut g = pod(2);
        let angel = ready(&mut g, 0, catalog::serra_angel());
        attack(&mut g, angel, 1);
        g.players[0].life = life;
        cast(&mut g, catalog::clinging_mists(), &[]);
        assert_eq!(g.battlefield_find(angel).unwrap().tapped, tapped, "at {life}");
    }
}

/// CR 120.10: the reflexive destroy reads the excess.
#[test]
fn unleash_the_inferno_spends_its_excess() {
    for (victim, destroyed) in [(catalog::grizzly_bears(), true), (catalog::craw_wurm(), false)] {
        let mut g = pod(2);
        let id = ready(&mut g, 1, victim);
        // Excess 5 off a Bear, 3 off a Wurm; the artifact costs four.
        let icy = ready(&mut g, 1, catalog::icy_manipulator());
        cast(&mut g, catalog::unleash_the_inferno(), &[perm(id)]);
        assert_eq!(in_graveyard(&g, 1, icy), destroyed);
    }
}

/// CR 601.2h: Shared Discovery taps four creatures.
#[test]
fn shared_discovery_needs_four_creatures() {
    let mut g = pod(2);
    for n in 0..4 {
        let id = g.add_card_to_hand(0, catalog::shared_discovery());
        flood(&mut g, 0);
        let cast = GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(g.perform_action(cast).is_err(), "{n} creatures");
        g.players[0].hand.clear();
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    enters(&mut g, catalog::shared_discovery());
    assert_eq!(g.players[0].hand.len(), 3);
    assert!(g.battlefield.iter().all(|c| c.tapped));
}

/// CR 603.4: Syndicate Heavy counts life gained this turn, on any end step.
#[test]
fn syndicate_heavy_investigates_after_four() {
    for (gained, clues) in [(3, 0), (4, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::syndicate_heavy());
        g.players[0].life_gained_this_turn = gained;
        g.active_player_idx = 1;
        at(&mut g, TurnStep::End);
        assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Clue").count(), clues);
    }
}

/// Food Fight counts itself, and every other one.
#[test]
fn food_fight_scales_with_copies() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::food_fight());
    ready(&mut g, 0, catalog::food_fight());
    let relic = ready(&mut g, 0, catalog::darksteel_ingot());
    let life = g.players[1].life;
    assert!(activate(&mut g, relic, 1, &[Target::Player(1)]));
    assert_eq!(g.players[1].life, life - 3);
}

#[test]
fn river_serpent_waits_for_five_cards() {
    let mut g = pod(2);
    let serpent = ready(&mut g, 0, catalog::river_serpent());
    for _ in 0..4 {
        g.add_card_to_graveyard(0, catalog::island());
    }
    assert!(has(&g, serpent, Keyword::CantAttack));
    g.add_card_to_graveyard(0, catalog::island());
    assert!(!has(&g, serpent, Keyword::CantAttack));
}

/// Alpha Brawl: the packmates die to it and still hit back.
#[test]
fn alpha_brawl_deals_both_ways() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let pack: Vec<CardId> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let bystander = ready(&mut g, 2, catalog::grizzly_bears());
    cast(&mut g, catalog::alpha_brawl(), &[perm(wurm)]);
    assert!(pack.iter().all(|c| in_graveyard(&g, 1, *c)));
    assert!(in_graveyard(&g, 1, wurm), "2 + 2 on a 6/4");
    assert!(g.battlefield_find(bystander).is_some());
}

/// Mishra's Command: X caps the rummage and sizes the burn.
#[test]
fn mishras_command_rummages_and_burns() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let hand: Vec<CardId> = (0..3).map(|_| g.add_card_to_hand(0, catalog::island())).collect();
    let id = g.add_card_to_hand(0, catalog::mishras_command());
    flood(&mut g, 0);
    script(&mut g, vec![DecisionAnswer::Discard(hand[..2].to_vec())]);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: id,
        spree_modes: vec![0, 1],
        target: Some(Target::Player(0)),
        additional_targets: vec![perm(bear)],
        x_value: Some(2),
    })
    .expect("command");
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, bear));
    assert!(in_graveyard(&g, 0, hand[0]) && in_graveyard(&g, 0, hand[1]));
    assert_eq!(g.players[0].hand.len(), 3);
}

/// CR 702.146: the werewolves' night faces.
#[test]
fn graveyard_trespasser_drains_per_creature_card() {
    let mut g = pod(3);
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let land = g.add_card_to_graveyard(1, catalog::island());
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    script(&mut g, vec![DecisionAnswer::Target(perm(bear)), DecisionAnswer::Target(perm(land))]);
    let glutton = ready(&mut g, 0, back(catalog::graveyard_trespasser()));
    attack(&mut g, glutton, 1);
    let delta: Vec<i32> = g.players.iter().zip(&life).map(|(p, l)| p.life - l).collect();
    assert_eq!(delta, [1, -1, -1]);
    assert_eq!(g.exile.len(), 2);
}

/// Deathbonnet Sprout transforms the upkeep its third creature card is milled.
#[test]
fn deathbonnet_sprout_grows_up() {
    let mut g = pod(2);
    let sprout = ready(&mut g, 0, catalog::deathbonnet_sprout());
    for _ in 0..2 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    at(&mut g, TurnStep::Upkeep);
    assert_eq!(pt(&g, sprout), (1, 1), "an Island was milled");
    g.add_card_to_library(0, catalog::grizzly_bears());
    g.players[0].library.rotate_right(1);
    at(&mut g, TurnStep::Upkeep);
    assert_eq!(pt(&g, sprout), (3, 3));
    let card = g.players[0].graveyard.iter().find(|c| c.definition.name == "Grizzly Bears").unwrap().id;
    script(&mut g, vec![DecisionAnswer::Cards(vec![card])]);
    at(&mut g, TurnStep::Upkeep);
    assert_eq!(pt(&g, sprout), (4, 4));
}

/// CR 712.14 / 303.4: Vengeful Strangler comes back as an Aura and taxes the
/// host's controller each of your upkeeps.
#[test]
fn vengeful_strangler_comes_back_as_an_aura() {
    let mut g = pod(3);
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    let ring = ready(&mut g, 2, catalog::sol_ring());
    let strangler = ready(&mut g, 0, catalog::vengeful_strangler());
    destroy(&mut g, strangler);
    let aura = g.battlefield.iter().find(|c| c.definition.name == "Strangling Grasp").expect("aura");
    assert_eq!((aura.attached_to, aura.controller), (Some(bear), 0));
    let life = g.players[2].life;
    at(&mut g, TurnStep::Upkeep);
    assert_eq!(g.players[2].life, life - 1);
    let left = [bear, ring].iter().filter(|c| g.battlefield_find(**c).is_some()).count();
    assert_eq!(left, 1);
}

/// CR 702.167: the Raptor's power is the crafted Dinosaurs' total; its
/// toughness is printed.
#[test]
fn saheelis_lattice_crafts_a_raptor() {
    let mut g = pod(2);
    let lattice = ready(&mut g, 0, catalog::saheelis_lattice());
    g.add_card_to_graveyard(0, catalog::kinjallis_sunwing());
    assert!(activate(&mut g, lattice, 0, &[]));
    let raptor = g.battlefield.iter().find(|c| c.definition.name == "Mastercraft Raptor").expect("raptor").id;
    assert_eq!(pt(&g, raptor), (2, 4));
}

/// Path of Mettle spares the martial, and flips when two of them attack.
#[test]
fn path_of_mettle_wants_two_martial_attackers() {
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let angels: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::serra_angel())).collect();
    let path = enters(&mut g, catalog::path_of_mettle());
    assert!(in_graveyard(&g, 1, elf));
    assert!(angels.iter().all(|a| g.battlefield_find(*a).unwrap().damage == 0));
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(
        angels.iter().map(|a| Attack { attacker: *a, target: AttackTarget::Player(1) }).collect(),
    ))
    .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(path).unwrap().definition.name, "Metzali, Tower of Triumph");
}

/// The Sieges' back faces.
#[test]
fn siege_backs_do_their_jobs() {
    // Prickle Faeries: a hand of two or fewer, that player only.
    for (hand, hurt) in [(2, 2), (3, 0)] {
        let mut g = pod(3);
        ready(&mut g, 0, back(catalog::invasion_of_eldraine()));
        for _ in 0..hand {
            g.add_card_to_hand(2, catalog::island());
        }
        let life = g.players[2].life;
        g.active_player_idx = 2;
        at(&mut g, TurnStep::Upkeep);
        assert_eq!(g.players[2].life, life - hurt, "hand of {hand}");
    }
    // Ashen Reaper: any permanent's death, a token's included.
    let mut g = pod(2);
    let reaper = ready(&mut g, 0, back(catalog::invasion_of_azgol()));
    at(&mut g, TurnStep::End);
    assert_eq!(p1p1(&g, reaper), 0);
    let token = saproling_token(&mut g);
    destroy(&mut g, token);
    at(&mut g, TurnStep::End);
    assert_eq!(p1p1(&g, reaper), 1);
    // Grandmother Ravi Sengir: opponents' creatures.
    let mut g = pod(2);
    let ravi = ready(&mut g, 0, back(catalog::invasion_of_ulgrotha()));
    for seat in [0, 1] {
        let bear = ready(&mut g, seat, catalog::grizzly_bears());
        destroy(&mut g, bear);
    }
    assert_eq!(p1p1(&g, ravi), 1);
}

/// Invasion of Lorwyn's target is capped by your lands and never an Elf.
#[test]
fn invasion_of_lorwyn_reads_your_lands() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    ready(&mut g, 1, catalog::llanowar_elves());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::forest());
    }
    enters(&mut g, catalog::invasion_of_lorwyn());
    assert!(g.battlefield_find(giant).is_some(), "power 3 over two lands");
    ready(&mut g, 0, catalog::forest());
    enters(&mut g, catalog::invasion_of_lorwyn());
    assert!(in_graveyard(&g, 1, giant));
}

/// The Last Ronin III watches this turn's lone attacker.
#[test]
fn the_last_ronin_rewards_attacking_alone() {
    let mut g = pod(2);
    let saga = ready(&mut g, 0, catalog::the_last_ronin());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let body = catalog::the_last_ronin().saga_chapters[2].1.clone();
    g.resolve_effect(&body, &EffectContext::for_ability(saga, 0, None)).unwrap();
    attack(&mut g, bear, 1);
    assert_eq!(pt(&g, bear), (5, 5));
    assert!(has(&g, bear, Keyword::Indestructible) && has(&g, bear, Keyword::Lifelink));
}

/// Samut, Sarkhan and Liliana's printed numbers.
#[test]
fn sarkhan_the_mad_takes_his_own_medicine() {
    let mut g = pod(3);
    let sarkhan = ready(&mut g, 0, catalog::sarkhan_the_mad());
    let wurm = g.add_card_to_library(0, catalog::hill_giant());
    g.players[0].library.rotate_right(1);
    let loyal = |g: &GameState| g.battlefield_find(sarkhan).unwrap().counter_count(CounterType::Loyalty);
    let start = loyal(&g);
    loyalty(&mut g, sarkhan, 0, None);
    assert!(in_hand(&g, 0, wurm));
    assert_eq!(loyal(&g), start - 4);

    let mut g = pod(3);
    let sarkhan = ready(&mut g, 0, catalog::sarkhan_the_mad());
    let bear = ready(&mut g, 2, catalog::grizzly_bears());
    loyalty(&mut g, sarkhan, 1, Some(perm(bear)));
    let dragon = g.battlefield.iter().find(|c| c.definition.name == "Dragon").expect("dragon");
    assert_eq!(dragon.controller, 2, "the sacrificing player gets it");
}

/// CR 707.2 / 611: Oko is the creature until end of turn and takes no damage.
#[test]
fn oko_the_trickster_wears_a_creature() {
    let mut g = pod(2);
    let oko = ready(&mut g, 0, catalog::oko_the_trickster());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    loyalty(&mut g, oko, 1, Some(perm(wurm)));
    assert_eq!(pt(&g, oko), (6, 4));
    cast(&mut g, catalog::lightning_bolt(), &[perm(oko)]);
    assert_eq!(g.battlefield_find(oko).unwrap().damage, 0);
}

/// CR 702.87: Enclave Cryptologist's abilities follow its level.
#[test]
fn enclave_cryptologist_learns_to_draw() {
    let mut g = pod(2);
    let c = ready(&mut g, 0, catalog::enclave_cryptologist());
    let usable = |g: &mut GameState, i| {
        g.battlefield_find_mut(c).unwrap().tapped = false;
        activate(g, c, i, &[])
    };
    assert!(!usable(&mut g, 1) && !usable(&mut g, 2));
    assert!(activate(&mut g, c, 0, &[]));
    assert!(usable(&mut g, 1) && !usable(&mut g, 2));
    activate(&mut g, c, 0, &[]);
    activate(&mut g, c, 0, &[]);
    assert!(!usable(&mut g, 1) && usable(&mut g, 2));
}

/// Yggdrasil deploys only creature cards it exiled.
#[test]
fn yggdrasil_deploys_from_its_exile() {
    let mut g = pod(2);
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let land = g.add_card_to_graveyard(0, catalog::island());
    let tree = enters(&mut g, catalog::yggdrasil_rebirth_engine());
    assert!(g.exile.iter().any(|c| c.id == bear) && in_graveyard(&g, 0, land));
    script(&mut g, vec![DecisionAnswer::Cards(vec![bear])]);
    assert!(activate(&mut g, tree, 1, &[]));
    assert!(g.battlefield_find(bear).is_some() && has(&g, bear, Keyword::Haste));
}

/// Endless Horizons banks the Plains and pays one back each upkeep.
#[test]
fn endless_horizons_pays_back_a_plains() {
    let mut g = pod(2);
    let plains: Vec<CardId> = (0..3).map(|_| g.add_card_to_library(0, catalog::plains())).collect();
    script(
        &mut g,
        plains.iter().map(|p| DecisionAnswer::Search(Some(*p))).chain([DecisionAnswer::Search(None)]).collect(),
    );
    enters(&mut g, catalog::endless_horizons());
    let banked = plains.iter().filter(|p| g.exile.iter().any(|c| c.id == **p)).count();
    assert_eq!(banked, 3);
    script(&mut g, vec![DecisionAnswer::Cards(vec![plains[0]])]);
    at(&mut g, TurnStep::Upkeep);
    assert!(in_hand(&g, 0, plains[0]));
}

/// CR 107.3 / 613.4b: Chimeric Mass is as big as its live counters.
#[test]
fn chimeric_mass_tracks_its_counters() {
    let mut g = pod(2);
    let mass = cast_x(&mut g, catalog::chimeric_mass(), None, 4);
    assert!(activate(&mut g, mass, 0, &[]));
    assert_eq!(pt(&g, mass), (4, 4));
    g.battlefield_find_mut(mass).unwrap().remove_counters(CounterType::Charge, 1);
    assert_eq!(pt(&g, mass), (3, 3));
}

/// Sigil of Distinction pays a counter to move and shrinks for it.
#[test]
fn sigil_of_distinction_spends_counters() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let sigil = cast_x(&mut g, catalog::sigil_of_distinction(), None, 1);
    assert!(activate(&mut g, sigil, 0, &[perm(bear)]));
    assert_eq!(g.battlefield_find(sigil).unwrap().attached_to, Some(bear));
    assert_eq!(pt(&g, bear), (2, 2));
    assert!(!activate(&mut g, sigil, 0, &[perm(bear)]), "no counters left");
}

/// Prince of Thralls asks the permanent's controller, noncreatures included,
/// and a token stays gone.
#[test]
fn prince_of_thralls_takes_the_unpaid() {
    for (life, taken) in [(20, false), (2, true)] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::prince_of_thralls());
        let ring = ready(&mut g, 2, catalog::sol_ring());
        g.players[2].life = life;
        script(&mut g, vec![DecisionAnswer::Bool(true)]);
        destroy(&mut g, ring);
        assert_eq!(g.battlefield_find(ring).is_some_and(|c| c.controller == 0), taken, "at {life}");
        assert_eq!(g.players[2].life, if taken { life } else { life - 3 });
    }
}

/// Rebuild the City's copies are lands and creatures at once.
#[test]
fn rebuild_the_city_animates_its_copies() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::forest());
    cast(&mut g, catalog::rebuild_the_city(), &[perm(land)]);
    let copies: Vec<CardId> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.id).collect();
    assert_eq!(copies.len(), 3);
    for c in copies {
        assert_eq!(pt(&g, c), (3, 3));
        assert!(g.computed_permanent(c).unwrap().card_types().contains(&crabomination::card::CardType::Land));
        assert!(has(&g, c, Keyword::Menace));
    }
}

/// CR 702.137: Once and Future's adamant sends both cards to hand.
#[test]
fn once_and_future_needs_three_green() {
    for (green, both) in [(3, true), (1, false)] {
        let mut g = pod(2);
        let a = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let b = g.add_card_to_graveyard(0, catalog::hill_giant());
        let id = g.add_card_to_hand(0, catalog::once_and_future());
        g.players[0].mana_pool.add(Color::Green, green);
        g.players[0].mana_pool.add_colorless(4 - green);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(perm(a)),
            additional_targets: vec![perm(b)],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        drain_stack(&mut g);
        assert!(in_hand(&g, 0, a));
        assert_eq!(in_hand(&g, 0, b), both);
        assert_eq!(g.players[0].library[0].id == b, !both);
        assert!(g.exile.iter().any(|c| c.id == id));
    }
}

/// Covetous Urge and Shadow of the Enemy lend what they exile, any mana.
#[test]
fn stolen_cards_cast_off_color() {
    for def in [catalog::covetous_urge(), catalog::shadow_of_the_enemy()] {
        let name = def.name;
        let mut g = pod(2);
        let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
        cast(&mut g, def, &[Target::Player(1)]);
        assert!(g.exile.iter().any(|c| c.id == bear), "{name}");
        for p in &mut g.players {
            p.mana_pool = Default::default();
        }
        g.players[0].mana_pool.add(Color::Blue, 2);
        g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: bear,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect(name);
        drain_stack(&mut g);
        assert!(g.battlefield_find(bear).is_some_and(|c| c.controller == 0), "{name}");
    }
}

/// Moonveil Regent's ruling: discarding an empty hand still draws.
#[test]
fn moonveil_regent_draws_per_color() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::moonveil_regent());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(g.players[0].hand.len(), 1);
}

/// Emrakul's Evangel counts itself among the sacrificed.
#[test]
fn emrakuls_evangel_counts_itself() {
    let mut g = pod(2);
    let evangel = ready(&mut g, 0, catalog::emrakuls_evangel());
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, evangel, 0, &[]));
    let horrors = g.battlefield.iter().filter(|c| c.definition.name == "Eldrazi Horror").count();
    let others = g.battlefield.iter().filter(|c| c.definition.name == "Grizzly Bears").count();
    assert_eq!(horrors + others, 2, "one Horror for itself, one for a sacrificed Bear");
}

/// Incriminate's targets share a controller, who keeps one.
#[test]
fn incriminate_wants_one_controller() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::hill_giant());
    let c = ready(&mut g, 2, catalog::grizzly_bears());
    let id = g.add_card_to_hand(0, catalog::incriminate());
    flood(&mut g, 0);
    let go = |g: &mut GameState, second| {
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(perm(a)),
            additional_targets: vec![perm(second)],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!go(&mut g, c));
    assert!(go(&mut g, b));
    drain_stack(&mut g);
    assert_eq!([a, b].iter().filter(|x| g.battlefield_find(**x).is_some()).count(), 1);
}

/// Prints whose payoff is one number.
#[test]
fn spells_that_count() {
    // Fog of War: 1 life per creature on the battlefield.
    let mut g = pod(2);
    for seat in [0, 1, 1] {
        ready(&mut g, seat, catalog::grizzly_bears());
    }
    let life = g.players[0].life;
    cast(&mut g, catalog::fog_of_war(), &[]);
    assert_eq!(g.players[0].life, life + 3);
    // Luminescent Rain: 2 per permanent of the chosen type you control.
    script(&mut g, vec![DecisionAnswer::CreatureType(crabomination::card::CreatureType::Bear)]);
    cast(&mut g, catalog::luminescent_rain(), &[]);
    assert_eq!(g.players[0].life, life + 5);
    // Liliana's Indignation: 2 per creature card milled.
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    g.players[0].library.rotate_right(2);
    let theirs = g.players[1].life;
    cast_x(&mut g, catalog::lilianas_indignation(), Some(Target::Player(1)), 3);
    assert_eq!(g.players[1].life, theirs - 4);
    // Hero of the Dunes: +1/+0 at mana value 3 or less.
    let bear = g.battlefield.iter().find(|c| c.controller == 0).unwrap().id;
    let hero = enters(&mut g, catalog::hero_of_the_dunes());
    assert_eq!((pt(&g, bear), pt(&g, hero)), ((3, 2), (3, 2)));
}

/// CR 702.79a / 702.93a / 603.6a: a persist or undying return is an entry, so
/// the creature's own enters trigger fires again and it arrives as printed.
#[test]
fn a_persist_or_undying_return_enters_like_any_other() {
    for (def, gained) in [(catalog::kitchen_finks(), 2), (catalog::murderous_redcap(), 0), (catalog::geralfs_messenger(), 0)] {
        let name = def.name;
        let mut g = commander_pod(2);
        let id = ready(&mut g, 0, def);
        let before: Vec<i32> = g.players.iter().map(|p| p.life).collect();
        destroy(&mut g, id);
        let c = g.battlefield.iter().find(|c| c.definition.name == name).expect(name);
        assert_eq!(c.tapped, name == "Geralf's Messenger", "{name}");
        assert_eq!(g.players[0].life, before[0] + gained, "{name}");
        if gained == 0 {
            assert!(g.players[1].life < before[1], "{name}: {} life", g.players[1].life);
        }
    }
}
