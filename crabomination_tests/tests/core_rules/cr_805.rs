//! CR 805 — the shared team turns option (Two-Headed Giant, Archenemy), beyond
//! the draw and land drop in `cr_recent71`: rotation, untap, step triggers,
//! skips and extra turns, the combined attack and block, durations, cleanup.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::format::Format;
use crabomination::game::types::{Attack, AttackTarget, DayNight, GameAction};
use crabomination::game::*;

/// Seats 0+1 against 2+3, twenty Forests deep, in seat 0's precombat main.
fn giants() -> GameState {
    let mut g = multi_player_game(4);
    g.apply_format(Format::TwoHeadedGiant);
    for seat in 0..4 {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.set_skip_first_draw(false);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

fn pass_until(g: &mut GameState, mut done: impl FnMut(&GameState) -> bool) {
    for _ in 0..400 {
        if done(g) {
            return;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    panic!("never got there: turn {} {:?}", g.turn_number, g.step);
}

fn next_turn(g: &mut GameState) {
    let turn = g.turn_number;
    pass_until(g, |g| g.turn_number != turn && g.step == TurnStep::Upkeep);
}

fn ready(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(seat, def);
    g.clear_sickness(id);
    id
}

fn at(attacker: CardId, seat: usize) -> Attack {
    Attack { attacker, target: AttackTarget::Player(seat) }
}

fn to_attackers(g: &mut GameState) {
    pass_until(g, |g| g.step == TurnStep::DeclareAttackers);
}

/// CR 805.4 — teams take turns, not players: 0+1, then 2+3, then 0+1.
#[test]
fn cr_805_4_turns_rotate_by_team() {
    let mut g = giants();
    for active in [2, 0, 2] {
        next_turn(&mut g);
        assert_eq!(g.active_player_idx, active);
        assert!(g.on_active_team(active) && g.on_active_team(active + 1));
    }
}

/// CR 805.4a / 502.3 / 302.6 — the team's untap step untaps both members'
/// permanents and settles both members' creatures; the other team's stay.
#[test]
fn cr_805_4a_both_members_untap() {
    let mut g = giants();
    let ids: Vec<CardId> = (0..4)
        .map(|seat| {
            let id = g.add_card_to_battlefield(seat, catalog::grizzly_bears());
            let c = g.battlefield_find_mut(id).unwrap();
            c.tapped = true;
            c.summoning_sick = true;
            id
        })
        .collect();
    next_turn(&mut g);
    let state: Vec<(bool, bool)> =
        ids.iter().map(|&id| g.battlefield_find(id).map(|c| (c.tapped, c.summoning_sick)).unwrap()).collect();
    assert_eq!(state, [(true, true), (true, true), (false, false), (false, false)]);
}

/// CR 805.4d — "your upkeep" is the team's, once per ability; a trigger that
/// refers to "that player" fires for each active player.
#[test]
fn cr_805_4d_step_triggers() {
    let mut g = giants();
    g.add_card_to_battlefield(3, catalog::phyrexian_arena());
    g.add_card_to_battlefield(0, catalog::howling_mine());
    for p in &mut g.players {
        p.hand.clear();
    }
    let turn = g.turn_number;
    pass_until(&mut g, |g| g.turn_number != turn && g.step == TurnStep::PreCombatMain);
    let hands: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
    assert_eq!(hands, [0, 0, 2, 3], "a draw and the Mine each; the teammate's Arena once");
    assert_eq!(g.effective_life(2), 29);
}

/// CR 805.8 — an extra turn, or a skipped one, given to either member is the
/// team's.
#[test]
fn cr_805_8_extra_and_skipped_turns_are_the_teams() {
    let mut g = giants();
    g.players[1].extra_turns = 1;
    g.players[3].skip_turns = 1;
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 0, "seat 1's extra turn");
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 0, "seat 3's skip took the other team's turn");
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 2);
}

/// CR 805.8 — one member's skipped untap step skips the team's, and spends
/// one charge.
#[test]
fn cr_805_8_a_skipped_untap_step_is_the_teams() {
    let mut g = giants();
    let ids = [2, 3].map(|seat| {
        let id = g.add_card_to_battlefield(seat, catalog::grizzly_bears());
        g.battlefield_find_mut(id).unwrap().tapped = true;
        id
    });
    g.players[3].skip_next_untap_step = 1;
    next_turn(&mut g);
    assert!(ids.iter().all(|&id| g.battlefield_find(id).unwrap().tapped));
    assert_eq!(g.players[3].skip_next_untap_step, 0);
}

/// CR 805.10a-b — one combined attack over both members' creatures, each
/// aimed on its own; either member submits it.
#[test]
fn cr_805_10b_the_team_declares_one_attack() {
    let mut g = giants();
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let foe = ready(&mut g, 2, catalog::grizzly_bears());
    to_attackers(&mut g);
    assert_eq!(g.legal_attackers(0).len(), 2);
    assert!(!g.would_accept(GameAction::DeclareAttackers(vec![at(mine, 2), at(foe, 3)])));
    assert!(!g.would_accept(GameAction::DeclareAttackers(vec![at(mine, 1)])), "a teammate");
    g.perform_action(GameAction::DeclareAttackers(vec![at(mine, 2), at(theirs, 3)])).expect("the team attacks");
    assert!(g.players[0].attacked_this_turn && g.players[1].attacked_this_turn);
    assert_eq!(g.active_player_idx, 0);
    pass_until(&mut g, |g| g.step == TurnStep::PostCombatMain);
    assert_eq!(g.effective_life(2), 26);
}

/// CR 805.10b / 508.1c-d — the declaration is legal or not as a whole: a
/// teammate's attacker breaks "attacks only alone", and a teammate's "attacks
/// each combat if able" binds it.
#[test]
fn cr_805_10b_the_attack_is_judged_as_a_whole() {
    let mut g = giants();
    let loner = ready(&mut g, 0, catalog::master_of_cruelties());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    to_attackers(&mut g);
    assert!(g.would_accept(GameAction::DeclareAttackers(vec![at(loner, 2)])));
    assert!(!g.would_accept(GameAction::DeclareAttackers(vec![at(loner, 2), at(bear, 2)])));
    let mut must = catalog::grizzly_bears();
    must.keywords.push(Keyword::MustAttack);
    ready(&mut g, 1, must);
    assert!(!g.would_accept(GameAction::DeclareAttackers(vec![at(loner, 2)])));
}

/// CR 506.5 / 702.83a — a creature attacking beside a teammate's isn't
/// attacking alone.
#[test]
fn cr_506_5_a_teammates_attacker_is_company() {
    let mut g = giants();
    let squire = ready(&mut g, 0, catalog::akrasan_squire());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    to_attackers(&mut g);
    let mut alone = g.clone();
    alone.perform_action(GameAction::DeclareAttackers(vec![at(squire, 2)])).unwrap();
    assert_eq!(alone.stack.len(), 1, "exalted");
    g.perform_action(GameAction::DeclareAttackers(vec![at(squire, 2), at(bear, 2)])).unwrap();
    assert!(g.stack.is_empty());
}

/// CR 805.10d — either defending player's creatures block an attack on the
/// team, together in one declaration.
#[test]
fn cr_805_10d_the_defending_team_blocks_together() {
    let mut g = giants();
    let mut brute = catalog::grizzly_bears();
    brute.keywords.push(Keyword::Menace);
    let brute = ready(&mut g, 1, brute);
    let blockers = [2, 3].map(|seat| ready(&mut g, seat, catalog::grizzly_bears()));
    to_attackers(&mut g);
    g.perform_action(GameAction::DeclareAttackers(vec![at(brute, 2)])).unwrap();
    pass_until(&mut g, |g| g.step == TurnStep::DeclareBlockers && g.player_with_priority() == 2);
    g.perform_action(GameAction::DeclareBlockers(blockers.map(|b| (b, brute)).to_vec())).expect("a joint double block");
    pass_until(&mut g, |g| g.step == TurnStep::PostCombatMain);
    assert!(g.battlefield_find(brute).is_none());
    assert_eq!(g.effective_life(2), 30);
}

/// CR 805.5a / 601.3 — a teammate casts at sorcery speed on the team's turn,
/// and the other team doesn't.
#[test]
fn cr_805_5a_a_teammate_casts_creatures_on_the_shared_turn() {
    for (seat, ok) in [(1, true), (2, false)] {
        let mut g = giants();
        for _ in 0..2 {
            g.add_card_to_battlefield(seat, catalog::forest());
        }
        let bear = g.add_card_to_hand(seat, catalog::grizzly_bears());
        g.priority.player_with_priority = seat;
        let cast = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.would_accept(cast), ok);
    }
}

/// CR 701.15a / 611.2b — "until your next turn" ends as the goader's team's
/// turn begins.
#[test]
fn cr_805_4_until_your_next_turn_ends_on_the_teams_turn() {
    let mut g = giants();
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().goaded_by.push(3);
    next_turn(&mut g);
    assert!(g.battlefield_find(bear).unwrap().goaded_by.is_empty());
}

/// CR 514.1 — each member discards down to their own maximum hand size.
#[test]
fn cr_514_1_both_members_discard_at_cleanup() {
    let mut g = giants();
    for seat in 0..4 {
        g.players[seat].hand.clear();
        for _ in 0..9 {
            g.add_card_to_hand(seat, catalog::forest());
        }
    }
    next_turn(&mut g);
    let hands: Vec<usize> = g.players.iter().map(|p| p.hand.len()).collect();
    assert_eq!(hands, [7, 7, 9, 9]);
}

/// CR 502.2a / 732.2a — it stays day while any member of the previous turn's
/// team cast a spell.
#[test]
fn cr_502_2a_day_reads_the_whole_previous_team() {
    for (cast, after) in [(1, DayNight::Day), (0, DayNight::Night)] {
        let mut g = giants();
        g.day_night = Some(DayNight::Day);
        g.players[1].spells_cast_this_turn = cast;
        next_turn(&mut g);
        assert_eq!(g.day_night, Some(after));
    }
}

/// CR 715.2b / 702.63a — a turn-based action of the turn's player (vanishing's
/// tick) is taken for each member, once.
#[test]
fn cr_805_4_upkeep_actions_run_once_a_member() {
    let mut g = giants();
    let mut def = catalog::grizzly_bears();
    def.keywords.push(Keyword::Vanishing(3));
    let ids = [2, 3].map(|seat| {
        let id = g.add_card_to_battlefield(seat, def.clone());
        g.battlefield_find_mut(id).unwrap().counters.insert(CounterType::Time, 3);
        id
    });
    next_turn(&mut g);
    assert_eq!(ids.map(|id| g.battlefield_find(id).unwrap().counter_count(CounterType::Time)), [2, 2]);
}

/// CR 904.2 — Archenemy uses shared team turns: the archenemy, then everyone
/// else together, a departed teammate aside.
#[test]
fn cr_904_2_the_archenemys_opponents_share_a_turn() {
    let mut g = multi_player_game(4);
    for seat in 0..4 {
        for _ in 0..20 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    g.seat_archenemy(0, Vec::new());
    g.step = TurnStep::PreCombatMain;
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 1);
    assert_eq!(g.active_team_members().to_vec(), [1, 2, 3]);
    g.concede(1);
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 0);
    next_turn(&mut g);
    assert_eq!(g.active_player_idx, 2);
    assert_eq!(g.active_team_members().to_vec(), [2, 3]);
}

/// CR 805.10b — the bot asked for the attack declares its teammate's creatures
/// with its own.
#[test]
fn cr_805_10b_the_bot_attacks_with_the_whole_team() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = giants();
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    to_attackers(&mut g);
    let Some(GameAction::DeclareAttackers(a)) = HeuristicBot::new().next_action(&g, 0) else { panic!("no declaration") };
    let mut who: Vec<CardId> = a.iter().map(|a| a.attacker).collect();
    who.sort();
    assert_eq!(who, [mine, theirs]);
    g.perform_action(GameAction::DeclareAttackers(a)).unwrap();
}

/// CR 805.2 — a person is the primary player of the team they share with a bot,
/// whoever sits first or was given the turn: the bot sent their creatures to
/// attack.
#[test]
fn cr_805_2_a_person_decides_for_a_team_with_bots() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    for extra in [false, true] {
        let mut g = giants();
        g.players[1].manual_mana = true;
        if extra {
            g.players[0].extra_turns = 1;
        } else {
            next_turn(&mut g);
            assert_eq!(g.active_player_idx, 2, "bots alone play in the order they sit");
        }
        let mine = ready(&mut g, 1, catalog::grizzly_bears());
        ready(&mut g, 0, catalog::grizzly_bears());
        next_turn(&mut g);
        assert_eq!((g.active_player_idx, g.active_team_members().to_vec()), (1, vec![0, 1]));
        to_attackers(&mut g);
        assert_eq!(g.player_with_priority(), 1);
        g.perform_action(GameAction::DeclareAttackers(vec![at(mine, 2)])).unwrap();
        // With the person gone, the bot's word counts.
        next_turn(&mut g);
        g.players[1].manual_mana = false;
        next_turn(&mut g);
        to_attackers(&mut g);
        let attack = HeuristicBot::new().next_action(&g, g.active_player_idx);
        assert!(matches!(attack, Some(GameAction::DeclareAttackers(_))), "{attack:?}");
    }
}

/// CR 810.9a — a member's life total is the team's, wherever it is read: life
/// lost by one shows on both, and a cost is judged by the pool.
#[test]
fn cr_810_9a_a_members_life_total_is_the_teams() {
    let mut g = giants();
    g.adjust_life(0, -7);
    assert_eq!([g.players[0].life, g.players[1].life, g.players[2].life], [23, 23, 30]);
    g.set_life(1, 2);
    assert_eq!([g.players[0].life, g.players[1].life], [2, 2]);
}

/// CR 810.9 — "each player loses a third of their life, rounded up" sizes
/// every loss off the team's total, then both members' come out of it (a 2HG
/// pod read the untouched per-seat life and both teams died at 40).
#[test]
fn cr_810_9_dire_fleet_ravager_takes_a_third_from_each_member() {
    let mut g = giants();
    g.set_life(0, 24);
    g.set_life(2, 10);
    for _ in 0..5 {
        g.add_card_to_battlefield(0, catalog::swamp());
    }
    let orc = g.add_card_to_hand(0, catalog::dire_fleet_ravager());
    g.perform_action(GameAction::CastSpell { card_id: orc, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    pass_until(&mut g, |g| g.stack.is_empty() && g.battlefield_find(orc).is_some());
    assert_eq!([g.effective_life(0), g.effective_life(2)], [8, 2]);
}

/// CR 102.3 — a teammate isn't an opponent: the bot counters an opposing
/// seven-drop and lets its teammate's resolve.
#[test]
fn cr_102_3_the_bot_never_counters_its_teammate() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    for (caster, counters) in [(1, false), (2, true)] {
        let mut g = giants();
        g.active_player_idx = caster;
        g.priority.player_with_priority = caster;
        for _ in 0..7 {
            g.add_card_to_battlefield(caster, catalog::forest());
        }
        let wurm = g.add_card_to_hand(caster, catalog::enormous_baloth());
        for _ in 0..2 {
            g.add_card_to_battlefield(0, catalog::island());
        }
        let no = g.add_card_to_hand(0, catalog::counterspell());
        g.perform_action(GameAction::CastSpell { card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        g.priority.player_with_priority = 0;
        let action = HeuristicBot::new().next_action(&g, 0);
        let countered = matches!(action, Some(GameAction::CastSpell { card_id, .. }) if card_id == no);
        assert_eq!(countered, counters, "caster {caster}: {action:?}");
    }
}

/// CR 805.4 — "during your turn" is the whole team's on a shared turn; asked on
/// a solo view of it (the team attack's planner), the memoized layers move too.
#[test]
fn cr_805_4_the_layer_memo_sees_whose_turn_it_is() {
    let mut g = giants();
    let anara = ready(&mut g, 1, catalog::anara_wolvid_familiar());
    g.players[1].commanders.push(anara);
    let holds = |g: &GameState| g.permanent_has_keyword(anara, &Keyword::Indestructible);
    assert!(holds(&g), "a teammate's turn is yours");
    let mut solo = g.clone();
    solo.shared_team_turns = false;
    assert!(!holds(&solo));
}

/// CR 800.4a / 726.4 / 727.4 — a claim that outlives its taker crowns nobody.
#[test]
fn cr_800_4a_a_departed_player_is_never_the_monarch() {
    let mut g = multi_player_game(3);
    let mut ev = vec![];
    g.set_monarch(0, &mut ev);
    g.take_initiative(0, &mut ev);
    g.players[2].eliminated = true;
    g.set_monarch(2, &mut ev);
    g.take_initiative(2, &mut ev);
    assert_eq!((g.monarch, g.initiative), (Some(0), Some(0)));
}
