//! The hundred-twenty-second Commander run: CR 602.2b — the activation tax
//! reaches loyalty, crew, saddle and non-mana cycling costs; CR 109.2 — type
//! locks read permanents, not cards in hand. The hundred-seventy-eighth: CR
//! 603.2 — a "repeat this process" enters its permanents one pass at a time.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;

fn main_phase(g: &mut GameState, seat: usize) {
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
}

fn loyalty(g: &mut GameState, pw: CardId, index: usize) -> Result<Vec<GameEvent>, GameError> {
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: pw, ability_index: index, target: None, x_value: None })
}

/// CR 602.2b / 606 — a loyalty ability is an activated ability: Suppression
/// Field makes it cost {2} more. With no mana it can't be activated and no
/// loyalty moves.
#[test]
fn cr_602_2b_suppression_field_taxes_loyalty_abilities() {
    for (field, mana) in [(false, 0), (true, 0), (true, 2)] {
        let mut g = two_player_game();
        if field {
            g.add_card_to_battlefield(0, catalog::suppression_field());
        }
        let jace = g.add_card_to_battlefield(1, catalog::jace_beleren());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let before = g.battlefield_find(jace).unwrap().counter_count(CounterType::Loyalty);
        let r = loyalty(&mut g, jace, 0);
        let ok = !field || mana == 2;
        assert_eq!(r.is_ok(), ok, "field {field} mana {mana}: {r:?}");
        let after = g.battlefield_find(jace).unwrap().counter_count(CounterType::Loyalty);
        assert_eq!(after, if ok { before + 2 } else { before });
        assert_eq!(g.players[1].mana_pool.total(), 0, "the tax is spent");
    }
}

/// CR 602.2b — the tax is paid only once every check has passed: a loyalty
/// ability that can't be paid (Jace's −10 at 3 loyalty) keeps the mana.
#[test]
fn cr_602_2b_an_unaffordable_loyalty_cost_keeps_the_tax_mana() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::suppression_field());
    let jace = g.add_card_to_battlefield(1, catalog::jace_beleren());
    main_phase(&mut g, 1);
    g.players[1].mana_pool.add_colorless(2);
    assert!(loyalty(&mut g, jace, 2).is_err());
    assert_eq!(g.players[1].mana_pool.total(), 2);
}

/// CR 602.2b / 702.122a — crew is an activated ability: Suppression Field
/// taxes it; unpaid, no crew taps.
#[test]
fn cr_602_2b_suppression_field_taxes_crew() {
    for (field, mana) in [(false, 0), (true, 0), (true, 2)] {
        let mut g = two_player_game();
        if field {
            g.add_card_to_battlefield(0, catalog::suppression_field());
        }
        let copter = g.add_card_to_battlefield(1, catalog::smugglers_copter());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] });
        drain_stack(&mut g);
        let ok = !field || mana == 2;
        assert_eq!(r.is_ok(), ok, "field {field} mana {mana}: {r:?}");
        assert_eq!(g.battlefield_find(bear).unwrap().tapped, ok);
    }
}

/// CR 602.2b / 702.171a — saddle is an activated ability: taxed like crew.
#[test]
fn cr_602_2b_suppression_field_taxes_saddle() {
    for (field, mana) in [(false, 0), (true, 0), (true, 2)] {
        let mut g = two_player_game();
        if field {
            g.add_card_to_battlefield(0, catalog::suppression_field());
        }
        let charger = g.add_card_to_battlefield(1, catalog::quilled_charger());
        let rider = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::Saddle { mount: charger, creatures: vec![rider] });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), !field || mana == 2, "field {field} mana {mana}: {r:?}");
    }
}

/// CR 602.2b / 118.8 — "Cycling—Pay 2 life" is still an activated ability:
/// Suppression Field adds {2} to it.
#[test]
fn cr_602_2b_suppression_field_taxes_life_cycling() {
    for (field, mana) in [(false, 0), (true, 0), (true, 2)] {
        let mut g = two_player_game();
        if field {
            g.add_card_to_battlefield(0, catalog::suppression_field());
        }
        let wraith = g.add_card_to_hand(1, catalog::street_wraith());
        g.add_card_to_library(1, catalog::island());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let life = g.players[1].life;
        let r = g.perform_action(GameAction::Cycle { card_id: wraith, x_value: None });
        drain_stack(&mut g);
        let ok = !field || mana == 2;
        assert_eq!(r.is_ok(), ok, "field {field} mana {mana}: {r:?}");
        assert_eq!(g.players[1].life, if ok { life - 2 } else { life });
    }
}

/// Skyseer's Chariot — "activated abilities of sources with the chosen name
/// cost {2} more": a named planeswalker's loyalty abilities and a named
/// card's channel ability in hand (any source, CR 113.7) are taxed.
#[test]
fn skyseers_chariot_taxes_loyalty_and_hand_abilities_of_the_named_source() {
    for name in ["Jace Beleren", "Twinshot Sniper"] {
        let mut g = two_player_game();
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::NamedCard(name.into())]));
        let chariot = g.add_card_to_hand(0, catalog::skyseers_chariot());
        g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::CastSpell { card_id: chariot, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("Chariot");
        drain_stack(&mut g);
        main_phase(&mut g, 1);
        if name == "Jace Beleren" {
            let jace = g.add_card_to_battlefield(1, catalog::jace_beleren());
            assert!(loyalty(&mut g, jace, 0).is_err(), "untaxed");
            g.players[1].mana_pool.add_colorless(2);
            assert!(loyalty(&mut g, jace, 0).is_ok());
        } else {
            let sniper = g.add_card_to_hand(1, catalog::twinshot_sniper());
            g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
            g.players[1].mana_pool.add_colorless(1);
            let act = |g: &mut GameState| {
                g.perform_action(GameAction::ActivateAbility {
                    card_id: sniper,
                    ability_index: 0,
                    target: Some(Target::Player(0)),
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                })
            };
            assert!(act(&mut g).is_err(), "untaxed");
            g.players[1].mana_pool.add_colorless(2);
            assert!(act(&mut g).is_ok());
        }
    }
}

/// CR 109.2 — "activated abilities of artifacts / creatures" mean permanents:
/// Cursed Totem's ruling leaves a creature card's channel ability in hand
/// alone, and Collector Ouphe an artifact card's (Twinshot Sniper).
#[test]
fn cr_109_2_type_locks_leave_a_cards_hand_ability_alone() {
    for lock in 0..2 {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, if lock == 0 { catalog::cursed_totem() } else { catalog::collector_ouphe() });
        let sniper = g.add_card_to_hand(1, catalog::twinshot_sniper());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.players[1].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: sniper,
            ability_index: 0,
            target: Some(Target::Player(0)),
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        });
        assert!(r.is_ok(), "lock {lock}: {r:?}");
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, 18, "lock {lock}");
    }
}

/// CR 605.1a — a mana ability is an activated ability: "can't be activated" (Null Rod, Stony Silence, Cursed Totem)
/// takes it, "unless they're mana abilities" (Damping Matrix) doesn't. The auto-payer passes over what it can't tap
/// and pays with the lands. In a Commander game (`catalog::commander_text`).
#[test]
fn cr_605_1a_a_lock_on_activated_abilities_takes_the_mana_ones() {
    type Card = fn() -> crabomination::card::CardDefinition;
    // (lock, whose, the source, whether it still makes mana)
    let rows: [(Card, usize, Card, bool); 12] = [
        (catalog::null_rod, 0, catalog::sol_ring, false),
        (catalog::null_rod, 1, catalog::sol_ring, false),
        (catalog::stony_silence, 1, catalog::sol_ring, false),
        (catalog::collector_ouphe, 1, catalog::sol_ring, false),
        (catalog::collector_ouphe, 1, catalog::llanowar_elves, true),
        (catalog::cursed_totem, 1, catalog::llanowar_elves, false),
        (catalog::cursed_totem, 1, catalog::sol_ring, true),
        (catalog::damping_matrix, 1, catalog::sol_ring, true),
        (catalog::damping_matrix, 1, catalog::llanowar_elves, true),
        (catalog::karn_the_great_creator, 1, catalog::sol_ring, false),
        (catalog::karn_the_great_creator, 0, catalog::sol_ring, true),
        (catalog::linvala_keeper_of_silence, 1, catalog::llanowar_elves, false),
    ];
    for (lock, whose, source, makes) in rows {
        let lock = catalog::commander_text(&lock()).unwrap_or_else(lock);
        let label = format!("{} (seat {whose}) over {}", lock.name, source().name);
        let mut g = two_player_game();
        for seat in 0..2 {
            let id = g.add_card_to_exile(seat, catalog::isamaru_hound_of_konda());
            g.players[seat].commanders.push(id);
        }
        g.add_card_to_battlefield(whose, lock);
        let id = g.add_card_to_battlefield(0, source());
        g.clear_sickness(id);
        for _ in 0..2 {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
        main_phase(&mut g, 0);
        let mut tapped = g.clone();
        let mana = GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        };
        assert_eq!(tapped.perform_action(mana).is_ok(), makes, "{label}");
        let cast = GameAction::CastSpell {
            card_id: bears,
            target: None,
            additional_targets: Vec::new(),
            mode: None,
            x_value: None,
        };
        assert!(g.perform_action(cast).is_ok(), "{label}: two Forests pay for the Bears");
    }
}

/// Kopala, Warden of Waves — "abilities your opponents activate that target a
/// Merfolk you control cost {2} more" reaches loyalty abilities (Tamiyo, the
/// Moon Sage's +1); a non-Merfolk target pays nothing.
#[test]
fn kopala_taxes_a_loyalty_ability_aimed_at_a_merfolk() {
    for merfolk in [false, true] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::kopala_warden_of_waves());
        let aim = g.add_card_to_battlefield(0, if merfolk { catalog::silvergill_adept() } else { catalog::grizzly_bears() });
        let tamiyo = g.add_card_to_battlefield(1, catalog::tamiyo_the_moon_sage());
        main_phase(&mut g, 1);
        let act = |g: &mut GameState| {
            g.perform_action(GameAction::ActivateLoyaltyAbility {
                card_id: tamiyo,
                ability_index: 0,
                target: Some(Target::Permanent(aim)),
                x_value: None,
            })
        };
        assert_eq!(act(&mut g).is_ok(), !merfolk, "merfolk {merfolk}");
        if merfolk {
            g.players[1].mana_pool.add_colorless(2);
            assert!(act(&mut g).is_ok());
        }
    }
}

/// Zirda, the Dawnwaker — "abilities you activate that aren't mana abilities
/// cost {2} less … can't reduce the mana in that cost to less than one mana"
/// reaches equip (Loxodon Warhammer's {3} → {1}; Bonesplitter's {1} stays);
/// an opponent's Zirda doesn't.
#[test]
fn zirda_cuts_equip_floored_at_one_mana() {
    for (owner, mana, ok) in [(1, 1, true), (1, 0, false), (0, 1, false)] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(owner, catalog::zirda_the_dawnwaker());
        let hammer = g.add_card_to_battlefield(1, catalog::loxodon_warhammer());
        let splitter = g.add_card_to_battlefield(1, catalog::bonesplitter());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::Equip { equipment: hammer, target: bear });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), ok, "owner {owner} mana {mana}: {r:?}");
        if owner == 1 {
            // {1} can't go below one mana.
            assert!(g.perform_action(GameAction::Equip { equipment: splitter, target: bear }).is_err());
            g.players[1].mana_pool.add_colorless(1);
            assert!(g.perform_action(GameAction::Equip { equipment: splitter, target: bear }).is_ok());
        }
    }
}

/// Zirda after Suppression Field (CR 601.2f: increases, then reductions):
/// crew taxed {2} costs {1}.
#[test]
fn zirda_reduces_suppression_fields_crew_tax_to_one() {
    for mana in [0, 1] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::suppression_field());
        g.add_card_to_battlefield(1, catalog::zirda_the_dawnwaker());
        let copter = g.add_card_to_battlefield(1, catalog::smugglers_copter());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), mana == 1, "mana {mana}: {r:?}");
    }
}

/// CR 601.2f — increases, then reductions: Zirda's own {1} ability under
/// Suppression Field is {3} cut to {1}, not {1} (floored) then taxed to {3}.
#[test]
fn cr_601_2f_zirda_cuts_after_suppression_fields_tax() {
    for mana in [1, 3] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::suppression_field());
        let zirda = g.add_card_to_battlefield(1, catalog::zirda_the_dawnwaker());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.battlefield_find_mut(zirda).unwrap().summoning_sick = false;
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: zirda,
            ability_index: 0,
            target: Some(Target::Permanent(bear)),
            additional_targets: Vec::new(),
            x_value: None,
            mode: None,
        });
        assert!(r.is_ok(), "mana {mana}: {r:?}");
        assert_eq!(g.players[1].mana_pool.total(), mana - 1, "paid {{1}}");
    }
}

/// CR 602.1 / 702.6a — equip and crew are activated abilities: Harsh Mentor
/// ("whenever an opponent activates an ability of an artifact, creature, or
/// land …, 2 damage to that player") hears both.
#[test]
fn cr_602_1_harsh_mentor_hears_equip_and_crew() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::harsh_mentor());
    let sword = g.add_card_to_battlefield(1, catalog::bonesplitter());
    let copter = g.add_card_to_battlefield(1, catalog::smugglers_copter());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    main_phase(&mut g, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::Equip { equipment: sword, target: bear }).expect("equip");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18, "equip");
    g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear2] }).expect("crew");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 16, "crew");
}

/// CR 702.29a — cycling is an activated ability: Burning-Tree Shaman deals 1
/// damage to the cycler (Street Wraith also paid 2 life).
#[test]
fn cr_702_29a_burning_tree_shaman_hears_cycling() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::burning_tree_shaman());
    let wraith = g.add_card_to_hand(1, catalog::street_wraith());
    g.add_card_to_library(1, catalog::island());
    main_phase(&mut g, 1);
    g.perform_action(GameAction::Cycle { card_id: wraith, x_value: None }).expect("cycle");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 17);
}

/// Rings of Brighthearth copies an ability on the stack. CR 602.2a: equip is
/// one (the hundred-twenty-third run put it there), so "pay {2} to copy"
/// fires on it and the copy resolves too — the sword still lands on the bear.
#[test]
fn rings_of_brighthearth_copies_an_equip() {
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.add_card_to_battlefield(1, catalog::rings_of_brighthearth());
    let sword = g.add_card_to_battlefield(1, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    main_phase(&mut g, 1);
    g.players[1].mana_pool.add_colorless(3);
    g.perform_action(GameAction::Equip { equipment: sword, target: bear }).expect("equip");
    drain_stack(&mut g);
    assert!(g.stack.is_empty() && g.pending_decision.is_none());
    assert_eq!(g.players[1].mana_pool.total(), 0, "{{1}} for equip, {{2}} for the copy");
    assert_eq!(g.battlefield_find(sword).unwrap().attached_to, Some(bear));
}

/// Forensic Gadgeteer ("activated abilities of artifacts you control cost {1}
/// less … not less than one mana") and Power Artifact ("enchanted artifact's
/// activated abilities cost {2} less") reach equip: Loxodon Warhammer's {3}
/// becomes {2}, then {1} with both.
#[test]
fn gadgeteer_and_power_artifact_cut_equip() {
    for (power_artifact, mana, ok) in [(false, 1, false), (false, 2, true), (true, 1, true)] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(1, catalog::forensic_gadgeteer());
        let hammer = g.add_card_to_battlefield(1, catalog::loxodon_warhammer());
        if power_artifact {
            let pa = g.add_card_to_battlefield(1, catalog::power_artifact());
            g.battlefield_find_mut(pa).unwrap().attached_to = Some(hammer);
        }
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::Equip { equipment: hammer, target: bear });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), ok, "power artifact {power_artifact} mana {mana}: {r:?}");
    }
}

/// Training Grounds — "activated abilities of creatures you control cost {2}
/// less … not less than one mana": Lizard Blades is an Equipment creature, so
/// its reconfigure {2} costs {1}.
#[test]
fn training_grounds_cuts_a_creatures_reconfigure() {
    for mana in [0, 1] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(1, catalog::training_grounds());
        let blades = g.add_card_to_battlefield(1, catalog::lizard_blades());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        g.players[1].mana_pool.add_colorless(mana);
        let r = g.perform_action(GameAction::Reconfigure { equipment: blades, target: Some(bear) });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), mana == 1, "mana {mana}: {r:?}");
    }
}

/// Tezzeret, Betrayer of Flesh — "the first activated ability of an artifact
/// you activate each turn costs {2} less": equip is one (Loxodon Warhammer's
/// {3} costs {1}); a crew first spends it, so the equip pays {3}.
#[test]
fn tezzeret_cuts_the_first_artifact_activation_equip_or_crew() {
    for crew_first in [false, true] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(1, catalog::tezzeret_betrayer_of_flesh());
        let hammer = g.add_card_to_battlefield(1, catalog::loxodon_warhammer());
        let copter = g.add_card_to_battlefield(1, catalog::smugglers_copter());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let bear2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        main_phase(&mut g, 1);
        if crew_first {
            g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear2] }).expect("crew");
            drain_stack(&mut g);
        }
        g.players[1].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::Equip { equipment: hammer, target: bear });
        drain_stack(&mut g);
        assert_eq!(r.is_ok(), !crew_first, "crew first {crew_first}: {r:?}");
    }
}

/// CR 102.3 / Tithe Taker — "abilities your opponents activate cost {1} more"
/// on its controller's turn: a teammate's cycling isn't taxed, an opponent's is.
#[test]
fn cr_102_3_tithe_taker_taxes_opponents_not_teammates() {
    use crabomination::team::{Team, TeamId};
    for (seat, taxed) in [(2, false), (1, true)] {
        let mut g = multi_player_game(4);
        g.teams = vec![
            Team { id: TeamId(0), members: vec![0, 2], shared_life: None },
            Team { id: TeamId(1), members: vec![1, 3], shared_life: None },
        ];
        g.add_card_to_battlefield(0, catalog::tithe_taker());
        let wraith = g.add_card_to_hand(seat, catalog::street_wraith());
        g.add_card_to_library(seat, catalog::island());
        main_phase(&mut g, 0);
        g.priority.player_with_priority = seat;
        let r = g.perform_action(GameAction::Cycle { card_id: wraith, x_value: None });
        drain_stack(&mut g);
        assert_eq!(r.is_err(), taxed, "seat {seat}: {r:?}");
    }
}

/// Resolve `def`'s spell effect for seat 0 and put its triggers on the stack.
fn resolve_spell(g: &mut GameState, def: crabomination::card::CardDefinition) {
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, None);
    let eff = def.effect.clone();
    let events = g.resolve_effect(&eff, &ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

/// CR 603.2 / 603.6a — "repeat this process" puts permanents onto the
/// battlefield one at a time (Hypergenesis ruling: "later ones may cause
/// triggered abilities of earlier ones to trigger, but not vice versa"). Bug
/// fix: every entrant of Primal Surge heard every other, a Soul Warden exiled
/// last gained life for the creatures before it.
#[test]
fn cr_603_2_primal_surge_s_later_entrant_does_not_hear_the_earlier_ones() {
    for (warden_first, gain) in [(true, 1), (false, 0)] {
        let mut g = two_player_game();
        g.players[0].library.clear();
        if warden_first {
            g.add_card_to_library(0, catalog::soul_warden());
            g.add_card_to_library(0, catalog::serra_angel());
        } else {
            g.add_card_to_library(0, catalog::serra_angel());
            g.add_card_to_library(0, catalog::soul_warden());
        }
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]));
        let life = g.players[0].life;
        resolve_spell(&mut g, catalog::primal_surge());
        let on = |n: &str| g.battlefield.iter().any(|c| c.definition.name == n);
        assert!(on("Soul Warden") && on("Serra Angel"), "both put");
        assert_eq!(g.players[0].life - life, gain, "Warden first: {warden_first}");
    }
}

/// CR 603.2 — Eureka's puts are sequential across seats: the opponent's
/// Soul Warden, put after the caster's creature, hears nothing; the caster's
/// Soul Warden, put first, hears the opponent's creature.
#[test]
fn cr_603_2_eureka_s_puts_enter_one_at_a_time() {
    for (warden_seat, gain) in [(0usize, 1), (1, 0)] {
        let mut g = two_player_game();
        g.add_card_to_hand(warden_seat, catalog::soul_warden());
        g.add_card_to_hand(1 - warden_seat, catalog::serra_angel());
        let life = g.players[warden_seat].life;
        resolve_spell(&mut g, catalog::eureka());
        let on = |n: &str| g.battlefield.iter().any(|c| c.definition.name == n);
        assert!(on("Soul Warden") && on("Serra Angel"), "both put");
        assert_eq!(g.players[warden_seat].life - life, gain, "Warden at seat {warden_seat}");
    }
}

/// CR 603.2 / 603.6a — Calamity's "repeat this process once": the second
/// token copy of a Soul Warden saddler enters after the first, so it doesn't
/// hear it (the original Warden hears both, the first copy the second: 3).
/// Bug fix: both copies entered in one pass and each heard the other (4).
#[test]
fn cr_603_2_calamity_s_second_copy_does_not_hear_the_first() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    let calamity = g.add_card_to_battlefield(0, catalog::calamity_galloping_inferno());
    let warden = g.add_card_to_battlefield(0, catalog::soul_warden());
    g.clear_sickness(warden);
    g.perform_action(GameAction::Saddle { mount: calamity, creatures: vec![warden] }).expect("saddle");
    drain_stack(&mut g);
    g.clear_sickness(calamity);
    let life = g.players[0].life;
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![Attack { attacker: calamity, target: AttackTarget::Player(1) }]).expect("attack");
    drain_stack(&mut g);
    let copies = g.battlefield.iter().filter(|c| c.is_token && c.definition.name == "Soul Warden").count();
    assert_eq!(copies, 2, "the process repeats once");
    assert_eq!(g.players[0].life - life, 3);
}

/// A pod whose seat 0 has the turn, every seat a commander at home.
fn arrival_pod() -> GameState {
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    for seat in 0..3 {
        g.seat_commanders(seat, vec![catalog::serra_angel()]);
    }
    g
}

fn cast_free(g: &mut GameState, card: CardId, target: Option<Target>) {
    for c in crabomination::mana::Color::ALL {
        g.players[0].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell { card_id: card, target, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(g);
}

/// CR 603.3d / 704.3 — a permanent put onto the battlefield aims its enters
/// trigger only when the resolution is over: Living Death's first arrival (the
/// active player's Chupacabra) can destroy an opponent's, which entered later.
#[test]
fn cr_603_3d_an_arrival_can_target_a_later_one_of_the_same_resolution() {
    let mut g = arrival_pod();
    let chupacabra = g.add_card_to_graveyard(0, catalog::ravenous_chupacabra());
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let ld = g.add_card_to_hand(0, catalog::living_death());
    cast_free(&mut g, ld, None);
    assert!(g.battlefield_find(chupacabra).is_some());
    assert!(g.battlefield_find(bear).is_none(), "the Chupacabra saw it");
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear));
}

/// CR 603.3d / 704.3 — state-based actions come first: a Karmic Guide that
/// dies as it arrives (an opposing Elesh Norn) is in the graveyard when its
/// trigger is aimed, cast or reanimated, so it can name itself.
#[test]
fn cr_704_3_a_guide_dead_on_arrival_is_its_own_target() {
    for reanimated in [false, true] {
        let mut g = arrival_pod();
        g.add_card_to_battlefield(1, catalog::elesh_norn_grand_cenobite());
        let (guide, card, target) = if reanimated {
            let guide = g.add_card_to_graveyard(0, catalog::karmic_guide());
            (guide, g.add_card_to_hand(0, catalog::reanimate()), Some(Target::Permanent(guide)))
        } else {
            let guide = g.add_card_to_hand(0, catalog::karmic_guide());
            (guide, guide, None)
        };
        for c in crabomination::mana::Color::ALL {
            g.players[0].mana_pool.add(c, 5);
        }
        g.perform_action(GameAction::CastSpell { card_id: card, target, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        while !g.stack.iter().any(|s| matches!(s, StackItem::Trigger { .. })) {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        let aimed = g.stack.iter().any(|s| {
            matches!(s, StackItem::Trigger { source, target: Some(Target::Permanent(t)), .. } if *source == guide && *t == guide)
        });
        assert!(aimed, "reanimated: {reanimated}");
    }
}

/// CR 603.3b — the arrivals' triggers go on in APNAP order whatever order the
/// resolution returned them in: the active player's lands on the bottom.
#[test]
fn cr_603_3b_arrival_triggers_stack_in_apnap_order() {
    let mut g = arrival_pod();
    let visionaries: Vec<CardId> =
        (0..3).map(|s| g.add_card_to_graveyard(s, catalog::elvish_visionary())).collect();
    let ld = g.add_card_to_hand(1, catalog::living_death());
    main_phase(&mut g, 1);
    for c in crabomination::mana::Color::ALL {
        g.players[1].mana_pool.add(c, 5);
    }
    g.perform_action(GameAction::CastSpell { card_id: ld, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    while !g.stack.iter().any(|s| matches!(s, StackItem::Trigger { .. })) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    let order: Vec<CardId> = g
        .stack
        .iter()
        .filter_map(|s| match s {
            StackItem::Trigger { source, .. } => Some(*source),
            _ => None,
        })
        .collect();
    assert_eq!(order, [visionaries[1], visionaries[2], visionaries[0]]);
}

/// CR 603.2d / 701.6 — Strict Proctor counters each ability whose controller
/// doesn't pay {2}: Panharmonicon's additional trigger is an ability of its
/// own, so {2} saves one Elvish Visionary draw and {4} both. Bug fix: one
/// payment covered every fire.
#[test]
fn cr_603_2d_strict_proctor_taxes_each_fire() {
    for (floated, draws) in [(0, 0), (2, 1), (4, 2)] {
        let mut g = two_player_game();
        main_phase(&mut g, 0);
        g.add_card_to_battlefield(1, catalog::strict_proctor());
        g.add_card_to_battlefield(0, catalog::panharmonicon());
        for _ in 0..3 {
            g.add_card_to_library(0, catalog::island());
        }
        let elf = g.add_card_to_hand(0, catalog::elvish_visionary());
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1 + floated);
        g.perform_action(GameAction::CastSpell { card_id: elf, target: None, additional_targets: vec![], mode: None, x_value: None })
            .expect("cast");
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.len(), draws, "{floated} floated");
    }
}

/// CR 603.2 — a land entering is a permanent entering: Strict Proctor counters
/// an unpaid landfall trigger. Bug fix: land drops were never taxed.
#[test]
fn cr_603_2_strict_proctor_taxes_landfall() {
    for (proctor, gained) in [(false, 1), (true, 0)] {
        let mut g = two_player_game();
        main_phase(&mut g, 0);
        if proctor {
            g.add_card_to_battlefield(1, catalog::strict_proctor());
        }
        g.add_card_to_battlefield(0, catalog::jaddi_offshoot());
        let land = g.add_card_to_hand(0, catalog::island());
        let life = g.players[0].life;
        g.perform_action(GameAction::PlayLand(land)).expect("land");
        drain_stack(&mut g);
        assert_eq!(g.players[0].life - life, gained);
    }
}

/// CR 603.6a / 603.4 — cards returned together enter as one event, so each
/// one's "if you control another Wizard" sees the others: both Journeymages
/// deal their 2. Bug fix: the condition was read as each arrived.
#[test]
fn cr_603_4_simultaneous_arrivals_satisfy_each_others_if() {
    for mass in [catalog::living_death(), catalog::rise_of_the_dark_realms()] {
        for mages in [1, 2] {
            let mut g = arrival_pod();
            for _ in 0..mages {
                g.add_card_to_graveyard(0, catalog::ghitu_journeymage());
            }
            let life = g.players[1].life;
            let spell = g.add_card_to_hand(0, mass.clone());
            cast_free(&mut g, spell, None);
            let dealt = if mages == 2 { 4 } else { 0 };
            assert_eq!(life - g.players[1].life, dealt, "{} with {mages}", mass.name);
        }
    }
}

/// CR 603.2d / 603.6a — a trigger doubler or suppressor that enters with a
/// permanent applies to it, whichever card the engine moves first.
#[test]
fn cr_603_2d_a_doubler_or_norn_entering_alongside_counts() {
    for (seat, beside, draws) in
        [(0, catalog::yarok_the_desecrated(), 2), (1, catalog::elesh_norn_mother_of_machines(), 0)]
    {
        for beside_first in [false, true] {
            let mut g = arrival_pod();
            for _ in 0..4 {
                g.add_card_to_library(0, catalog::island());
            }
            if beside_first {
                g.add_card_to_graveyard(seat, beside.clone());
            }
            g.add_card_to_graveyard(0, catalog::elvish_visionary());
            if !beside_first {
                g.add_card_to_graveyard(seat, beside.clone());
            }
            let ld = g.add_card_to_hand(0, catalog::living_death());
            cast_free(&mut g, ld, None);
            assert_eq!(g.players[0].hand.len(), draws, "{} first: {beside_first}", beside.name);
        }
    }
}

/// CR 614.12 / 614.13a — entry replacements don't see what enters at the same
/// time: a Clone returned with a bear has nothing to copy, a devourer can't eat
/// it, a Squad Captain doesn't count it. Whichever card the engine moves first.
#[test]
fn cr_614_12_entry_replacements_ignore_simultaneous_arrivals() {
    for bear_first in [false, true] {
        for (def, survives) in
            [(catalog::clone_card(), false), (catalog::skullmulcher(), true), (catalog::squad_captain(), true)]
        {
            let name = def.name;
            let mut g = arrival_pod();
            let mut cards = vec![def, catalog::grizzly_bears()];
            if bear_first {
                cards.reverse();
            }
            let mut ids: Vec<CardId> = cards.into_iter().map(|c| g.add_card_to_graveyard(0, c)).collect();
            if bear_first {
                ids.reverse();
            }
            g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true); 4]));
            let ld = g.add_card_to_hand(0, catalog::living_death());
            cast_free(&mut g, ld, None);
            assert!(g.battlefield_find(ids[1]).is_some(), "{name}: the bear is back");
            let body = g.battlefield_find(ids[0]);
            assert_eq!(body.is_some(), survives, "{name} {bear_first}");
            if let Some(c) = body {
                assert_eq!(c.counter_count(CounterType::PlusOnePlusOne), 0, "{name} {bear_first}");
            }
        }
    }
}

/// CR 614.12 — only an effect that already exists taps an entrant: an Imposing
/// Sovereign returned alongside does not, one already out does.
#[test]
fn cr_614_12_a_sovereign_returned_alongside_taps_nothing() {
    for already_out in [false, true] {
        let mut g = arrival_pod();
        if already_out {
            g.add_card_to_battlefield(1, catalog::imposing_sovereign());
        } else {
            g.add_card_to_graveyard(0, catalog::imposing_sovereign());
        }
        let (caster, bear_seat) = (0, if already_out { 0 } else { 1 });
        let bear = g.add_card_to_graveyard(bear_seat, catalog::grizzly_bears());
        let spell = if already_out { catalog::rise_of_the_dark_realms() } else { catalog::living_death() };
        let spell = g.add_card_to_hand(caster, spell);
        cast_free(&mut g, spell, None);
        assert_eq!(g.battlefield_find(bear).expect("back").tapped, already_out);
    }
}

/// CR 700.4 / 702.12b — one Wrath destroys everything at once, so a Treefolk
/// the Timber Protector makes indestructible survives though the Protector
/// dies, whichever the engine takes first.
#[test]
fn cr_702_12b_a_wrath_reads_indestructible_before_the_granter_dies() {
    for protector_first in [false, true] {
        let mut g = arrival_pod();
        let out = |g: &mut GameState, first: bool| {
            g.add_card_to_battlefield(1, if first { catalog::timber_protector() } else { catalog::dauntless_dourbark() })
        };
        let a = out(&mut g, protector_first);
        let b = out(&mut g, !protector_first);
        let (protector, dourbark) = if protector_first { (a, b) } else { (b, a) };
        let wrath = g.add_card_to_hand(0, catalog::wrath_of_god());
        cast_free(&mut g, wrath, None);
        assert!(g.battlefield_find(protector).is_none());
        assert!(g.battlefield_find(dourbark).is_some(), "protector first: {protector_first}");
    }
}

/// "If Kalitas dies at the same time as creatures your opponents control, those
/// creature cards will be exiled and you'll get that many Zombies" (ruling
/// 2016-01-22) — in a Wrath, a Living Death,
/// one state-based sweep and an "each player sacrifices" alike.
#[test]
fn cr_614_kalitas_replaces_the_deaths_he_shares() {
    for how in ["wrath", "living death", "damage", "edict", "all is dust", "barter"] {
        for kalitas_first in [false, true] {
            let mut g = arrival_pod();
            let (mut kalitas, mut bear) = (None, None);
            for turn in [kalitas_first, !kalitas_first] {
                if turn {
                    kalitas = Some(g.add_card_to_battlefield(0, catalog::kalitas_traitor_of_ghet()));
                } else {
                    bear = Some(g.add_card_to_battlefield(1, catalog::grizzly_bears()));
                }
            }
            let (kalitas, bear) = (kalitas.unwrap(), bear.unwrap());
            if how == "damage" {
                for id in [kalitas, bear] {
                    g.battlefield_find_mut(id).unwrap().damage = 10;
                }
                g.check_state_based_actions();
                drain_stack(&mut g);
            } else {
                let spell = match how {
                    "wrath" => catalog::wrath_of_god(),
                    "edict" => catalog::innocent_blood(),
                    "all is dust" => catalog::all_is_dust(),
                    "barter" => catalog::barter_in_blood(),
                    _ => catalog::living_death(),
                };
                let spell = g.add_card_to_hand(0, spell);
                cast_free(&mut g, spell, None);
            }
            assert!(g.battlefield_find(kalitas).is_none(), "{how}");
            assert!(g.exile.iter().any(|c| c.id == bear), "{how}, Kalitas first: {kalitas_first}");
            let zombies = g.battlefield.iter().filter(|c| c.is_token && c.controller == 0).count();
            assert_eq!(zombies, 1, "{how}, Kalitas first: {kalitas_first}");
        }
    }
}

/// CR 603.10a — "a creature dying at the same time as Teysa … that ability
/// triggers an additional time" (ruling 2019-01-25): the dying creature's own
/// trigger, a survivor's and a fellow victim's; two dead doublers add two. A
/// Hushbringer dying with them hushes all three (ruling 2019-10-04).
#[test]
fn cr_603_10a_a_doubler_or_hushbringer_dying_too_still_counts() {
    // (what dies besides the bear, life the watcher's controller gains a death)
    for (governors, fires) in [
        (vec![], 1),
        (vec![catalog::teysa_karlov()], 2),
        (vec![catalog::teysa_karlov(), catalog::drivnod_carnage_dominus()], 3),
        (vec![catalog::hushbringer()], 0),
    ] {
        for governors_first in [false, true] {
            let mut g = arrival_pod();
            for _ in 0..12 {
                g.add_card_to_library(0, catalog::island());
            }
            // Bastion of Remembrance: "whenever a creature you control dies,
            // each opponent loses 1 life and you gain 1 life."
            g.add_card_to_battlefield(0, catalog::bastion_of_remembrance());
            let add = |g: &mut GameState| {
                for d in &governors {
                    g.add_card_to_battlefield(0, d.clone());
                }
            };
            if governors_first {
                add(&mut g);
            }
            g.add_card_to_battlefield(0, catalog::doomed_dissenter());
            if !governors_first {
                add(&mut g);
            }
            let (life, deaths) = (g.players[0].life, 1 + governors.len());
            let wrath = g.add_card_to_hand(0, catalog::wrath_of_god());
            cast_free(&mut g, wrath, None);
            let zombies = g.battlefield.iter().filter(|c| c.is_token).count();
            assert_eq!(zombies, fires, "its own trigger; first: {governors_first}");
            assert_eq!(g.players[0].life - life, (deaths * fires) as i32, "the survivor's; first: {governors_first}");
        }
    }
}

/// A pod with `defs` out for seat 0 in the given order (reversed on request),
/// then Akroma's Vengeance: artifacts, creatures and enchantments go at once.
fn vengeance_over(defs: &[crabomination::card::CardDefinition], reversed: bool) -> (GameState, Vec<CardId>) {
    let mut g = arrival_pod();
    for _ in 0..8 {
        g.add_card_to_library(0, catalog::island());
    }
    let mut ids = vec![CardId(0); defs.len()];
    let mut order: Vec<usize> = (0..defs.len()).collect();
    if reversed {
        order.reverse();
    }
    for i in order {
        ids[i] = g.add_card_to_battlefield(0, defs[i].clone());
    }
    (g, ids)
}

fn sweep(g: &mut GameState) {
    let spell = g.add_card_to_hand(0, catalog::akromas_vengeance());
    cast_free(g, spell, None);
}

/// CR 603.10a — a granted dies ability works though its granter dies too.
/// "If a non-Human creature you control without a +1/+1 counter dies at the
/// same time as Mikaeus, [the] undying ability granted by Mikaeus triggers"
/// (ruling 2018-12-07); an attached Skullclamp destroyed with its host draws.
#[test]
fn cr_603_10a_a_granted_dies_ability_outlives_its_granter() {
    for reversed in [false, true] {
        let (mut g, ids) = vengeance_over(&[catalog::mikaeus_the_unhallowed(), catalog::grizzly_bears()], reversed);
        sweep(&mut g);
        assert!(g.battlefield_find(ids[0]).is_none(), "Mikaeus reversed: {reversed}");
        let bear = g.battlefield_find(ids[1]).unwrap_or_else(|| panic!("undying, reversed: {reversed}"));
        assert_eq!(bear.counter_count(CounterType::PlusOnePlusOne), 1);

        let (mut g, ids) = vengeance_over(&[catalog::skullclamp(), catalog::hill_giant()], reversed);
        g.battlefield_find_mut(ids[0]).unwrap().attached_to = Some(ids[1]);
        let hand = g.players[0].hand.len();
        sweep(&mut g);
        assert_eq!(g.players[0].hand.len(), hand + 2, "Skullclamp, reversed: {reversed}");

        let (mut g, ids) = vengeance_over(&[catalog::kayas_ghostform(), catalog::hill_giant()], reversed);
        g.battlefield_find_mut(ids[0]).unwrap().attached_to = Some(ids[1]);
        sweep(&mut g);
        assert!(g.battlefield_find(ids[1]).is_some(), "Kaya's Ghostform, reversed: {reversed}");
    }
}

/// CR 603.10a — a listener swept with what it watches hears it die, creature or
/// not (Moldervine Reclamation 2019-07-12, Luminous Broodmoth 2020-04-17,
/// Slimefoot 2021-03-19).
#[test]
fn cr_603_10a_listeners_swept_with_their_subjects_hear_them() {
    for reversed in [false, true] {
        let (mut g, _) = vengeance_over(
            &[catalog::moldervine_reclamation(), catalog::grizzly_bears(), catalog::hill_giant()],
            reversed,
        );
        let (life, hand) = (g.players[0].life, g.players[0].hand.len());
        sweep(&mut g);
        assert_eq!((g.players[0].life - life, g.players[0].hand.len() - hand), (2, 2), "reversed: {reversed}");

        let (mut g, ids) = vengeance_over(&[catalog::luminous_broodmoth(), catalog::grizzly_bears()], reversed);
        sweep(&mut g);
        assert!(g.battlefield_find(ids[1]).is_some() && g.battlefield_find(ids[0]).is_none(), "reversed: {reversed}");
    }
}

/// CR 614.12 — tokens created together don't see each other as they enter:
/// three copies of a Master Biomancer each get the original's counters, none
/// another copy's. A doubled Clone token copies what was already there.
#[test]
fn cr_614_12_tokens_created_together_ignore_each_other() {
    let mut g = arrival_pod();
    let original = g.add_card_to_battlefield(0, catalog::master_biomancer());
    let rite = g.add_card_to_hand(0, catalog::rite_of_replication());
    for c in crabomination::mana::Color::ALL {
        g.players[0].mana_pool.add(c, 9);
    }
    g.perform_action(GameAction::CastSpellKicked {
        card_id: rite,
        target: Some(Target::Permanent(original)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("kicked");
    drain_stack(&mut g);
    let grown: Vec<u32> =
        g.battlefield.iter().filter(|c| c.is_token).map(|c| c.counter_count(CounterType::PlusOnePlusOne)).collect();
    assert_eq!(grown, [2; 5]);
}

/// CR 614 / 603.10a — two that replace deaths, dying together, replace each
/// other's: opposing Kalitases under a Wrath, one sweep or an edict are both
/// exiled, and each makes a Zombie.
#[test]
fn cr_614_two_death_replacers_dying_together_replace_each_other() {
    for how in ["wrath", "damage", "edict"] {
        let mut g = arrival_pod();
        let pair = [0, 1].map(|seat| g.add_card_to_battlefield(seat, catalog::kalitas_traitor_of_ghet()));
        match how {
            "damage" => {
                for id in pair {
                    g.battlefield_find_mut(id).unwrap().damage = 10;
                }
                g.check_state_based_actions();
                drain_stack(&mut g);
            }
            _ => {
                let def = if how == "wrath" { catalog::wrath_of_god() } else { catalog::innocent_blood() };
                let spell = g.add_card_to_hand(0, def);
                cast_free(&mut g, spell, None);
            }
        }
        for id in pair {
            assert!(g.exile.iter().any(|c| c.id == id), "{how}");
        }
        for seat in [0, 1] {
            assert_eq!(g.battlefield.iter().filter(|c| c.is_token && c.controller == seat).count(), 1, "{how}");
        }
        // The event is over: a later death is an ordinary one.
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().damage = 10;
        g.check_state_based_actions();
        assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "{how}");
    }
}
