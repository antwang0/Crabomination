//! CR 903.10a — the attack leaves home a blocker for each opposing commander
//! whose next unblocked hit is this seat's 21st point of its damage.
//!
//! `hold_back_for_crack_back` reads life only: a seat at 987 life swung its
//! whole board, then took Reyav's attack-granted double strike (8 + 8) with
//! nothing untapped (4 seats 32733 g2073).

use smallvec::SmallVec;

use crate::card::{CardId, CardInstance, Keyword, KeywordSlice};
use crate::effect::{Effect, EventKind, EventScope, Predicate, Selector};
use crate::game::GameState;
use crate::game::types::{Attack, AttackTarget, Target};

/// Drop from `attacks` the smallest creature able to block each commander
/// that threatens `seat` ([`threatens`]), unless one already stays home, the
/// attack kills that commander's controller, or the rules oblige the
/// attacker. Kept whole if the engine refuses the trimmed set.
pub(crate) fn hold_back_for_commanders(state: &GameState, seat: usize, attacks: Vec<Attack>) -> Vec<Attack> {
    if attacks.is_empty() || !state.commander_game() {
        return attacks;
    }
    let threats: SmallVec<[&CardInstance; 4]> = state
        .battlefield
        .iter()
        .filter(|c| c.controller != seat && !state.same_team(c.controller, seat))
        .filter(|c| threatens(state, seat, c) && !finishes(state, c.controller, &attacks))
        .collect();
    if threats.is_empty() {
        return attacks;
    }
    let has = |id: CardId, kw: &Keyword| state.computed_permanent(id).is_some_and(|cp| cp.keywords().has_kw(kw));
    let forced = super::bot::forced_attacks(state);
    let mut home: Vec<CardId> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && !c.tapped && state.computed_is_creature(c))
        .filter(|c| has(c.id, &Keyword::Vigilance) || !attacks.iter().any(|a| a.attacker == c.id))
        .map(|c| c.id)
        .collect();
    let mut kept = attacks.clone();
    for t in threats {
        // CR 702.111b — a menace commander takes two blockers or none.
        let need = if has(t.id, &Keyword::Menace) { 2 } else { 1 };
        let mut found: SmallVec<[CardId; 2]> =
            home.iter().copied().filter(|&b| state.blocker_can_block_attacker(b, t.id)).take(need).collect();
        if found.len() < need {
            let mut spare: Vec<CardId> = kept
                .iter()
                .map(|a| a.attacker)
                .filter(|&id| !home.contains(&id) && !forced.iter().any(|f| f.attacker == id))
                .filter(|&id| state.blocker_can_block_attacker(id, t.id))
                .collect();
            if found.len() + spare.len() < need {
                continue;
            }
            spare.sort_by_key(|&id| (state.computed_permanent(id).map_or(0, |cp| cp.power), id));
            spare.truncate(need - found.len());
            kept.retain(|a| !spare.contains(&a.attacker));
            found.extend(spare);
        }
        home.retain(|id| !found.contains(id));
    }
    if kept.len() == attacks.len()
        || !state.would_accept(crate::game::GameAction::DeclareAttackers(kept.clone()))
    {
        return attacks;
    }
    kept
}

/// Would `c`, a commander, deal `seat` its 21st point of commander damage by
/// connecting on its controller's next attack?
fn threatens(state: &GameState, seat: usize, c: &CardInstance) -> bool {
    let Some(cmd) = state.commander_card_of(c.id) else { return false };
    let Some(cp) = state.computed_permanent_on(c) else { return false };
    let kws = cp.keywords();
    if !state.computed_is_creature(c) || kws.has_kw(&Keyword::Defender) || kws.has_kw(&Keyword::CantAttack) {
        return false;
    }
    let power = cp.power.saturating_add(super::pod_attack::self_attack_pump(c));
    let mut hit = super::heuristic_pt::commander_hit(state, c, power);
    if !kws.has_kw(&Keyword::DoubleStrike) && gains_double_strike_attacking(state, c) {
        hit = hit.saturating_mul(2);
    }
    let dealt = state.commander_damage.get(&(seat, cmd)).copied().unwrap_or(0);
    hit > 0 && dealt.saturating_add(hit) >= state.commander_damage_loses()
}

/// An attack trigger on `c`'s side hands `c` double strike (Reyav's is
/// seat-wide, for an enchanted or equipped attacker).
fn gains_double_strike_attacking(state: &GameState, c: &CardInstance) -> bool {
    let subject = |s: &Selector, own: bool| matches!(s, Selector::TriggerSource) || (own && matches!(s, Selector::This));
    state.battlefield.iter().filter(|s| s.controller == c.controller).any(|s| {
        s.definition.triggered_abilities.iter().any(|t| {
            let own = s.id == c.id;
            t.event.kind == EventKind::Attacks
                && match t.event.scope {
                    EventScope::SelfSource => own,
                    EventScope::YourControl => true,
                    _ => false,
                }
                && match &t.event.filter {
                    None => true,
                    Some(Predicate::EntityMatches { what: Selector::TriggerSource, filter }) => state
                        .evaluate_requirement_static(filter, &Target::Permanent(c.id), c.controller, Some(s.id)),
                    Some(_) => false,
                }
                && matches!(&t.effect, Effect::GrantKeyword { what, keyword: Keyword::DoubleStrike, .. } if subject(what, own))
        })
    })
}

/// Do `attacks` kill `d` through its best chump blocks?
fn finishes(state: &GameState, d: usize, attacks: &[Attack]) -> bool {
    let mut powers: Vec<i32> = attacks
        .iter()
        .filter(|a| a.target == AttackTarget::Player(d))
        .filter_map(|a| state.computed_permanent(a.attacker).map(|cp| cp.power.max(0)))
        .collect();
    powers.sort_unstable_by(|a, b| b.cmp(a));
    let blockers =
        state.battlefield.iter().filter(|c| c.controller == d && !c.tapped && state.computed_is_creature(c)).count();
    powers.iter().skip(blockers).fold(0i32, |a, &p| a.saturating_add(p)) >= state.effective_life(d).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::game::multi_player_game;
    use crate::game::types::TurnStep;

    fn table() -> (GameState, CardId, [CardId; 2]) {
        let mut g = multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 0;
        let general = g.add_card_to_battlefield(1, catalog::reyav_master_smith());
        g.battlefield_find_mut(general).unwrap().add_counters(crate::card::CounterType::PlusOnePlusOne, 6);
        g.players[1].commanders.push(general);
        let big = g.add_card_to_battlefield(0, catalog::juggernaut());
        let small = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(big);
        g.clear_sickness(small);
        g.players[0].life = 987;
        (g, general, [big, small])
    }

    fn at(id: CardId, d: usize) -> Attack {
        Attack { attacker: id, target: AttackTarget::Player(d) }
    }

    /// CR 903.10a — an 8-power commander with 13 dealt hits for the 21st
    /// point: the smaller attacker stays home at any life total.
    #[test]
    fn cr_903_10a_a_blocker_stays_home_for_the_21st_point() {
        let (mut g, general, [big, small]) = table();
        let swing = vec![at(big, 1), at(small, 1)];
        g.commander_damage.insert((0, general), 12);
        assert_eq!(hold_back_for_commanders(&g, 0, swing.clone()), swing, "12 + 8 is 20");
        g.commander_damage.insert((0, general), 13);
        assert_eq!(hold_back_for_commanders(&g, 0, swing.clone()), vec![at(big, 1)]);
        g.players[1].life = 1;
        g.battlefield_find_mut(general).unwrap().tapped = true;
        assert_eq!(hold_back_for_commanders(&g, 0, swing.clone()), swing, "the attack kills its controller");
        g.players[1].life = 40;
        let home = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        assert_eq!(hold_back_for_commanders(&g, 0, swing.clone()), swing, "{home:?} already stays home");
    }

    /// CR 702.4b / 903.10a — Reyav doubles only as it attacks and only while
    /// enchanted or equipped: 5 dealt + 10 + 10 passes the 21st point.
    #[test]
    fn cr_702_4b_an_attack_granted_double_strike_counts() {
        let (mut g, general, [big, small]) = table();
        let swing = vec![at(big, 2), at(small, 2)];
        g.commander_damage.insert((0, general), 5);
        assert_eq!(hold_back_for_commanders(&g, 0, swing.clone()), swing, "unequipped: 13");
        let blade = g.add_card_to_battlefield(1, catalog::bonesplitter());
        g.battlefield_find_mut(blade).unwrap().attached_to = Some(general);
        assert_eq!(hold_back_for_commanders(&g, 0, swing), vec![at(big, 2)]);
    }

    /// CR 508.1d — under Seeker of Slaanesh somebody attacks: the only attacker
    /// can't be the one kept home (an empty declaration went unchecked).
    #[test]
    fn cr_508_1d_the_last_attacker_goes_when_one_must() {
        let (mut g, general, [big, small]) = table();
        g.battlefield_find_mut(big).unwrap().tapped = true;
        g.commander_damage.insert((0, general), 13);
        let swing = vec![at(small, 2)];
        assert!(hold_back_for_commanders(&g, 0, swing.clone()).is_empty());
        g.add_card_to_battlefield(1, catalog::seeker_of_slaanesh());
        assert_eq!(hold_back_for_commanders(&g, 0, swing.clone()), swing);
    }
}
