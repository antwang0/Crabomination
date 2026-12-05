//! Most-built commanders, second batch (`decks::cmdr_legends2`,
//! COMMANDER_BACKLOG §1 regenerated 2026-09-27).

use crabomination::card::{CardId, Keyword, KeywordSlice};
use crabomination::catalog;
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
            g.add_card_to_library(seat, catalog::grizzly_bears());
        }
    }
    g
}

fn cast(g: &mut GameState, seat: usize, id: CardId, target: Option<Target>) -> Result<(), GameError> {
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None })?;
    drain_stack(g);
    Ok(())
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

fn attack(g: &mut GameState, attackers: &[CardId]) {
    for &a in attackers {
        g.clear_sickness(a);
    }
    advance_to(g, TurnStep::DeclareAttackers);
    let attacks = attackers.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect();
    g.perform_action(GameAction::DeclareAttackers(attacks)).expect("attack");
    drain_stack(g);
}

fn pt(g: &GameState, id: CardId) -> (i32, i32) {
    let c = g.computed_permanent(id).expect("on the battlefield");
    (c.power, c.toughness)
}

/// CR 202.3f — Reaper King's {2/W}…{2/G} is mana value 10; another Scarecrow
/// entering under its controller destroys target permanent, and gets +1/+1.
#[test]
fn reaper_king_destroys_on_another_scarecrow() {
    let mut g = pod(3);
    assert_eq!(catalog::reaper_king().cost.cmc(), 10);
    g.add_card_to_battlefield(0, catalog::reaper_king());
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    let guide = g.add_card_to_hand(0, catalog::scarecrow_guide());
    g.players[0].mana_pool.add_colorless(2);
    cast(&mut g, 0, guide, None).expect("cast the Scarecrow");
    assert!(g.battlefield_find(giant).is_none(), "the Giant was destroyed");
    let base = catalog::scarecrow_guide();
    assert_eq!(pt(&g, guide), (base.power + 1, base.toughness + 1));
}

/// CR 510.2 — Shroofus (a Saproling) connecting for 1 makes one Saproling.
#[test]
fn shroofus_saprolings_make_saprolings_on_combat_damage() {
    let mut g = pod(3);
    let shroofus = g.add_card_to_battlefield(0, catalog::shroofus_sproutsire());
    let life = g.players[1].life;
    attack(&mut g, &[shroofus]);
    advance_to(&mut g, TurnStep::PostCombatMain);
    let saprolings = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Saproling").count();
    assert_eq!(saprolings, 1);
    assert_eq!(g.players[1].life, life - 1);
}

/// Kratos gives every creature haste (CR 702.10b), and at a player's end step
/// deals that player damage per creature of theirs that didn't attack.
#[test]
fn kratos_punishes_creatures_that_stayed_home() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::kratos_god_of_war());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    assert!(g.computed_permanent(theirs).unwrap().keywords().has_kw(&Keyword::Haste), "anyone's creature");
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    attack(&mut g, &[bear]);
    let life = g.players[0].life;
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 2, "Kratos and the second Bear stayed home");
}

/// Myrel: attacking makes a Soldier per Soldier you control (itself
/// included), and during your turn an opponent can't cast a spell.
#[test]
fn myrel_makes_soldiers_and_silences_opponents() {
    let mut g = pod(3);
    let myrel = g.add_card_to_battlefield(0, catalog::myrel_shield_of_argive());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    assert!(cast(&mut g, 1, bolt, Some(Target::Player(0))).is_err(), "not during Myrel's controller's turn");
    attack(&mut g, &[myrel]);
    let soldiers = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == "Soldier").count();
    assert_eq!(soldiers, 1);
}

/// Doran: a creature spell with toughness above power costs {1} less, and an
/// attacker gets +X/+X for the gap between its power and toughness.
#[test]
fn doran_discounts_walls_and_pumps_by_the_gap() {
    let mut g = pod(3);
    let doran = g.add_card_to_battlefield(0, catalog::doran_besieged_by_time());
    let turtle = g.add_card_to_hand(0, catalog::horned_turtle());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    cast(&mut g, 0, turtle, None).expect("{2}{U} for {1}{U}");
    attack(&mut g, &[doran]);
    assert_eq!(pt(&g, doran), (5, 10), "0/5 attacking: +5/+5");
}

/// Gargos: a creature of yours becoming the target of a spell makes Gargos
/// fight a creature you don't control.
#[test]
fn gargos_fights_when_your_creature_is_targeted_by_a_spell() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::gargos_vicious_watcher());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    let growth = g.add_card_to_hand(0, catalog::giant_growth());
    g.players[0].mana_pool.add(Color::Green, 1);
    cast(&mut g, 0, growth, Some(Target::Permanent(bear))).expect("Giant Growth");
    assert!(g.battlefield_find(giant).is_none(), "Gargos (8 power) fought the Giant");
}

/// CR 702.6c — Syr Gwyn's equip Knight {0}: a Knight is equipped for free, a
/// Bear still pays; an equipped attacker draws a card for 1 life.
#[test]
fn syr_gwyn_equips_knights_for_free_and_draws_on_equipped_attacks() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::syr_gwyn_hero_of_ashvale());
    let knight = g.add_card_to_battlefield(0, catalog::white_knight());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blade = g.add_card_to_battlefield(0, catalog::bonesplitter());
    assert!(g.perform_action(GameAction::Equip { equipment: blade, target: bear }).is_err(), "equip {{1}} unpaid");
    g.perform_action(GameAction::Equip { equipment: blade, target: knight }).expect("equip Knight {0}");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(blade).unwrap().attached_to, Some(knight));
    let (hand, life) = (g.players[0].hand.len(), g.players[0].life);
    attack(&mut g, &[knight]);
    assert_eq!((g.players[0].hand.len(), g.players[0].life), (hand + 1, life - 1));
}

/// CR 118.9 — Jodah, Archmage Eternal lets a spell be cast for WUBRG.
#[test]
fn jodah_archmage_casts_anything_for_wubrg() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::jodah_archmage_eternal());
    let wurm = g.add_card_to_hand(0, catalog::craw_wurm());
    for c in [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: wurm, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast for WUBRG");
    drain_stack(&mut g);
    assert!(g.battlefield_find(wurm).is_some());
}

/// Raggadragga: a mana creature gets +2/+2 and untaps when it attacks; a
/// spell cast with seven or more mana gives a creature +7/+7 and trample.
#[test]
fn raggadragga_pumps_mana_creatures_and_rewards_big_spells() {
    let mut g = pod(3);
    let boss = g.add_card_to_battlefield(0, catalog::raggadragga_goreguts_boss());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    assert_eq!(pt(&g, elf), (3, 3));
    attack(&mut g, &[elf]);
    assert!(!g.battlefield_find(elf).unwrap().tapped, "untapped as it attacked");
    advance_to(&mut g, TurnStep::PostCombatMain);
    let crusher = g.add_card_to_hand(0, catalog::ulamogs_crusher());
    g.players[0].mana_pool.add_colorless(8);
    cast(&mut g, 0, crusher, None).expect("eight mana into the Crusher");
    let pumped = [boss, elf, crusher].iter().any(|&c| {
        let cp = g.computed_permanent(c).unwrap();
        cp.keywords().has_kw(&Keyword::Trample) && cp.power >= 10
    });
    assert!(pumped, "+7/+7 and trample on a creature");
}

/// Alexios moves to each player at their upkeep, untapped, with a +1/+1
/// counter and haste.
#[test]
fn alexios_changes_hands_every_upkeep() {
    let mut g = pod(3);
    let alexios = g.add_card_to_battlefield(0, catalog::alexios_deimos_of_kosmos());
    advance_to(&mut g, TurnStep::End);
    advance_to(&mut g, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.active_player_idx, 1);
    let a = g.battlefield_find(alexios).unwrap();
    assert_eq!(a.controller, 1);
    assert_eq!(a.counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
    assert!(g.computed_permanent(alexios).unwrap().keywords().has_kw(&Keyword::Haste));
}

/// Narset gives your creatures prowess; attacking exiles a cheap noncreature
/// card from a graveyard to cast a copy.
#[test]
fn narset_recasts_a_graveyard_spell_on_attack() {
    let mut g = pod(3);
    let narset = g.add_card_to_battlefield(0, catalog::narset_enlightened_exile());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().keywords().has_kw(&Keyword::Prowess));
    let bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    attack(&mut g, &[narset]);
    assert!(g.exile.iter().any(|c| c.id == bolt), "the Bolt left the graveyard for exile");
}

/// CR 605.1a — a permanent's printed mana ability counts on the battlefield
/// (Raggadragga's pump, Midnight Arsonist's "without mana abilities").
#[test]
fn cr_605_1a_battlefield_permanents_read_their_mana_abilities() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = pod(3);
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    let thopter = g.add_card_to_battlefield(1, catalog::ornithopter());
    let without = R::Artifact.and(R::HasManaAbility.negate());
    assert!(!g.evaluate_requirement_static(&without, &Target::Permanent(ring), 0, None), "Sol Ring has one");
    assert!(g.evaluate_requirement_static(&without, &Target::Permanent(thopter), 0, None));
}

/// Thalia and The Gitrog Monster: an opponent's creature enters tapped
/// (CR 614.12), and attacking sacrifices a creature or land, then draws.
#[test]
fn thalia_and_gitrog_taps_their_entrants_and_trades_a_land_for_a_card() {
    let mut g = pod(3);
    let tg = g.add_card_to_battlefield(0, catalog::thalia_and_the_gitrog_monster());
    let bear = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 2);
    g.active_player_idx = 1;
    cast(&mut g, 1, bear, None).expect("their Bear");
    assert!(g.battlefield_find(bear).unwrap().tapped, "entered tapped");
    g.active_player_idx = 0;
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    let hand = g.players[0].hand.len();
    attack(&mut g, &[tg]);
    assert!(g.battlefield_find(forest).is_none(), "the Forest was sacrificed");
    assert_eq!(g.players[0].hand.len(), hand + 1);
}

/// Rocco, Cabaretti Caterer cast for X = 2 puts a creature with mana value
/// 2 or less onto the battlefield from the library.
#[test]
fn rocco_fetches_a_creature_up_to_x() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(3);
    let rocco = g.add_card_to_hand(0, catalog::rocco_cabaretti_caterer());
    let angel = g.add_card_to_library(0, catalog::serra_angel());
    let elf = g.add_card_to_library(0, catalog::llanowar_elves());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Search(Some(elf))]));
    for c in [Color::Red, Color::Green, Color::White] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: rocco, target: None, additional_targets: vec![], mode: None, x_value: Some(2) })
        .expect("X = 2");
    drain_stack(&mut g);
    assert!(g.battlefield_find(elf).is_some(), "the Elves came in");
    assert!(g.battlefield_find(angel).is_none(), "the Angel is too big");
}

/// Anti-Venom: cast, he returns a creature card; damage to him becomes
/// +1/+1 counters.
#[test]
fn anti_venom_reanimates_and_grows_from_damage() {
    let mut g = pod(3);
    let dead = g.add_card_to_graveyard(0, catalog::serra_angel());
    let av = g.add_card_to_hand(0, catalog::anti_venom_horrifying_healer());
    g.players[0].mana_pool.add(Color::White, 5);
    cast(&mut g, 0, av, None).expect("cast Anti-Venom");
    assert!(g.battlefield_find(dead).is_some(), "the Angel returned");
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    cast(&mut g, 1, bolt, Some(Target::Permanent(av))).expect("Bolt him");
    assert_eq!(pt(&g, av), (8, 8));
}

/// Anti-Venom's counters are put by Anti-Venom's controller (CR 109.5 — a
/// static ability acts for the controller of the object it's on), so an
/// opponent's All Will Be One doesn't trigger off damage it dealt him. It
/// used to, and an All Will Be One aimed at an opponent's Anti-Venom looped
/// until the action cap (sweep 197001).
#[test]
fn anti_venoms_counters_are_his_controllers() {
    let mut g = pod(3);
    let av = g.add_card_to_battlefield(0, catalog::anti_venom_horrifying_healer());
    g.add_card_to_battlefield(1, catalog::all_will_be_one());
    let lives: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    cast(&mut g, 1, bolt, Some(Target::Permanent(av))).expect("Bolt him");
    assert_eq!(pt(&g, av), (8, 8), "three counters");
    assert!(g.stack.is_empty(), "no All Will Be One trigger");
    assert_eq!(g.players.iter().map(|p| p.life).collect::<Vec<_>>(), lives);
}

/// Sonic: attacking puts a counter on each creature of yours with haste
/// (Sonic among them).
#[test]
fn sonic_counters_hasty_creatures_on_attack() {
    let mut g = pod(3);
    let sonic = g.add_card_to_battlefield(0, catalog::sonic_the_hedgehog());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    attack(&mut g, &[sonic]);
    assert_eq!(pt(&g, sonic), (3, 5));
    assert_eq!(pt(&g, bear), (2, 2), "no flash or haste");
}

/// Iron Man: attacking makes a Treasure; sacrificing a noncreature artifact
/// (that Treasure, mana value 0) fetches a mana value 1 artifact, tapped.
#[test]
fn iron_man_climbs_the_artifact_ladder() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(3);
    let im = g.add_card_to_battlefield(0, catalog::iron_man_titan_of_innovation());
    let sol = g.add_card_to_library(0, catalog::sol_ring());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true), DecisionAnswer::Search(Some(sol))]));
    attack(&mut g, &[im]);
    let ring = g.battlefield_find(sol).expect("Sol Ring (mana value 1) came in");
    assert!(ring.tapped);
}

/// CR 702.124i — Kratos and Atreus share "Partner—Father & son". Attacking
/// with a God gets Kratos's controller an experience counter; the end step
/// spends it as +1/+1 counters.
#[test]
fn kratos_stoic_father_banks_experience_and_atreus_cashes_it() {
    assert!(crabomination::format::commanders_may_pair(&catalog::kratos_stoic_father(), &catalog::atreus_impulsive_son()));
    let mut g = pod(3);
    let kratos = g.add_card_to_battlefield(0, catalog::kratos_stoic_father());
    attack(&mut g, &[kratos]);
    assert_eq!(g.players[0].experience, 1);
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(kratos).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);

    let mut g = pod(3);
    let atreus = g.add_card_to_battlefield(0, catalog::atreus_impulsive_son());
    g.clear_sickness(atreus);
    g.players[0].experience = 2;
    g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(3);
    let (hand, life) = (g.players[0].hand.len(), g.players[1].life);
    g.perform_action(GameAction::ActivateAbility {
        card_id: atreus, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate Atreus");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew two, discarded one");
    assert_eq!(g.players[1].life, life - 2);
}

/// CR 506.2 — Jin Sakai counts attackers per player: two creatures attacking
/// two different opponents each get the choice (the headless pick is double
/// strike); two attacking the same opponent get nothing.
#[test]
fn jin_sakai_rewards_a_creature_alone_at_its_player() {
    let setup = |targets: [usize; 2]| {
        let mut g = pod(4);
        g.add_card_to_battlefield(0, catalog::jin_sakai_ghost_of_tsushima());
        let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        for id in [a, b] {
            g.clear_sickness(id);
        }
        advance_to(&mut g, TurnStep::DeclareAttackers);
        g.perform_action(GameAction::DeclareAttackers(vec![
            Attack { attacker: a, target: AttackTarget::Player(targets[0]) },
            Attack { attacker: b, target: AttackTarget::Player(targets[1]) },
        ]))
        .expect("attack");
        drain_stack(&mut g);
        let ds = |id| g.computed_permanent(id).unwrap().keywords().has_kw(&Keyword::DoubleStrike);
        (ds(a), ds(b))
    };
    assert_eq!(setup([1, 2]), (true, true), "each alone at its player");
    assert_eq!(setup([1, 1]), (false, false), "sharing a player");
}

fn activate_loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>, x: Option<u32>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: id, ability_index: index, target, x_value: x,
    })
    .expect("loyalty ability");
    drain_stack(g);
}

/// CR 903.8 — Jeska enters with a loyalty counter per command-zone cast of
/// her controller's commanders; her 0 triples a creature's combat damage to
/// an opponent (CR 614.1a) until her controller's next turn.
#[test]
fn jeska_loyalty_counts_commander_casts_and_triples_combat_damage() {
    let mut g = pod(3);
    let cmd = g.seat_commanders(0, vec![catalog::grizzly_bears()])[0];
    g.commander_cast_count.insert(cmd, 2);
    let jeska = g.add_card_to_hand(0, catalog::jeska_thrice_reborn());
    g.players[0].mana_pool.add(Color::Red, 3);
    cast(&mut g, 0, jeska, None).expect("cast Jeska");
    assert_eq!(g.battlefield_find(jeska).unwrap().counter_count(crabomination::card::CounterType::Loyalty), 2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    activate_loyalty(&mut g, jeska, 0, Some(Target::Permanent(bear)), None);
    let life = g.players[1].life;
    attack(&mut g, &[bear]);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life - 6, "2 power, tripled");
}

/// Jeska's −X: X damage to the target, X loyalty paid. (A headless seat's
/// slots 2 and 3 are the engine's auto-fill.)
#[test]
fn jeska_minus_x_pays_x_and_deals_x() {
    let mut g = pod(3);
    let jeska = g.add_card_to_battlefield(0, catalog::jeska_thrice_reborn());
    g.battlefield_find_mut(jeska).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 3);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    activate_loyalty(&mut g, jeska, 1, Some(Target::Permanent(a)), Some(2));
    assert!(g.battlefield_find(a).is_none(), "2 damage kills the Bears");
    assert!(g.battlefield_find(mine).is_some_and(|c| c.damage == 0), "never her controller's");
    assert_eq!(g.battlefield_find(jeska).unwrap().counter_count(crabomination::card::CounterType::Loyalty), 1);
}

/// CR 115.1 — Jeska's "each of up to three targets" may name a player beside
/// the creature: the auto-fill past the declared target hits a face too.
#[test]
fn jeska_minus_x_fills_a_player_slot() {
    let mut g = pod(3);
    let jeska = g.add_card_to_battlefield(0, catalog::jeska_thrice_reborn());
    g.battlefield_find_mut(jeska).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 3);
    let life: i32 = (1..3).map(|p| g.players[p].life).sum();
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    activate_loyalty(&mut g, jeska, 1, Some(Target::Permanent(b)), Some(2));
    assert!(g.battlefield_find(b).is_none());
    assert_eq!((1..3).map(|p| g.players[p].life).sum::<i32>(), life - 2, "an opponent took the X too");
}

/// CR 602.2b + 601.2c — a prompting seat names every target of Jeska's −X as
/// it activates: slot 2 is asked (its own creature is a legal pick, the
/// slot-0 creature is not — CR 115.3), slot 3 is declined, and only the
/// named targets take X. Nothing is paid until the targets are named.
#[test]
fn jeska_minus_x_asks_a_prompting_seat_for_each_extra_target() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = pod(3);
    g.players[0].wants_ui = true;
    let jeska = g.add_card_to_battlefield(0, catalog::jeska_thrice_reborn());
    g.battlefield_find_mut(jeska).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 3);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: jeska, ability_index: 1, target: Some(Target::Permanent(a)), x_value: Some(2),
    })
    .expect("announce");
    let Some(Decision::ChooseTarget { legal, optional, .. }) = g.pending_decision.as_ref().map(|d| &d.decision) else {
        panic!("slot 2 is asked");
    };
    assert!(*optional, "up to three");
    assert!(legal.contains(&Target::Permanent(mine)) && legal.contains(&Target::Player(2)));
    assert!(!legal.contains(&Target::Permanent(a)), "slot 0's creature is not offered again");
    assert_eq!(g.battlefield_find(jeska).unwrap().counter_count(crabomination::card::CounterType::Loyalty), 3, "unpaid");
    g.submit_decision(DecisionAnswer::Target(Target::Permanent(mine))).expect("slot 2");
    assert!(matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::ChooseTarget { .. })), "slot 3 is asked");
    g.submit_decision(DecisionAnswer::DeclineTarget).expect("decline slot 3");
    drain_stack(&mut g);
    assert!(g.battlefield_find(a).is_none() && g.battlefield_find(mine).is_none(), "both named creatures took 2");
    assert!(g.battlefield_find(b).is_some_and(|c| c.damage == 0), "the unnamed one did not");
    assert_eq!(g.players.iter().map(|p| p.life).collect::<Vec<_>>(), life, "no player was named");
    assert_eq!(g.battlefield_find(jeska).unwrap().counter_count(crabomination::card::CounterType::Loyalty), 1);
}

/// Tevesh Szat's +1 draws a third card when the sacrificed permanent was a
/// commander (any player's, CR 903.3); the −10 takes every commander, on the
/// battlefield and in each command zone.
#[test]
fn tevesh_szat_rewards_a_commander_sacrifice_and_steals_every_commander() {
    let mut g = pod(3);
    let mine = g.seat_commanders(0, vec![catalog::grizzly_bears()])[0];
    let pos = g.players[0].command.iter().position(|c| c.id == mine).unwrap();
    let card = g.players[0].command.remove(pos);
    g.battlefield.push(card);
    let szat = g.add_card_to_battlefield(0, catalog::tevesh_szat_doom_of_fools());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    let hand = g.players[0].hand.len();
    activate_loyalty(&mut g, szat, 1, None, None);
    assert_eq!(g.players[0].hand.len(), hand + 3, "two, and one for the commander");

    let mut g = pod(3);
    let theirs = g.seat_commanders(1, vec![catalog::serra_angel()])[0];
    let other = g.seat_commanders(2, vec![catalog::craw_wurm()])[0];
    let pos = g.players[2].command.iter().position(|c| c.id == other).unwrap();
    let card = g.players[2].command.remove(pos);
    g.battlefield.push(card);
    g.battlefield_find_mut(other).unwrap().controller = 2;
    let szat = g.add_card_to_battlefield(0, catalog::tevesh_szat_doom_of_fools());
    g.battlefield_find_mut(szat).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 6);
    activate_loyalty(&mut g, szat, 2, None, None);
    for id in [theirs, other] {
        assert_eq!(g.battlefield_find(id).map(|c| c.controller), Some(0), "{id:?} is ours");
    }
}

/// CR 508.1g / 119.4 — Sivitri's +1: attacking her controller costs 2 life
/// per creature until their next turn; a declaration costing more life than
/// the attacker has is refused, and the bot trims to what it can pay.
#[test]
fn sivitri_taxes_attackers_in_life() {
    let setup = |life: i32| {
        let mut g = pod(3);
        let sivitri = g.add_card_to_battlefield(0, catalog::sivitri_dragon_master());
        activate_loyalty(&mut g, sivitri, 0, None, None);
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.step = TurnStep::DeclareAttackers;
        g.players[1].life = life;
        let bears: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears())).collect();
        for &b in &bears {
            g.clear_sickness(b);
        }
        (g, bears)
    };
    let (mut g, bears) = setup(40);
    let at_zero = |b: &[CardId]| GameAction::DeclareAttackers(b.iter().map(|&a| Attack { attacker: a, target: AttackTarget::Player(0) }).collect());
    g.perform_action(at_zero(&bears)).expect("two attackers for 4 life");
    assert_eq!(g.players[1].life, 36);

    let (mut g, bears) = setup(3);
    assert!(g.perform_action(at_zero(&bears)).is_err(), "4 life from 3");
    let picked = crabomination::server::bot::pick_attacks(&g, 1);
    let taxed = picked.iter().filter(|a| a.target == AttackTarget::Player(0)).count() as i32;
    assert!(2 * taxed < 3, "the bot keeps the tax under its life: {picked:?}");
}

/// Elminster's +2 draws and scries 2; the scry makes the next instant cost
/// {2} less. −3 makes a Faerie Dragon per point of the exiled card's mana
/// value.
#[test]
fn elminster_scry_discount_and_faerie_dragons() {
    let mut g = pod(3);
    let elminster = g.add_card_to_battlefield(0, catalog::elminster());
    activate_loyalty(&mut g, elminster, 0, None, None);
    let tt = g.add_card_to_hand(0, catalog::think_twice());
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, 0, tt, None).expect("Think Twice for {U} after scry 2");

    let mut g = pod(3);
    let elminster = g.add_card_to_battlefield(0, catalog::elminster());
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::serra_angel());
    let before = g.battlefield.len();
    activate_loyalty(&mut g, elminster, 1, None, None);
    assert_eq!(g.battlefield.len(), before + 5, "Serra Angel is mana value 5");
}

/// Tasha's +1 exiles an opponent's instant or sorcery with a page counter;
/// her −3 casts it free — a spell she doesn't own, so a 3/3 Demon follows.
#[test]
fn tasha_pages_opposing_spells_and_casts_them() {
    use crabomination::card::CounterType;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = pod(3);
    let tasha = g.add_card_to_battlefield(0, catalog::tasha_the_witch_queen());
    let bolt = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    activate_loyalty(&mut g, tasha, 0, Some(Target::Permanent(bolt)), None);
    let paged = g.exile.iter().find(|c| c.id == bolt).expect("Bolt exiled");
    assert_eq!(paged.counter_count(CounterType::Page), 1, "CR 400.7: the effect that moved it finds it");
    // The −3's pick among paged cards (rulings pass: the controller's
    // choice, not the priciest), then the cast's own "may".
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(0), DecisionAnswer::Bool(true)]));
    g.battlefield_find_mut(tasha).unwrap().add_counters(CounterType::Loyalty, 3);
    let hand = g.players[0].hand.len();
    let before = g.battlefield.len();
    g.battlefield_find_mut(tasha).unwrap().loyalty_uses_this_turn = 0;
    activate_loyalty(&mut g, tasha, 1, None, None);
    assert!(g.exile.iter().all(|c| c.id != bolt), "Bolt was cast from exile");
    assert_eq!(g.battlefield.len(), before + 1, "a spell she doesn't own: one Demon");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Demon"));
    let _ = hand;
}

/// CR 601.2c — Tasha's +1 targets up to one instant or sorcery in *each*
/// opponent's graveyard: the declared slot is one seat's, the auto-fill takes
/// the other opponent's, and her own graveyard is never a target.
#[test]
fn tasha_pages_one_card_from_each_opponents_graveyard() {
    use crabomination::card::CounterType;
    let mut g = pod(3);
    let tasha = g.add_card_to_battlefield(0, catalog::tasha_the_witch_queen());
    let a = g.add_card_to_graveyard(1, catalog::lightning_bolt());
    let b = g.add_card_to_graveyard(2, catalog::lightning_bolt());
    let mine = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    activate_loyalty(&mut g, tasha, 0, Some(Target::Permanent(a)), None);
    for id in [a, b] {
        let c = g.exile.iter().find(|c| c.id == id).expect("each opponent's Bolt exiled");
        assert_eq!(c.counter_count(CounterType::Page), 1);
    }
    assert!(g.players[0].graveyard.iter().any(|c| c.id == mine), "not her own");
}

/// Jon Irenicus's end step hands a creature to an opponent: two +1/+1
/// counters, tapped, goaded for the rest of the game (CR 701.15), can't be
/// sacrificed; when it attacks, its owner draws.
#[test]
fn jon_irenicus_gifts_a_goaded_creature_and_draws_when_it_attacks() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::jon_irenicus_shattered_one());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    let c = g.battlefield_find(bear).unwrap();
    let new_owner = c.controller;
    assert_ne!(new_owner, 0, "an opponent controls it");
    assert!(c.tapped && c.counter_count(crabomination::card::CounterType::PlusOnePlusOne) == 2);
    assert!(g.computed_permanent(bear).unwrap().keywords().has_kw(&Keyword::CantBeSacrificed));

    g.battlefield_find_mut(bear).unwrap().tapped = false;
    g.clear_sickness(bear);
    g.active_player_idx = new_owner;
    g.priority.player_with_priority = new_owner;
    g.step = TurnStep::DeclareAttackers;
    let other = if new_owner == 1 { 2 } else { 1 };
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(other) }]))
        .expect("the goaded Bears attack someone else");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "its owner draws");
}

fn activate(g: &mut GameState, seat: usize, card: CardId, index: usize) {
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::ActivateAbility {
        card_id: card,
        ability_index: index,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("activate");
    drain_stack(g);
}

/// Aloy discovers only when an artifact creature attacks, for the greatest
/// power among them (Juggernaut's 5 finds the top Bears).
#[test]
fn aloy_discovers_for_attacking_artifact_creatures() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::aloy_savior_of_meridian());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let lib = g.players[0].library.len();
    attack(&mut g, &[bear]);
    assert_eq!(g.players[0].library.len(), lib, "no artifact creature attacked");

    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::aloy_savior_of_meridian());
    let jugg = g.add_card_to_battlefield(0, catalog::juggernaut());
    let lib = g.players[0].library.len();
    attack(&mut g, &[jugg]);
    assert_eq!(g.players[0].library.len(), lib - 1, "discover took the top Bears");
}

/// Kibo: every seat gets a Banana (mana and 2 life); an opponent's artifact
/// dying grows Kibo, a Monkey — CR 603.10: the sacrificed token is read by its
/// last-known controller; attacking, the defender sacrifices an artifact.
#[test]
fn kibo_hands_out_bananas_and_eats_artifacts() {
    let mut g = pod(3);
    let kibo = g.add_card_to_battlefield(0, catalog::kibo_uktabi_prince());
    g.clear_sickness(kibo);
    activate(&mut g, 0, kibo, 0);
    let banana = |g: &GameState, seat: usize| {
        g.battlefield.iter().find(|c| c.controller == seat && c.definition.name == "Banana").map(|c| c.id)
    };
    assert!((0..3).all(|s| banana(&g, s).is_some()), "each player has a Banana");

    let life = g.players[1].life;
    let theirs = banana(&g, 1).unwrap();
    activate(&mut g, 1, theirs, 0);
    assert_eq!(g.players[1].life, life + 2);
    assert_eq!(g.players[1].mana_pool.total(), 1);
    assert_eq!(pt(&g, kibo), (3, 3), "an opponent's artifact died: +1/+1 on the Monkey");

    g.battlefield_find_mut(kibo).unwrap().tapped = false;
    attack(&mut g, &[kibo]);
    assert!(banana(&g, 1).is_none() && banana(&g, 2).is_some(), "seat 1 sacrificed its artifact");
}

/// Shilgengar: a sacrificed creature makes one Blood, an Angel as many as its
/// toughness; six Blood tokens return every creature card with a finality
/// counter, as Vampires.
#[test]
fn shilgengar_bleeds_angels_and_raises_vampires() {
    use crabomination::card::{CounterType, CreatureType};
    let mut g = pod(3);
    let shil = g.add_card_to_battlefield(0, catalog::shilgengar_sire_of_famine());
    let blood = |g: &GameState| g.battlefield.iter().filter(|c| c.definition.name == "Blood").count();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    activate(&mut g, 0, shil, 0);
    assert_eq!(blood(&g), 1);
    g.add_card_to_battlefield(0, catalog::serra_angel());
    activate(&mut g, 0, shil, 0);
    assert_eq!(blood(&g), 5, "the Angel's toughness 4");
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    activate(&mut g, 0, shil, 0);
    assert_eq!(blood(&g), 6);

    g.players[0].mana_pool.add(Color::Black, 3);
    activate(&mut g, 0, shil, 1);
    assert_eq!(blood(&g), 0, "six Blood tokens paid");
    let back: Vec<_> = g.battlefield.iter().filter(|c| c.controller == 0 && !c.is_token && c.id != shil).map(|c| c.id).collect();
    assert_eq!(back.len(), 3, "both Bears and the Angel");
    for id in back {
        let c = g.battlefield_find(id).unwrap();
        assert_eq!(c.counter_count(CounterType::Finality), 1);
        assert!(g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&CreatureType::Vampire));
    }
}

/// Goro-Goro and Satoru: combat damage from creatures that entered THIS turn
/// makes one 5/5 flying Dragon Spirit per damaged player (CR 603.2c "one or
/// more"), however many of them connected; an old creature makes none.
#[test]
fn goro_goro_makes_a_dragon_for_this_turns_entrants() {
    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::goro_goro_and_satoru());
    let fresh: Vec<CardId> = (0..2).map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears())).collect();
    for &id in &fresh {
        g.battlefield_find_mut(id).unwrap().entered_turn = Some(g.turn_number);
    }
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(old).unwrap().entered_turn = Some(g.turn_number - 1);
    attack(&mut g, &[fresh[0], fresh[1], old]);
    advance_to(&mut g, TurnStep::PostCombatMain);
    let dragons: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Dragon Spirit").collect();
    assert_eq!(dragons.len(), 1, "one batch, one Dragon");
    assert!(dragons[0].definition.keywords.contains(&Keyword::Flying));

    let mut g = pod(3);
    g.add_card_to_battlefield(0, catalog::goro_goro_and_satoru());
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(old).unwrap().entered_turn = Some(g.turn_number - 1);
    attack(&mut g, &[old]);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert!(g.battlefield.iter().all(|c| c.definition.name != "Dragon Spirit"));
}
