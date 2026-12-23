//! `catalog::commander_text` — a Commander deck plays the printed text of a
//! card whose duel definition is frozen with the nets.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword, SelectionRequirement as R};
use crabomination::catalog::{self, commander_text, commander_text_rows};
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, multi_player_game, GameState};
use crabomination::mana::Color;

type Card = fn() -> CardDefinition;

fn printed(card: Card) -> CardDefinition {
    commander_text(&card()).unwrap_or_else(|| panic!("{} has no row", card().name))
}

fn pod() -> GameState {
    let mut g = multi_player_game(3);
    for seat in 0..3 {
        g.seat_commanders(seat, vec![catalog::isamaru_hound_of_konda()]);
        for _ in 0..8 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn ready(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn flood(g: &mut GameState) {
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 6);
    }
}

fn cast(g: &mut GameState, def: CardDefinition, targets: &[Target], mode: Option<usize>, x: Option<u32>) -> Option<CardId> {
    flood(g);
    let id = g.add_card_to_hand(0, def);
    g.priority.player_with_priority = 0;
    let action = GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode,
        x_value: x,
    };
    g.perform_action(action).ok()?;
    drain_stack(g);
    Some(id)
}

fn enters(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_hand(seat, def);
    let ctx = EffectContext::for_ability(id, seat, None);
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    let ev = g.resolve_effect(&Effect::Move { what: Selector::This, to }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    // A Commander game holds an arrival's trigger until this check.
    g.check_state_based_actions();
    drain_stack(g);
    id
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn until(g: &mut GameState, seat: usize, step: TurnStep) {
    for _ in 0..300 {
        if g.active_player_idx == seat && g.step == step && g.stack.is_empty() {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("never reached {step:?}");
}

fn attack(g: &mut GameState, attacker: CardId, target: AttackTarget) {
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target }])).unwrap();
    drain_stack(g);
}

/// The table is for frozen cards alone: anything else is fixed where it is defined.
#[test]
fn every_commander_text_corrects_a_frozen_card() {
    let frozen: std::collections::BTreeSet<&str> = crabomination::cube::all_cube_cards()
        .into_iter()
        .chain(crabomination::sos_mode::all_sos_cards())
        .chain(crabomination::demo::brg_combo_deck().iter().copied())
        .chain(crabomination::demo::goryos_vengeance_deck().iter().copied())
        .map(|f| f().name)
        .collect();
    let rows = commander_text_rows();
    assert!(rows.windows(2).all(|w| w[0].0 < w[1].0), "sorted, one row a card");
    let mut wrong = Vec::new();
    for (name, _) in rows {
        let Some(def) = crabomination_catalog::sets::all_factories::all_catalog_card_factories().map(|f| f()).find(|d| d.name == *name) else {
            wrong.push(format!("{name}: no such card"));
            continue;
        };
        if !frozen.contains(name) {
            wrong.push(format!("{name}: not in a frozen pool"));
        }
        let text = commander_text(&def).unwrap();
        if format!("{def:?}") == format!("{text:?}") {
            wrong.push(format!("{name}: changes nothing"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// CR 903 — the deck and the commander are corrected as they are seated; a duel's are not.
#[test]
fn a_seated_deck_plays_printed_text() {
    let mut g = multi_player_game(2);
    let id = g.add_card_to_library(0, catalog::null_rod());
    let other = g.add_card_to_library(1, catalog::null_rod());
    let lord = g.seat_commanders(0, vec![catalog::urza_chief_artificer()])[0];
    let library = |g: &GameState, s: usize, id| format!("{:?}", g.players[s].library.iter().find(|c| c.id == id).unwrap().definition);
    assert_ne!(library(&g, 0, id), library(&g, 1, other));
    let urza = g.players[0].command.iter().find(|c| c.id == lord).unwrap();
    assert_eq!(format!("{:?}", urza.definition.affinity_filter), format!("{:?}", printed(catalog::urza_chief_artificer).affinity_filter));
}

/// CR 400.7 — the delayed "exile it" is of the creature that came back, not of the card once it died.
#[test]
fn cr_400_7_a_borrowed_creature_that_died_stays_in_the_graveyard() {
    for (spell, targeted) in [(catalog::corpse_dance as Card, false), (catalog::goryos_vengeance, true)] {
        for dies in [false, true] {
            let mut g = pod();
            g.add_card_to_graveyard(0, catalog::llanowar_elves());
            let top = g.add_card_to_graveyard(0, catalog::isamaru_hound_of_konda());
            let targets = if targeted { vec![Target::Permanent(top)] } else { vec![] };
            cast(&mut g, printed(spell), &targets, None, None).unwrap();
            assert!(on_board(&g, top), "the top creature card came back");
            if dies {
                let ctx = EffectContext::for_ability(top, 1, Some(Target::Permanent(top)));
                g.resolve_effect(&Effect::Destroy { what: Selector::Target(0) }, &ctx).unwrap();
            }
            until(&mut g, 0, TurnStep::End);
            assert_eq!(g.exile.iter().any(|c| c.id == top), !dies, "{} dies: {dies}", spell().name);
        }
    }
}

/// CR 603.2 / Oracle: exactly the second creature spell brings Vengevine back.
#[test]
fn vengevine_hears_the_second_creature_spell_and_no_later_one() {
    let mut g = pod();
    cast(&mut g, catalog::grizzly_bears(), &[], None, None).unwrap();
    cast(&mut g, catalog::grizzly_bears(), &[], None, None).unwrap();
    let elemental = g.add_card_to_graveyard(0, printed(catalog::vengevine));
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(vec![crabomination::decision::DecisionAnswer::Bool(true); 4]));
    cast(&mut g, catalog::grizzly_bears(), &[], None, None).unwrap();
    assert!(!on_board(&g, elemental), "the third");
}

/// Repeal names a permanent of mana value X, no smaller one, and draws only if it resolves (CR 601.2c).
#[test]
fn repeal_targets_exactly_x() {
    for (x, ok) in [(1, false), (2, true), (3, false)] {
        let mut g = pod();
        let bears = ready(&mut g, 1, catalog::grizzly_bears());
        let done = cast(&mut g, printed(catalog::repeal), &[Target::Permanent(bears)], None, Some(x)).is_some();
        assert_eq!((done, on_board(&g, bears)), (ok, !ok), "X = {x}");
    }
}

/// "The player or planeswalker it's attacking" (Hellrider, Scorch Spitter), each attacker its own.
#[test]
fn an_attack_ping_follows_the_attacker() {
    for (def, count) in [(catalog::hellrider as Card, 2), (catalog::scorch_spitter, 1)] {
        let mut g = pod();
        let walker = ready(&mut g, 1, catalog::karn_the_great_creator());
        let before = g.battlefield_find(walker).unwrap().counter_count(CounterType::Loyalty);
        let source = ready(&mut g, 0, printed(def));
        attack(&mut g, source, AttackTarget::Planeswalker(walker));
        let after = g.battlefield_find(walker).unwrap().counter_count(CounterType::Loyalty);
        assert_eq!((before - after, g.players[1].life), (1, 20), "{} of {count}", def().name);
    }
}

/// CR 700.4 / 613 — anthems and counts reach whom they print.
#[test]
fn anthems_reach_whom_they_print() {
    let mut g = pod();
    ready(&mut g, 0, printed(catalog::goblin_king));
    let theirs = ready(&mut g, 1, catalog::mons_goblin_raiders());
    assert_eq!(g.computed_permanent(theirs).map(|c| c.power), Some(2), "every Goblin");
    let knight = ready(&mut g, 0, printed(catalog::kinsbaile_cavalier));
    assert!(g.permanent_has_keyword(knight, &Keyword::DoubleStrike), "itself a Knight");
    let reliquary = ready(&mut g, 0, printed(catalog::knight_of_the_reliquary));
    g.add_card_to_graveyard(0, catalog::forest());
    g.add_card_to_graveyard(1, catalog::forest());
    assert_eq!(g.computed_permanent(reliquary).map(|c| c.power), Some(3), "your graveyard only");
}

/// CR 120.3 — Umezawa's Jitte gets two counters for one combat damage event, a trampler's split included.
#[test]
fn the_jitte_counts_a_trampling_hit_once() {
    let mut g = pod();
    let jitte = ready(&mut g, 0, printed(catalog::umezawas_jitte));
    let mammoth = ready(&mut g, 0, catalog::war_mammoth());
    g.battlefield_find_mut(jitte).unwrap().attached_to = Some(mammoth);
    let blocker = ready(&mut g, 1, catalog::llanowar_elves());
    attack(&mut g, mammoth, AttackTarget::Player(1));
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, mammoth)])).unwrap();
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(jitte).unwrap().counter_count(CounterType::Charge), 2);
}

/// Corrupt's life is the damage dealt; Promise of Power's Demon is an X/X, not a 0/0 with counters.
#[test]
fn amounts_are_read_where_they_are_printed() {
    let mut g = pod();
    for _ in 0..3 {
        ready(&mut g, 0, catalog::swamp());
    }
    cast(&mut g, printed(catalog::corrupt), &[Target::Player(1)], None, None).unwrap();
    assert_eq!((g.players[0].life, g.players[1].life), (23, 17));
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::island());
    }
    cast(&mut g, printed(catalog::promise_of_power), &[], Some(1), None).unwrap();
    let demon = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(g.computed_permanent(demon).map(|c| (c.power, c.toughness)), Some((3, 3)));
    assert_eq!(g.battlefield_find(demon).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Consign to Memory: any triggered ability, a colorless spell; Bone Shredder: anyone's creature; Scrounger: the battlefield.
#[test]
fn corrected_targets_and_zones() {
    let mut g = pod();
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, printed(catalog::bone_shredder));
    assert!(!on_board(&g, mine), "a mandatory target, yours if it must be");
    let scrounger = g.add_card_to_graveyard(0, printed(catalog::scrapheap_scrounger));
    flood(&mut g);
    g.priority.player_with_priority = 0;
    let action = GameAction::ActivateAbility {
        card_id: scrounger,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.perform_action(action).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, scrounger));
    assert!(g.battlefield.iter().all(|c| g.evaluate_requirement_static(&R::Any, &Target::Permanent(c.id), 0, None)));
    let ring = g.add_card_to_hand(1, catalog::sol_ring());
    g.players[1].mana_pool.add_colorless(1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: ring, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    cast(&mut g, printed(catalog::consign_to_memory), &[Target::Permanent(ring)], Some(1), None).unwrap();
    assert!(!on_board(&g, ring), "a colorless spell");
}

/// CR 614.12 — "enters with" is no trigger: Baloth Prime is stunned as it arrives, a kicked Aether Figment a 3/3.
#[test]
fn cr_614_12_counters_come_with_the_permanent() {
    let mut g = pod();
    let prime = g.add_card_to_hand(0, printed(catalog::baloth_prime));
    let ctx = EffectContext::for_ability(prime, 0, None);
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    g.resolve_effect(&Effect::Move { what: Selector::This, to }, &ctx).unwrap();
    let c = g.battlefield_find(prime).unwrap();
    assert_eq!((c.tapped, c.counter_count(CounterType::Stun)), (true, 6), "before any trigger resolves");
    flood(&mut g);
    let figment = g.add_card_to_hand(0, printed(catalog::aether_figment));
    g.priority.player_with_priority = 0;
    let kicked = GameAction::CastSpellKicked { card_id: figment, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(kicked).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(figment).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// Every corrected creature, artifact and spell still works: cast (or put there) with its first legal targets.
#[test]
fn every_corrected_card_can_be_played() {
    for (name, _) in commander_text_rows() {
        let def = crabomination_catalog::sets::all_factories::all_catalog_card_factories()
            .map(|f| f())
            .find(|d| d.name == *name)
            .unwrap();
        let def = commander_text(&def).unwrap();
        let mut g = pod();
        for seat in 0..2 {
            for d in [catalog::grizzly_bears(), catalog::sol_ring(), catalog::hill_giant()] {
                ready(&mut g, seat, d);
            }
            g.add_card_to_graveyard(seat, catalog::isamaru_hound_of_konda());
        }
        if def.is_permanent() && !def.is_aura() {
            let id = enters(&mut g, 0, def);
            for _ in 0..60 {
                g.perform_action(GameAction::PassPriority).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            }
            assert!(g.players[0].is_alive() && g.find_card_anywhere(id).is_some(), "{name}");
        } else {
            let (target, more) = g.auto_targets_for_effect_all_slots(&def.effect, 0, None);
            let targets: Vec<Target> = target.into_iter().chain(more).collect();
            cast(&mut g, def, &targets, None, Some(2));
        }
    }
}

/// CR 701.6a — Remand returns only a spell it countered: an uncounterable one stays on the stack.
#[test]
fn cr_701_6a_remand_leaves_an_uncounterable_spell_alone() {
    for (spell, back) in [(catalog::grizzly_bears as Card, true), (catalog::carnage_tyrant, false)] {
        let mut g = pod();
        let id = g.add_card_to_hand(1, spell());
        for c in Color::ALL {
            g.players[1].mana_pool.add(c, 6);
        }
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        cast(&mut g, printed(catalog::remand), &[Target::Permanent(id)], None, None).unwrap();
        assert_eq!(g.players[1].hand.iter().any(|c| c.id == id), back, "{}", spell().name);
        assert_eq!(on_board(&g, id), !back);
    }
}
