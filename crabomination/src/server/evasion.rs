//! Pre-combat evasion and haste grants, which no bot path activated (the
//! main-phase score reads a temporary grant as idle). Commander games only,
//! so two-player play is unchanged.
//!
//! - "Target creature gains [keyword] until end of turn" (Rogue's Passage,
//!   Sunhome, Whirler Rogue): idle first-main mana, aimed at the biggest
//!   ready attacker lacking the keyword, or a board-wide one ("all Zombies
//!   gain menace" — Lord of the Accursed) when a ready attacker gains. A
//!   grant that taps its source doesn't count the source as an attacker.
//! - Haste (Flamekin Village, Crashing Drawbridge): [`pick_haste_grant`]
//!   gives it to the biggest creature that entered this turn (CR 302.6,
//!   702.10b) so it can join the attack.

use crate::card::{Keyword, KeywordSlice};
use crate::effect::{Duration, Effect, Selector};
use crate::game::GameState;
use crate::game::types::{GameAction, Target, TurnStep};

/// Keywords worth buying for an attack.
fn attack_keyword(k: &Keyword) -> bool {
    matches!(
        k,
        Keyword::Unblockable
            | Keyword::Flying
            | Keyword::Menace
            | Keyword::Trample
            | Keyword::DoubleStrike
            | Keyword::Lifelink
            | Keyword::CantBeBlockedExceptBy(_)
            | Keyword::CantBeBlockedByPowerAtMost(_)
    )
}

/// The first accepted grant of an attack keyword to `seat`'s biggest creature
/// able to attack this turn that lacks it. `None` outside `seat`'s first main
/// phase, outside Commander, or without such an ability on the board.
pub(super) fn pick_evasion_grant(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty()
        || state.step != TurnStep::PreCombatMain
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
    {
        return None;
    }
    // (source, ability, keyword, board-wide filter — `None` for a target
    // slot, whether it taps its source)
    type Grant<'a> = (crate::card::CardId, usize, &'a Keyword, Option<&'a crate::card::SelectionRequirement>, bool);
    let grants: Vec<Grant> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| {
            c.definition.activated_abilities.iter().enumerate().filter_map(move |(i, ab)| {
                // An {X} is a size to pay for once the blocks are in (Kessig Wolf Run).
                let (keyword, board) = lent(&ab.effect).filter(|_| !ab.sac_cost && !ab.mana_cost.has_x())?;
                Some((c.id, i, keyword, board, ab.tap_cost))
            })
        })
        .collect();
    let self_grants = || {
        state.battlefield.iter().any(|c| {
            c.controller == seat && c.definition.activated_abilities.iter().any(|ab| self_grant(&ab.effect).is_some())
        })
    };
    if grants.is_empty() && !self_grants() {
        return None;
    }
    let statics = crate::game::combat::attack_static_scan(state);
    // CR 508.1g — under an attack tax (Sphere of Safety, Ghostly Prison) the
    // mana is the attack's budget: a Ranar seat spent 112 Replicated Rings on
    // Whirler Rogue every turn, then declared no attack, for 200 turns (audit
    // pod, seed 3130282 game 9).
    if state.attack_tax_possible(statics) {
        return None;
    }
    let caps = state.attack_power_caps(statics);
    let mut ready: Vec<(i32, crate::card::CardId)> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.definition.is_creature())
        .filter_map(|c| {
            let cp = state.computed_permanent(c.id)?;
            state.attacker_self_block(seat, c, Some(&cp), &caps).is_none().then_some((cp.power, c.id))
        })
        .filter(|(power, _)| *power > 0)
        .collect();
    ready.sort_by_key(|(power, id)| (std::cmp::Reverse(*power), *id));
    for (source, index, keyword, board, taps_source) in grants {
        for &(_, creature) in &ready {
            // A source the grant taps won't be attacking.
            if (taps_source && creature == source)
                || state.computed_permanent(creature).is_some_and(|cp| cp.keywords().has_kw(keyword))
            {
                continue;
            }
            if board.is_some_and(|f| {
                !state.evaluate_requirement_static(f, &Target::Permanent(creature), seat, Some(source))
            }) {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: source,
                ability_index: index,
                target: board.is_none().then_some(Target::Permanent(creature)),
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    // A ready attacker's own untapped "{cost}: this gets -1/-0 and gains
    // flying" (Hyalopterous Lemure, Viscid Lemures' swampwalk — never
    // activated in 160 Loot pods, seeds 9445/9446): bought once, while it
    // still has power left and the keyword is evasion here.
    for &(power, creature) in &ready {
        let Some(card) = state.battlefield_find(creature) else { continue };
        for (index, ab) in card.definition.activated_abilities.iter().enumerate() {
            let Some((keyword, dp)) = self_grant(&ab.effect) else { continue };
            if ab.tap_cost
                || ab.sac_cost
                || power + dp <= 0
                || !evasion_here(state, seat, keyword)
                || state.computed_permanent(creature).is_some_and(|cp| cp.keywords().has_kw(keyword))
            {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: creature,
                ability_index: index,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

/// The attack keyword `e` gives its target (`None`) or a board-wide set until end of turn, beside whatever else it does
/// for it (Apocalypse Runner's "gains lifelink and can't be blocked"): the one that gets it through, if it has one.
/// "All Zombies gain menace" (Lord of the Accursed) is bought when one of our ready attackers gains.
fn lent(e: &Effect) -> Option<(&Keyword, Option<&crate::card::SelectionRequirement>)> {
    let to = |what: &Selector| {
        matches!(what, Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } | Selector::EachPermanent(_))
    };
    fn board(what: &Selector) -> Option<&crate::card::SelectionRequirement> {
        match what {
            Selector::EachPermanent(filter) => Some(filter),
            _ => None,
        }
    }
    match e {
        Effect::GrantKeyword { what, keyword, duration: Duration::EndOfTurn } if to(what) && attack_keyword(keyword) => {
            Some((keyword, board(what)))
        }
        Effect::GrantKeywords { what, keywords, duration: Duration::EndOfTurn } if to(what) => {
            let first = |f: fn(&Keyword) -> bool| keywords.iter().find(|k| f(k));
            Some((first(|k| *k == Keyword::Unblockable).or_else(|| first(attack_keyword))?, board(what)))
        }
        Effect::Seq(v) if v.iter().all(|s| matches!(s, Effect::GrantKeyword { .. } | Effect::PumpPT { .. })) => {
            let all = || v.iter().filter_map(lent);
            all().find(|(k, _)| **k == Keyword::Unblockable).or_else(|| all().next())
        }
        _ => None,
    }
}

/// "This gains [keyword] until end of turn", alone or beside a constant pump
/// of itself: the keyword and the power change.
fn self_grant(e: &Effect) -> Option<(&Keyword, i32)> {
    use crate::effect::Value;
    match e {
        Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::EndOfTurn } => Some((keyword, 0)),
        Effect::Seq(v) => {
            let mut kw = None;
            let mut dp = 0;
            for s in v {
                match s {
                    Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::EndOfTurn } if kw.is_none() => {
                        kw = Some(keyword)
                    }
                    Effect::PumpPT { what: Selector::This, power: Value::Const(p), duration: Duration::EndOfTurn, .. } => dp += p,
                    _ => return None,
                }
            }
            kw.map(|k| (k, dp))
        }
        _ => None,
    }
}

/// An attack keyword, or landwalk against an opponent who controls that land
/// type (CR 702.14c).
fn evasion_here(state: &GameState, seat: usize, k: &Keyword) -> bool {
    match k {
        Keyword::Landwalk(lt) => state.opponents_of(seat).iter().any(|&o| {
            state.battlefield.iter().any(|c| c.controller == o && state.permanent_has_land_type(c, *lt))
        }),
        k => attack_keyword(k),
    }
}

/// Whom a haste grant in `e` reaches, if `e` is one — alone, or among
/// pumps and keyword grants (Dr. Madison Li's "+1/+0 and gains trample and
/// haste", which no census ever saw activated).
fn haste_reach(e: &Effect) -> Option<&Selector> {
    match e {
        Effect::GrantKeyword { what, keyword: Keyword::Haste, duration: Duration::EndOfTurn } => Some(what),
        Effect::Seq(v) if v.iter().all(|s| matches!(s, Effect::GrantKeyword { .. } | Effect::PumpPT { .. })) => {
            v.iter().find_map(haste_reach)
        }
        _ => None,
    }
}

/// The first accepted haste grant that lets `seat`'s biggest summoning-sick
/// creature attack this turn, in `seat`'s first main phase of a Commander
/// game.
pub(super) fn pick_haste_grant(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty()
        || state.step != TurnStep::PreCombatMain
        || !state.on_active_team(seat)
        || !state.stack.is_empty()
    {
        return None;
    }
    let mut sick: Vec<(i32, crate::card::CardId)> = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat && c.summoning_sick && c.definition.is_creature())
        .filter_map(|c| {
            let cp = state.computed_permanent(c.id)?;
            let kws = cp.keywords();
            (!kws.has_kw(&Keyword::Haste) && !kws.has_kw(&Keyword::Defender) && cp.power > 0)
                .then_some((cp.power, c.id))
        })
        .collect();
    if sick.is_empty() {
        return None;
    }
    sick.sort_by_key(|(power, id)| (std::cmp::Reverse(*power), *id));
    for c in state.battlefield.iter().filter(|c| c.controller == seat) {
        for (i, ab) in c.definition.activated_abilities.iter().enumerate() {
            let Some(what) = haste_reach(&ab.effect) else { continue };
            if ab.sac_cost || ab.sac_other_filter.is_some() || ab.discard_cost.is_some() || ab.life_cost > 0 {
                continue;
            }
            let aims: Vec<Option<Target>> = match what {
                Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. } => {
                    sick.iter().map(|&(_, id)| Some(Target::Permanent(id))).collect()
                }
                // "This creature gains haste", on a sick source; a board-wide
                // grant, when a sick creature is ours.
                Selector::This if sick.iter().any(|&(_, id)| id == c.id) => vec![None],
                Selector::EachPermanent(_) => vec![None],
                _ => continue,
            };
            for target in aims {
                let action = GameAction::ActivateAbility {
                    card_id: c.id,
                    ability_index: i,
                    target,
                    additional_targets: Vec::new(),
                    x_value: None,
                    mode: None,
                };
                if state.would_accept(action.clone()) {
                    return Some(action);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mana::Color;

    /// Dr. Madison Li's "{T}, pay {E}: +1/+0, trample and haste" is a haste
    /// grant: aimed at the creature that entered this turn.
    #[test]
    fn dr_madison_li_hastes_the_new_creature() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        let li = g.add_card_to_battlefield(0, crate::catalog::dr_madison_li());
        g.clear_sickness(li);
        let wurm = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        g.players[0].energy = 1;
        assert!(matches!(
            pick_haste_grant(&g, 0),
            Some(GameAction::ActivateAbility { card_id, ability_index: 0, target: Some(Target::Permanent(t)), .. })
                if card_id == li && t == wurm
        ));
    }

    /// Whirler Rogue taps two artifacts that aren't attacking (its Thopters
    /// are, so a Mind Stone pair) to make the biggest ready attacker
    /// unblockable, on a prompting pod seat too.
    #[test]
    fn whirler_rogue_taps_two_artifacts_for_the_biggest_attacker() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.players[0].wants_ui = true;
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        let rogue = g.add_card_to_battlefield(0, crate::catalog::whirler_rogue());
        let wurm = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        for id in [rogue, wurm] {
            g.clear_sickness(id);
        }
        g.add_card_to_battlefield(0, crate::catalog::mind_stone());
        g.add_card_to_battlefield(0, crate::catalog::mind_stone());
        let got = pick_evasion_grant(&g, 0);
        assert!(matches!(
            got,
            Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. })
                if card_id == rogue && t == wurm
        ));
    }

    /// CR 508.1g — under an opponent's Sphere of Safety the artifacts are the
    /// attack tax's budget, so no evasion is bought with them (audit pod, seed
    /// 3130282 game 9: 200 turns of unblockable creatures that never attacked).
    #[test]
    fn no_evasion_is_bought_under_an_attack_tax() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        let rogue = g.add_card_to_battlefield(0, crate::catalog::whirler_rogue());
        let wurm = g.add_card_to_battlefield(0, crate::catalog::craw_wurm());
        for id in [rogue, wurm] {
            g.clear_sickness(id);
        }
        g.add_card_to_battlefield(0, crate::catalog::mind_stone());
        g.add_card_to_battlefield(0, crate::catalog::mind_stone());
        g.add_card_to_battlefield(1, crate::catalog::sphere_of_safety());
        assert!(pick_evasion_grant(&g, 0).is_none());
    }

    /// Rogue's Passage makes the biggest ready attacker unblockable in the
    /// first main phase of a Commander game, and not in a duel.
    #[test]
    fn rogues_passage_is_aimed_at_the_biggest_ready_attacker() {
        let mut g = crate::game::multi_player_game(3);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let passage = g.add_card_to_battlefield(0, crate::catalog::rogues_passage());
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        let giant = g.add_card_to_battlefield(0, crate::catalog::hill_giant());
        g.add_card_to_battlefield(0, crate::catalog::craw_wurm()); // summoning sick
        for id in [bear, giant] {
            g.clear_sickness(id);
        }
        g.players[0].mana_pool.add(Color::Green, 4);
        assert!(pick_evasion_grant(&g, 0).is_none(), "outside Commander");
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        assert!(matches!(
            pick_evasion_grant(&g, 0),
            Some(GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. })
                if card_id == passage && t == giant
        ), "the sick Wurm can't attack; the Giant outsizes the Bear");
    }

    /// CR 702.10b — Flamekin Village gives the Hill Giant cast this turn
    /// haste in the first main phase; with nothing sick it stays a land.
    #[test]
    fn flamekin_village_hastes_a_fresh_creature() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let village = g.add_card_to_battlefield(0, crate::catalog::flamekin_village());
        g.clear_sickness(village);
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.players[0].mana_pool.add(Color::Red, 1);
        assert!(pick_haste_grant(&g, 0).is_none(), "nothing sick");
        let giant = g.add_card_to_battlefield(0, crate::catalog::hill_giant());
        let a = pick_haste_grant(&g, 0).expect("haste");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, target: Some(Target::Permanent(t)), .. }
            if card_id == village && t == giant));
        g.perform_action(a).expect("activate");
        crate::game::drain_stack(&mut g);
        assert!(g.computed_permanent(giant).unwrap().keywords().has_kw(&Keyword::Haste));
    }

    /// Lord of the Accursed's "all Zombies gain menace" is bought for a ready
    /// Zombie attacker — not for the Lord alone, which the cost taps.
    #[test]
    fn lord_of_the_accursed_menaces_ready_zombies() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::llanowar_elves()]);
        g.active_player_idx = 0;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        let lord = g.add_card_to_battlefield(0, crate::catalog::lord_of_the_accursed());
        g.clear_sickness(lord);
        let bear = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.players[0].mana_pool.add(Color::Black, 2);
        assert!(pick_evasion_grant(&g, 0).is_none(), "the Lord taps; the Bear isn't a Zombie");
        let zombie = g.add_card_to_battlefield(0, crate::catalog::walking_corpse());
        g.clear_sickness(zombie);
        let a = pick_evasion_grant(&g, 0).expect("menace for the Corpse");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, target: None, .. } if card_id == lord));
    }

    /// Hyalopterous Lemure buys its own flying once before a pod attack, and
    /// not a second time.
    #[test]
    fn a_lemure_buys_its_own_flying_once() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let lemure = g.add_card_to_battlefield(0, crate::catalog::hyalopterous_lemure());
        g.clear_sickness(lemure);
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let a = pick_evasion_grant(&g, 0).expect("buy flying");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, .. } if card_id == lemure));
        g.perform_action(a).expect("activate");
        crate::game::drain_stack(&mut g);
        assert!(pick_evasion_grant(&g, 0).is_none(), "already flying");
    }
}
