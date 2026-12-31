//! CR 801.5-801.16 — what a limited range of influence does to choices, triggers, attachments, what a card counts, and
//! the end of the game.

use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{multi_player_game, *};
use crabomination::mana::Color;

/// Five seats of range 1, in seat 0's precombat main: seats 1 and 4 are in its range, 2 and 3 aren't.
fn table(cards: &[(usize, fn() -> CardDefinition)]) -> GameState {
    let mut g = multi_player_game(5);
    g.range_of_influence = Some(1);
    g.refresh_range_matrix();
    for seat in 0..5 {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    for (seat, def) in cards {
        let id = g.add_card_to_battlefield(*seat, def());
        g.clear_sickness(id);
    }
    g
}

fn cast(g: &mut GameState, seat: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let card_id = g.add_card_to_hand(seat, def);
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 8);
    }
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(g);
    card_id
}

fn does(g: &mut GameState, seat: usize, effect: Effect) {
    let ev = g.resolve_effect(&effect, &EffectContext::for_ability(CardId(0), seat, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    sweep(g);
}

fn sweep(g: &mut GameState) {
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn lives(g: &GameState) -> Vec<i32> {
    g.players.iter().map(|p| p.life).collect()
}

fn named(g: &GameState, name: &str) -> CardId {
    g.battlefield.iter().find(|c| c.definition.name == name).unwrap().id
}

/// CR 801.10 — "each opponent" and "each player" are the ones in range.
#[test]
fn cr_801_10_each_opponent_in_range() {
    let mut g = table(&[]);
    let hands: Vec<_> = g.players.iter().map(|p| p.hand.len()).collect();
    does(&mut g, 0, Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(3) });
    assert_eq!(lives(&g), [20, 17, 20, 20, 17]);
    does(&mut g, 0, Effect::Draw { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE });
    let drew: Vec<_> = g.players.iter().zip(hands).map(|(p, h)| p.hand.len() - h).collect();
    assert_eq!(drew, [1, 1, 0, 0, 1]);
}

/// CR 801.7 — a trigger hears nothing from beyond its controller's range.
#[test]
fn cr_801_7_what_happens_out_of_range_is_not_heard() {
    let mut g = table(&[(0, catalog::soul_warden), (0, catalog::rhystic_study), (2, catalog::grizzly_bears), (1, catalog::grizzly_bears)]);
    let life = g.players[0].life;
    g.active_player_idx = 2;
    cast(&mut g, 2, catalog::craw_wurm(), None);
    assert_eq!(g.players[0].life, life, "seat 2's Wurm");
    g.active_player_idx = 1;
    cast(&mut g, 1, catalog::craw_wurm(), None);
    assert_eq!(g.players[0].life, life + 1, "seat 1's");
}

/// CR 801.11 — what a card counts is what is in range.
#[test]
fn cr_801_11_a_count_stops_at_the_range_edge() {
    let bears = |s| (s, catalog::grizzly_bears as fn() -> CardDefinition);
    let mut g = table(&[bears(0), bears(1), bears(2), bears(3), bears(4)]);
    // "For each creature on the battlefield": seats 4, 0 and 1.
    does(&mut g, 0, Effect::GainLife {
        who: Selector::You,
        amount: Value::CountOf(std::sync::Arc::new(Selector::EachPermanent(crabomination::card::SelectionRequirement::Creature))),
    });
    assert_eq!(g.players[0].life, 23);
}

/// CR 801.8-801.9 — an Aura out of its controller's range falls off, an Equipment comes loose.
#[test]
fn cr_801_9_attachments_out_of_range() {
    let mut g = table(&[(0, catalog::grizzly_bears), (0, catalog::bonesplitter)]);
    let (bear, axe) = (named(&g, "Grizzly Bears"), named(&g, "Bonesplitter"));
    g.battlefield_find_mut(axe).unwrap().attached_to = Some(bear);
    let aura = cast(&mut g, 0, catalog::holy_strength(), Some(Target::Permanent(bear)));
    sweep(&mut g);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(bear));
    let was = g.battlefield_find(bear).unwrap().owner;
    does(&mut g, 2, Effect::Noop);
    g.battlefield_find_mut(bear).unwrap().controller = 2;
    sweep(&mut g);
    assert_eq!(was, 0);
    assert!(g.battlefield_find(aura).is_none(), "the Aura");
    assert_eq!(g.battlefield_find(axe).map(|c| c.attached_to), Some(None), "the Equipment stays, loose");
}

/// CR 801.12 — two worlds out of each other's range are both there.
#[test]
fn cr_801_12_two_worlds() {
    let mut g = table(&[(0, catalog::concordant_crossroads), (2, catalog::nether_void)]);
    sweep(&mut g);
    assert_eq!(g.battlefield.len(), 2);
    let mut g = table(&[(0, catalog::concordant_crossroads), (1, catalog::nether_void)]);
    sweep(&mut g);
    assert!(g.battlefield.len() < 2);
}

/// CR 801.14 — to win is for the opponents in range to lose; the others play on.
#[test]
fn cr_801_14_a_win_in_range() {
    let mut g = table(&[]);
    does(&mut g, 0, Effect::WinGame { who: PlayerRef::You });
    let alive: Vec<_> = g.players.iter().map(|p| p.is_alive()).collect();
    assert_eq!((alive, g.is_game_over()), (vec![true, false, true, true, false], false));
}

/// CR 801.15 — a draw is for those in range, who leave.
#[test]
fn cr_801_15_a_draw_in_range() {
    let mut g = table(&[]);
    does(&mut g, 0, Effect::GameIsADraw);
    let alive: Vec<_> = g.players.iter().map(|p| p.is_alive()).collect();
    assert_eq!((alive, g.is_game_over()), (vec![false, false, true, true, false], false));
}

/// CR 801.13b — a Fog prevents damage by sources in range alone; a static reaches as far.
#[test]
fn cr_801_10_a_lord_and_a_lock_in_range() {
    let mut g = table(&[(0, catalog::elesh_norn_grand_cenobite), (1, catalog::craw_wurm), (2, catalog::hill_giant), (0, catalog::linvala_keeper_of_silence), (2, catalog::llanowar_elves)]);
    let pt = |g: &GameState, n| g.computed_permanent(named(g, n)).map(|c| (c.power, c.toughness)).unwrap();
    assert_eq!((pt(&g, "Craw Wurm"), pt(&g, "Hill Giant")), ((4, 2), (3, 3)));
    let elf = named(&g, "Llanowar Elves");
    g.priority.player_with_priority = 2;
    assert!(
        g.perform_action(GameAction::ActivateAbility { card_id: elf, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).is_ok(),
        "Linvala is out of range"
    );
}

/// Can `seat` cast `def` with any mana it likes, on its own turn?
fn casts(g: &mut GameState, seat: usize, def: CardDefinition) -> bool {
    g.active_player_idx = seat;
    let card_id = g.add_card_to_hand(seat, def);
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 8);
    }
    g.priority.player_with_priority = seat;
    g.would_accept(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
}

/// CR 801.10 — "players" and "each player" of a static are those in range of its controller: a Rule of Law's second
/// spell, a Sulfuric Vortex's life, a Spirit of the Labyrinth's second card and a Rites of Flourishing's
/// second land.
#[test]
fn cr_801_10_players_are_those_in_range() {
    let mut g = table(&[(0, catalog::rule_of_law)]);
    for seat in [1, 2] {
        g.players[seat].spells_cast_this_game_turn = 1;
    }
    assert_eq!((casts(&mut g, 1, catalog::grizzly_bears()), casts(&mut g, 2, catalog::grizzly_bears())), (false, true));

    let mut g = table(&[(0, catalog::sulfuric_vortex)]);
    for seat in 0..5 {
        does(&mut g, seat, Effect::GainLife { who: Selector::You, amount: Value::ONE });
    }
    assert_eq!(lives(&g), [20, 20, 21, 21, 20]);

    let g = table(&[(0, catalog::spirit_of_the_labyrinth)]);
    assert_eq!((g.draw_cap_for(1), g.draw_cap_for(2)), (Some(1), None));

    let g = table(&[(0, catalog::rites_of_flourishing)]);
    assert_eq!((g.max_lands_per_turn(1), g.max_lands_per_turn(2)), (2, 1));
}
