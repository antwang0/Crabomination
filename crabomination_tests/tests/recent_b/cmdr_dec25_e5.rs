//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 5.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn exile_it() -> Effect {
    Effect::Move { what: Selector::This, to: ZoneDest::Exile }
}

/// Seat 0 declares `attacker` at `seat` and nobody has passed yet.
fn declare(g: &mut GameState, attacker: CardId, seat: usize) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let attack = Attack { attacker, target: AttackTarget::Player(seat) };
    g.perform_action(GameAction::DeclareAttackers(vec![attack])).unwrap();
}

/// Seat 0 casts `card` and nobody has passed yet.
fn announce(g: &mut GameState, card: CardId, targets: &[Target]) {
    flood(g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: card,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode: None,
        x_value: None,
    })
    .unwrap();
}

/// "Remove a counter from this. If you do, …": killed in response, it has none to
/// remove, whatever it last had.
#[test]
fn a_departed_source_has_no_counters_to_remove() {
    for dead in [false, true] {
        let mut g = pod(2);
        let nazar = ready(&mut g, 0, catalog::nazar_the_velvet_fang());
        g.battlefield_find_mut(nazar).unwrap().add_counters(CounterType::Feeding, 3);
        script(&mut g, [yes()]);
        declare(&mut g, nazar, 1);
        if dead {
            destroy(&mut g, nazar);
        }
        drain_stack(&mut g);
        assert_eq!((cards(&g, 0), life(&g, 0)), if dead { (0, 20) } else { (3, 17) }, "Nazar, dead: {dead}");

        let mut g = pod(2);
        let walker = ready(&mut g, 0, catalog::slumbering_walker());
        g.battlefield_find_mut(walker).unwrap().add_counters(CounterType::MinusOneMinusOne, 2);
        let small = bury(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [yes()]);
        g.step = TurnStep::End;
        g.fire_step_triggers(TurnStep::End);
        if dead {
            destroy(&mut g, walker);
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, small), !dead, "Slumbering Walker, dead: {dead}");

        let mut g = pod(2);
        let mob = ready(&mut g, 0, catalog::noosegraf_mob());
        g.battlefield_find_mut(mob).unwrap().add_counters(CounterType::PlusOnePlusOne, 5);
        let spell = hand(&mut g, 0, catalog::divination());
        announce(&mut g, spell, &[]);
        if dead {
            destroy(&mut g, mob);
        }
        drain_stack(&mut g);
        assert_eq!(tokens(&g, 0).len(), usize::from(!dead), "Noosegraf Mob, dead: {dead}");

        // "If no counters were removed this way, … draw a card."
        let mut g = pod(2);
        let bounty = ready(&mut g, 0, catalog::bounty_of_the_luxa());
        g.battlefield_find_mut(bounty).unwrap().add_counters(CounterType::Flood, 1);
        g.fire_step_triggers(TurnStep::PreCombatMain);
        if dead {
            destroy(&mut g, bounty);
        }
        drain_stack(&mut g);
        assert_eq!(cards(&g, 0), usize::from(dead), "Bounty of the Luxa, dead: {dead}");
    }
}

/// CR 603.4: Ichorplate Golem asks again whether the creature has an oil counter.
#[test]
fn ichorplate_golem_asks_for_oil_again() {
    for wiped in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::ichorplate_golem());
        let mantis = bury(&mut g, 0, catalog::lattice_blade_mantis());
        let enter = Effect::Move {
            what: Selector::This,
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        };
        let ev = g.resolve_effect(&enter, &EffectContext::for_ability(mantis, 0, None)).unwrap();
        g.dispatch_triggers_for_events(&ev);
        assert_eq!(count(&g, mantis, CounterType::Oil), 2);
        if wiped {
            g.battlefield_find_mut(mantis).unwrap().remove_counters(CounterType::Oil, 2);
        }
        drain_stack(&mut g);
        assert_eq!(count(&g, mantis, CounterType::Oil), if wiped { 0 } else { 3 });
    }
}

/// "If its mana value was …" is the permanent's, not the card's: a bounced token's is 0, and so
/// is a face-down creature's.
#[test]
fn its_mana_value_was_the_permanents() {
    let mut g = pod(2);
    let adept = ready(&mut g, 0, catalog::flamespeaker_adept());
    enters(&mut g, 1, catalog::alirios_enraptured());
    let token = tokens(&g, 1)[0];
    cast(&mut g, catalog::perilous_voyage(), &[perm(token)]);
    assert!(!on_board(&g, token));
    assert_eq!(pt(&g, adept).0, 4, "scried");

    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    g.battlefield_find_mut(angel).unwrap().turn_face_down();
    cast(&mut g, catalog::vindictive_triumph(), &[perm(angel)]);
    assert_eq!(g.battlefield_find(angel).map(|c| c.controller), Some(0));
}

/// Drop of Honey, Porphyry Nodes: of those tied for least power, one without indestructible.
#[test]
fn the_least_creature_is_one_that_can_be_destroyed() {
    for def in [catalog::drop_of_honey(), catalog::porphyry_nodes()] {
        for first in [0, 1] {
            let name = def.name;
            let mut g = pod(2);
            ready(&mut g, 0, def.clone());
            let myr = ready(&mut g, 1, catalog::darksteel_myr());
            let thopter = ready(&mut g, 1, catalog::ornithopter());
            script(&mut g, [DecisionAnswer::Cards(vec![[myr, thopter][first]])]);
            upkeep(&mut g, 0);
            assert_eq!((on_board(&g, myr), on_board(&g, thopter)), (true, false), "{name}");
        }
    }
}

/// Hazezon Tamar exiles what is both a Sand and a Warrior.
#[test]
fn hazezon_exiles_sand_warriors_only() {
    let mut g = pod(2);
    let of = |types: Vec<CreatureType>| {
        let mut def = catalog::grizzly_bears();
        def.subtypes.creature_types = types;
        def
    };
    let hazezon = ready(&mut g, 0, catalog::hazezon_tamar());
    let sand = ready(&mut g, 1, of(vec![CreatureType::Sand]));
    let both = ready(&mut g, 1, of(vec![CreatureType::Sand, CreatureType::Warrior]));
    destroy(&mut g, hazezon);
    assert_eq!((on_board(&g, sand), on_board(&g, both)), (true, false));
}

/// Kayla's Music Box: "cards you own exiled with" it, not another player's.
#[test]
fn kaylas_music_box_plays_your_own_cards() {
    let mut g = pod(2);
    let music = ready(&mut g, 0, catalog::kaylas_music_box());
    let [mine, theirs] = [0, 1].map(|seat| {
        let id = g.add_card_to_exile(seat, catalog::divination());
        g.exile.iter_mut().find(|c| c.id == id).unwrap().exiled_with = Some(music);
        id
    });
    assert!(activate(&mut g, music, 1, &[]));
    let playable = |id| g.exile.iter().find(|c| c.id == id).unwrap().may_play_until.is_some();
    assert_eq!((playable(mine), playable(theirs)), (true, false));
}

/// CR 707.10: a copy wasn't cast, so not "during your main phase" either.
#[test]
fn a_copied_careful_consideration_discards_three() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::careful_consideration());
    announce(&mut g, spell, &[Target::Player(0)]);
    cast(&mut g, catalog::twincast(), &[perm(spell)]);
    assert_eq!(cards(&g, 0), 3, "four less three, then four less two");
}

/// CR 608.2b: a target card that left the graveyard is illegal and stays where it went; Foul
/// Renewal then has no card returned to measure.
#[test]
fn a_graveyard_target_that_left_is_left_alone() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let spell = hand(&mut g, 0, catalog::foul_renewal());
    announce(&mut g, spell, &[perm(bear), perm(angel)]);
    resolve(&mut g, &exile_it(), bear, 1);
    drain_stack(&mut g);
    assert!(exiled(&g, bear));
    assert_eq!(pt(&g, angel), (4, 4));
}

/// CR 603.4, eminence: an Edgar Markov that has left makes no Vampire.
#[test]
fn a_departed_edgar_makes_no_vampire() {
    for dead in [false, true] {
        let mut g = pod(2);
        let edgar = ready(&mut g, 0, catalog::edgar_markov());
        let spell = hand(&mut g, 0, catalog::bloodcrazed_paladin());
        announce(&mut g, spell, &[]);
        if dead {
            destroy(&mut g, edgar);
        }
        drain_stack(&mut g);
        assert_eq!(tokens(&g, 0).len(), usize::from(!dead), "dead: {dead}");
    }
}

/// Calibrated Blast is cast without a target: it is picked once the card has been revealed.
#[test]
fn calibrated_blast_aims_after_the_reveal() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::serra_angel());
    assert!(catalog::calibrated_blast().keywords.iter().any(|k| matches!(k, Keyword::Flashback(_))));
    let spell = hand(&mut g, 0, catalog::calibrated_blast());
    announce(&mut g, spell, &[]);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 15);
}

/// CR 110.2a: the dead creature's controller returns Traveling Plague, so it enters under their control.
#[test]
fn traveling_plague_changes_hands() {
    let mut g = pod(2);
    let host = ready(&mut g, 1, catalog::grizzly_bears());
    let next = ready(&mut g, 0, catalog::serra_angel());
    let plague = cast(&mut g, catalog::traveling_plague(), &[perm(host)]);
    cast(&mut g, catalog::murder(), &[perm(host)]);
    let back = g.battlefield_find(plague).unwrap();
    assert_eq!((back.controller, back.attached_to), (1, Some(next)));
}

/// Tablet of the Guilds' life comes though the Tablet left with the trigger on the stack.
#[test]
fn a_departed_tablet_still_knows_its_colors() {
    let mut g = pod(2);
    let tablet = ready(&mut g, 0, catalog::tablet_of_the_guilds());
    g.battlefield_find_mut(tablet).unwrap().chosen_colors = vec![Color::Blue, Color::Red];
    let spell = hand(&mut g, 0, catalog::divination());
    announce(&mut g, spell, &[]);
    destroy(&mut g, tablet);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 21);
}

/// Wasteful Harvest finds a card milled this way in exile (CR 701.17c).
#[test]
fn a_milled_card_is_found_in_exile() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::leyline_of_the_void());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let had = cards(&g, 0);
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    cast(&mut g, catalog::wasteful_harvest(), &[]);
    assert!(in_hand(&g, 0, bear));
    assert_eq!(cards(&g, 0), had + 1);
}

/// CR 508.4: Winota's controller picks what the Human attacks.
#[test]
fn winotas_human_attacks_whom_you_please() {
    let mut g = pod(3);
    g.players[0].wants_ui = true;
    ready(&mut g, 0, catalog::winota_joiner_of_forces());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let human = on_top(&mut g, 0, catalog::elite_vanguard());
    declare(&mut g, bear, 1);
    for answer in [DecisionAnswer::Cards(vec![human]), DecisionAnswer::Target(Target::Player(2))] {
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.perform_action(GameAction::SubmitDecision(answer)).unwrap();
    }
    let at = g.attacking.iter().find(|a| a.attacker == human).map(|a| a.target);
    assert_eq!(at, Some(AttackTarget::Player(2)));
    assert!(tapped(&g, human) && has(&g, human, Keyword::Indestructible));
}

/// Fiery Annihilation leaves an Equipment that has come off the creature.
#[test]
fn fiery_annihilation_leaves_a_loose_equipment() {
    for dead in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let bow = ready(&mut g, 1, catalog::heart_piercer_bow());
        g.battlefield_find_mut(bow).unwrap().attached_to = Some(bear);
        let spell = hand(&mut g, 0, catalog::fiery_annihilation());
        announce(&mut g, spell, &[perm(bear), perm(bow)]);
        if dead {
            destroy(&mut g, bear);
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, bow), dead);
    }
}
