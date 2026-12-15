//! The eighty-fourth Commander run: the INCOMPLETE_CARDS OPEN rows at three
//! seats — taxes and equip costs whose permanent the engine picked (Chisei,
//! Demonmail Hauberk), casts offered during resolution rather than granted for
//! the turn (Kotis, the Fangkeeper; Transforming Flourish), and two missing
//! clauses (Spy Network, The Tale of Tamiyo IV).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, seat_bit};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer as A, ScriptedDecider};
use crabomination::effect::Effect;
use crabomination::game::effects::EffectContext;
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

fn in_exile(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

fn trigger_effect(def: &crabomination::card::CardDefinition) -> Effect {
    def.triggered_abilities[0].effect.clone()
}

/// Chisei: "sacrifice Chisei unless you remove a counter from a permanent you
/// control" — CR 118.3: the payer chooses which permanent pays. The engine used
/// to take the first permanent on the board carrying a counter. (The tax rides a
/// sorcery here so the UI seat's asks park and resume like a live game's.)
#[test]
fn chisei_removes_the_counter_from_the_permanent_its_controller_picks() {
    let mut g = main_phase();
    let first = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let second = g.add_card_to_battlefield(0, catalog::savannah_lions());
    g.battlefield_find_mut(first).unwrap().counters.insert(CounterType::PlusOnePlusOne, 2);
    g.battlefield_find_mut(second).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1);
    g.players[0].wants_ui = true;
    let tax = g.add_card_to_hand(0, CardDefinition {
        name: "Chisei's Tax",
        card_types: vec![CardType::Sorcery],
        effect: trigger_effect(&catalog::chisei_heart_of_oceans()),
        ..Default::default()
    });
    g.perform_action(GameAction::CastSpell { card_id: tax, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    g.resolve_top_of_stack().expect("resolve");
    for answer in [A::Bool(true), A::Cards(vec![second])] {
        assert!(g.pending_decision.is_some(), "asked");
        g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
    }
    assert_eq!(g.battlefield_find(second).unwrap().counter_count(CounterType::PlusOnePlusOne), 0, "the pick paid");
    assert_eq!(g.battlefield_find(first).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// CR 306.5b / 118.3 — a loyalty counter is a counter: Chisei's headless payer
/// may remove one when it is the only counter it has (the auto-pick refused
/// loyalty and sacrificed Chisei instead).
#[test]
fn chisei_can_be_kept_with_a_loyalty_counter() {
    let mut g = main_phase();
    let def = catalog::chisei_heart_of_oceans();
    let chisei = g.add_card_to_battlefield(0, def.clone());
    let walker = g.add_card_to_battlefield(0, catalog::calix_destinys_hand());
    g.battlefield_find_mut(walker).unwrap().counters.insert(CounterType::Loyalty, 4);
    g.decider = Box::new(ScriptedDecider::new([A::Bool(true)]));
    g.resolve_effect(&trigger_effect(&def), &EffectContext::for_trigger(chisei, 0, None, 0)).expect("resolves");
    assert!(g.battlefield_find(chisei).is_some(), "kept");
    assert_eq!(g.battlefield_find(walker).unwrap().counter_count(CounterType::Loyalty), 3);
}

/// Demonmail Hauberk's "Equip—Sacrifice a creature": the activating player
/// chooses the creature (CR 602.2b), not the engine's lowest-power pick.
#[test]
fn demonmail_hauberk_sacrifices_the_creature_its_controller_picks() {
    let mut g = main_phase();
    let hauberk = g.add_card_to_battlefield(0, catalog::demonmail_hauberk());
    let host = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let lions = g.add_card_to_battlefield(0, catalog::savannah_lions());
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([A::Cards(vec![bears])]));
    g.perform_action(GameAction::Equip { equipment: hauberk, target: host }).expect("equips");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none(), "the chosen Bears paid");
    assert!(g.battlefield_find(lions).is_some(), "the auto-pick's Lions stay");
    assert_eq!(g.battlefield_find(hauberk).unwrap().attached_to, Some(host));
}

/// Kotis, the Fangkeeper ruling (2025-04-04): the spells are cast while the
/// trigger resolves — not a permission for later — and only those with mana
/// value X or less.
#[test]
fn kotis_the_fangkeeper_casts_during_resolution() {
    let mut g = main_phase();
    stock_libraries(&mut g, 3);
    g.players[1].library.clear();
    let bears = g.add_card_to_library(1, catalog::grizzly_bears());
    let wurm = g.add_card_to_library(1, catalog::craw_wurm());
    let _forest = g.add_card_to_library(1, catalog::forest());
    let _tail = g.add_card_to_library(1, catalog::forest());
    let def = catalog::kotis_the_fangkeeper();
    let kotis = g.add_card_to_battlefield(0, def.clone());
    let mut ctx = EffectContext::for_trigger(kotis, 0, Some(Target::Player(1)), 0);
    ctx.event_amount = 3;
    g.resolve_effect(&trigger_effect(&def), &ctx).expect("resolves");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some_and(|c| c.controller == 0), "cast then and there");
    assert!(in_exile(&g, wurm), "mana value 6 > 3 stays exiled");
    assert!(
        g.exile.iter().find(|c| c.id == wurm).unwrap().may_play_until.is_none(),
        "no lingering permission"
    );
    assert_eq!(g.players[1].library.len(), 1, "exactly X cards exiled");
}

/// Transforming Flourish: "If that permanent is destroyed this way" — an
/// indestructible target exiles nothing from its controller's library.
#[test]
fn transforming_flourish_needs_the_destroy_to_happen() {
    let mut g = main_phase();
    let myr = g.add_card_to_battlefield(1, catalog::darksteel_myr());
    let _top = g.add_card_to_library(1, catalog::grizzly_bears());
    let def = catalog::transforming_flourish();
    g.resolve_effect(&def.effect, &EffectContext::for_spell(0, Some(Target::Permanent(myr)), 0, 0))
        .expect("resolves");
    assert!(g.battlefield_find(myr).is_some());
    assert_eq!(g.players[1].library.len(), 1, "nothing exiled");
}

/// Transforming Flourish ruling (2025-04-04): the destroyed permanent's
/// controller casts the exiled card during resolution, free.
#[test]
fn transforming_flourish_controller_casts_the_card_during_resolution() {
    let mut g = main_phase();
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let _land = g.add_card_to_library(1, catalog::forest());
    let wurm = g.add_card_to_library(1, catalog::craw_wurm());
    let def = catalog::transforming_flourish();
    g.resolve_effect(&def.effect, &EffectContext::for_spell(0, Some(Target::Permanent(bears)), 0, 0))
        .expect("resolves");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none());
    assert!(g.battlefield_find(wurm).is_some_and(|c| c.controller == 1), "its controller cast the Wurm");
}

/// Spy Network: "Look at target player's hand, the top card of that player's
/// library, …" — the top-card look was missing.
#[test]
fn spy_network_looks_at_the_top_of_the_targets_library() {
    let mut g = main_phase();
    let top = g.add_card_to_library(1, catalog::island());
    let next = g.add_card_to_library(1, catalog::forest());
    let def = catalog::spy_network();
    g.resolve_effect(&def.effect, &EffectContext::for_spell(0, Some(Target::Player(1)), 0, 0)).expect("resolves");
    let known = |id: CardId| g.players[1].library.iter().find(|c| c.id == id).unwrap().known_to & seat_bit(0) != 0;
    assert!(known(top), "the top card is seen");
    assert!(!known(next), "only the top card");
}

/// The Tale of Tamiyo IV: "Exile any number of target … cards from your
/// graveyard. Copy them." — the originals used to stay in the graveyard.
#[test]
fn tale_of_tamiyo_iv_exiles_the_originals() {
    let mut g = main_phase();
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    let def = catalog::the_tale_of_tamiyo();
    let saga = g.add_card_to_battlefield(0, def.clone());
    let iv = def.saga_chapters.iter().find(|(n, _)| *n == 4).unwrap().1.clone();
    g.resolve_effect(&iv, &EffectContext::for_trigger(saga, 0, Some(Target::Permanent(bolt)), 0)).expect("resolves");
    assert!(in_exile(&g, bolt), "the original is exiled");
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == bolt));
}

/// Kaya, Spirits' Justice — "creatures you control and/or creature cards in your
/// graveyard": a creature is scoped by its controller as it left, not its owner.
/// A stolen creature exiled triggers; your creature an opponent controls doesn't.
#[test]
fn kaya_spirits_justice_hears_exiles_from_under_your_control() {
    use crabomination::effect::Selector;
    let run = |owner: usize, controller: usize| {
        let mut g = main_phase();
        g.add_card_to_battlefield(0, catalog::kaya_spirits_justice());
        let token = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.battlefield_find_mut(token).unwrap().is_token = true;
        let victim = g.add_card_to_battlefield(owner, catalog::savannah_lions());
        g.battlefield_find_mut(victim).unwrap().controller = controller;
        let ctx = EffectContext::for_spell(0, None, 0, 0);
        let events = g.resolve_effect(&Effect::Exile { what: Selector::ExactObjects(vec![victim]) }, &ctx).expect("exiles");
        g.dispatch_triggers_for_events(&events);
        !g.stack.is_empty()
    };
    assert!(run(1, 0), "a creature you control, owned by an opponent");
    assert!(!run(0, 1), "your card under an opponent's control");
}

/// Quicksilver Fountain — "That land is an Island for as long as it has a flood
/// counter on it" (CR 611.2b): the effect is the trigger's, so it outlives the
/// Fountain, and ends with the counter.
#[test]
fn quicksilver_fountain_island_outlasts_the_fountain() {
    use crabomination::card::LandType;
    let mut g = main_phase();
    let def = catalog::quicksilver_fountain();
    let fountain = g.add_card_to_battlefield(0, def.clone());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.resolve_effect(&trigger_effect(&def), &EffectContext::for_trigger(fountain, 0, Some(Target::Permanent(land)), 0))
        .expect("resolves");
    let is = |g: &GameState, t| g.computed_permanent(land).unwrap().subtypes().land_types.contains(&t);
    assert!(is(&g, LandType::Island) && !is(&g, LandType::Forest), "an Island, no longer a Forest");
    let mut events = Vec::new();
    assert!(g.destroy_permanent(fountain, false, &mut events));
    assert!(is(&g, LandType::Island), "still an Island without the Fountain");
    g.battlefield_find_mut(land).unwrap().remove_counters(CounterType::Flood, 1);
    g.check_state_based_actions();
    assert!(is(&g, LandType::Forest), "the counter gone, a Forest again");
}

/// The Infamous Cruelclaw ruling (2024-07-26): the exiled card is cast while the
/// trigger resolves, by discarding a card rather than paying its mana cost — it
/// was a free cast good for the rest of the turn, no discard.
#[test]
fn infamous_cruelclaw_casts_now_by_discarding() {
    let mut g = main_phase();
    let wurm = g.add_card_to_library(0, catalog::craw_wurm());
    let pitched = g.add_card_to_hand(0, catalog::island());
    let def = catalog::the_infamous_cruelclaw();
    let claw = g.add_card_to_battlefield(0, def.clone());
    g.resolve_effect(&trigger_effect(&def), &EffectContext::for_trigger(claw, 0, Some(Target::Player(1)), 0))
        .expect("resolves");
    drain_stack(&mut g);
    assert!(g.battlefield_find(wurm).is_some(), "cast then and there");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == pitched), "a card was discarded to cast it");
}

/// With nothing to discard, Cruelclaw's card can't be cast and stays exiled.
#[test]
fn infamous_cruelclaw_needs_a_card_to_discard() {
    let mut g = main_phase();
    let wurm = g.add_card_to_library(0, catalog::craw_wurm());
    let def = catalog::the_infamous_cruelclaw();
    let claw = g.add_card_to_battlefield(0, def.clone());
    g.resolve_effect(&trigger_effect(&def), &EffectContext::for_trigger(claw, 0, Some(Target::Player(1)), 0))
        .expect("resolves");
    drain_stack(&mut g);
    assert!(in_exile(&g, wurm));
    assert!(g.exile.iter().find(|c| c.id == wurm).unwrap().may_play_until.is_none(), "no later cast");
}

/// CR 400.7 — Aerie Ouphes: "Sacrifice this creature: It deals damage equal to
/// its power" reads the sacrificed object's power (3), not the 2/2 persist
/// returned under the same id.
#[test]
fn aerie_ouphes_deals_its_last_known_power_after_persisting() {
    let mut g = main_phase();
    let ouphes = g.add_card_to_battlefield(0, catalog::aerie_ouphes());
    let wurm = g.add_card_to_battlefield(1, crabomination::card::CardDefinition {
        name: "Flier",
        card_types: vec![CardType::Creature],
        keywords: vec![crabomination::card::Keyword::Flying],
        power: 1,
        toughness: 3,
        ..Default::default()
    });
    g.perform_action(GameAction::ActivateAbility {
        card_id: ouphes,
        ability_index: 0,
        target: Some(Target::Permanent(wurm)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activates");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ouphes).is_some(), "persisted back");
    assert!(g.battlefield_find(wurm).is_none(), "3 damage killed the 1/3");
}
