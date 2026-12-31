//! CR 613.1d — what a permanent *is* is its current type line, not its printed
//! one: a creature under Song of the Dryads is a land, an artifact under March
//! of the Machines a creature, a bear under Leyline of Singularity legendary.
//! Each test is one reader that asked the printed line.

use crabomination::card::{CardDefinition, CardId, LandType};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn table(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.step = TurnStep::PreCombatMain;
    for seat in 0..n {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g
}

fn put(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

/// `id` under a Song of the Dryads: a Forest land and nothing else.
fn sing(g: &mut GameState, id: CardId) {
    let song = put(g, 0, catalog::song_of_the_dryads());
    g.battlefield_find_mut(song).unwrap().attached_to = Some(id);
    let now = g.computed_permanent(id).unwrap();
    assert!(now.subtypes().land_types.contains(&LandType::Forest) && now.subtypes().creature_types.is_empty());
}

fn resolve(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
    let ev = g.resolve_effect(effect, &EffectContext::for_ability(source, seat, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn enters(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_graveyard(seat, def);
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    resolve(g, &Effect::Move { what: Selector::This, to }, id, seat);
    id
}

/// "Lands you control don't untap" holds a creature that is a land now.
#[test]
fn cr_613_1d_an_untap_lock_on_lands_holds_what_is_a_land_now() {
    let mut g = table(2);
    let bear = put(&mut g, 1, catalog::grizzly_bears());
    let free = put(&mut g, 1, catalog::llanowar_elves());
    sing(&mut g, bear);
    for id in [bear, free] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    resolve(&mut g, &Effect::LandsDontUntapNextUntapStep { who: Selector::You }, free, 1);
    while !(g.active_player_idx == 1 && g.step == TurnStep::Upkeep) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.battlefield_find(bear).unwrap().tapped && !g.battlefield_find(free).unwrap().tapped);
}

/// Lavinia, Azorius Renegade — "the number of lands that player controls".
#[test]
fn cr_613_1d_lavinia_counts_a_creature_that_is_a_land() {
    let mut g = table(2);
    put(&mut g, 1, catalog::lavinia_azorius_renegade());
    let bear = put(&mut g, 0, catalog::grizzly_bears());
    let ring = g.add_card_to_hand(0, catalog::sol_ring());
    let cast = |g: &GameState| {
        let mut g = g.clone();
        g.players[0].mana_pool.add(Color::Green, 1);
        g.perform_action(GameAction::CastSpell { card_id: ring, target: None, additional_targets: vec![], mode: None, x_value: None })
            .is_ok()
    };
    assert!(!cast(&g), "no lands");
    sing(&mut g, bear);
    assert!(cast(&g), "one land");
}

/// Storage Matrix — the type chosen is matched against current types.
#[test]
fn cr_613_1d_storage_matrix_untaps_what_is_a_land_now() {
    let mut g = table(2);
    put(&mut g, 0, catalog::storage_matrix());
    let bear = put(&mut g, 1, catalog::grizzly_bears());
    let forest = put(&mut g, 1, catalog::forest());
    sing(&mut g, bear);
    for id in [bear, forest] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    while !(g.active_player_idx == 1 && g.step == TurnStep::Upkeep) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!([bear, forest].iter().all(|id| !g.battlefield_find(*id).unwrap().tapped));
}

/// Aboleth Spawn copies the entry trigger of an artifact that enters as a creature.
#[test]
fn cr_613_1d_aboleth_spawn_sees_an_artifact_creature_by_effect() {
    let mut g = table(2);
    put(&mut g, 0, catalog::aboleth_spawn());
    let before = g.players[0].hand.len();
    enters(&mut g, 1, catalog::ichor_wellspring());
    assert_eq!(g.players[0].hand.len(), before, "no creature entered");
    put(&mut g, 0, catalog::march_of_the_machines());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    enters(&mut g, 1, catalog::ichor_wellspring());
    assert_eq!(g.players[0].hand.len(), before + 1);
}

/// Robaran Mercenaries borrows from every legendary creature, however it became one.
#[test]
fn cr_205_4a_robaran_mercenaries_reads_a_granted_supertype() {
    let mut g = table(2);
    let band = put(&mut g, 0, catalog::robaran_mercenaries());
    put(&mut g, 0, catalog::llanowar_elves());
    let tap = |g: &GameState| {
        let mut g = g.clone();
        g.perform_action(GameAction::ActivateAbility {
            card_id: band,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .is_ok()
    };
    assert!(!tap(&g));
    put(&mut g, 1, catalog::leyline_of_singularity());
    assert!(tap(&g), "the Elves are legendary");
}

/// Sharkey locks the abilities of lands, creatures under Ashaya among them.
#[test]
fn cr_613_1d_sharkey_locks_creatures_that_are_lands() {
    let mut g = table(2);
    put(&mut g, 1, catalog::sharkey_tyrant_of_the_shire());
    let tim = put(&mut g, 0, catalog::prodigal_sorcerer());
    let ping = |g: &GameState| {
        let mut g = g.clone();
        g.perform_action(GameAction::ActivateAbility {
            card_id: tim,
            ability_index: 0,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .is_ok()
    };
    assert!(ping(&g));
    put(&mut g, 0, catalog::ashaya_soul_of_the_wild());
    assert!(!ping(&g), "it is a Forest land now");
}

/// Dungrove Elder counts Forests; under Life and Limb a Saproling is one.
#[test]
fn cr_613_1d_a_forest_count_takes_in_saprolings_under_life_and_limb() {
    let mut g = table(2);
    let elder = put(&mut g, 0, catalog::dungrove_elder());
    put(&mut g, 0, catalog::forest());
    let saproling = crabomination::card::TokenDefinition {
        name: "Saproling".into(),
        power: 1,
        toughness: 1,
        card_types: vec![crabomination::card::CardType::Creature],
        colors: vec![Color::Green],
        subtypes: crabomination::card::Subtypes {
            creature_types: vec![crabomination::card::CreatureType::Saproling],
            ..Default::default()
        },
        ..Default::default()
    };
    let mint = Effect::CreateToken { who: PlayerRef::You, count: Value::Const(2), definition: std::sync::Arc::new(saproling) };
    resolve(&mut g, &mint, elder, 0);
    assert_eq!(g.computed_permanent(elder).unwrap().power, 1);
    put(&mut g, 0, catalog::life_and_limb());
    assert_eq!(g.computed_permanent(elder).unwrap().power, 3);
}

/// Nicol Bolas, Dragon-God's −8 spares who controls a legendary creature by effect.
#[test]
fn cr_205_4a_a_granted_supertype_saves_from_nicol_bolas() {
    for (leyline, alive) in [(false, false), (true, true)] {
        let mut g = table(2);
        let bolas = put(&mut g, 0, catalog::nicol_bolas_dragon_god());
        put(&mut g, 1, catalog::grizzly_bears());
        if leyline {
            put(&mut g, 0, catalog::leyline_of_singularity());
        }
        resolve(&mut g, &Effect::EachOpponentWithoutLegendaryLoses, bolas, 0);
        assert_eq!(g.players[1].is_alive(), alive);
    }
}

/// Livonya Silone — legendary landwalk by a land that is legendary by effect.
#[test]
fn cr_205_4a_legendary_landwalk_reads_a_granted_supertype() {
    let mut g = table(2);
    let livonya = put(&mut g, 0, catalog::livonya_silone());
    let wall = put(&mut g, 1, catalog::wall_of_stone());
    let forest = put(&mut g, 1, catalog::forest());
    let blocks = |g: &GameState| {
        let mut g = g.clone();
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: livonya, target: AttackTarget::Player(1) }]))
            .unwrap();
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareBlockers(vec![(wall, livonya)])).is_ok()
    };
    assert!(blocks(&g));
    let clutches = put(&mut g, 1, catalog::in_bolass_clutches());
    g.battlefield_find_mut(clutches).unwrap().attached_to = Some(forest);
    assert!(!blocks(&g));
}

/// Crackling Doom — "the greatest power among creatures that player controls", Equipment included.
#[test]
fn cr_613_4c_the_greatest_power_to_sacrifice_is_the_computed_one() {
    let mut g = table(2);
    let armed = put(&mut g, 1, catalog::grizzly_bears());
    let giant = put(&mut g, 1, catalog::hill_giant());
    let axe = put(&mut g, 1, catalog::bonesplitter());
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(armed);
    let doom = catalog::crackling_doom();
    let source = g.add_card_to_graveyard(0, doom.clone());
    resolve(&mut g, &doom.effect, source, 0);
    assert!(g.battlefield_find(armed).is_none() && g.battlefield_find(giant).is_some());
}

/// CR 702.73a — a Mutavault awake is every creature type, a Rogue among them.
#[test]
fn cr_702_73a_an_animated_mutavault_is_an_outlaw() {
    let mut g = table(2);
    let vault = put(&mut g, 0, catalog::mutavault());
    let outlaw = |g: &GameState| {
        g.evaluate_requirement_static(&crabomination::card::SelectionRequirement::IsOutlaw, &Target::Permanent(vault), 0, None)
    };
    assert!(!outlaw(&g));
    g.players[0].mana_pool.add(Color::Green, 1);
    let animate = GameAction::ActivateAbility {
        card_id: vault,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    g.perform_action(animate).unwrap();
    drain_stack(&mut g);
    assert!(outlaw(&g));
}

/// CR 603.3d — "this ability triggers only once each turn" holds for a trigger an Aura lends (Well Rested), and for one an effect
/// grants the object itself.
#[test]
fn cr_603_3d_a_lent_trigger_keeps_its_once_each_turn() {
    use crabomination::card::{EventKind, EventScope, EventSpec, TriggeredAbility};
    use crabomination::effect::Duration;
    let mut g = table(2);
    let bear = put(&mut g, 0, catalog::grizzly_bears());
    let aura = put(&mut g, 0, catalog::well_rested());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    let mut gains = EventSpec::new(EventKind::Tapped, EventScope::SelfSource);
    gains.once_per_turn = true;
    let lend = Effect::GrantTriggeredAbility {
        what: Selector::This,
        trigger: Box::new(TriggeredAbility { event: gains, effect: Effect::GainLife { who: Selector::You, amount: Value::Const(5) } }),
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &lend, bear, 0);
    for _ in 0..3 {
        resolve(&mut g, &Effect::Tap { what: Selector::This }, bear, 0);
        resolve(&mut g, &Effect::Untap { what: Selector::This, up_to: None }, bear, 0);
    }
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 2);
    assert_eq!(g.players[0].life, 20 + 2 + 5);
}

/// CR 115.2 — "target card from a graveyard" never reaches the battlefield.
#[test]
fn cr_115_2_a_graveyard_card_target_is_in_a_graveyard() {
    let mut wrong = vec![];
    for def in [
        catalog::lorehold_battlemage(),
        catalog::lorehold_conservator(),
        catalog::lorehold_tomescholar(),
        catalog::lorehold_pyrostriker(),
        catalog::lorehold_soulchanter(),
        catalog::lorehold_stoneweaver(),
        catalog::lorehold_grave_crusader(),
        catalog::lorehold_memoirist(),
        catalog::lorehold_warden_v2(),
        catalog::lorehold_ironbacked_archivist(),
        catalog::lorehold_bonereader_b57(),
        catalog::lorehold_relic_keeper_b131(),
        catalog::lorehold_battlescholar(),
        catalog::territorial_kavu(),
        catalog::restless_cottage(),
    ] {
        let abilities = def.triggered_abilities.iter().map(|t| &t.effect).chain(def.activated_abilities.iter().map(|a| &a.effect));
        let exiles = |e: &Effect| {
            e.any_nested(&|e| matches!(e, Effect::Exile { .. } | Effect::Move { to: ZoneDest::Exile, .. }))
        };
        let effect = abilities
            .flat_map(|e| if let Effect::ChooseMode(m) = e { m.clone() } else { vec![e.clone()] })
            .find(|e| exiles(e))
            .unwrap_or_else(|| panic!("{} exiles nothing", def.name));
        let mut g = two_player_game();
        let src = g.add_card_to_battlefield(0, def.clone());
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let dead = g.add_card_to_graveyard(1, catalog::craw_wurm());
        let filter = effect.target_filter_for_slot_in_mode(0, None).unwrap();
        let aim = |t: CardId| g.evaluate_requirement_static(filter, &Target::Permanent(t), 0, Some(src));
        if aim(bear) || !aim(dead) {
            wrong.push(def.name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
