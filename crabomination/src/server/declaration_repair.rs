//! The last word on a Commander seat's attack and block declarations. The
//! engine refuses a declaration **whole** (CR 508.1 / 509.1), and any stage of
//! the pick can leave one it refuses, so the finished list is dry-run and the
//! card the engine names is sent home, or sent in, until the rest stands.

use crate::card::{CardId, Keyword};
use crate::game::types::{Attack, AttackTarget, GameAction};
use crate::game::{GameError, GameState};

/// Rounds of repair before the pick is left as it was.
const ROUNDS: usize = 16;

fn refusal(state: &GameState, action: GameAction) -> Option<GameError> {
    state.clone().perform_action(action).err()
}

/// Where a creature the rules oblige to attack (CR 508.1d) goes: an open seat
/// obeying the most requirements, else any open one.
pub(super) fn obliged_aim(state: &GameState, seat: usize, id: CardId, statics: u32) -> Option<Attack> {
    let cp = state.computed_permanent(id)?;
    let defenders = state.attackable_players_for(seat);
    let at = |q: usize| Attack { attacker: id, target: AttackTarget::Player(q) };
    let open = |q: &usize| {
        state.attacker_target_block(seat, id, cp.keywords(), Some(*q)).is_none()
            && state.attack_target_prohibited(&at(*q), statics).is_none()
    };
    let obeys = |q: &usize| state.attack_target_obeys_most(seat, id, AttackTarget::Player(*q));
    defenders.iter().copied().find(|q| open(q) && obeys(q)).or_else(|| defenders.iter().copied().find(open)).map(at)
}

/// `attacks`, made one the engine takes. Unrepairable, they come back as picked.
pub(super) fn repair_attacks(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    if !state.commander_game() {
        return attacks;
    }
    let power = |id: CardId| state.computed_permanent(id).map_or(0, |cp| cp.power);
    let mut out = attacks.clone();
    let mut home: Vec<CardId> = Vec::new();
    for _ in 0..ROUNDS {
        let Some(e) = refusal(state, GameAction::DeclareAttackers(out.clone())) else { return out };
        let GameError::CannotAttack(id) = e else { break };
        if out.iter().any(|a| a.attacker == id) {
            // CR 508.1g — Hollow Warrior taps a creature that stays home: a
            // smaller attacker, or it stays home itself.
            let taps = state.computed_permanent(id).is_some_and(|cp| {
                cp.keywords().iter().any(|k| matches!(k, Keyword::AttackBlockCostTapAnother(_)))
            });
            let helper = out
                .iter()
                .map(|a| a.attacker)
                .filter(|&o| taps && o != id && power(o) < power(id))
                .min_by_key(|&o| (power(o), o));
            let drop = helper.unwrap_or(id);
            out.retain(|a| a.attacker != drop);
            home.push(drop);
        } else {
            // CR 508.1d — one the pick left home and the rules don't.
            let statics = crate::game::combat::attack_static_scan(state);
            if home.contains(&id) {
                // CR 508.1c — sent home for attacking alone: it brings someone.
                let Some(a) = obliged_aim(state, seat, id, statics) else { break };
                let mine = state.battlefield.iter().filter(|c| c.controller == seat && c.id != id).map(|c| c.id);
                return mine
                    .filter(|&o| !out.iter().any(|x| x.attacker == o))
                    .filter_map(|o| obliged_aim(state, seat, o, statics))
                    .map(|with| out.iter().copied().chain([a, with]).collect::<Vec<_>>())
                    .find(|next| refusal(state, GameAction::DeclareAttackers(next.clone())).is_none())
                    .unwrap_or(attacks);
            }
            let Some(a) = obliged_aim(state, seat, id, statics) else { break };
            out.push(a);
        }
    }
    attacks
}

/// CR 509.1c — `blocks` with one of `seat`'s creatures sent to the block the
/// engine named: to the attacker `named`, or `named` itself to any attacker. An
/// idle one before one that leaves another block; the first the engine takes,
/// else the first it refuses for something else.
fn obliged_block(
    state: &GameState,
    seat: usize,
    blocks: &[(CardId, CardId)],
    named: CardId,
) -> Option<Vec<(CardId, CardId)>> {
    let attacks = |id: CardId| state.attacking.iter().any(|a| a.attacker == id);
    let pairs: Vec<(CardId, CardId)> = if attacks(named) {
        let mine = state.battlefield.iter().filter(|c| c.controller == seat).map(|c| c.id);
        let busy = |b: CardId| blocks.iter().any(|&(x, _)| x == b);
        let (idle, moved): (Vec<_>, Vec<_>) = mine.partition(|&b| !busy(b));
        idle.into_iter().chain(moved).map(|b| (b, named)).collect()
    } else {
        state.attacking.iter().map(|a| (named, a.attacker)).collect()
    };
    let mut fallback = None;
    for (b, a) in pairs {
        if blocks.contains(&(b, a)) || !state.blocker_can_block_attacker(b, a) {
            continue;
        }
        let mut next: Vec<_> = blocks.iter().copied().filter(|&(x, _)| x != b).collect();
        next.push((b, a));
        match refusal(state, GameAction::DeclareBlockers(next.clone())) {
            None => return Some(next),
            Some(GameError::MustBeBlockedIfAble(id)) if id == named => {}
            // CR 702.111b — menace takes a second blocker with it.
            Some(GameError::MenaceRequiresTwoBlockers(_)) => {
                let mine = state.battlefield.iter().filter(|c| c.controller == seat && c.id != b).map(|c| c.id);
                let pair = mine
                    .filter(|&o| state.blocker_can_block_attacker(o, a))
                    .map(|o| next.iter().copied().filter(|&(x, _)| x != o).chain([(o, a)]).collect::<Vec<_>>())
                    .find(|pair| refusal(state, GameAction::DeclareBlockers(pair.clone())).is_none());
                if pair.is_some() {
                    return pair;
                }
            }
            Some(_) => fallback = fallback.or(Some(next)),
        }
    }
    // Tromokratis can be blocked only by everyone at once.
    let all: Vec<_> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && state.blocker_can_block_attacker(c.id, named))
        .map(|c| (c.id, named))
        .collect();
    if all.len() > 1 && refusal(state, GameAction::DeclareBlockers(all.clone())).is_none() {
        return Some(all);
    }
    fallback
}

/// `blocks`, made ones the engine takes. Unrepairable, they come back as picked.
pub(super) fn repair_blocks(state: &GameState, seat: usize, blocks: Vec<(CardId, CardId)>) -> Vec<(CardId, CardId)> {
    if !state.commander_game() {
        return blocks;
    }
    let mut out = blocks.clone();
    for _ in 0..ROUNDS {
        let Some(e) = refusal(state, GameAction::DeclareBlockers(out.clone())) else { return out };
        if let GameError::MustBeBlockedIfAble(id) = e {
            let Some(next) = obliged_block(state, seat, &out, id) else { break };
            out = next;
            continue;
        }
        let before = out.len();
        match e {
            // CR 702.111b — a later stage took one of the pair.
            GameError::MenaceRequiresTwoBlockers(id) => out.retain(|&(_, a)| a != id),
            GameError::CannotBlock(id) => out.retain(|&(b, _)| b != id),
            _ => break,
        }
        if out.len() == before {
            break;
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::game::multi_player_game;
    use crate::game::types::TurnStep;
    use crate::server::bot::{Bot, HeuristicBot};

    fn combat(step: TurnStep) -> GameState {
        let mut g = multi_player_game(3);
        for seat in 0..3 {
            g.seat_commanders(seat, vec![catalog::sigarda_host_of_herons()]);
        }
        g.active_player_idx = 0;
        g.step = step;
        g.priority.player_with_priority = 0;
        g
    }

    /// CR 508.1g — Hollow Warrior taps a creature that isn't attacking. The bot
    /// swung with everything, the engine refused, and the seat never attacked
    /// (6-seat pod, seed 33169: three turns running). The smaller one taps.
    #[test]
    fn cr_508_1g_hollow_warrior_leaves_a_creature_to_tap() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let mut ready = |def| {
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            id
        };
        let warrior = ready(catalog::hollow_warrior());
        let bears = ready(catalog::grizzly_bears());
        let wurm = ready(catalog::craw_wurm());
        let action = HeuristicBot::new().next_action(&g, 0).expect("a declaration");
        let GameAction::DeclareAttackers(a) = &action else { panic!("{action:?}") };
        let mut ids: Vec<CardId> = a.iter().map(|a| a.attacker).collect();
        ids.sort();
        assert_eq!(ids, [warrior, wurm]);
        g.perform_action(action).expect("the engine takes it");
        assert!(g.battlefield_find(bears).unwrap().tapped);
    }

    /// CR 508.1d — a creature the rules oblige, dropped by some stage, is put
    /// back; an attack the engine takes is left alone.
    #[test]
    fn cr_508_1d_an_obliged_creature_left_home_goes() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let jugg = g.add_card_to_battlefield(0, catalog::juggernaut());
        g.clear_sickness(jugg);
        let out = repair_attacks(&g, 0, vec![]);
        assert_eq!(out.iter().map(|a| a.attacker).collect::<Vec<_>>(), [jugg]);
        assert_eq!(repair_attacks(&g, 0, out.clone()), out);
    }

    /// CR 702.111b — one blocker left on a menace attacker goes home and the
    /// other blocks stand.
    #[test]
    fn cr_702_111b_a_lone_blocker_on_menace_doesnt_sink_the_rest() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let mut add = |seat, def| {
            let id = g.add_card_to_battlefield(seat, def);
            g.clear_sickness(id);
            id
        };
        let menace = add(0, catalog::boggart_brute());
        let plain = add(0, catalog::hill_giant());
        let (b1, b2) = (add(1, catalog::grizzly_bears()), add(1, catalog::grizzly_bears()));
        let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at(menace), at(plain)])).expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.priority.player_with_priority = 1;
        assert_eq!(repair_blocks(&g, 1, vec![(b1, menace), (b2, plain)]), [(b2, plain)]);
        assert_eq!(repair_blocks(&g, 1, vec![(b1, menace), (b2, menace)]).len(), 2);
    }

    /// CR 509.1c — a creature that must be blocked takes a blocker from the
    /// pick, and the rest of it stands (4- and 7-seat pods, seed 33325).
    #[test]
    fn cr_509_1c_a_must_be_blocked_attacker_takes_a_blocker() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let mut add = |seat, def| {
            let id = g.add_card_to_battlefield(seat, def);
            g.clear_sickness(id);
            id
        };
        let bully = add(0, catalog::gaeas_protector());
        let plain = add(0, catalog::hill_giant());
        let (b1, b2) = (add(1, catalog::grizzly_bears()), add(1, catalog::grizzly_bears()));
        let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at(bully), at(plain)])).expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.priority.player_with_priority = 1;
        let both = repair_blocks(&g, 1, vec![(b1, plain), (b2, plain)]);
        assert_eq!(both.iter().filter(|&&(_, a)| a == bully).count(), 1);
        assert_eq!(both.len(), 2);
        assert_eq!(repair_blocks(&g, 1, vec![]).len(), 1, "nobody blocks is refused too");
    }

    /// CR 509.1b / 509.1c — Tromokratis can be blocked only by every creature at
    /// once, so one that must be blocked takes them all (4-seat pod, seed 33325).
    #[test]
    fn cr_509_1c_an_all_or_nothing_attacker_takes_every_blocker() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let mut add = |seat, def| {
            let id = g.add_card_to_battlefield(seat, def);
            g.clear_sickness(id);
            id
        };
        let kraken = add(0, catalog::tromokratis());
        let plain = add(0, catalog::hill_giant());
        let (b1, b2) = (add(1, catalog::grizzly_bears()), add(1, catalog::grizzly_bears()));
        g.battlefield_find_mut(kraken).unwrap().granted_keywords_eot.push(Keyword::MustBeBlocked);
        let at = |id| Attack { attacker: id, target: AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at(kraken), at(plain)])).expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.priority.player_with_priority = 1;
        let mut all = repair_blocks(&g, 1, vec![(b1, plain), (b2, plain)]);
        all.sort();
        assert_eq!(all, [(b1, kraken), (b2, kraken)]);
    }

    /// CR 509.1c / 702.111b — one that must block, against a lone menace
    /// attacker, blocks with a second (6- and 8-seat pods, seed 33322).
    #[test]
    fn cr_509_1c_a_forced_blocker_brings_a_second_to_menace() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let mut add = |seat, def| {
            let id = g.add_card_to_battlefield(seat, def);
            g.clear_sickness(id);
            id
        };
        let brute = add(0, catalog::boggart_brute());
        let (forced, other) = (add(1, catalog::hill_giant()), add(1, catalog::grizzly_bears()));
        g.battlefield_find_mut(forced).unwrap().granted_keywords_eot.push(Keyword::MustAttackOrBlock);
        let at = Attack { attacker: brute, target: AttackTarget::Player(1) };
        g.perform_action(GameAction::DeclareAttackers(vec![at])).expect("attack");
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        g.priority.player_with_priority = 1;
        let mut both = repair_blocks(&g, 1, vec![]);
        both.sort();
        assert_eq!(both, [(forced, brute), (other, brute)]);
    }

    /// CR 508.1d — one that must attack and can't alone attacks beside another
    /// (3-seat pod, seed 33331).
    #[test]
    fn cr_508_1d_a_forced_attacker_that_cant_attack_alone_brings_one() {
        let mut g = combat(TurnStep::DeclareAttackers);
        let mut add = |def| {
            let id = g.add_card_to_battlefield(0, def);
            g.clear_sickness(id);
            id
        };
        let (horn, bear) = (add(catalog::bonded_horncrest()), add(catalog::grizzly_bears()));
        g.battlefield_find_mut(horn).unwrap().granted_keywords_eot.push(Keyword::MustAttack);
        let mut out: Vec<_> = repair_attacks(&g, 0, vec![]).iter().map(|a| a.attacker).collect();
        out.sort();
        assert_eq!(out, [horn, bear]);
    }
}
