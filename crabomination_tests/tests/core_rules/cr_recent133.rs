//! The eighty-third Commander run: INCOMPLETE_CARDS OPEN rows by seat count —
//! CR 610.3 exiles anchored to another permanent (Calix, Destiny's Hand), and
//! choices the engine used to make for the player (Desperate Gambit's source,
//! Harold and Bob's Forest).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer as A, ScriptedDecider};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn enchantment(name: &'static str) -> CardDefinition {
    CardDefinition { name, card_types: vec![CardType::Enchantment], ..Default::default() }
}

/// Destroys `id` and dispatches what that triggers.
fn destroy(g: &mut GameState, id: CardId) {
    let mut events = Vec::new();
    assert!(g.destroy_permanent(id, false, &mut events), "destroyed");
    g.dispatch_triggers_for_events(&events);
}

fn in_exile(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

/// Calix at 4 loyalty with seat 1's Grizzly Bears, seat 0's enchantment (the
/// only legal anchor) and seat 1's enchantment; activates the −3 at the Bears.
fn calix_exiles_bears() -> (GameState, CardId, CardId, CardId, CardId) {
    let mut g = main_phase();
    let calix = g.add_card_to_battlefield(0, catalog::calix_destinys_hand());
    g.battlefield_find_mut(calix).unwrap().counters.insert(CounterType::Loyalty, 4);
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let anchor = g.add_card_to_battlefield(0, enchantment("Anchor"));
    let theirs = g.add_card_to_battlefield(1, enchantment("Theirs"));
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: calix,
        ability_index: 1,
        target: Some(Target::Permanent(bears)),
        x_value: None,
    })
    .expect("−3 with two targets");
    (g, calix, bears, anchor, theirs)
}

/// CR 610.3 — Calix's −3 exiles "until target enchantment you control leaves
/// the battlefield": the return waits on that enchantment, not on Calix (the
/// row read "until Calix leaves").
#[test]
fn cr_610_3_calix_exiles_until_the_target_enchantment_leaves() {
    let (mut g, calix, bears, anchor, theirs) = calix_exiles_bears();
    drain_stack(&mut g);
    assert!(in_exile(&g, bears), "the Bears are exiled");
    destroy(&mut g, calix);
    destroy(&mut g, theirs);
    assert!(in_exile(&g, bears), "neither Calix nor another enchantment frees them");
    destroy(&mut g, anchor);
    assert!(g.battlefield_find(bears).is_some_and(|c| c.controller == 1), "back under their owner");
}

/// Calix ruling (2020-01-24): if the target enchantment leaves before the −3
/// resolves, the permanent you don't control isn't exiled.
#[test]
fn cr_610_3_calix_exiles_nothing_once_the_anchor_is_gone() {
    let (mut g, _calix, bears, anchor, _) = calix_exiles_bears();
    destroy(&mut g, anchor);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some(), "no anchor, no exile");
}

/// Desperate Gambit: "Choose a source you control" — the caster's pick, not
/// the engine's biggest creature. The flip's outcome lands on the 1/1 either
/// way; the 5/5 is untouched.
#[test]
fn desperate_gambit_flips_for_the_source_its_caster_chooses() {
    let mut g = main_phase();
    let big = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let small = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let gambit = g.add_card_to_hand(0, catalog::desperate_gambit());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.decider = Box::new(ScriptedDecider::new([A::Cards(vec![small])]));
    g.perform_action(GameAction::CastSpell {
        card_id: gambit,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    // Each source deals 2 to seat 1: the pick's hit is doubled or prevented.
    let hit = |g: &mut GameState, src: CardId| {
        use crabomination::effect::{Effect, Selector, Value};
        let before = g.players[1].life;
        let ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, Some(Target::Player(1)));
        g.resolve_effect(&Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(2) }, &ctx)
            .expect("deals");
        before - g.players[1].life
    };
    assert_eq!(hit(&mut g, big), 2, "the biggest creature was not picked for the player");
    assert!(matches!(hit(&mut g, small), 0 | 4), "the chosen source carries the flip's result");
}

/// Harold and Bob ruling (2024-03-08): "You'll choose which Forest you control
/// it will enchant as it returns" — the pick was the engine's first Forest.
#[test]
fn harold_and_bob_returns_onto_the_forest_its_controller_chooses() {
    let mut g = main_phase();
    let hb = g.add_card_to_battlefield(0, catalog::harold_and_bob_first_numens());
    let _first = g.add_card_to_battlefield(0, catalog::forest());
    let second = g.add_card_to_battlefield(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([A::Cards(vec![second])]));
    destroy(&mut g, hb); // dies
    drain_stack(&mut g);
    let aura = g.battlefield_find(hb).expect("returned as an Aura");
    assert_eq!(aura.attached_to, Some(second), "on the chosen Forest");
}

fn cast(g: &mut GameState, seat: usize, id: CardId, target: Option<Target>) -> Result<(), GameError> {
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })
        .map(|_| ())
}

/// Autumn's Veil (2010-08-15 rulings): after it resolves, a blue spell can't
/// counter its caster's spells — Counterspell resolves and does nothing.
#[test]
fn autumns_veil_spells_cant_be_countered_by_blue_spells() {
    let mut g = main_phase();
    let veil = g.add_card_to_hand(0, catalog::autumns_veil());
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 3);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, 0, veil, None).expect("Veil");
    drain_stack(&mut g);
    cast(&mut g, 0, bears, None).expect("Bears");
    let counter = g.add_card_to_hand(1, catalog::counterspell());
    g.players[1].mana_pool.add(Color::Blue, 2);
    cast(&mut g, 1, counter, Some(Target::Permanent(bears))).expect("Counterspell can still target it");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some(), "a blue spell can't counter it");
}

/// Autumn's Veil: "creatures you control can't be the targets of blue or
/// black spells this turn" — anyone's spells, its caster's own included;
/// spells of other colours still can.
#[test]
fn autumns_veil_creatures_cant_be_targeted_by_blue_or_black_spells() {
    let mut g = main_phase();
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let veil = g.add_card_to_hand(0, catalog::autumns_veil());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast(&mut g, 0, veil, None).expect("Veil");
    drain_stack(&mut g);
    let blade = g.add_card_to_hand(1, catalog::doom_blade());
    g.players[1].mana_pool.add(Color::Black, 1);
    g.players[1].mana_pool.add_colorless(1);
    assert!(cast(&mut g, 1, blade, Some(Target::Permanent(bears))).is_err(), "a black spell can't target it");
    let unsummon = g.add_card_to_hand(0, catalog::unsummon());
    g.players[0].mana_pool.add(Color::Blue, 1);
    assert!(cast(&mut g, 0, unsummon, Some(Target::Permanent(bears))).is_err(), "nor its controller's blue spell");
    let shock = g.add_card_to_hand(1, catalog::shock());
    g.players[1].mana_pool.add(Color::Red, 1);
    cast(&mut g, 1, shock, Some(Target::Permanent(bears))).expect("a red spell still can");
}

/// Confusion in the Ranks: the entering permanent's controller chooses the
/// permanent to exchange with — not the engine's highest mana value.
#[test]
fn confusion_in_the_ranks_the_entering_permanents_controller_picks() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::confusion_in_the_ranks());
    let their_bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let mine = g.add_card_to_hand(0, catalog::savannah_lions());
    g.players[0].mana_pool.add(Color::White, 1);
    g.decider = Box::new(ScriptedDecider::new([A::Target(Target::Permanent(their_bears))]));
    cast(&mut g, 0, mine, None).expect("Lions");
    drain_stack(&mut g);
    let ctl = |id: CardId| g.battlefield_find(id).map(|c| c.controller);
    assert_eq!((ctl(their_bears), ctl(mine), ctl(angel)), (Some(0), Some(1), Some(1)), "swapped with the pick");
}

/// Nissa, Worldwaker −7: "Search your library for any number of basic land
/// cards … Those lands become 4/4 Elemental creatures" — every basic found
/// (the cap was 5), and only those lands (it animated every land you control).
#[test]
fn nissa_worldwaker_minus_seven_animates_only_the_searched_lands() {
    let mut g = main_phase();
    let nissa = g.add_card_to_battlefield(0, catalog::nissa_worldwaker());
    g.battlefield_find_mut(nissa).unwrap().counters.insert(CounterType::Loyalty, 7);
    let old = g.add_card_to_battlefield(0, catalog::forest());
    let found: Vec<CardId> = (0..6).map(|_| g.add_card_to_library(0, catalog::forest())).collect();
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: nissa, ability_index: 2, target: None, x_value: None })
        .expect("−7");
    drain_stack(&mut g);
    let creature =
        |g: &GameState, id: CardId| g.computed_permanent(id).is_some_and(|cp| cp.card_types().contains(&CardType::Creature));
    assert!(found.iter().all(|&id| creature(&g, id)), "all six searched basics are 4/4s");
    assert!(!creature(&g, old), "the Forest already in play stays a land");
}

/// Breath of Fury (2005 ruling: the Aura moves to "a creature you control"):
/// the controller picks the new host — the engine took the first creature.
#[test]
fn breath_of_fury_moves_to_the_creature_its_controller_chooses() {
    use crabomination::effect::Effect;
    use crabomination::game::effects::EffectContext;
    let mut g = main_phase();
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let _wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let lions = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let breath = g.add_card_to_battlefield(0, catalog::breath_of_fury());
    g.battlefield_find_mut(breath).unwrap().attached_to = Some(bears);
    g.decider = Box::new(ScriptedDecider::new([A::Cards(vec![lions])]));
    g.resolve_effect(&Effect::SacrificeEnchantedForExtraCombat, &EffectContext::for_ability(breath, 0, None))
        .expect("resolves");
    assert!(g.battlefield_find(bears).is_none(), "the old host was sacrificed");
    assert_eq!(g.battlefield_find(breath).and_then(|c| c.attached_to), Some(lions), "on the chosen creature");
}

/// CR 601.2d — Avacyn's Judgment divides 2 damage (each target takes at least
/// 1), or the madness X: the cap was a fixed 2 slots, so X = 4 still reached two.
#[test]
fn cr_601_2d_avacyns_judgment_caps_its_targets_at_the_amount_divided() {
    let e = catalog::avacyns_judgment().effect;
    assert!(!e.slot_past_x_cap(1, 0) && e.slot_past_x_cap(2, 0), "two targets for the printed 2");
    assert!(!e.slot_past_x_cap(3, 4) && e.slot_past_x_cap(4, 4), "four for a madness X of 4");
}

/// Nine Lives (2020-06-23 ruling): "If damage that a source would deal to you
/// can't be prevented, you still put an incarnation counter on Nine Lives" —
/// the damage is dealt and the counter is added (both were skipped).
#[test]
fn nine_lives_counts_damage_that_cant_be_prevented() {
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = main_phase();
    let cat = g.add_card_to_battlefield(0, catalog::nine_lives());
    let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx = EffectContext::for_ability(src, 1, Some(Target::Player(0)));
    let hit = Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(3) };
    g.resolve_effect(&hit, &ctx).expect("prevented");
    let counters = |g: &GameState| g.battlefield_find(cat).map_or(0, |c| c.counter_count(CounterType::Incarnation));
    assert_eq!((g.players[0].life, counters(&g)), (20, 1), "prevented, one counter");
    g.resolve_effect(&Effect::DamageCantBePreventedThisTurn, &ctx).expect("lock");
    g.resolve_effect(&hit, &ctx).expect("dealt");
    assert_eq!((g.players[0].life, counters(&g)), (17, 2), "dealt, and still a counter");
}

/// Djinn of Wishes: "You may play that card … If you don't, exile it." A
/// revealed land was played without asking; declined, it is exiled.
#[test]
fn djinn_of_wishes_a_revealed_land_is_a_may() {
    for play in [false, true] {
        let mut g = main_phase();
        let djinn = g.add_card_to_battlefield(0, catalog::djinn_of_wishes());
        g.battlefield_find_mut(djinn).unwrap().counters.insert(CounterType::Wish, 3);
        let forest = g.add_card_to_library(0, catalog::forest());
        g.players[0].mana_pool.add(Color::Blue, 2);
        g.players[0].mana_pool.add_colorless(2);
        g.decider = Box::new(ScriptedDecider::new([A::Cards(if play { vec![forest] } else { vec![] })]));
        g.perform_action(GameAction::ActivateAbility {
            card_id: djinn,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("wish");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(forest).is_some(), play, "played only when chosen");
        assert_eq!(in_exile(&g, forest), !play, "exiled when declined");
    }
}

/// Cryoshatter: "When enchanted creature becomes tapped …, destroy it" is the
/// Aura's trigger, controlled by the Aura's controller — it rode the host as a
/// granted ability, so the host's controller controlled it.
#[test]
fn cryoshatter_its_trigger_is_the_auras_controllers() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let mut g = main_phase();
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::cryoshatter());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bears);
    let events = g
        .resolve_effect(&Effect::Tap { what: Selector::Target(0) }, &EffectContext::for_ability(aura, 0, Some(Target::Permanent(bears))))
        .expect("taps");
    g.dispatch_triggers_for_events(&events);
    assert!(
        g.stack.iter().any(|si| matches!(si, crabomination::game::types::StackItem::Trigger { controller: 0, .. })),
        "seat 0 controls the trigger"
    );
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none(), "destroyed");
}
