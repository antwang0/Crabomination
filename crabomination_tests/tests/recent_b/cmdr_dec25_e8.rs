//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 8.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector, Value};
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::effects::EffectContext;
use crabomination::game::{GameState, drain_stack};

use super::cmdr_kit::*;

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// Seat `to` gains control of `id` for good.
fn steal(g: &mut GameState, id: CardId, to: usize) {
    resolve(g, &Effect::GainControl { what: Selector::This, to: None, duration: Duration::Permanent }, id, to);
    assert_eq!(g.battlefield_find(id).unwrap().controller, to);
}

/// CR 613.4a — "power and toughness are each equal to …" is set first: a later
/// base 1/1 overwrites it instead of being added to.
#[test]
fn a_counted_power_is_a_characteristic_defining_ability() {
    let shrunk = |g: &mut GameState, id: CardId, name: &str| {
        let small = Effect::SetBasePT { what: Selector::This, power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn };
        resolve(g, &small, id, 0);
        assert_eq!(pt(g, id), (1, 1), "{name}");
    };
    for (def, before) in [
        (catalog::detritivore(), (1, 1)),
        (catalog::robobrain_war_mind(), (2, 5)),
        (catalog::uchuulon(), (1, 4)),
    ] {
        let mut g = pod(2);
        bury(&mut g, 1, catalog::evolving_wilds());
        hand(&mut g, 0, bear());
        hand(&mut g, 0, bear());
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert_eq!(pt(&g, id), before, "{name}");
        shrunk(&mut g, id, name);
    }
    for (def, sized) in [(catalog::doomed_artisan(), 1), (catalog::vernal_sovereign(), 2), (catalog::thousand_moons_smithy(), 2)] {
        let mut g = pod(2);
        let name = def.name;
        enters(&mut g, 0, def);
        if tokens(&g, 0).is_empty() {
            end_step(&mut g, 0);
        }
        let token = tokens(&g, 0)[0];
        assert_eq!(pt(&g, token), (sized, sized), "{name}");
        shrunk(&mut g, token, name);
    }
}

/// "If you have fewer than six cards in your library … the ability will do nothing."
#[test]
fn saint_katherine_needs_six_cards_to_hide_among() {
    let mut g = pod(2);
    while g.players[0].library.len() > 5 {
        g.players[0].library.pop();
    }
    let saint = ready(&mut g, 0, catalog::triumph_of_saint_katherine());
    destroy(&mut g, saint);
    assert!(in_graveyard(&g, 0, saint));
}

/// Muddle's myriad comes with the copy: no target, no myriad.
#[test]
fn muddle_without_a_target_has_no_myriad() {
    let mut g = pod(3);
    let muddle = ready(&mut g, 0, catalog::muddle_the_ever_changing());
    cast(&mut g, catalog::opt(), &[]);
    assert!(attack(&mut g, muddle, 1));
    assert!(tokens(&g, 0).is_empty());
}

/// "Triggers and deals damage only if you sacrifice it while resolving" (ruling).
#[test]
fn lavabrink_floodgates_already_gone_deals_nothing() {
    let mut g = pod(2);
    let gates = ready(&mut g, 0, catalog::lavabrink_floodgates());
    g.battlefield_find_mut(gates).unwrap().add_counters(CounterType::Doom, 3);
    let bear = ready(&mut g, 1, bear());
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    assert_eq!(g.stack.len(), 1);
    destroy(&mut g, gates);
    assert!(on_board(&g, bear));
}

/// CR 603.12 — Nevinyrral's "when you do" waits on the stack for a response.
#[test]
fn nevinyrrals_disk_is_a_reflexive_trigger() {
    let mut g = pod(2);
    let nev = ready(&mut g, 0, catalog::nevinyrral_urborg_tyrant());
    let bear = ready(&mut g, 1, bear());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(nev, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 1);
    g.priority.player_with_priority = 0;
    for _ in 0..2 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(on_board(&g, bear), "paid, the payoff not yet resolved");
    assert_eq!(g.stack.len(), 1);
    drain_stack(&mut g);
    assert!(!on_board(&g, bear));
}

/// The creature is sacrificed first, so a Mondrak doubles nothing on its way out.
#[test]
fn mercy_killing_sacrifices_before_it_pays() {
    let mut g = pod(2);
    let mondrak = ready(&mut g, 1, catalog::mondrak_glory_dominus());
    cast(&mut g, catalog::mercy_killing(), &[perm(mondrak)]);
    assert!(!on_board(&g, mondrak));
    assert_eq!(tokens(&g, 1).len(), 4);
}

/// CR 701.21a — a delayed "sacrifice it" does nothing once you've lost control of it.
#[test]
fn a_stolen_creature_is_not_sacrificed_at_the_end_step() {
    let mut g = pod(3);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let thrall = hand(&mut g, 0, catalog::in_thrall_to_the_pit());
    flood(&mut g, 0);
    let kicked = GameAction::CastSpellKicked { card_id: thrall, target: Some(perm(wurm)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(kicked).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    steal(&mut g, wurm, 2);
    end_step(&mut g, 0);
    assert!(on_board(&g, wurm));

    let mut g = pod(2);
    let alarmist = ready(&mut g, 0, catalog::skirk_alarmist());
    let hidden = ready(&mut g, 0, catalog::sootfeather_flock());
    g.battlefield_find_mut(hidden).unwrap().turn_face_down();
    assert!(activate(&mut g, alarmist, 0, &[perm(hidden)]));
    steal(&mut g, hidden, 1);
    end_step(&mut g, 0);
    assert!(on_board(&g, hidden));
}

/// "Checks at each end step whether it was kicked": its new controller's, too.
#[test]
fn skizzik_leaves_whoever_controls_it() {
    for (kicked, stays) in [(false, false), (true, true)] {
        let mut g = pod(2);
        let skizzik = ready(&mut g, 0, catalog::skizzik());
        g.battlefield_find_mut(skizzik).unwrap().kicked = kicked;
        steal(&mut g, skizzik, 1);
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, skizzik), stays, "kicked: {kicked}");
    }
}

/// Pest Control destroys everything at once: a dying Disciple hears the artifact beside it.
#[test]
fn pest_control_destroys_all_at_once() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::disciple_of_the_vault());
    ready(&mut g, 0, catalog::ornithopter());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::pest_control(), &[]);
    assert_eq!(life(&g, 1), 19);
}

/// CR 608.2h — the Borgs count the copy's mana value as it last existed, not the card's.
#[test]
fn deliver_from_chaos_reads_the_permanent_as_it_was() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let copy = ready(&mut g, 1, bear());
    let become_wurm = Effect::BecomeCopyOfFor {
        what: Selector::This,
        source: Selector::ExactObjects(vec![wurm]),
        duration: Duration::EndOfTurn,
        non_legendary: false,
    };
    resolve(&mut g, &become_wurm, copy, 1);
    cast(&mut g, catalog::deliver_from_chaos(), &[perm(copy)]);
    assert_eq!(tokens(&g, 0).len(), 6);
}

/// Triumph of Ferocity always triggers; the greatest power is asked as it resolves (ruling).
#[test]
fn triumph_of_ferocity_asks_on_resolution() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::triumph_of_ferocity());
    ready(&mut g, 0, bear());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let had = cards(&g, 0);
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    destroy(&mut g, wurm);
    assert_eq!(cards(&g, 0), had + 1);
}

/// CR 400.7 — a Firemane Angel that died in response is another object: no life.
#[test]
fn firemane_angel_gone_in_response_gains_nothing() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::firemane_angel());
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    assert_eq!(g.stack.len(), 1);
    script(&mut g, [yes()]);
    destroy(&mut g, angel);
    assert_eq!(life(&g, 0), 20);
}

/// CR 303.4f — Nomad Mythmaker's host is one the Aura can enchant; with none it stays (CR 303.4g).
#[test]
fn nomad_mythmaker_picks_a_legal_host() {
    let mut g = pod(2);
    let nomad = ready(&mut g, 0, catalog::nomad_mythmaker());
    let knight = ready(&mut g, 0, catalog::white_knight());
    let aura = bury(&mut g, 1, catalog::quag_sickness());
    script(&mut g, [DecisionAnswer::Cards(vec![knight])]);
    assert!(activate(&mut g, nomad, 0, &[perm(aura)]));
    assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(nomad));

    let mut g = pod(2);
    let drake = catalog::iridescent_drake();
    let aura = bury(&mut g, 0, catalog::wild_growth());
    enters(&mut g, 0, drake);
    assert!(in_graveyard(&g, 0, aura), "it enchants lands");
}

/// Bomb Squad hears the fourth fuse counter however it got there.
#[test]
fn bomb_squad_hears_any_fuse_counter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bomb_squad());
    let bear = ready(&mut g, 1, bear());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Fuse, 3);
    resolve(&mut g, &Effect::AddCounter { what: Selector::This, kind: CounterType::Fuse, amount: Value::ONE }, bear, 1);
    assert!(!on_board(&g, bear));
    assert_eq!(life(&g, 1), 16);
}

/// CR 115.4 — "each of X targets" is any target, a battle among them.
#[test]
fn meteor_blast_may_hit_a_battle() {
    let mut g = pod(2);
    let battle = ready(&mut g, 1, catalog::invasion_of_zendikar());
    g.battlefield_find_mut(battle).unwrap().add_counters(CounterType::Defense, 9);
    let before = count(&g, battle, CounterType::Defense);
    let blast = hand(&mut g, 0, catalog::meteor_blast());
    assert!(cast_x(&mut g, blast, &[perm(battle)], Some(1), None));
    assert_eq!(count(&g, battle, CounterType::Defense), before - 4);
}
