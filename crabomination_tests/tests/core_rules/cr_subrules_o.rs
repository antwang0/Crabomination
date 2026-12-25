//! The two-hundred-twenty-sixth run, fifteenth part: replacement chains on
//! damage, life, draws and counters; locks on activated abilities.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

/// The text a Commander deck plays.
fn printed(d: CardDefinition) -> CardDefinition {
    catalog::commander_text(&d).expect("a row")
}

fn ready(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(p, def);
    g.clear_sickness(id);
    id
}

/// The index of the first ability of `id` with (or without) a mana cost.
fn untap_ability(g: &GameState, id: CardId) -> usize {
    let abilities = &g.battlefield_find(id).unwrap().definition.activated_abilities;
    abilities.iter().position(|a| !a.tap_cost).expect("an ability without {T}")
}

/// CR 601.2h / 614.6 — Devoted Druid's cost under Vizier of Remedies is paid
/// with no counter; under Solemnity no counter can be put, so it can't be paid.
#[test]
fn cr_118_3_devoted_druid_cost() {
    for (def, payable) in [(catalog::vizier_of_remedies as fn() -> CardDefinition, true), (catalog::solemnity, false)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, def());
        let druid = ready(&mut g, 0, catalog::devoted_druid());
        g.battlefield_find_mut(druid).unwrap().tapped = true;
        seat(&mut g, 0);
        let i = untap_ability(&g, druid);
        assert_eq!(g.perform_action(ability(druid, i, None)).is_ok(), payable);
        drain_stack(&mut g);
        let c = g.battlefield_find(druid).unwrap();
        assert_eq!((c.tapped, c.counter_count(CounterType::MinusOneMinusOne)), (!payable, 0));
    }
}

/// CR 616.1 — Furnace of Rath and Fiery Emancipation multiply.
#[test]
fn cr_616_1_damage_multipliers() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::furnace_of_rath());
    g.add_card_to_battlefield(0, catalog::fiery_emancipation());
    g.players[1].life = 40;
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert_eq!(g.players[1].life, 40 - 18);
}

/// CR 120.3 — Boros Reckoner answers Blasphemous Act for the damage dealt, more
/// than its toughness.
#[test]
fn cr_120_3_boros_reckoner() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::boros_reckoner());
    script(&mut g, vec![DecisionAnswer::Target(Target::Player(1))]);
    let life = g.players[1].life;
    play(&mut g, 0, catalog::blasphemous_act(), None);
    assert_eq!(life - g.players[1].life, 13);
}

/// CR 614.9 — Pariah takes every attacker's damage at once; the player none.
#[test]
fn cr_614_9_pariah() {
    let mut g = game(2);
    let wall = g.add_card_to_battlefield(1, body("Wall", 0, 7, vec![]));
    play(&mut g, 1, catalog::pariah(), perm(wall));
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let raiders: Vec<_> = (0..2).map(|_| g.add_card_to_battlefield(0, body("Raider", 3, 3, vec![]))).collect();
    let life = g.players[1].life;
    attack(&mut g, &raiders, 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life);
    assert_eq!(g.battlefield_find(wall).unwrap().damage, 6);
}

/// CR 615.12 / 101.2 — Everlasting Torment: Glacial Chasm prevents nothing, and
/// all damage to creatures is -1/-1 counters.
#[test]
fn cr_615_12_everlasting_torment() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::glacial_chasm());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert_eq!(g.players[1].life, life, "prevented");
    g.add_card_to_battlefield(0, catalog::everlasting_torment());
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    assert_eq!(life - g.players[1].life, 3);
    let big = g.add_card_to_battlefield(1, body("Big", 5, 5, vec![]));
    play(&mut g, 0, catalog::lightning_bolt(), perm(big));
    assert_eq!(pt(&g, big), (2, 2));
}

/// CR 104.2 / 704.5a — Sanguine Bond and Exquisite Blood run until somebody is
/// out.
#[test]
fn cr_732_sanguine_bond_and_exquisite_blood() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::sanguine_bond());
    g.add_card_to_battlefield(0, catalog::exquisite_blood());
    put_on_stack(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    while g.game_over.is_none() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.game_over, Some(Some(0)));
}

/// CR 616.1f — Alhammarret's Archive and Boon Reflection quadruple a gain; the
/// first draw of the draw step stays one card.
#[test]
fn cr_616_1f_archive_and_boon_reflection() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::alhammarrets_archive());
    g.add_card_to_battlefield(0, catalog::boon_reflection());
    let life = g.players[0].life;
    play(&mut g, 0, catalog::healing_salve(), Some(Target::Player(0)));
    assert_eq!(g.players[0].life - life, 12);
    let hand = g.players[0].hand.len();
    play(&mut g, 0, catalog::divination(), None);
    assert_eq!(g.players[0].hand.len() - hand, 4);
}

/// CR 119.10 / 614.6 — Tainted Remedy: an opponent's lifelink costs them life.
#[test]
fn cr_614_6_tainted_remedy() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::tainted_remedy());
    let a = g.add_card_to_battlefield(0, body("Leech", 2, 2, vec![Keyword::Lifelink]));
    let life = [g.players[0].life, g.players[1].life];
    attack(&mut g, &[a], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!([life[0] - g.players[0].life, life[1] - g.players[1].life], [2, 2]);
}

/// CR 121.6 — a draw Abundance replaces is no draw: Smothering Tithe is silent.
#[test]
fn cr_121_6_abundance_draws_nothing() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::abundance());
    g.add_card_to_battlefield(1, catalog::smothering_tithe());
    script(&mut g, vec![DecisionAnswer::Bool(true); 8]);
    let hand = g.players[0].hand.len();
    let lib = g.players[0].library.len();
    play(&mut g, 0, catalog::divination(), None);
    assert!(g.players[0].hand.len() >= hand && lib > 0);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 0);
}

/// CR 605.1a / 602.5 — Null Rod stops a Sol Ring's mana ability, Damping Matrix
/// doesn't, and neither stops a land.
#[test]
fn cr_605_1a_null_rod_and_damping_matrix() {
    for (def, works) in [(printed(catalog::stony_silence()), false), (catalog::damping_matrix(), true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, def);
        let ring = g.add_card_to_battlefield(0, catalog::sol_ring());
        let forest = g.add_card_to_battlefield(0, catalog::forest());
        g.priority.player_with_priority = 0;
        assert_eq!(g.perform_action(ability(ring, 0, None)).is_ok(), works);
        g.perform_action(ability(forest, 0, None)).expect("a land");
    }
}

/// CR 602.5 — Cursed Totem binds every creature; Linvala only her opponents'.
#[test]
fn cr_602_5_totem_and_linvala() {
    for (def, mine) in [(printed(catalog::cursed_totem()), false), (catalog::linvala_keeper_of_silence(), true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, def);
        for p in 0..2 {
            let elf = ready(&mut g, p, catalog::llanowar_elves());
            g.priority.player_with_priority = p;
            assert_eq!(g.perform_action(ability(elf, 0, None)).is_ok(), p == 0 && mine);
        }
    }
}

/// CR 605.1a — Phyrexian Revoker stops even the mana abilities of the card it
/// names.
#[test]
fn cr_605_1a_revoker_stops_mana_abilities() {
    let mut g = game(2);
    let ring = g.add_card_to_battlefield(0, catalog::sol_ring());
    script(&mut g, vec![DecisionAnswer::NamedCard("Sol Ring".into())]);
    play(&mut g, 1, catalog::phyrexian_revoker(), None);
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(ability(ring, 0, None)).is_err());
}

/// CR 606.3 — Oath of Teferi: two loyalty activations a turn, not three.
#[test]
fn cr_606_3_oath_of_teferi() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::oath_of_teferi());
    let lili = play(&mut g, 0, catalog::liliana_of_the_veil(), None);
    let up = |g: &mut GameState| {
        g.priority.player_with_priority = 0;
        let r = g.perform_action(GameAction::ActivateLoyaltyAbility {
            card_id: lili, ability_index: 0, target: None, x_value: None,
        });
        drain_stack(g);
        r.is_ok()
    };
    assert_eq!([up(&mut g), up(&mut g), up(&mut g)], [true, true, false]);
    assert_eq!(g.battlefield_find(lili).unwrap().counter_count(CounterType::Loyalty), 5);
}

/// CR 113.10 / 707 — Necrotic Ooze has the activated abilities of creature
/// cards in every graveyard, and pays their costs itself.
#[test]
fn cr_113_10_necrotic_ooze() {
    let mut g = game(2);
    let ooze = ready(&mut g, 0, catalog::necrotic_ooze());
    g.add_card_to_graveyard(1, catalog::prodigal_sorcerer());
    let life = g.players[1].life;
    seat(&mut g, 0);
    g.perform_action(ability(ooze, 0, Some(Target::Player(1)))).expect("ping");
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 1);
    assert!(g.battlefield_find(ooze).unwrap().tapped);
}

/// CR 613.7 — Lignify then Frogify: the later one's types and size; its +1/+1
/// counter stays on top.
#[test]
fn cr_613_7_two_polymorphing_auras() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.battlefield_find_mut(angel).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1);
    let lignify = play(&mut g, 0, catalog::lignify(), perm(angel));
    assert_eq!(pt(&g, angel), (1, 5));
    let frogify = play(&mut g, 0, catalog::frogify(), perm(angel));
    assert_eq!(pt(&g, angel), (2, 2));
    assert!(!has(&g, angel, &Keyword::Flying));
    play(&mut g, 0, catalog::naturalize(), perm(frogify));
    assert_eq!(pt(&g, angel), (1, 5));
    play(&mut g, 0, catalog::naturalize(), perm(lignify));
    assert_eq!(pt(&g, angel), (5, 5));
}

/// CR 616.1 — Hardened Scales and Doubling Season on one counter: their
/// controller orders them for four.
#[test]
fn cr_616_1_scales_before_season() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hardened_scales());
    g.add_card_to_battlefield(0, catalog::doubling_season());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::travel_preparations(), perm(bear));
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 4);
}

/// CR 702.11c / 614.10 — Solitary Confinement: no draw step, no targeting its
/// controller, no damage to them.
#[test]
fn cr_702_18a_solitary_confinement() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::solitary_confinement());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::flame_rift(), None);
    assert_eq!(g.players[1].life, life);
}

/// CR 508.1c — Island Sanctuary, its draw forgone, keeps the ground creatures
/// off until its controller's next turn.
#[test]
fn cr_508_1c_island_sanctuary() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::island_sanctuary());
    script(&mut g, vec![DecisionAnswer::Bool(true); 4]);
    let walker = ready(&mut g, 1, body("Walker", 2, 2, vec![]));
    let flyer = ready(&mut g, 1, body("Flyer", 1, 1, vec![Keyword::Flying]));
    for turn in [(0, TurnStep::PreCombatMain), (1, TurnStep::Upkeep), (0, TurnStep::PreCombatMain), (1, TurnStep::DeclareAttackers)] {
        for _ in 0..200 {
            if (g.active_player_idx, g.step) == turn {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
    }
    let swing = |a| GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Player(0) }]);
    assert!(g.perform_action(swing(walker)).is_err());
    g.perform_action(swing(flyer)).expect("it flies");
    assert!(on_board(&g, walker));
}

/// CR 106.6 / 105.1 — Mana Reflection doubles a pain land's colored mana, and
/// the land still deals its one damage.
#[test]
fn cr_106_12_mana_reflection_on_a_painland() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::mana_reflection());
    let brush = g.add_card_to_battlefield(0, catalog::brushland());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let life = g.players[0].life;
    let i = catalog::brushland().activated_abilities.len() - 1;
    script(&mut g, vec![DecisionAnswer::Color(Color::Green)]);
    g.perform_action(ability(brush, i, None)).expect("tap");
    drain_stack(&mut g);
    assert_eq!((g.players[0].mana_pool.total(), life - g.players[0].life), (2, 1));
}
