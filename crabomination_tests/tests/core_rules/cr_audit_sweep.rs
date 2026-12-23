//! Regressions found by the audit-build pod sweeps (`scripts/pod_sweep.py`,
//! the hundred-twenty-fifth Commander run onward): each names its seed.

use crabomination::catalog;
use crabomination::game::types::{GameAction, TurnStep};
use crabomination::game::*;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

/// CR 704.5d — a token sacrificed to Demonmail Hauberk's "Equip—Sacrifice a
/// creature" ceases to exist at the sweep the activation's priority brings
/// (CR 117.5), not whenever a later action happens to sweep. Audit pod seed
/// 3179098: the cost's events were dispatched but not returned, so the
/// action's gated sweep saw only inert events.
#[test]
fn cr_704_5d_a_token_sacrificed_to_an_equip_cost_ceases_to_exist() {
    let mut g = main_phase();
    let hauberk = g.add_card_to_battlefield(0, catalog::demonmail_hauberk());
    let host = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let tok = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(tok).unwrap().is_token = true;
    g.perform_action(GameAction::Equip { equipment: hauberk, target: host }).expect("equips");
    assert!(g.battlefield_find(tok).is_none(), "the token paid");
    assert!(g.players[0].graveyard.iter().all(|c| !c.is_token), "the token is gone before anyone acts");
}

/// CR 613.7e / 704.5m — the Sword's new timestamp outranks Frozen in Ice's
/// "loses all abilities", so its protection from blue sheds the Aura before
/// anyone acts (the pass's restamp sweep, `1c78a79`). Audit pod seed 3181954.
#[test]
fn cr_704_5m_an_aura_falls_off_when_an_equip_grants_protection_from_it() {
    let mut g = main_phase();
    let host = g.add_card_to_battlefield(0, catalog::anti_venom_horrifying_healer());
    let sword = g.add_card_to_battlefield(0, catalog::sword_of_fire_and_ice());
    let ice = g.add_card_to_battlefield(1, catalog::frozen_in_ice());
    g.battlefield_find_mut(ice).unwrap().attached_to = Some(host);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Equip { equipment: sword, target: host }).expect("equips");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(sword).unwrap().attached_to, Some(host));
    assert!(g.battlefield_find(ice).is_none(), "the blue Aura is put into its owner's graveyard");
}

/// CR 113.10b — a permanent stripped of all abilities has no printed keyword
/// ability to activate: Darksteel Mutation's Acquisition Octopus can't
/// reconfigure (or equip by its reconfigure cost), nor can a Humility'd Mount
/// saddle. Audit pod seed 3183964 reconfigured the stripped Octopus.
#[test]
fn cr_113_10b_a_stripped_permanent_activates_no_printed_keyword_ability() {
    let mut g = main_phase();
    let octopus = g.add_card_to_battlefield(0, catalog::acquisition_octopus());
    let host = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let mutation = g.add_card_to_battlefield(1, catalog::darksteel_mutation());
    g.battlefield_find_mut(mutation).unwrap().attached_to = Some(octopus);
    g.players[0].mana_pool.add_colorless(4);
    assert!(g.perform_action(GameAction::Reconfigure { equipment: octopus, target: Some(host) }).is_err());
    assert!(g.perform_action(GameAction::Equip { equipment: octopus, target: host }).is_err());
    assert!(g.stack.is_empty());

    let mut g = main_phase();
    let mount = g.add_card_to_battlefield(0, catalog::drover_grizzly());
    let rider = g.add_card_to_battlefield(0, catalog::craw_wurm());
    g.add_card_to_battlefield(1, catalog::humility());
    assert!(g.perform_action(GameAction::Saddle { mount, creatures: vec![rider] }).is_err());
}

/// CR 707.2 / 704.5j — a pod seat prompts, but an entering copier's ask is
/// synchronous and the state's decider is the AutoDecider: its "none" made
/// every pod Evil Twin enter as a 0/0, and under Solemnity Luminous Broodmoth
/// returned it forever (audit pod seed 3182952). It now copies the best
/// candidate that isn't a legend its seat holds, and declines only if all are.
#[test]
fn cr_707_2_an_unanswered_prompting_seat_still_enters_as_a_copy() {
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let thalia = g.add_card_to_battlefield(0, catalog::thalia_guardian_of_thraben());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let twin = g.add_card_to_hand(0, catalog::evil_twin());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 1);
    g.perform_action(GameAction::CastSpell { card_id: twin, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("casts");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(twin).map(|c| c.definition.name), Some("Grizzly Bears"), "not a second Thalia");
    assert!(g.battlefield_find(thalia).is_some());
}

/// CR 614.12 — a prompting seat's "as this enters, it becomes your choice of"
/// is its own pick, not the headless mode 0. Pod seats prompt and the ask can't
/// suspend mid-entry, so every pod Corrupted Shapeshifter entered as the 3/3
/// flier; facing lethal on board it now walls up as the 0/12 defender.
#[test]
fn cr_614_12_a_prompting_seat_picks_its_entering_body() {
    for (life, defender) in [(20, false), (3, true)] {
        let mut g = main_phase();
        g.players[0].wants_ui = true;
        g.players[0].life = life;
        g.add_card_to_battlefield(1, catalog::craw_wurm());
        let shifter = g.add_card_to_hand(0, catalog::corrupted_shapeshifter());
        g.players[0].mana_pool.add_colorless(3);
        g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
        g.perform_action(GameAction::CastSpell { card_id: shifter, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("casts");
        drain_stack(&mut g);
        let c = g.battlefield_find(shifter).expect("entered");
        assert_eq!(c.definition.keywords.contains(&crabomination::card::Keyword::Defender), defender, "life {life}");
        assert_eq!(c.definition.toughness, if defender { 12 } else { 3 }, "life {life}");
    }
}

/// CR 733.2a — Wild Ricochets aimed at a Reverberate that is aimed back at one
/// of them: each Ricochet copy re-aims the Reverberate at another Ricochet and
/// copies it, whose copy copies that Ricochet, for ever (release pod seed
/// 31802, 5 seats, game 661: 53,782 actions to the cap). Every "choose new
/// targets" can stop it, so the default re-aim and repoint avoid the cycle.
#[test]
fn cr_733_2a_a_ricochet_reverberate_cycle_stops() {
    use crabomination::game::types::{StackItem, Target};
    let mut g = main_phase();
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 30);
    g.players[0].mana_pool.add_colorless(30);
    let cast = |g: &mut GameState, card, target| {
        let id = g.add_card_to_hand(0, card);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
            .expect("casts");
        id
    };
    let shock = cast(&mut g, catalog::shock(), Some(Target::Player(1)));
    let rev = cast(&mut g, catalog::reverberate(), Some(Target::Permanent(shock)));
    let first = cast(&mut g, catalog::wild_ricochet(), Some(Target::Permanent(rev)));
    for _ in 0..3 {
        cast(&mut g, catalog::wild_ricochet(), Some(Target::Permanent(rev)));
    }
    for si in g.stack.iter_mut() {
        if let StackItem::Spell { card, target, .. } = si
            && card.id == rev
        {
            *target = Some(Target::Permanent(first));
        }
    }
    for _ in 0..200 {
        if g.stack.is_empty() {
            break;
        }
        g.resolve_top_of_stack().expect("resolves");
    }
    assert!(g.stack.is_empty(), "the cycle ended: {} on the stack", g.stack.len());
}

/// CR 707.10c / 733.2a — an opponent's Reverberates aimed at your Increasing
/// Vengeance: each copy of the Vengeance they make must aim at "a spell you
/// control", and their only one is the other Reverberate, aimed back at the
/// Vengeance — for ever (8-seat pod 32010 game 107, Parnesse handing out the
/// copies: 50,000 passes over a stack of 16). Keeping the original target is
/// a choice even when it is illegal; the copy then does nothing, and the
/// cycle stops.
#[test]
fn cr_707_10c_an_opponents_copier_cycle_keeps_the_illegal_target() {
    use crabomination::game::types::Target;
    let mut g = main_phase();
    for player in g.players.iter_mut().take(2) {
        player.mana_pool.add(crabomination::mana::Color::Red, 30);
        player.mana_pool.add_colorless(30);
    }
    let cast = |g: &mut GameState, p: usize, card, target| {
        let id = g.add_card_to_hand(p, card);
        g.priority.player_with_priority = p;
        g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
            .expect("casts");
        id
    };
    let shock = cast(&mut g, 0, catalog::shock(), Some(Target::Player(1)));
    let vengeance = cast(&mut g, 0, catalog::increasing_vengeance(), Some(Target::Permanent(shock)));
    for _ in 0..2 {
        cast(&mut g, 1, catalog::reverberate(), Some(Target::Permanent(vengeance)));
    }
    let mut resolved = 0;
    while !g.stack.is_empty() && resolved < 1000 {
        g.resolve_top_of_stack().expect("resolves");
        resolved += 1;
    }
    assert!(g.stack.is_empty(), "the cycle ended: {} on the stack after {resolved}", g.stack.len());
}

/// CR 702.82 / 614.12 — the same off-stack shape as the copier above: a
/// prompting seat whose as-enters "sacrifice any number of creatures" only the
/// AutoDecider hears fed nothing, so pod and sim devourers never ate and a 0/0
/// Dracoplasm died. They now eat the seat's small tokens (`devour_fodder`).
#[test]
fn cr_702_82_an_unanswered_prompting_seat_still_devours() {
    let mut g = main_phase();
    g.players[0].wants_ui = true;
    let alarm = g.add_card_to_hand(0, catalog::raise_the_alarm());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.perform_action(GameAction::CastSpell { card_id: alarm, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("two Soldiers");
    drain_stack(&mut g);
    let plasm = g.add_card_to_hand(0, catalog::dracoplasm());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: plasm, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("casts");
    drain_stack(&mut g);
    let cp = g.computed_permanent(plasm).expect("Dracoplasm survives");
    assert_eq!((cp.power, cp.toughness), (2, 2), "both 1/1 Soldiers eaten");
}

/// CR 305.4 — a land an effect puts onto the battlefield isn't played: "whenever
/// [a player] plays a land" doesn't hear it (Burgeoning, The Endstone).
#[test]
fn cr_305_4_a_land_put_onto_the_battlefield_is_not_played() {
    use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::{GameAction, Target, TurnStep};
    // (the card, the seat whose land it hears)
    for (def, seat) in [(catalog::burgeoning as fn() -> _, 1usize), (catalog::the_endstone, 0)] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, def());
        g.active_player_idx = seat;
        g.priority.player_with_priority = seat;
        g.step = TurnStep::PreCombatMain;
        let put = g.add_card_to_hand(seat, catalog::forest());
        let ctx = EffectContext::for_spell(seat, Some(Target::Permanent(put)), 0, 0);
        let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
        let events = g.resolve_effect(&Effect::Move { what: Selector::Target(0), to }, &ctx).unwrap();
        g.dispatch_triggers_for_events(&events);
        assert!(g.stack.is_empty(), "{}: put, not played", def().name);
        let played = g.add_card_to_hand(seat, catalog::forest());
        g.perform_action(GameAction::PlayLand(played)).expect("play a land");
        assert_eq!(g.stack.len(), 1, "{}: played", def().name);
    }
}
