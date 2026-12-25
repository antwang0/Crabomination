//! The two-hundred-twenty-ninth run, third part: copies of spells, tables of
//! more than two, taxes and doublers on much-played cards.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::*;
use crabomination::mana::Color;

fn tokens(g: &GameState, p: usize) -> usize {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == p).count()
}

fn life(g: &GameState, p: usize) -> i32 {
    g.players[p].life
}

/// CR 707.10f — a copy of a creature spell becomes a token, not legendary when
/// Double Major says so, and enters with its trigger.
#[test]
fn cr_707_10f_a_copied_permanent_spell_is_a_token() {
    let mut g = game(2);
    let id = put_on_stack(&mut g, 0, catalog::isamaru_hound_of_konda(), None);
    let twice = g.add_card_to_hand(0, catalog::double_major());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(twice, perm(id))));
    drain_stack(&mut g);
    assert_eq!(tokens(&g, 0), 1);
    assert!(on_board(&g, id), "the copy isn't legendary");
}

/// CR 707.10 / 107.3 — a copy of an X spell keeps X; Walking Ballista's token
/// has its counters.
#[test]
fn cr_707_10_a_copied_x_creature_keeps_x() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::walking_ballista());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain_x(id, 3)));
    let engine = g.add_card_to_battlefield(0, catalog::lithoform_engine());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, ability(engine, 2, perm(id))));
    drain_stack(&mut g);
    let copy = g.battlefield.iter().find(|c| c.is_token).expect("a token").id;
    assert_eq!((pt(&g, id), pt(&g, copy)), ((3, 3), (3, 3)));
}

/// CR 601.2f — Hinata, Dawn-Crowned: your spell costs {1} less a target,
/// an opponent's {1} more.
#[test]
fn cr_601_2f_hinata_counts_targets() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hinata_dawn_crowned());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.active_player_idx = 1;
    pool(&mut g, 1, 0, 0);
    g.players[1].mana_pool.add(Color::Red, 1);
    assert!(!act(&mut g, 1, plain(bolt, Some(Target::Player(0)))));
    g.players[1].mana_pool.add_colorless(1);
    assert!(act(&mut g, 1, plain(bolt, Some(Target::Player(0)))));
}

/// CR 701.34 — proliferate reaches poison, loyalty and a Saga's lore.
#[test]
fn cr_701_34_proliferate_reaches_everything() {
    let mut g = game(2);
    g.players[1].poison_counters = 2;
    let saga = play(&mut g, 0, catalog::history_of_benalia(), None);
    assert_eq!(tokens(&g, 0), 1);
    g.add_card_to_battlefield(0, catalog::atraxa_praetors_voice());
    step_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(saga).unwrap().counter_count(CounterType::Lore), 2);
    assert_eq!(tokens(&g, 0), 2, "chapter II");
    assert_eq!(g.players[1].poison_counters, 3);
}

/// CR 702.103f — a bestowed Boon Satyr whose host dies stays as a creature.
#[test]
fn cr_702_103f_bestow_outlives_its_host() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let satyr = g.add_card_to_hand(0, catalog::boon_satyr());
    let bestow = GameAction::CastBestow { card_id: satyr, target: perm(bear), additional_targets: vec![], mode: None, x_value: None };
    assert!(go(&mut g, 0, bestow));
    assert_eq!(pt(&g, bear), (6, 4));
    assert!(!g.computed_permanent(satyr).unwrap().card_types().contains(&CardType::Creature));
    play(&mut g, 1, catalog::murder(), perm(bear));
    assert_eq!(pt(&g, satyr), (4, 2));
}

/// CR 608.3b / 702.103e — with its target gone, a bestowed spell resolves as a
/// creature.
#[test]
fn cr_702_103e_bestow_without_its_target() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let satyr = g.add_card_to_hand(0, catalog::boon_satyr());
    let bestow = GameAction::CastBestow { card_id: satyr, target: perm(bear), additional_targets: vec![], mode: None, x_value: None };
    fund(&mut g, 0);
    g.active_player_idx = 0;
    assert!(act(&mut g, 0, bestow));
    let kill = g.add_card_to_hand(1, catalog::murder());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(kill, perm(bear))));
    drain_stack(&mut g);
    assert_eq!(pt(&g, satyr), (4, 2));
}

/// CR 800.4a — a player who leaves takes their Control Magic with them: the
/// creature is its owner's again.
#[test]
fn cr_800_4a_a_leaver_ends_their_control_effects() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::control_magic(), perm(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 0);
    g.concede(0);
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 1);
}

/// CR 800.4a / 610.3 — and their Banisher Priest gives its card back.
#[test]
fn cr_800_4a_a_leavers_exile_ends() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::banisher_priest(), None);
    assert!(exiled(&g, bear));
    g.concede(0);
    assert!(on_board(&g, bear));
}

/// CR 800.4a — a creature a leaver stole for the turn stays with nobody but its
/// owner; one the leaver owned goes, whoever controls it.
#[test]
fn cr_800_4a_a_leavers_own_cards_leave() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 1, catalog::control_magic(), perm(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().controller, 1);
    g.concede(0);
    assert!(!on_board(&g, bear) && !g.players[1].graveyard.iter().any(|c| c.id == bear));
}

/// CR 508.1h — taxes of two Ghostly Prison-likes add up, a creature at a time.
#[test]
fn cr_508_1h_attack_taxes_add_up() {
    for (mana, ok) in [(7, false), (8, true)] {
        let mut g = game(2);
        g.add_card_to_battlefield(1, catalog::propaganda());
        g.add_card_to_battlefield(1, catalog::ghostly_prison());
        let two = [0, 0].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
        for id in two {
            g.clear_sickness(id);
        }
        step_to(&mut g, TurnStep::DeclareAttackers);
        pool(&mut g, 0, 0, mana);
        let attacks = two.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(1) }).collect();
        assert_eq!(g.perform_action(GameAction::DeclareAttackers(attacks)).is_ok(), ok, "{mana}");
    }
}

/// CR 506.1 — Aurelia's second combat: untapped attackers attack again,
/// her trigger once a turn.
#[test]
fn cr_506_1_aurelias_second_combat() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(0, catalog::aurelia_the_warleader());
    g.active_player_idx = 0;
    for _ in 0..2 {
        attack(&mut g, &[angel], 1);
        drain_stack(&mut g);
        step_to(&mut g, TurnStep::CombatDamage);
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life(&g, 1), 14);
}

/// CR 104.3b — Platinum Angel: at zero life its controller plays on, and
/// loses as it leaves.
#[test]
fn cr_104_3b_platinum_angel_leaving() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(0, catalog::platinum_angel());
    g.players[0].life = 3;
    play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    assert!(!g.is_game_over());
    play(&mut g, 1, catalog::disenchant(), perm(angel));
    assert_eq!(g.game_over, Some(Some(1)));
}

/// CR 605.3b — Basalt Monolith untaps with its own mana; Rings of Brighthearth
/// never copy a mana ability.
#[test]
fn cr_605_3b_a_mana_ability_isnt_copied() {
    let mut g = game(2);
    let rock = g.add_card_to_battlefield(0, catalog::basalt_monolith());
    g.add_card_to_battlefield(0, catalog::rings_of_brighthearth());
    script(&mut g, vec![DecisionAnswer::Bool(true); 3]);
    pool(&mut g, 0, 0, 5);
    assert!(act(&mut g, 0, ability(rock, 0, None)));
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 8);
}

/// CR 603.6c — Thragtusk blinked: its leaving makes a Beast, its return gains
/// five more.
#[test]
fn cr_603_6c_a_blinked_thragtusk() {
    let mut g = game(2);
    let tusk = play(&mut g, 0, catalog::thragtusk(), None);
    assert_eq!(life(&g, 0), 25);
    play(&mut g, 0, catalog::cloudshift(), perm(tusk));
    assert_eq!((life(&g, 0), tokens(&g, 0)), (30, 1));
}

/// CR 603.3d — an enters trigger with no legal target is removed: Restoration
/// Angel alone.
#[test]
fn cr_603_3d_restoration_angel_alone() {
    let mut g = game(2);
    let id = play(&mut g, 0, catalog::restoration_angel(), None);
    assert!(on_board(&g, id));
}

/// CR 614.5 — Notion Thief takes an opponent's whole wheel.
#[test]
fn cr_614_5_notion_thief_and_a_wheel() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::notion_thief());
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    play(&mut g, 0, catalog::wheel_of_fortune(), None);
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (14, 0));
}

/// CR 614.6 — Alms Collector: an opponent's draw of four is a card each.
#[test]
fn cr_614_6_alms_collector() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::alms_collector());
    play(&mut g, 0, catalog::wheel_of_fortune(), None);
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (1, 8));
}

/// CR 101.2 — Spirit of the Labyrinth: a second draw this turn doesn't happen,
/// for either player.
#[test]
fn cr_101_2_spirit_of_the_labyrinth() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::spirit_of_the_labyrinth());
    play(&mut g, 0, catalog::brainstorm(), None);
    assert!(g.players[0].hand.is_empty(), "one drawn, one put back of two");
}

/// CR 603.2 / 118.12 — Rhystic Study's tax is asked of the caster for each
/// spell.
#[test]
fn cr_118_12_rhystic_study() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::rhystic_study());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(false), DecisionAnswer::Bool(true)]);
    play(&mut g, 1, catalog::ornithopter(), None);
    assert_eq!(g.players[0].hand.len(), 0, "paid");
    play(&mut g, 1, catalog::ornithopter(), None);
    assert_eq!(g.players[0].hand.len(), 1);
}

/// CR 702.40a — storm counts every player's earlier spells, and its copies are
/// aimed anew.
#[test]
fn cr_702_40a_storm_counts_the_table() {
    let mut g = game(3);
    play(&mut g, 0, catalog::ornithopter(), None);
    put_on_stack(&mut g, 0, catalog::memnite(), None);
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(bolt, Some(Target::Player(2)))));
    drain_stack(&mut g);
    let total: i32 = (0..3).map(|p| life(&g, p)).sum();
    play(&mut g, 0, catalog::grapeshot(), Some(Target::Player(2)));
    assert_eq!(total - (0..3).map(|p| life(&g, p)).sum::<i32>(), 4);
}

/// CR 614.1 / 616.1 — Furnace of Rath and Torbran: the player dealt damage picks
/// the order; three red damage is at least eight either way.
#[test]
fn cr_616_1_torbran_and_furnace() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::torbran_thane_of_red_fell());
    g.add_card_to_battlefield(0, catalog::furnace_of_rath());
    play(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    // (3 x 2) + 2: the affected player's cheapest order (CR 616.1e).
    assert_eq!(20 - life(&g, 1), 8);
}

/// CR 702.11b — Leyline of Sanctity: an opponent's Bolt can't aim at the player,
/// its controller's can, and an untargeted drain still works.
#[test]
fn cr_702_11b_leyline_of_sanctity() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::leyline_of_sanctity());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    assert!(!go(&mut g, 0, plain(bolt, Some(Target::Player(1)))));
    play(&mut g, 0, catalog::gray_merchant_of_asphodel(), None);
    assert_eq!(life(&g, 1), 18);
    let own = g.add_card_to_hand(1, catalog::lightning_bolt());
    assert!(go(&mut g, 1, plain(own, Some(Target::Player(1)))));
}

/// CR 602.2b — Training Grounds takes {2} off, never the last mana.
#[test]
fn cr_602_2b_training_grounds() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::training_grounds());
    let ballista = g.add_card_to_battlefield(0, catalog::walking_ballista());
    g.battlefield_find_mut(ballista).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    pool(&mut g, 0, 0, 2);
    let index = catalog::walking_ballista().activated_abilities.iter().position(|a| !a.mana_cost.symbols.is_empty()).unwrap();
    assert!(act(&mut g, 0, ability(ballista, index, None)));
    drain_stack(&mut g);
    assert_eq!((pt(&g, ballista), g.players[0].mana_pool.total()), ((2, 2), 0), "four less two");
}

/// CR 701.21 — Smokestack: each player sacrifices on
/// their own upkeep, their own pick.
#[test]
fn cr_701_21_smokestack() {
    let mut g = game(2);
    let stack = g.add_card_to_battlefield(0, catalog::smokestack());
    g.battlefield_find_mut(stack).unwrap().add_counters(CounterType::Soot, 1);
    let theirs = [0, 0].map(|_| g.add_card_to_battlefield(1, catalog::island()));
    main_of(&mut g, 1);
    assert_eq!(theirs.iter().filter(|&&l| on_board(&g, l)).count(), 1);
}

/// CR 601.2f — Terror of the Peaks: a spell aimed at it costs its caster three
/// life (an additional cost), and a creature entering burns for its live power.
#[test]
fn cr_601_2f_terror_of_the_peaks() {
    let mut g = game(2);
    let dragon = g.add_card_to_battlefield(0, catalog::terror_of_the_peaks());
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(life(&g, 1), 17, "three with the anthem");
    g.players[1].life = 2;
    let kill = g.add_card_to_hand(1, catalog::murder());
    assert!(!go(&mut g, 1, plain(kill, perm(dragon))), "three life from two");
    g.players[1].life = 5;
    assert!(go(&mut g, 1, plain(kill, perm(dragon))));
    assert_eq!(life(&g, 1), 2);
}

/// CR 702.12b — Avacyn, Angel of Hope survives a Wrath with the rest; lethal
/// damage too, but not zero toughness.
#[test]
fn cr_702_12b_avacyns_indestructible_board() {
    let mut g = game(2);
    let avacyn = g.add_card_to_battlefield(0, catalog::avacyn_angel_of_hope());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 1, catalog::wrath_of_god(), None);
    play(&mut g, 1, catalog::lightning_bolt(), perm(bear));
    assert!(on_board(&g, avacyn) && on_board(&g, bear));
    play(&mut g, 1, catalog::dismember(), perm(bear));
    assert!(!on_board(&g, bear));
}

/// CR 603.7 / 400.7 — Gift of Immortality returns with the creature it brought
/// back, at the next end step.
#[test]
fn cr_303_4_gift_of_immortality() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gift = play(&mut g, 0, catalog::gift_of_immortality(), perm(bear));
    play(&mut g, 0, catalog::murder(), perm(bear));
    assert!(on_board(&g, bear) && !on_board(&g, gift));
    step_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(gift).and_then(|c| c.attached_to), Some(bear));
}

/// CR 702.40a — Remand on a storm spell leaves its
/// copies.
#[test]
fn cr_702_40a_a_remanded_storm_spell() {
    let mut g = game(2);
    play(&mut g, 0, catalog::ornithopter(), None);
    let shot = put_on_stack(&mut g, 0, catalog::grapeshot(), Some(Target::Player(1)));
    let stop = g.add_card_to_hand(1, catalog::remand());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(stop, perm(shot))));
    drain_stack(&mut g);
    assert!(held(&g, 0, shot));
    assert_eq!(life(&g, 1), 19, "the copy");
}

/// CR 701.6a — Memory Lapse puts it on top, Dissipate exiles it, an uncounterable
/// Carnage Tyrant shrugs both off.
#[test]
fn cr_701_6a_where_a_countered_spell_goes() {
    let mut g = game(2);
    for (def, place) in [(catalog::memory_lapse(), 0), (catalog::dissipate(), 1)] {
        let id = put_on_stack(&mut g, 0, catalog::grizzly_bears(), None);
        let stop = g.add_card_to_hand(1, def);
        fund(&mut g, 1);
        assert!(act(&mut g, 1, plain(stop, perm(id))));
        drain_stack(&mut g);
        assert_eq!((g.players[0].library.first().map(|c| c.id) == Some(id), exiled(&g, id)), (place == 0, place == 1));
    }
    let id = put_on_stack(&mut g, 0, catalog::carnage_tyrant(), None);
    let stop = g.add_card_to_hand(1, catalog::dissipate());
    fund(&mut g, 1);
    act(&mut g, 1, plain(stop, perm(id)));
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

/// CR 603.6a — a haste grant from Dragon Tempest and its damage count the live
/// Dragons as it resolves.
#[test]
fn cr_608_2h_dragon_tempest_counts_on_resolution() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::dragon_tempest());
    g.add_card_to_battlefield(0, catalog::shivan_dragon());
    let id = play(&mut g, 0, catalog::shivan_dragon(), None);
    assert!(has(&g, id, &Keyword::Haste));
    assert_eq!(life(&g, 1), 18);
}

/// CR 603.10a — Syr Konrad and a mass death: a point for each other creature
/// that died, and for each creature card leaving a graveyard.
#[test]
fn cr_603_10a_syr_konrad() {
    let mut g = game(2);
    let konrad = g.add_card_to_battlefield(0, catalog::syr_konrad_the_grim());
    for _ in 0..2 {
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
    }
    play(&mut g, 1, catalog::day_of_judgment(), None);
    assert!(!on_board(&g, konrad));
    assert_eq!(life(&g, 1), 18);
}

/// CR 615.5 — Deflecting Palm: the damage is prevented and dealt to
/// the source's controller.
#[test]
fn cr_615_5_deflecting_palm() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::serra_angel());
    attack(&mut g, &[a], 1);
    let palm = g.add_card_to_hand(1, catalog::deflecting_palm());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(palm, None)));
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((life(&g, 0), life(&g, 1)), (16, 20));
}

/// CR 202.3e — Sun Titan returns a permanent card of mana value three
/// or less: X is zero in a graveyard.
#[test]
fn cr_202_3e_sun_titan_and_an_x_card() {
    let mut g = game(2);
    let ballista = g.add_card_to_graveyard(0, catalog::hangarback_walker());
    script(&mut g, vec![DecisionAnswer::Bool(true); 2]);
    play(&mut g, 0, catalog::sun_titan(), None);
    assert!(buried(&g, 0, ballista) && !g.battlefield.iter().any(|c| c.id == ballista), "a 0/0 died again");
}

/// CR 611.2a — High Tide outlasts the phase, its mana doesn't.
#[test]
fn cr_611_2a_high_tide_lasts_the_turn() {
    let mut g = game(2);
    let island = g.add_card_to_battlefield(0, catalog::island());
    play(&mut g, 0, catalog::high_tide(), None);
    step_to(&mut g, TurnStep::PostCombatMain);
    pool(&mut g, 0, 0, 0);
    assert!(act(&mut g, 0, ability(island, 0, None)));
    assert_eq!(g.players[0].mana_pool.total(), 2);
}
