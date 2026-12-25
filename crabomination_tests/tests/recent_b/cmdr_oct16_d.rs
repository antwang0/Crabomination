//! Commander: the 2026-10-16 rescan's short-text gaps (`decks::cmdr_oct16_d`).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

fn pod(n: usize) -> GameState {
    let mut g = multi_player_game(n);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn ready(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn activate(g: &mut GameState, id: CardId, target: Option<Target>) -> Result<(), GameError> {
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target, additional_targets: vec![], x_value: None, mode: None })?;
    drain_stack(g);
    Ok(())
}

/// CR 603.8 — Skeleton Ship's "when you control no Islands" is a state
/// trigger: it goes the moment the last Island leaves, not at upkeep.
#[test]
fn skeleton_ship_dies_with_its_last_island() {
    let mut g = pod(2);
    let island = g.add_card_to_battlefield(0, catalog::island());
    let ship = ready(&mut g, 0, catalog::skeleton_ship());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    activate(&mut g, ship, Some(Target::Permanent(bears))).expect("ping");
    assert_eq!(g.battlefield_find(bears).unwrap().counter_count(CounterType::MinusOneMinusOne), 1);
    let destroy = crabomination::effect::Effect::Destroy {
        what: crabomination::effect::Selector::EachPermanent(crabomination::card::SelectionRequirement::Land),
    };
    let ctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
    let evs = g.resolve_effect(&destroy, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(island).is_none());
    assert!(g.battlefield_find(ship).is_none());
}

/// Apprentice Sorcerer pings only on its controller's turn before attackers;
/// Zuran Spellcaster any time.
#[test]
fn apprentice_sorcerer_pings_only_before_your_attack() {
    let mut g = pod(2);
    let app = ready(&mut g, 0, catalog::apprentice_sorcerer());
    let zur = ready(&mut g, 0, catalog::zuran_spellcaster());
    g.step = TurnStep::DeclareBlockers;
    assert!(activate(&mut g, app, Some(Target::Player(1))).is_err(), "after attackers");
    activate(&mut g, zur, Some(Target::Player(1))).expect("Zuran any time");
    g.step = TurnStep::PreCombatMain;
    activate(&mut g, app, Some(Target::Player(1))).expect("main phase, your turn");
    assert_eq!(g.players[1].life, 18);
}

/// Soul Barrier: an opponent who won't (or can't) pay {2} takes 2.
#[test]
fn soul_barrier_taxes_opposing_creature_spells() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::soul_barrier());
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
}

/// Tranquilize taps and stuns for three untaps.
#[test]
fn tranquilize_taps_and_stuns() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let t = g.add_card_to_hand(0, catalog::tranquilize());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSpell { card_id: t, target: Some(Target::Permanent(angel)), additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    drain_stack(&mut g);
    let a = g.battlefield_find(angel).unwrap();
    assert!(a.tapped);
    assert_eq!(a.counter_count(CounterType::Stun), 3);
}

/// Wargling's ferocious attack gives the team trample only beside a 4-power
/// creature.
#[test]
fn wargling_tramples_the_team_when_ferocious() {
    for (big, trample) in [(true, true), (false, false)] {
        let mut g = pod(2);
        let w = ready(&mut g, 0, catalog::wargling());
        let other = ready(&mut g, 0, if big { catalog::craw_wurm() } else { catalog::grizzly_bears() });
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: w, target: AttackTarget::Player(1) }])).expect("attack");
        drain_stack(&mut g);
        assert_eq!(g.computed_permanent(other).unwrap().keywords().contains(&Keyword::Trample), trample);
    }
}

/// Phantasmagorian: an opponent may discard three to counter it; from the
/// graveyard, discarding three returns it to hand.
#[test]
fn phantasmagorian_can_be_countered_by_a_discard_and_recurs() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::lightning_bolt());
    }
    let p = g.add_card_to_hand(0, catalog::phantasmagorian());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false), DecisionAnswer::Bool(true)]));
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell { card_id: p, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == p), "countered");
    assert!(g.players[1].hand.is_empty(), "the opponent paid three cards");
    for _ in 0..3 {
        g.add_card_to_hand(0, catalog::lightning_bolt());
    }
    activate(&mut g, p, None).expect("discard three");
    assert!(g.players[0].hand.iter().any(|c| c.id == p));
}

/// Soul Spike's alternative cost exiles two black cards from hand.
#[test]
fn soul_spike_pitches_two_black_cards() {
    let mut g = pod(2);
    let spike = g.add_card_to_hand(0, catalog::soul_spike());
    let a = g.add_card_to_hand(0, catalog::dark_ritual());
    let b = g.add_card_to_hand(0, catalog::dark_ritual());
    g.perform_action(GameAction::CastSpellAlternative { card_id: spike, pitch_card: Some(a), target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None })
        .expect("pitch cast");
    drain_stack(&mut g);
    assert_eq!((g.players[1].life, g.players[0].life), (16, 24));
    assert!(g.exile.iter().any(|c| c.id == a) && g.exile.iter().any(|c| c.id == b));
}

/// Ebon Stronghold sacrifices for {B}{B}.
#[test]
fn ebon_stronghold_sacrifices_for_two_black() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::ebon_stronghold());
    g.perform_action(GameAction::ActivateAbility { card_id: land, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None })
        .expect("sac");
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 2);
    assert!(g.battlefield_find(land).is_none());
}

fn cast(g: &mut GameState, id: CardId, target: Option<Target>) {
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 10);
    }
    g.players[0].mana_pool.add_colorless(10);
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    drain_stack(g);
}

/// Valor of the Worthy leaves a Spirit behind when the enchanted creature
/// leaves; Squire's Devotion's bonus is on the host, its Vampire on the board.
#[test]
fn valor_of_the_worthy_leaves_a_spirit() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let valor = g.add_card_to_hand(0, catalog::valor_of_the_worthy());
    cast(&mut g, valor, Some(Target::Permanent(bears)));
    assert_eq!(g.computed_permanent(bears).unwrap().power, 3);
    let kill = crabomination::effect::Effect::Destroy {
        what: crabomination::effect::Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature),
    };
    let evs = g.resolve_effect(&kill, &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Spirit"));
}

/// Nurturing Presence's granted trigger pumps the host when another creature
/// of yours enters (its own Spirit token included).
#[test]
fn nurturing_presence_pumps_on_each_entry() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let np = g.add_card_to_hand(0, catalog::nurturing_presence());
    cast(&mut g, np, Some(Target::Permanent(bears)));
    let elf = g.add_card_to_hand(0, catalog::llanowar_elves());
    cast(&mut g, elf, None);
    assert!(g.computed_permanent(bears).unwrap().power >= 3, "the elf's entry pumped it");
}

/// Palazzo Archers shoot a flier attacking their controller.
#[test]
fn palazzo_archers_shoot_an_attacking_flier() {
    let mut g = pod(2);
    let archers = ready(&mut g, 1, catalog::palazzo_archers());
    let bird = ready(&mut g, 0, catalog::birds_of_paradise());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bird, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bird).is_none());
    assert!(g.battlefield_find(archers).is_some());
}

/// Arbalest Elite shoots a blocker for 3 and then skips its next untap.
#[test]
fn arbalest_elite_shoots_and_stays_tapped() {
    let mut g = pod(2);
    let elite = ready(&mut g, 1, catalog::arbalest_elite());
    let wurm = ready(&mut g, 0, catalog::hill_giant());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wurm, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(&mut g);
    g.players[1].mana_pool.add(Color::White, 3);
    g.priority.player_with_priority = 1;
    activate(&mut g, elite, Some(Target::Permanent(wurm))).expect("shoot");
    assert!(g.battlefield_find(wurm).is_none(), "3 to the 3/3");
    assert!(g.battlefield_find(elite).unwrap().skip_next_untap);
}

/// Arni gets +X/+0 from an entering creature's power.
#[test]
fn arni_grows_with_each_entry() {
    let mut g = pod(2);
    let arni = ready(&mut g, 0, catalog::arni_renowned_champion());
    let wurm = g.add_card_to_hand(0, catalog::craw_wurm());
    cast(&mut g, wurm, None);
    assert_eq!(g.computed_permanent(arni).unwrap().power, 7);
}

/// Sima Yi's power counts Swamps; its toughness stays 4.
#[test]
fn sima_yi_counts_swamps_for_power_only() {
    let mut g = pod(2);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::swamp());
    }
    let s = ready(&mut g, 0, catalog::sima_yi_wei_field_marshal());
    let cp = g.computed_permanent(s).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 4));
}

/// Intimidator Initiate: a red spell lets you pay {1} so a creature can't block.
#[test]
fn intimidator_initiate_stops_a_blocker_on_a_red_spell() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::intimidator_initiate());
    let wall = ready(&mut g, 1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, bolt, Some(Target::Player(1)));
    assert!(g.computed_permanent(wall).unwrap().keywords().contains(&Keyword::CantBlock));
}

/// Wrath of Marit Lage taps red creatures and keeps them tapped.
#[test]
fn wrath_of_marit_lage_locks_red_creatures() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let goblin = ready(&mut g, 1, catalog::raging_goblin());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let w = g.add_card_to_hand(0, catalog::wrath_of_marit_lage());
    cast(&mut g, w, None);
    assert!(g.battlefield_find(goblin).unwrap().tapped);
    assert!(!g.battlefield_find(bears).unwrap().tapped, "green, untouched");
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    assert!(g.battlefield_find(goblin).unwrap().tapped, "doesn't untap");
}

fn step_to(g: &mut GameState, seat: usize, step: TurnStep) {
    for _ in 0..200 {
        if g.active_player_idx == seat && g.step == step {
            return;
        }
        let evs = g.advance_step(Vec::new()).unwrap();
        g.dispatch_triggers_for_events(&evs);
        drain_stack(g);
    }
    panic!("never reached seat {seat} {step:?}");
}

/// Bullseye's activated "sacrifice an artifact or discard a nonland card" is
/// two abilities; the discard one takes a nonland card and shoots for 2.
#[test]
fn bullseye_shoots_for_a_discarded_card() {
    let mut g = pod(2);
    let b = ready(&mut g, 0, catalog::bullseye_death_dealer());
    g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility { card_id: b, ability_index: 1, target: Some(Target::Player(1)), additional_targets: vec![], x_value: None, mode: None })
        .expect("discard to shoot");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
    assert!(g.players[0].hand.is_empty());
}

/// Gallia returns from the graveyard tapped with a counter, exiling another
/// creature card.
#[test]
fn gallia_returns_tapped_with_a_counter() {
    let mut g = pod(2);
    let gallia = g.add_card_to_graveyard(0, catalog::gallia_tragic_host());
    let fuel = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(4);
    activate(&mut g, gallia, None).expect("return");
    let c = g.battlefield_find(gallia).expect("back");
    assert!(c.tapped);
    assert_eq!(c.counter_count(CounterType::PlusOnePlusOne), 1);
    assert!(g.exile.iter().any(|c| c.id == fuel));
}

/// Ritual of the Machine sacrifices a creature to steal a nonblack one.
#[test]
fn ritual_of_the_machine_steals_a_nonblack_creature() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::llanowar_elves());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let r = g.add_card_to_hand(0, catalog::ritual_of_the_machine());
    cast(&mut g, r, Some(Target::Permanent(angel)));
    assert_eq!(g.battlefield_find(angel).unwrap().controller, 0);
}

/// Nefarox attacking alone: exalted from the Servant pumps it, and the
/// defending player — not a bystander — sacrifices a creature.
#[test]
fn nefarox_alone_makes_the_defender_sacrifice() {
    let mut g = pod(3);
    let nef = ready(&mut g, 0, catalog::nefarox_overlord_of_grixis());
    ready(&mut g, 0, catalog::servant_of_nefarox());
    let victim = ready(&mut g, 1, catalog::grizzly_bears());
    let bystander = ready(&mut g, 2, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: nef, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(victim).is_none());
    assert!(g.battlefield_find(bystander).is_some());
    assert_eq!(g.computed_permanent(nef).unwrap().power, 7, "two exalted instances");
}

/// Vraska, Scheming Gorgon's −10: a creature that damages an opponent makes
/// that player lose.
#[test]
fn vraska_ultimate_makes_damage_lethal() {
    let mut g = pod(3);
    stock_libraries(&mut g, 5);
    let v = ready(&mut g, 0, catalog::vraska_scheming_gorgon());
    g.battlefield.iter_mut().find(|c| c.id == v).unwrap().counters.insert(CounterType::Loyalty, 10);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: v, ability_index: 2, target: None, x_value: None }).expect("ult");
    drain_stack(&mut g);
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bears, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    while g.step != TurnStep::EndCombat {
        let evs = g.advance_step(Vec::new()).unwrap();
        g.dispatch_triggers_for_events(&evs);
        drain_stack(&mut g);
    }
    assert!(g.players[1].eliminated, "dealt damage → lost");
    assert!(!g.players[2].eliminated);
}

/// Embereth Paladin's adamant: three red mana spent → a +1/+1 counter.
#[test]
fn embereth_paladin_adamant_counter() {
    for (red, counter) in [(4, 1), (1, 0)] {
        let mut g = pod(2);
        let p = g.add_card_to_hand(0, catalog::embereth_paladin());
        g.players[0].mana_pool.add(Color::Red, red);
        g.players[0].mana_pool.add_colorless(4 - red);
        g.perform_action(GameAction::CastSpell { card_id: p, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("cast");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(p).unwrap().counter_count(CounterType::PlusOnePlusOne), counter);
    }
}

/// Joust pumps a Knight before the fight: the 2/2 Askari fights as a 4/3 and
/// survives the 2/2 it kills.
#[test]
fn joust_pumps_a_knight_then_fights() {
    let mut g = pod(2);
    let askari = ready(&mut g, 0, catalog::blazing_blade_askari());
    let giant = ready(&mut g, 1, catalog::grizzly_bears());
    let j = g.add_card_to_hand(0, catalog::joust());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastSpell { card_id: j, target: Some(Target::Permanent(askari)), additional_targets: vec![Target::Permanent(giant)], mode: None, x_value: None })
        .expect("joust");
    drain_stack(&mut g);
    assert!(g.battlefield_find(giant).is_none());
    assert!(g.battlefield_find(askari).is_some(), "a 4/3 takes 2");
}

/// Fleetwheel Cruiser is a creature the turn it enters, without crewing.
#[test]
fn fleetwheel_cruiser_animates_on_entry() {
    use crabomination::card::CardType;
    let mut g = pod(2);
    let c = g.add_card_to_hand(0, catalog::fleetwheel_cruiser());
    cast(&mut g, c, None);
    assert!(g.computed_permanent(c).unwrap().card_types().contains(&CardType::Creature));
}

/// Renegade Wheelsmith becoming tapped (crewing here) stops a blocker.
#[test]
fn renegade_wheelsmith_tapping_stops_a_blocker() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let ws = ready(&mut g, 0, catalog::renegade_wheelsmith());
    let wall = ready(&mut g, 1, catalog::grizzly_bears());
    let tap = crabomination::effect::Effect::Tap { what: crabomination::effect::Selector::EachPermanent(crabomination::card::SelectionRequirement::HasName("Renegade Wheelsmith".into())) };
    let evs = g.resolve_effect(&tap, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(ws).unwrap().tapped);
    assert!(g.computed_permanent(wall).unwrap().keywords().contains(&Keyword::CantBlock));
}

/// Doc Ock, Evil Inventor turns a noncreature artifact into an 8/8 Robot
/// Villain at the beginning of combat, and it stays one.
#[test]
fn doc_ock_makes_an_eight_eight_robot() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    ready(&mut g, 0, catalog::doc_ock_evil_inventor());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    g.step = TurnStep::PreCombatMain;
    let evs = g.advance_step(Vec::new()).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let cp = g.computed_permanent(ring).unwrap();
    assert_eq!((cp.power, cp.toughness), (8, 8));
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.computed_permanent(ring).unwrap().power, 8, "no duration");
}

/// Doc Ock, Sinister Scientist is 8/8 with eight cards in the graveyard.
#[test]
fn doc_ock_sinister_scientist_grows_with_the_graveyard() {
    let mut g = pod(2);
    let d = ready(&mut g, 0, catalog::doc_ock_sinister_scientist());
    assert_eq!(g.computed_permanent(d).unwrap().power, 4);
    for _ in 0..8 {
        g.add_card_to_graveyard(0, catalog::lightning_bolt());
    }
    let cp = g.computed_permanent(d).unwrap();
    assert_eq!((cp.power, cp.toughness), (8, 8));
}

/// Grasping Tentacles mills the opponent and takes an artifact from the pile.
#[test]
fn grasping_tentacles_takes_a_milled_artifact() {
    let mut g = pod(2);
    let ring = g.add_card_to_library(1, catalog::sol_ring());
    stock_libraries(&mut g, 10);
    let t = g.add_card_to_hand(0, catalog::grasping_tentacles());
    cast(&mut g, t, Some(Target::Player(1)));
    assert_eq!(g.battlefield_find(ring).map(|c| c.controller), Some(0));
}

/// Mabel strips three counters off another creature.
#[test]
fn mabel_removes_three_counters() {
    let mut g = pod(2);
    let big = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == big).unwrap().counters.insert(CounterType::PlusOnePlusOne, 4);
    let m = g.add_card_to_hand(0, catalog::mabel_bitter_recluse());
    cast(&mut g, m, None);
    assert_eq!(g.battlefield_find(big).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Bug fix (2026-12-02): Mabel removes counters, never the prepared
/// designation (CR 723), which the engine keeps in the counter map.
#[test]
fn mabel_leaves_the_prepared_designation() {
    let mut g = pod(2);
    let prep = ready(&mut g, 1, catalog::abigale_poet_laureate());
    let c = g.battlefield.iter_mut().find(|c| c.id == prep).unwrap();
    c.counters.insert(CounterType::Prepared, 1);
    c.counters.insert(CounterType::PlusOnePlusOne, 1);
    let m = g.add_card_to_hand(0, catalog::mabel_bitter_recluse());
    cast(&mut g, m, None);
    let c = g.battlefield_find(prep).unwrap();
    assert_eq!(c.counter_count(CounterType::PlusOnePlusOne), 0, "the real counter goes");
    assert_eq!(c.counter_count(CounterType::Prepared), 1, "prepared is not a counter");
}

/// CR 702.193 — Marvel Boy counts a power-up activation (and the creature
/// that entered before it) as a +1/+1 counter each; another seat's power-up
/// doesn't count.
#[test]
fn cr_702_193_marvel_boy_grows_on_your_power_up() {
    let mut g = pod(2);
    let mb = ready(&mut g, 0, catalog::marvel_boy_noh_varr());
    let brawler = g.add_card_to_hand(0, catalog::brave_brawler());
    cast(&mut g, brawler, None);
    assert_eq!(g.battlefield_find(mb).unwrap().counter_count(CounterType::PlusOnePlusOne), 1, "the Brawler entered");
    g.players[0].mana_pool.add(Color::White, 5);
    activate(&mut g, brawler, None).expect("power-up");
    assert_eq!(g.battlefield_find(mb).unwrap().counter_count(CounterType::PlusOnePlusOne), 2, "and powered up");
    assert_eq!(g.battlefield_find(brawler).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// Raise the Draugr's second mode needs two cards sharing a creature type —
/// read off the graveyard cards' printed types (bug fix: the cross-slot
/// check only knew battlefield permanents and rejected two Bears).
#[test]
fn raise_the_draugr_returns_two_sharing_a_type() {
    let mut g = pod(2);
    let a = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let b = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let elf = g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let r = g.add_card_to_hand(0, catalog::raise_the_draugr());
    g.players[0].mana_pool.add(Color::Black, 2);
    assert!(g
        .perform_action(GameAction::CastSpell { card_id: r, target: Some(Target::Permanent(a)), additional_targets: vec![Target::Permanent(elf)], mode: Some(1), x_value: None })
        .is_err(), "a Bear and an Elf share no type");
    g.perform_action(GameAction::CastSpell { card_id: r, target: Some(Target::Permanent(a)), additional_targets: vec![Target::Permanent(b)], mode: Some(1), x_value: None })
        .expect("two Bears");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == a) && g.players[0].hand.iter().any(|c| c.id == b));
}

/// Qarsi High Priest sacrifices another creature to manifest.
#[test]
fn qarsi_high_priest_manifests_off_a_sacrifice() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let q = ready(&mut g, 0, catalog::qarsi_high_priest());
    ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Black, 2);
    activate(&mut g, q, None).expect("manifest");
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.face_down));
}

/// Overwhelming Splendor: the cursed player's creatures are vanilla 1/1s and
/// the player can't activate a non-mana ability, but can still tap for mana.
#[test]
fn overwhelming_splendor_shrinks_and_locks_the_cursed_player() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let ship = ready(&mut g, 1, catalog::skeleton_ship());
    let island = g.add_card_to_battlefield(1, catalog::island());
    let s = g.add_card_to_hand(0, catalog::overwhelming_splendor());
    cast(&mut g, s, Some(Target::Player(1)));
    let cp = g.computed_permanent(angel).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1));
    assert!(!cp.keywords().contains(&Keyword::Flying));
    g.priority.player_with_priority = 1;
    assert!(activate(&mut g, ship, Some(Target::Permanent(angel))).is_err(), "a non-mana ability is locked");
    activate(&mut g, island, None).expect("mana abilities stay open");
}

/// Demonic Pact never repeats a mode: four upkeeps, four different modes.
#[test]
fn demonic_pact_picks_each_mode_once() {
    let mut g = pod(2);
    stock_libraries(&mut g, 20);
    ready(&mut g, 0, catalog::demonic_pact());
    for _ in 0..3 {
        step_to(&mut g, 1, TurnStep::PreCombatMain);
        step_to(&mut g, 0, TurnStep::PreCombatMain);
    }
    assert!(!g.players[0].eliminated, "three upkeeps, the loss not yet forced");
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    step_to(&mut g, 0, TurnStep::PreCombatMain);
    assert!(g.players[0].eliminated, "the fourth upkeep has only the loss left");
}

/// CR 702.80a — Spinerock Tyrant gives the single-target spell it copies
/// wither, so a Bolt leaves -1/-1 counters instead of marked damage.
#[test]
fn spinerock_tyrant_gives_the_spell_wither() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::spinerock_tyrant());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let tough = crabomination::effect::Effect::PumpPT {
        what: crabomination::effect::Selector::EachPermanent(crabomination::card::SelectionRequirement::HasName("Craw Wurm".into())),
        power: crabomination::card::Value::ZERO,
        toughness: crabomination::card::Value::Const(10),
        duration: crabomination::effect::Duration::EndOfTurn,
    };
    g.resolve_effect(&tough, &crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0)).unwrap();
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, bolt, Some(Target::Permanent(wurm)));
    let w = g.battlefield_find(wurm).expect("a 6/14 survives");
    assert_eq!(w.counter_count(CounterType::MinusOneMinusOne), 6, "both Bolts' damage lands as counters");
    assert_eq!(w.damage, 0);
}

/// Fin Fang Foom copies an artifact-targeting spell and grows by two; Smashing
/// Success's destroyed artifact leaves a Treasure.
#[test]
fn fin_fang_foom_copies_artifact_removal() {
    let mut g = pod(2);
    let foom = ready(&mut g, 0, catalog::fin_fang_foom());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let ss = g.add_card_to_hand(0, catalog::smashing_success());
    cast(&mut g, ss, Some(Target::Permanent(ring)));
    assert!(g.battlefield_find(ring).is_none());
    assert_eq!(g.battlefield_find(foom).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"));
}

/// CR 702.11d — Mondo Gecko becomes one color and gains hexproof from it.
#[test]
fn mondo_gecko_becomes_a_color_with_hexproof_from_it() {
    let mut g = pod(2);
    let gecko = ready(&mut g, 0, catalog::mondo_gecko());
    g.add_card_to_hand(0, catalog::island());
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, gecko, None).expect("activate");
    let cp = g.computed_permanent(gecko).unwrap();
    let cs: Vec<Color> = cp.colors.iter().collect();
    assert_eq!(cs.len(), 1);
    let c = cs[0];
    assert!(cp.keywords().contains(&Keyword::HexproofFromColor(c)));
    assert!(g.players[0].hand.is_empty(), "the discard was paid");
}

/// CR 101.2 — Dragonlord's Prerogative can't be countered when a Dragon card
/// was revealed as it was cast, and can be otherwise.
#[test]
fn dragonlords_prerogative_is_uncounterable_with_a_dragon() {
    use crabomination::game::types::StackItem;
    let uncounterable = |g: &GameState| {
        g.stack.iter().any(|s| matches!(s, StackItem::Spell { card, uncounterable: true, .. } if card.definition.name == "Dragonlord's Prerogative"))
    };
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let p = g.add_card_to_hand(0, catalog::dragonlords_prerogative());
    g.players[0].mana_pool.add(Color::Blue, 6);
    g.perform_action(GameAction::CastSpell { card_id: p, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    assert!(!uncounterable(&g), "no Dragon: counterable");
    drain_stack(&mut g);

    g.add_card_to_hand(0, catalog::broodmate_dragon());
    let p2 = g.add_card_to_hand(0, catalog::dragonlords_prerogative());
    g.players[0].mana_pool.add(Color::Blue, 6);
    let h = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell { card_id: p2, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("cast");
    assert!(uncounterable(&g), "a revealed Dragon card makes it uncounterable");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), h - 1 + 4);
}

/// CR 615 — Hyperion prevents all but 1 of the damage to its controller and
/// to Heroes they control, not to other creatures.
#[test]
fn hyperion_prevents_all_but_one() {
    let mut g = pod(2);
    let hyp = ready(&mut g, 0, catalog::hyperion_supreme_hero());
    let bucky = ready(&mut g, 0, catalog::bucky_barnes_eager_ally());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let hit = crabomination::effect::Effect::DealDamage { to: crabomination::effect::Selector::Target(0), amount: crabomination::card::Value::Const(5) };
    for t in [Target::Player(0), Target::Permanent(bucky), Target::Permanent(bears)] {
        let ctx = crabomination::game::effects::EffectContext::for_spell(1, Some(t), 0, 0);
        g.resolve_effect(&hit, &ctx).unwrap();
    }
    g.check_state_based_actions();
    assert_eq!(g.players[0].life, 19);
    assert_eq!(g.battlefield_find(bucky).unwrap().damage, 1, "a Hero takes 1");
    assert!(g.battlefield_find(bears).is_none(), "a non-Hero takes all 5");
    assert!(g.battlefield_find(hyp).is_some());
}

/// Juvenile Mist Dragon taps one creature per opponent; they skip the next
/// untap.
#[test]
fn juvenile_mist_dragon_taps_one_per_opponent() {
    let mut g = pod(3);
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 2, catalog::grizzly_bears());
    let d = g.add_card_to_hand(0, catalog::juvenile_mist_dragon());
    cast(&mut g, d, None);
    for id in [a, b] {
        let c = g.battlefield_find(id).unwrap();
        assert!(c.tapped && c.skip_next_untap, "{id:?} tapped={} skip={}", c.tapped, c.skip_next_untap);
    }
}

/// Oceanus Dragon taps and goads; Doctor Spectrum's counter mode skips itself.
#[test]
fn oceanus_goads_and_spectrum_counters_other_heroes() {
    let mut g = pod(2);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let o = g.add_card_to_hand(0, catalog::oceanus_dragon());
    cast(&mut g, o, Some(Target::Permanent(bears)));
    let c = g.battlefield_find(bears).unwrap();
    assert!(c.tapped && c.goaded_by.contains(&0));

    let bucky = ready(&mut g, 0, catalog::bucky_barnes_eager_ally());
    let s = g.add_card_to_hand(0, catalog::doctor_spectrum());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    cast(&mut g, s, None);
    assert_eq!(g.battlefield_find(bucky).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.battlefield_find(s).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
}

/// Wondrous Revival returns Hero creature cards only.
#[test]
fn wondrous_revival_returns_heroes() {
    let mut g = pod(2);
    let bucky = g.add_card_to_graveyard(0, catalog::bucky_barnes_eager_ally());
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let r = g.add_card_to_hand(0, catalog::wondrous_revival());
    cast(&mut g, r, Some(Target::Permanent(bucky)));
    assert!(g.battlefield_find(bucky).is_some());
    assert!(g.battlefield_find(bears).is_none());
}

fn attack(g: &mut GameState, attacker: CardId) {
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(g);
}

/// CR 509.1b / 205.1b — Kargan Intimidator's Coward mode makes the blocker a
/// Coward (its old types gone), and Cowards can't block Warriors.
#[test]
fn kargan_intimidator_makes_a_coward_that_cant_block() {
    let mut g = pod(2);
    let k = ready(&mut g, 0, catalog::kargan_intimidator());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    activate(&mut g, k, None).expect("activate");
    let cp = g.computed_permanent(bears).unwrap();
    assert_eq!(cp.subtypes().creature_types, vec![crabomination::card::CreatureType::Coward]);
    attack(&mut g, k);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(bears, k)])).is_err(), "a Coward can't block a Warrior");
}

/// Kargan Intimidator's modes can't repeat within a turn: the second {1}
/// can't pick the pump again.
#[test]
fn kargan_intimidator_modes_dont_repeat() {
    let mut g = pod(2);
    let k = ready(&mut g, 0, catalog::kargan_intimidator());
    g.players[0].mana_pool.add_colorless(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(0), DecisionAnswer::Mode(0)]));
    activate(&mut g, k, None).expect("pump");
    activate(&mut g, k, None).expect("again");
    assert_eq!(g.computed_permanent(k).unwrap().power, 4, "only one +1/+1");
}

/// CR 700.2a — "choose one that hasn't been chosen this turn" is chosen as the
/// ability is activated: on the stack it is already the Coward mode aimed at
/// the Bears, and the mode is spent even if the ability never resolves.
#[test]
fn cr_700_2a_kargan_chooses_its_mode_and_target_on_activation() {
    let mut g = pod(2);
    let k = ready(&mut g, 0, catalog::kargan_intimidator());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1), DecisionAnswer::Mode(0)]));
    g.perform_action(GameAction::ActivateAbility { card_id: k, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None })
        .expect("activate");
    let Some(types::StackItem::Trigger { effect, target, .. }) = g.stack.last() else { panic!("ability on the stack") };
    assert!(!matches!(**effect, crabomination::effect::Effect::ChooseUnchosenModeThisTurn { .. }), "mode chosen on the stack");
    assert_eq!(*target, Some(Target::Permanent(bears)));
    g.stack.pop();
    // The countered Coward mode stays chosen: the menu is now pump / trample,
    // and `Mode(0)` is the pump.
    activate(&mut g, k, None).expect("again");
    assert_eq!(g.computed_permanent(k).unwrap().power, 4, "the pump, not a second Coward");
}

/// CR 700.2a — a prompting seat (every pod seat) submits Kargan's mode with
/// its activation: the stack holds that mode at its target, and the spent
/// mode is refused for the rest of the turn.
#[test]
fn cr_700_2a_a_prompting_seat_submits_kargans_mode_on_activation() {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    let k = ready(&mut g, 0, catalog::kargan_intimidator());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(2);
    let act = |mode, target| GameAction::ActivateAbility { card_id: k, ability_index: 0, target, additional_targets: vec![], x_value: None, mode: Some(mode) };
    g.perform_action(act(1, Some(Target::Permanent(bears)))).expect("the Coward mode");
    let Some(types::StackItem::Trigger { effect, target, .. }) = g.stack.last() else { panic!("ability on the stack") };
    assert!(!matches!(**effect, crabomination::effect::Effect::ChooseUnchosenModeThisTurn { .. }));
    assert_eq!(*target, Some(Target::Permanent(bears)));
    assert!(g.perform_action(act(1, Some(Target::Permanent(bears)))).is_err(), "Coward is spent this turn");
}

/// Boldwyr Intimidator makes a creature a Warrior; Obsidian Battle-Axe jumps
/// onto a Warrior that enters under your control.
#[test]
fn battle_axe_follows_warriors() {
    let mut g = pod(2);
    let axe = ready(&mut g, 0, catalog::obsidian_battle_axe());
    let kargan = g.add_card_to_hand(0, catalog::kargan_intimidator());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, kargan, None);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(kargan));
    let cp = g.computed_permanent(kargan).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 2));
    assert!(cp.keywords().contains(&Keyword::Haste));
}

/// CR 702.83 — Zarda grants exalted to each other Hero: two Heroes besides the
/// attacker make a lone attacker +2/+2 (Zarda herself has none).
#[test]
fn zarda_gives_other_heroes_exalted() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::zarda_the_power_princess());
    let coulson = ready(&mut g, 0, catalog::agent_phil_coulson());
    ready(&mut g, 0, catalog::hyperion_supreme_hero());
    attack(&mut g, coulson);
    let cp = g.computed_permanent(coulson).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4), "Coulson's own exalted and Hyperion's");
}

/// Nick Fury: a lone attacker draws, then a small creature joins tapped,
/// attacking and indestructible.
#[test]
fn nick_fury_drops_in_a_small_attacker() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    ready(&mut g, 0, catalog::nick_fury_spymaster());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let elf = g.add_card_to_hand(0, catalog::llanowar_elves());
    g.add_card_to_hand(0, catalog::craw_wurm());
    attack(&mut g, bears);
    let e = g.battlefield_find(elf).expect("the Elf came in");
    assert!(e.tapped);
    assert!(g.attacking.iter().any(|a| a.attacker == elf));
    assert!(g.computed_permanent(elf).unwrap().keywords().contains(&Keyword::Indestructible));
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Craw Wurm"), "mana value 6 stays home");
}

/// Orbs of Warding: hexproof for its controller and one point off each
/// creature's damage.
#[test]
fn orbs_of_warding_shields_you() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::orbs_of_warding());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 1);
    assert!(
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None }).is_err(),
        "hexproof"
    );
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let hit = crabomination::effect::Effect::DealDamage { to: crabomination::effect::Selector::Target(0), amount: crabomination::card::Value::Const(6) };
    let ctx = crabomination::game::effects::EffectContext::for_ability(wurm, 1, Some(Target::Player(0)));
    g.resolve_effect(&hit, &ctx).unwrap();
    assert_eq!(g.players[0].life, 15);
}

/// Ferocious — Dragon Grip has flash only with a power-4 creature.
#[test]
fn dragon_grip_flashes_in_with_ferocious() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    g.active_player_idx = 1;
    let grip = g.add_card_to_hand(0, catalog::dragon_grip());
    g.players[0].mana_pool.add(Color::Red, 3);
    let try_cast = |g: &mut GameState| g.perform_action(GameAction::CastSpell { card_id: grip, target: Some(Target::Permanent(bears)), additional_targets: vec![], mode: None, x_value: None });
    assert!(try_cast(&mut g).is_err(), "no power-4 creature: sorcery speed");
    ready(&mut g, 0, catalog::craw_wurm());
    try_cast(&mut g).expect("ferocious: flash");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bears).unwrap();
    assert_eq!(cp.power, 4);
    assert!(cp.keywords().contains(&Keyword::FirstStrike));
}

/// CR 702.88 — Ojutai's Breath taps and stuns, then rebounds from exile.
#[test]
fn ojutais_breath_rebounds() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let b = g.add_card_to_hand(0, catalog::ojutais_breath());
    cast(&mut g, b, Some(Target::Permanent(bears)));
    let c = g.battlefield_find(bears).unwrap();
    assert!(c.tapped && c.skip_next_untap);
    assert!(g.exile.iter().any(|c| c.id == b), "rebound exiles it");
}

/// Ojutai Monument animates into a 4/4 flying white-blue Dragon.
#[test]
fn ojutai_monument_becomes_a_dragon() {
    let mut g = pod(2);
    let m = ready(&mut g, 0, catalog::ojutai_monument());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 5);
    g.perform_action(GameAction::ActivateAbility { card_id: m, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None }).expect("animate");
    drain_stack(&mut g);
    let cp = g.computed_permanent(m).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4));
    assert!(cp.keywords().contains(&Keyword::Flying));
}

/// Goma Fada Vanguard's target is capped by your Warrior count: with two
/// Warriors a 2-power creature can be stopped from blocking.
#[test]
fn goma_fada_vanguard_stops_a_small_blocker() {
    let mut g = pod(2);
    let v = ready(&mut g, 0, catalog::goma_fada_vanguard());
    ready(&mut g, 0, catalog::kargan_intimidator());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    attack(&mut g, v);
    assert!(g.computed_permanent(bears).unwrap().keywords().contains(&Keyword::CantBlock));
    assert!(!g.computed_permanent(wurm).unwrap().keywords().contains(&Keyword::CantBlock));
}

/// Hixus exiles a creature that hit you the turn Hixus came in, until Hixus
/// leaves.
#[test]
fn hixus_jails_an_attacker_on_its_first_turn() {
    let mut g = pod(2);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    let hixus = g.add_card_to_hand(0, catalog::hixus_prison_warden());
    cast(&mut g, hixus, None);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bears, target: AttackTarget::Player(0) }])).expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareBlockers(vec![])).expect("no blocks");
    while g.step != TurnStep::EndCombat {
        let evs = g.advance_step(Vec::new()).unwrap();
        g.dispatch_triggers_for_events(&evs);
        drain_stack(&mut g);
    }
    assert_eq!(g.players[0].life, 18, "the Bears connected");
    assert_eq!(g.battlefield_find(hixus).unwrap().entered_turn, Some(g.turn_number), "Hixus entered this turn");
    assert!(g.battlefield_find(bears).is_none(), "exiled");
    let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
    let ctx = crabomination::game::effects::EffectContext::for_spell(1, Some(Target::Permanent(hixus)), 0, 0);
    let evs = g.resolve_effect(&destroy, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some(), "back when Hixus leaves");
}

/// Prison Sentence locks the enchanted creature's attacks, blocks and
/// activated abilities.
#[test]
fn prison_sentence_locks_its_host() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let ship = ready(&mut g, 1, catalog::skeleton_ship());
    g.add_card_to_battlefield(1, catalog::island());
    let s = g.add_card_to_hand(0, catalog::prison_sentence());
    cast(&mut g, s, Some(Target::Permanent(ship)));
    let cp = g.computed_permanent(ship).unwrap();
    let kws = cp.keywords();
    assert!(kws.contains(&Keyword::CantAttack) && kws.contains(&Keyword::CantBlock));
    g.priority.player_with_priority = 1;
    assert!(activate(&mut g, ship, Some(Target::Player(0))).is_err());
}

/// CR 702.87 / 615 — Hedron-Field Purists: level 1 shaves 1 off damage to you
/// and your creatures, level 5 shaves 2.
#[test]
fn hedron_field_purists_shield_grows_with_level() {
    let mut g = pod(2);
    let p = ready(&mut g, 0, catalog::hedron_field_purists());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let hit = |g: &mut GameState, t: Target, n: i32| {
        let e = crabomination::effect::Effect::DealDamage { to: crabomination::effect::Selector::Target(0), amount: crabomination::card::Value::Const(n) };
        g.resolve_effect(&e, &crabomination::game::effects::EffectContext::for_spell(1, Some(t), 0, 0)).unwrap();
    };
    hit(&mut g, Target::Player(0), 3);
    assert_eq!(g.players[0].life, 17, "level 0: no shield");
    g.battlefield.iter_mut().find(|c| c.id == p).unwrap().add_counters(CounterType::Level, 1);
    hit(&mut g, Target::Player(0), 3);
    hit(&mut g, Target::Permanent(bears), 2);
    assert_eq!(g.players[0].life, 15);
    assert_eq!(g.battlefield_find(bears).unwrap().damage, 1);
    assert_eq!(g.computed_permanent(p).unwrap().power, 1);
    g.battlefield.iter_mut().find(|c| c.id == p).unwrap().add_counters(CounterType::Level, 4);
    hit(&mut g, Target::Player(0), 3);
    assert_eq!(g.players[0].life, 14, "level 5: prevent 2");
    let cp = g.computed_permanent(p).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 5));
}

/// Guardian Seraph only shaves damage from an opponent's sources.
#[test]
fn guardian_seraph_shaves_opposing_damage() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::guardian_seraph());
    let e = crabomination::effect::Effect::DealDamage { to: crabomination::effect::Selector::Target(0), amount: crabomination::card::Value::Const(3) };
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    g.resolve_effect(&e, &crabomination::game::effects::EffectContext::for_ability(theirs, 1, Some(Target::Player(0)))).unwrap();
    assert_eq!(g.players[0].life, 18);
    g.resolve_effect(&e, &crabomination::game::effects::EffectContext::for_ability(mine, 0, Some(Target::Player(0)))).unwrap();
    assert_eq!(g.players[0].life, 15);
}

/// All-Seeing Arbiter: entering loots, and the discard shrinks an opposing
/// creature by the graveyard's distinct mana values.
#[test]
fn all_seeing_arbiter_shrinks_on_discard() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.players[0].hand.clear();
    let a = g.add_card_to_hand(0, catalog::all_seeing_arbiter());
    cast(&mut g, a, None);
    assert_eq!(g.players[0].hand.len(), 1, "drew two, discarded one");
    let x = {
        let mut mvs: Vec<u32> = g.players[0].graveyard.iter().map(|c| c.definition.cost.cmc()).collect();
        mvs.sort();
        mvs.dedup();
        mvs.len() as i32
    };
    assert!(x >= 1);
    assert_eq!(g.computed_permanent(wurm).unwrap().power, 6 - x);
}

/// Just the Wind bounces; Nagging Thoughts keeps one of two and bins the other.
#[test]
fn just_the_wind_and_nagging_thoughts() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let w = g.add_card_to_hand(0, catalog::just_the_wind());
    cast(&mut g, w, Some(Target::Permanent(bears)));
    assert!(g.players[1].hand.iter().any(|c| c.id == bears));
    let n = g.add_card_to_hand(0, catalog::nagging_thoughts());
    let (h, gy) = (g.players[0].hand.len(), g.players[0].graveyard.len());
    cast(&mut g, n, None);
    assert_eq!(g.players[0].hand.len(), h, "one in, Nagging Thoughts out");
    assert_eq!(g.players[0].graveyard.len(), gy + 2, "the other card and the sorcery");
}

/// CR 702.35 — madness: discarding Just the Wind lets you cast it for {U}.
#[test]
fn just_the_wind_has_madness() {
    let mut g = pod(2);
    let w = g.add_card_to_hand(0, catalog::just_the_wind());
    assert!(g.players[0].hand.iter().find(|c| c.id == w).unwrap().definition.madness_cost().is_some());
}

/// Disciple of the Ring: exile an instant from the graveyard to tap a creature.
#[test]
fn disciple_of_the_ring_taps_for_a_graveyard_spell() {
    let mut g = pod(2);
    let d = ready(&mut g, 0, catalog::disciple_of_the_ring());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility { card_id: d, ability_index: 0, target: Some(Target::Permanent(bears)), additional_targets: vec![], x_value: None, mode: Some(2) })
        .expect("tap mode");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).unwrap().tapped);
    assert!(g.exile.iter().any(|c| c.id == bolt), "the Bolt paid the cost");
    g.players[0].mana_pool.add_colorless(1);
    assert!(
        g.perform_action(GameAction::ActivateAbility { card_id: d, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: Some(1) }).is_err(),
        "no instant or sorcery left to exile"
    );
}

/// Yasova borrows a smaller creature at the beginning of combat, untapped and
/// hasty.
#[test]
fn yasova_borrows_a_smaller_creature() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    ready(&mut g, 0, catalog::yasova_dragonclaw());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield.iter_mut().find(|c| c.id == bears).unwrap().tapped = true;
    g.players[0].mana_pool.add(Color::Blue, 3);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    step_to(&mut g, 0, TurnStep::BeginCombat);
    let b = g.battlefield_find(bears).unwrap();
    assert_eq!(b.controller, 0);
    assert!(!b.tapped);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1, "the Wurm is too big");
}

/// Demonmail Hauberk's equip is a sacrificed creature, not mana.
#[test]
fn demonmail_hauberk_equips_for_a_creature() {
    let mut g = pod(2);
    let h = ready(&mut g, 0, catalog::demonmail_hauberk());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    g.perform_action(GameAction::Equip { equipment: h, target: bears }).expect("equip");
    drain_stack(&mut g);
    assert!(g.battlefield_find(elf).is_none(), "the Elf paid");
    let cp = g.computed_permanent(bears).unwrap();
    assert_eq!((cp.power, cp.toughness), (6, 4));
}

/// Bug fix: the equip's sacrifice never takes the creature being equipped
/// (the lowest-power pick sacrificed the Elf it was equipping, and the equip
/// did nothing — CR 608.2b); with no other creature it can't be paid.
#[test]
fn demonmail_hauberk_never_sacrifices_its_target() {
    let mut g = pod(2);
    let h = ready(&mut g, 0, catalog::demonmail_hauberk());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(g.perform_action(GameAction::Equip { equipment: h, target: elf }).is_err(), "nothing else to sacrifice");
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    g.perform_action(GameAction::Equip { equipment: h, target: elf }).expect("equip");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_none(), "the Bears paid");
    assert_eq!(g.computed_permanent(elf).unwrap().power, 5);
}

/// Feed the Pack turns a nontoken creature into Wolves equal to its toughness.
#[test]
fn feed_the_pack_makes_wolves_per_toughness() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    ready(&mut g, 0, catalog::feed_the_pack());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    step_to(&mut g, 0, TurnStep::End);
    assert!(g.battlefield_find(wurm).is_none());
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Wolf").count(), 4);
}

/// Yuan Shao: a creature you control can't be blocked by two creatures.
#[test]
fn yuan_shao_limits_blockers_to_one() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yuan_shao_the_indecisive());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let a = ready(&mut g, 1, catalog::grizzly_bears());
    let b = ready(&mut g, 1, catalog::llanowar_elves());
    attack(&mut g, bears);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(a, bears), (b, bears)])).is_err(), "two blockers");
    g.perform_action(GameAction::DeclareBlockers(vec![(a, bears)])).expect("one blocker");
}

/// CR 604.3 — Horde of Boggarts counts red permanents (itself included);
/// Pyreheart Wolf's attack gives your team menace.
#[test]
fn horde_of_boggarts_and_pyreheart_wolf() {
    let mut g = pod(2);
    let horde = ready(&mut g, 0, catalog::horde_of_boggarts());
    let wolf = ready(&mut g, 0, catalog::pyreheart_wolf());
    let cp = g.computed_permanent(horde).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 2));
    attack(&mut g, wolf);
    assert!(g.computed_permanent(horde).unwrap().keywords().contains(&Keyword::Menace));
}

/// CR 700.8 — party: a Warrior (Emeria Captain itself) and a Cleric make two;
/// Concerted Defense taxes {1} plus that.
#[test]
fn emeria_captain_counts_the_party() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hedron_field_purists());
    let e = g.add_card_to_hand(0, catalog::emeria_captain());
    cast(&mut g, e, None);
    assert_eq!(g.battlefield_find(e).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// Journey to Oblivion exiles until it leaves, and costs {1} less per party
/// member.
#[test]
fn journey_to_oblivion_is_cheaper_with_a_party() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hedron_field_purists());
    ready(&mut g, 0, catalog::kargan_intimidator());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let j = g.add_card_to_hand(0, catalog::journey_to_oblivion());
    g.players[0].mana_pool.add(Color::White, 3);
    g.perform_action(GameAction::CastSpell { card_id: j, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("3 mana with two in the party");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ring).is_none());
}

/// Hungering Puppetbeast eats another artifact for a counter and a keyword;
/// Tenured Tethermage taps two artifacts for two counters.
#[test]
fn puppetbeast_and_tethermage_use_heartwoods() {
    let mut g = pod(2);
    let p = g.add_card_to_hand(0, catalog::hungering_puppetbeast());
    cast(&mut g, p, None);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Heartwood").count(), 1);
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(2)]));
    activate(&mut g, p, None).expect("eat the Heartwood");
    let cp = g.computed_permanent(p).unwrap();
    assert_eq!(cp.power, 6);
    assert!(cp.keywords().contains(&Keyword::Haste));
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Heartwood").count(), 0);

    g.add_card_to_battlefield(0, catalog::forest());
    let t = g.add_card_to_hand(0, catalog::tenured_tethermage());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, t, None);
    let hw: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Heartwood").collect();
    assert_eq!(hw.len(), 2);
    assert!(hw.iter().all(|c| c.tapped), "they enter tapped");
    for c in g.battlefield.iter_mut().filter(|c| c.definition.name == "Heartwood") {
        c.tapped = false;
    }
    g.clear_sickness(t);
    activate(&mut g, t, None).expect("tap two artifacts");
    assert_eq!(g.battlefield_find(t).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// Woodwork Prodigy re-prepares at your upkeep; its Soul Tether makes a
/// Heartwood.
#[test]
fn woodwork_prodigy_reprepares_each_upkeep() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let w = ready(&mut g, 0, catalog::woodwork_prodigy());
    assert_eq!(g.battlefield_find(w).unwrap().counter_count(CounterType::Prepared), 0);
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    step_to(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(w).unwrap().counter_count(CounterType::Prepared), 1);
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastPrepareSpell { creature_id: w, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("Soul Tether");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.iter().filter(|c| c.definition.name == "Heartwood").count(), 1);
}

/// Diviner of Victory enters prepared; Unwind History bounces and surveils,
/// which pumps the Diviner and lets Proft pay for a card.
#[test]
fn diviner_of_victory_unwinds_and_proft_draws() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let proft = ready(&mut g, 0, catalog::proft_consulting_detective());
    let d = g.add_card_to_hand(0, catalog::diviner_of_victory());
    cast(&mut g, d, None);
    assert_eq!(g.battlefield_find(d).unwrap().counter_count(CounterType::Prepared), 1);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Blue, 4);
    let top = g.players[0].library[0].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder { kept_top: vec![top], bottom: vec![] }, DecisionAnswer::Bool(true)]));
    let h = g.players[0].hand.len();
    g.perform_action(GameAction::CastPrepareSpell { creature_id: d, target: Some(Target::Permanent(bears)), additional_targets: vec![], mode: None, x_value: None }).expect("Unwind History");
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == bears));
    assert_eq!(g.computed_permanent(d).unwrap().power, 2, "surveil pumped it");
    assert_eq!(g.battlefield_find(proft).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(g.players[0].hand.len(), h + 1);
}

/// Proctor of Potential surveils as a creature enters, and comes back from the
/// graveyard with a finality counter only once you've scried or surveilled.
#[test]
fn proctor_of_potential_returns_after_a_surveil() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let p = g.add_card_to_graveyard(0, catalog::proctor_of_potential());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    let back = |g: &mut GameState| {
        let r = g.perform_action(GameAction::ActivateAbility { card_id: p, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None });
        drain_stack(g);
        r
    };
    assert!(back(&mut g).is_err(), "no scry or surveil yet");
    let top = g.players[0].library[0].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder { kept_top: vec![top], bottom: vec![] }]));
    let e = crabomination::effect::Effect::Surveil { who: crabomination::effect::PlayerRef::You, amount: crabomination::card::Value::ONE };
    let evs = g.resolve_effect(&e, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    back(&mut g).expect("surveilled this turn");
    assert_eq!(g.battlefield_find(p).expect("back").counter_count(CounterType::Finality), 1);
}

/// Bone Dragon climbs out by exiling seven other graveyard cards.
#[test]
fn bone_dragon_returns_for_seven_cards() {
    let mut g = pod(2);
    let d = g.add_card_to_graveyard(0, catalog::bone_dragon());
    for _ in 0..7 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    g.players[0].mana_pool.add(Color::Black, 5);
    g.perform_action(GameAction::ActivateAbility { card_id: d, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).expect("return");
    drain_stack(&mut g);
    assert!(g.battlefield_find(d).unwrap().tapped);
    assert!(g.players[0].graveyard.is_empty());
}

/// Ghastly Death Tyrant's Disintegration Ray destroys an opposing enchantment
/// and costs life equal to its mana value.
#[test]
fn ghastly_death_tyrant_rays() {
    let mut g = pod(2);
    let e = ready(&mut g, 1, catalog::demonic_pact());
    let t = g.add_card_to_hand(0, catalog::ghastly_death_tyrant());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(0)]));
    cast(&mut g, t, None);
    assert!(g.battlefield_find(e).is_none());
    assert_eq!(g.players[0].life, 16, "Demonic Pact is mana value 4");
}

/// CR 702.33 — a kicked Moss-Pit Skeleton enters with three counters; from the
/// graveyard it climbs onto the library when a creature of yours gets one.
#[test]
fn moss_pit_skeleton_kicks_and_climbs_back() {
    let mut g = pod(2);
    stock_libraries(&mut g, 3);
    let m = g.add_card_to_hand(0, catalog::moss_pit_skeleton());
    for c in [Color::Black, Color::Green] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpellKicked { card_id: m, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("kicked");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(m).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
    let s = g.add_card_to_graveyard(0, catalog::moss_pit_skeleton());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let add = crabomination::effect::Effect::AddCounter {
        what: crabomination::effect::Selector::Target(0),
        kind: CounterType::PlusOnePlusOne,
        amount: crabomination::card::Value::ONE,
    };
    let evs = g.resolve_effect(&add, &crabomination::game::effects::EffectContext::for_spell(0, Some(Target::Permanent(m)), 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].library[0].id, s, "on top of the library");
}

/// Skeletal Swarming: each Skeleton gets +1/+0 per other Skeleton and has
/// trample; the end step makes one tapped Skeleton, two after a death.
#[test]
fn skeletal_swarming_grows_the_swarm() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    ready(&mut g, 0, catalog::skeletal_swarming());
    let a = ready(&mut g, 0, catalog::moss_pit_skeleton());
    let b = ready(&mut g, 0, catalog::moss_pit_skeleton());
    let cp = g.computed_permanent(a).unwrap();
    assert_eq!(cp.power, 3);
    assert!(cp.keywords().contains(&Keyword::Trample));
    let _ = b;
    step_to(&mut g, 0, TurnStep::End);
    let n = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Skeleton").count();
    assert_eq!(n, 1);
    assert_eq!(g.computed_permanent(a).unwrap().power, 4, "two others now");
}

/// Rosheen Meanderer's mana pays an {X} spell; Wildest Dreams returns exactly X
/// cards and exiles itself.
#[test]
fn rosheen_pays_for_wildest_dreams() {
    let mut g = pod(2);
    let r = ready(&mut g, 0, catalog::rosheen_meanderer());
    let a = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let b = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    activate(&mut g, r, None).expect("four X-only mana");
    let w = g.add_card_to_hand(0, catalog::wildest_dreams());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell { card_id: w, target: Some(Target::Permanent(a)), additional_targets: vec![Target::Permanent(b)], mode: None, x_value: Some(2) })
        .expect("XX paid by Rosheen");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == a) && g.players[0].hand.iter().any(|c| c.id == b));
    assert!(g.exile.iter().any(|c| c.id == w), "exiled");
}

/// Rosheen Meanderer's mana can't pay a spell without {X}.
#[test]
fn rosheen_mana_is_x_only() {
    let mut g = pod(2);
    let r = ready(&mut g, 0, catalog::rosheen_meanderer());
    activate(&mut g, r, None).expect("mana");
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    assert!(g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None }).is_err());
}

/// Reap the Past returns X random cards and exiles itself.
#[test]
fn reap_the_past_returns_x_random() {
    let mut g = pod(2);
    for _ in 0..4 {
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
    }
    let r = g.add_card_to_hand(0, catalog::reap_the_past());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.players[0].mana_pool.add(Color::Green, 1);
    let h = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell { card_id: r, target: None, additional_targets: vec![], mode: None, x_value: Some(2) }).expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), h - 1 + 2);
    assert_eq!(g.players[0].graveyard.len(), 2);
    assert!(g.exile.iter().any(|c| c.id == r));
}

/// Elvenking's Halls taps for {G} or {U} and, sacrificed at sorcery speed,
/// puts two +1/+1 counters on an Elf.
#[test]
fn elvenkings_halls_feeds_an_elf() {
    let mut g = pod(2);
    let h = g.add_card_to_battlefield(0, catalog::elvenkings_halls());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add(Color::Blue, 2);
    let last = catalog::elvenkings_halls().activated_abilities.len() - 1;
    g.perform_action(GameAction::ActivateAbility { card_id: h, ability_index: last, target: Some(Target::Permanent(elf)), additional_targets: vec![], x_value: None, mode: None })
        .expect("sac for counters");
    drain_stack(&mut g);
    assert!(g.battlefield_find(h).is_none());
    assert_eq!(g.battlefield_find(elf).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// Mirkwood Nurturer bounces another permanent of yours and takes a counter.
#[test]
fn mirkwood_nurturer_bounces_for_a_counter() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let m = g.add_card_to_hand(0, catalog::mirkwood_nurturer());
    cast(&mut g, m, Some(Target::Permanent(ring)));
    assert!(g.players[0].hand.iter().any(|c| c.id == ring));
    assert_eq!(g.battlefield_find(m).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Silvan Reveler: a discarded land enters tapped; from the graveyard, a land
/// drop lets you buy it back.
#[test]
fn silvan_reveler_cheats_a_land_and_comes_back() {
    let mut g = pod(2);
    g.players[0].hand.clear();
    let forest = g.add_card_to_library(0, catalog::forest());
    let r = g.add_card_to_hand(0, catalog::silvan_reveler());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Discard(vec![forest])]));
    cast(&mut g, r, None);
    let f = g.battlefield_find(forest).expect("the discarded Forest is on the battlefield");
    assert!(f.tapped);
    let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
    let evs = g.resolve_effect(&destroy, &crabomination::game::effects::EffectContext::for_spell(1, Some(Target::Permanent(r)), 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == r));
    let island = g.add_card_to_hand(0, catalog::island());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::PlayLand(island)).expect("land drop");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == r), "bought back");
}

/// Thranduil's Decree exiles a countered permanent spell, castable for free;
/// an instant goes to the graveyard.
#[test]
fn thranduils_decree_steals_a_permanent_spell() {
    let mut g = pod(2);
    let bears = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None }).expect("Bears");
    g.priority.player_with_priority = 0;
    let d = g.add_card_to_hand(0, catalog::thranduils_decree());
    cast(&mut g, d, Some(Target::Permanent(bears)));
    let c = g.exile.iter().find(|c| c.id == bears).expect("exiled");
    assert_eq!(c.may_play_until.as_ref().map(|p| p.player), Some(0));

    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None }).expect("Bolt");
    g.priority.player_with_priority = 0;
    let d2 = g.add_card_to_hand(0, catalog::thranduils_decree());
    cast(&mut g, d2, Some(Target::Permanent(bolt)));
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt), "an instant is countered to the graveyard");
    assert_eq!(g.players[0].life, 20);
}

/// Surveillance Phantasm can attack only once you've scried or surveilled this
/// turn (CR 702.3b's defender, lifted by a condition).
#[test]
fn surveillance_phantasm_attacks_after_a_surveil() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let p = ready(&mut g, 0, catalog::surveillance_phantasm());
    g.step = TurnStep::DeclareAttackers;
    assert!(
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: p, target: AttackTarget::Player(1) }])).is_err(),
        "defender"
    );
    g.step = TurnStep::PreCombatMain;
    let top = g.players[0].library[0].id;
    g.players[0].mana_pool.add(Color::Blue, 4);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder { kept_top: vec![top], bottom: vec![] }]));
    activate(&mut g, p, None).expect("surveil");
    g.clear_sickness(p);
    attack(&mut g, p);
    assert!(g.attacking.iter().any(|a| a.attacker == p));
}

/// Select for Inspection only hits a tapped creature; Unexplained
/// Disappearance any.
#[test]
fn select_for_inspection_needs_a_tapped_creature() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    let s = g.add_card_to_hand(0, catalog::select_for_inspection());
    g.players[0].mana_pool.add(Color::Blue, 1);
    assert!(
        g.perform_action(GameAction::CastSpell { card_id: s, target: Some(Target::Permanent(bears)), additional_targets: vec![], mode: None, x_value: None }).is_err(),
        "untapped"
    );
    g.battlefield.iter_mut().find(|c| c.id == bears).unwrap().tapped = true;
    cast(&mut g, s, Some(Target::Permanent(bears)));
    assert!(g.players[1].hand.iter().any(|c| c.id == bears));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let u = g.add_card_to_hand(0, catalog::unexplained_disappearance());
    cast(&mut g, u, Some(Target::Permanent(wurm)));
    assert!(g.players[1].hand.iter().any(|c| c.id == wurm));
}

/// Geist of the Archives scries at upkeep, which turns the Phantasm loose.
#[test]
fn geist_of_the_archives_scries_each_upkeep() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    ready(&mut g, 0, catalog::geist_of_the_archives());
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    step_to(&mut g, 0, TurnStep::PreCombatMain);
    assert!(g.players[0].scry_batches_this_turn >= 1, "scried at upkeep");
}

/// CR 701.19 — Manor Skeleton regenerates out of a destroy.
#[test]
fn manor_skeleton_regenerates() {
    let mut g = pod(2);
    let m = ready(&mut g, 0, catalog::manor_skeleton());
    g.players[0].mana_pool.add(Color::Black, 2);
    activate(&mut g, m, None).expect("regen shield");
    let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
    g.resolve_effect(&destroy, &crabomination::game::effects::EffectContext::for_spell(1, Some(Target::Permanent(m)), 0, 0)).unwrap();
    let c = g.battlefield_find(m).expect("regenerated");
    assert!(c.tapped);
}

/// Blood for Bones: the sacrifice is paid, the best creature card comes back,
/// the next goes to hand.
#[test]
fn blood_for_bones_returns_two() {
    let mut g = pod(2);
    let fodder = ready(&mut g, 0, catalog::llanowar_elves());
    let wurm = g.add_card_to_graveyard(0, catalog::craw_wurm());
    let bears = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let b = g.add_card_to_hand(0, catalog::blood_for_bones());
    cast(&mut g, b, None);
    assert!(g.battlefield_find(fodder).is_none(), "sacrificed");
    assert!(g.battlefield_find(wurm).is_some(), "the Wurm returns");
    assert!(g.players[0].hand.iter().any(|c| c.id == bears || c.id == fodder), "another to hand");
}

/// Hapatra puts X -1/-1 counters, X the graveyard's greatest mana value, on one
/// creature per opponent.
#[test]
fn hapatra_shrinks_one_creature_per_opponent() {
    let mut g = pod(3);
    g.add_card_to_graveyard(0, catalog::craw_wurm());
    let a = ready(&mut g, 1, catalog::serra_angel());
    let b = ready(&mut g, 2, catalog::serra_angel());
    let h = g.add_card_to_hand(0, catalog::hapatra_the_desert_fang());
    cast(&mut g, h, None);
    for id in [a, b] {
        assert!(g.battlefield_find(id).is_none(), "six -1/-1 counters kill a 4/4");
    }
}

/// Altar of Bhaal exiles a creature you control to reanimate one; its
/// adventure makes a tapped 4/1 menace Skeleton.
#[test]
fn altar_of_bhaal_trades_a_creature_for_a_better_one() {
    let mut g = pod(2);
    let altar = ready(&mut g, 0, catalog::altar_of_bhaal());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let wurm = g.add_card_to_graveyard(0, catalog::craw_wurm());
    g.players[0].mana_pool.add(Color::Black, 3);
    activate(&mut g, altar, Some(Target::Permanent(wurm))).expect("reanimate");
    assert!(g.battlefield_find(wurm).is_some());
    assert!(g.exile.iter().any(|c| c.id == elf), "the Elf paid");
}

/// Something Worth Saving keeps one permanent card of four and gains 1.
#[test]
fn something_worth_saving_keeps_a_permanent() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::lightning_bolt());
    }
    let bears = g.add_card_to_library(0, catalog::grizzly_bears());
    let s = g.add_card_to_hand(0, catalog::something_worth_saving());
    cast(&mut g, s, None);
    assert!(g.players[0].hand.iter().any(|c| c.id == bears));
    assert_eq!(g.players[0].life, 21);
}

/// CR 702.109 raid / 707.2 — Protean Raider copies only if you attacked.
#[test]
fn protean_raider_copies_only_after_an_attack() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::craw_wurm());
    let p = g.add_card_to_hand(0, catalog::protean_raider());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, p, None);
    assert_eq!(g.battlefield_find(p).unwrap().definition.name, "Protean Raider", "no attack yet");

    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    attack(&mut g, bears);
    g.step = TurnStep::PostCombatMain;
    let p2 = g.add_card_to_hand(0, catalog::protean_raider());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    cast(&mut g, p2, None);
    assert_eq!(g.battlefield_find(p2).unwrap().definition.name, "Craw Wurm", "raid: a copy");
}

/// Captain Vargus Wrath pumps Pirates by commander casts; Mutiny turns one of
/// an opponent's creatures on another; Prosperous Pirates makes two Treasures.
#[test]
fn vargus_pirates_and_mutiny() {
    let mut g = pod(2);
    let v = ready(&mut g, 0, catalog::captain_vargus_wrath());
    g.players[0].commanders.push(v);
    g.commander_cast_count.insert(v, 2);
    let pp = g.add_card_to_hand(0, catalog::prosperous_pirates());
    cast(&mut g, pp, None);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Treasure").count(), 2);
    attack(&mut g, v);
    let cp = g.computed_permanent(pp).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 6), "+2/+2 for two commander casts");

    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    g.step = TurnStep::PostCombatMain;
    let m = g.add_card_to_hand(0, catalog::mutiny());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell { card_id: m, target: Some(Target::Permanent(wurm)), additional_targets: vec![Target::Permanent(angel)], mode: None, x_value: None }).expect("Mutiny");
    drain_stack(&mut g);
    assert!(g.battlefield_find(angel).is_none(), "the Wurm's 6 kills the Angel");
}

/// Grisly Survivor grows on each discard, including Burning-Fist Minotaur's
/// discard cost.
#[test]
fn grisly_survivor_grows_on_discards() {
    let mut g = pod(2);
    let s = ready(&mut g, 0, catalog::grisly_survivor());
    let m = ready(&mut g, 0, catalog::burning_fist_minotaur());
    g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 2);
    activate(&mut g, m, None).expect("discard to pump");
    assert_eq!(g.computed_permanent(m).unwrap().power, 4);
    assert_eq!(g.computed_permanent(s).unwrap().power, 4, "the discard pumped the Survivor");
}

/// Merciless Javelineer shrinks a creature and stops it blocking.
#[test]
fn merciless_javelineer_pins_a_blocker() {
    let mut g = pod(2);
    let j = ready(&mut g, 0, catalog::merciless_javelineer());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add_colorless(2);
    activate(&mut g, j, Some(Target::Permanent(bears))).expect("javelin");
    let cp = g.computed_permanent(bears).unwrap();
    assert_eq!(cp.power, 1);
    assert!(cp.keywords().contains(&Keyword::CantBlock));
}

/// CR 702.154 — Guardian of New Benalia enlists (adding the tapped creature's
/// power) and scries 2 when it does; Veteran of the Depths grows as it's tapped
/// for the enlist.
#[test]
fn guardian_enlists_the_veteran() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let guard = ready(&mut g, 0, catalog::guardian_of_new_benalia());
    let vet = ready(&mut g, 0, catalog::veteran_of_the_depths());
    let (t0, t1) = (g.players[0].library[0].id, g.players[0].library[1].id);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder { kept_top: vec![t0, t1], bottom: vec![] }, DecisionAnswer::Bool(true)]));
    attack(&mut g, guard);
    let v = g.battlefield_find(vet).unwrap();
    assert!(v.tapped, "enlisted");
    assert_eq!(v.counter_count(CounterType::PlusOnePlusOne), 1, "tapping fed the Veteran");
    assert_eq!(g.computed_permanent(guard).unwrap().power, 2 + 2, "the Veteran's printed 2 (its counter came after)");
    assert!(g.players[0].scry_batches_this_turn >= 1, "scried 2");
}

/// The Archimandrite: a life gain pumps its Advisors, Artificers and Monks by
/// the amount; three of them tap to draw.
#[test]
fn archimandrite_turns_life_into_power() {
    let mut g = pod(2);
    stock_libraries(&mut g, 5);
    let a = ready(&mut g, 0, catalog::the_archimandrite());
    let monk = ready(&mut g, 0, catalog::student_of_ojutai());
    let ex = ready(&mut g, 0, catalog::ojutai_exemplars());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    cast(&mut g, bolt, Some(Target::Player(1)));
    let cp = g.computed_permanent(monk).unwrap();
    assert_eq!(cp.power, 2 + 2, "Student gained 2, so +2/+0");
    assert!(cp.keywords().contains(&Keyword::Vigilance));
    assert!(g.computed_permanent(ex).unwrap().keywords().contains(&Keyword::Lifelink), "Exemplars picked mode 1");
    let h = g.players[0].hand.len();
    activate(&mut g, a, None).expect("tap three");
    assert_eq!(g.players[0].hand.len(), h + 1);
}

/// CR 700.9 — Upriser Renegade gets +2/+0 per other modified creature.
#[test]
fn upriser_renegade_counts_modified_creatures() {
    let mut g = pod(2);
    let u = ready(&mut g, 0, catalog::upriser_renegade());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(g.computed_permanent(u).unwrap().power, 1);
    g.battlefield.iter_mut().find(|c| c.id == bears).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    assert_eq!(g.computed_permanent(u).unwrap().power, 3);
}

/// The Shattered States Era: chapter I borrows a creature; III flips it into
/// Nameless Conqueror.
#[test]
fn shattered_states_era_borrows_then_transforms() {
    let mut g = pod(2);
    stock_libraries(&mut g, 10);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let s = g.add_card_to_hand(0, catalog::the_shattered_states_era());
    cast(&mut g, s, Some(Target::Permanent(wurm)));
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1, "only until end of turn");
    step_to(&mut g, 0, TurnStep::PreCombatMain);
    step_to(&mut g, 1, TurnStep::PreCombatMain);
    step_to(&mut g, 0, TurnStep::PreCombatMain);
    let c = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name == "Nameless Conqueror").expect("transformed");
    assert!(c.definition.keywords.contains(&Keyword::Trample));
}

/// CR 701.47 — Swarming of Moria amasses Orcs 2 beside a Treasure; Uglúk takes
/// two counters when an Orc of yours dies, one for anything else.
#[test]
fn swarming_of_moria_and_ugluk() {
    let mut g = pod(2);
    let u = ready(&mut g, 0, catalog::ugluk_of_the_white_hand());
    let s = g.add_card_to_hand(0, catalog::swarming_of_moria());
    cast(&mut g, s, None);
    let army = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name.contains("Army")).expect("an Orc Army").id;
    assert_eq!(g.battlefield_find(army).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
    assert!(g.battlefield.iter().any(|c| c.controller == 0 && c.definition.name == "Treasure"));
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let orc = ready(&mut g, 0, catalog::shagrat_loot_bearer());
    let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
    for (id, want) in [(bears, 1), (orc, 3), (army, 5)] {
        let evs = g.resolve_effect(&destroy, &crabomination::game::effects::EffectContext::for_spell(1, Some(Target::Permanent(id)), 0, 0)).unwrap();
        g.dispatch_triggers_for_events(&evs);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(u).unwrap().counter_count(CounterType::PlusOnePlusOne), want);
    }
}

/// Shagrat picks up an Equipment as it attacks, then amasses one per
/// Equipment attached.
#[test]
fn shagrat_grabs_equipment_and_amasses() {
    let mut g = pod(2);
    let s = ready(&mut g, 0, catalog::shagrat_loot_bearer());
    let axe = ready(&mut g, 0, catalog::obsidian_battle_axe());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: s, target: AttackTarget::Player(1) }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(s));
    let army = g.battlefield.iter().find(|c| c.controller == 0 && c.definition.name.contains("Army")).expect("amassed");
    assert_eq!(army.counter_count(CounterType::PlusOnePlusOne), 1);
}

/// Loyal Sentry trades with whatever it blocks.
#[test]
fn loyal_sentry_destroys_what_it_blocks() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let sentry = ready(&mut g, 0, catalog::loyal_sentry());
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wurm, target: AttackTarget::Player(0) }])).expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareBlockers(vec![(sentry, wurm)])).expect("block");
    drain_stack(&mut g);
    assert!(g.battlefield_find(wurm).is_none());
    assert!(g.battlefield_find(sentry).is_none());
}

/// CR 702.16 — Elite Inquisitor can't be blocked by a Zombie.
#[test]
fn elite_inquisitor_has_protection_from_zombies() {
    let mut g = pod(2);
    let e = ready(&mut g, 0, catalog::elite_inquisitor());
    let zombie = ready(&mut g, 1, catalog::walking_corpse());
    attack(&mut g, e);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(zombie, e)])).is_err());
}

/// Savior of Ollenbock trains beside a bigger attacker and exiles a creature
/// until it leaves; Planar Atlas enters tapped and taps for {C}.
#[test]
fn savior_of_ollenbock_jails_on_training() {
    let mut g = pod(2);
    let s = ready(&mut g, 0, catalog::savior_of_ollenbock());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bears = ready(&mut g, 1, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: s, target: AttackTarget::Player(1) },
        Attack { attacker: wurm, target: AttackTarget::Player(1) },
    ]))
    .expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(s).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert!(g.battlefield_find(bears).is_none(), "exiled");
    let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::Target(0) };
    let evs = g.resolve_effect(&destroy, &crabomination::game::effects::EffectContext::for_spell(1, Some(Target::Permanent(s)), 0, 0)).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some(), "back when the Savior leaves");

    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    let atlas = g.add_card_to_hand(0, catalog::planar_atlas());
    stock_libraries(&mut g, 5);
    cast(&mut g, atlas, None);
    assert!(g.battlefield_find(atlas).unwrap().tapped);
}

/// Planar Atlas: "you may look at the top four … reveal up to one LAND card
/// from among them, then put that card on top and the rest on the bottom" —
/// it kept any one card, nonland too.
#[test]
fn planar_atlas_keeps_only_a_land_on_top() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for f in [catalog::grizzly_bears, catalog::lightning_bolt, catalog::mountain, catalog::grizzly_bears, catalog::island] {
        g.add_card_to_library(0, f());
    }
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let atlas = g.add_card_to_hand(0, catalog::planar_atlas());
    cast(&mut g, atlas, None);
    let lib: Vec<&str> = g.players[0].library.iter().map(|c| c.definition.name).collect();
    assert_eq!(lib[0], "Mountain", "the land kept on top: {lib:?}");
    assert_eq!(lib[1], "Island", "the fifth card, untouched");
    assert_eq!(lib.len(), 5);
}
