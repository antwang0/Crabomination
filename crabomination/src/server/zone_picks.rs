//! A `Gain` card pick over cards in exile or the command zone (Jeleva's "you
//! may cast an instant or sorcery exiled with her", Skyway Robber, Vault 13's
//! returns, Next of Kin's hand-or-command put). `decide_choose_cards` reads
//! only the hand, the seat's library, the battlefield and graveyards, so these
//! answered with nothing — every free cast and return declined.

use crate::card::{CardId, CardInstance};
use crate::decision::DecisionAnswer;
use crate::game::GameState;

fn in_exile_hand_or_command(state: &GameState, id: CardId) -> Option<&CardInstance> {
    state
        .exile
        .iter()
        .find(|c| c.id == id)
        .or_else(|| state.players.iter().find_map(|p| p.command.iter().chain(p.hand.iter()).find(|c| c.id == id)))
}

/// The biggest cards up to `max`, when every candidate is in exile, a hand or
/// a command zone and at least one is outside `seat`'s own hand (a pure
/// own-hand pick has its own branch). That covers a free cast out of an
/// opponent's hand (Silent-Blade Oni's "you may cast a nonland card in it"),
/// which answered with nothing. `None` leaves the pick to the caller.
pub(super) fn pick_from_exile_or_command(
    state: &GameState,
    seat: usize,
    candidates: &[(CardId, String)],
    max: u32,
) -> Option<DecisionAnswer> {
    let cards: Vec<&CardInstance> =
        candidates.iter().map(|(id, _)| in_exile_hand_or_command(state, *id)).collect::<Option<_>>()?;
    let off_own_hand = |c: &CardInstance| state.players.get(seat).is_none_or(|p| !p.hand.iter().any(|h| h.id == c.id));
    if cards.is_empty() || !cards.iter().any(|c| off_own_hand(c)) {
        return None;
    }
    let mut ranked: Vec<(CardId, u32, i32)> =
        cards.iter().map(|c| (c.id, c.definition.cost.cmc(), c.definition.power)).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
    Some(DecisionAnswer::Cards(ranked.into_iter().take(max as usize).map(|(id, ..)| id).collect()))
}

/// A Commander seat choosing which of an opponent's cards they discard: the
/// nonland cards first, priciest first (the fallback took the first N).
pub(super) fn pick_from_opponents_hand(
    state: &GameState,
    seat: usize,
    hand: &[(CardId, String)],
    count: usize,
) -> Option<DecisionAnswer> {
    if state.players.get(seat).is_none_or(|p| p.commanders.is_empty()) {
        return None;
    }
    let theirs = |id: CardId| {
        state.players.iter().enumerate().find_map(|(i, p)| (i != seat).then(|| p.hand.iter().find(|c| c.id == id)).flatten())
    };
    let cards: Vec<&CardInstance> = hand.iter().map(|(id, _)| theirs(*id)).collect::<Option<_>>()?;
    let mut ranked: Vec<(CardId, bool, u32)> =
        cards.iter().map(|c| (c.id, !c.definition.is_land(), c.definition.cost.cmc())).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
    Some(DecisionAnswer::Discard(ranked.into_iter().take(count).map(|(id, ..)| id).collect()))
}

/// A Commander seat's `Gain` pick over graveyards ("return target card from
/// your graveyard", "put target creature card from a graveyard onto the
/// battlefield"): the richest card, and for a return to hand one the seat can
/// cast within two turns. The fallback named the cheapest. `duels`: any other
/// game's pick too (`play_fixes::GRAVE_PICK`).
pub(super) fn pick_from_graveyards(
    state: &GameState,
    seat: usize,
    candidates: &[(CardId, String)],
    max: u32,
    duels: bool,
) -> Option<DecisionAnswer> {
    if !state.commander_game() && !duels {
        return None;
    }
    let find = |id: CardId| state.players.iter().find_map(|p| p.graveyard.iter().find(|c| c.id == id));
    let cards: Vec<&CardInstance> = candidates.iter().map(|(id, _)| find(*id)).collect::<Option<_>>()?;
    let to_board = lands_on_the_battlefield(state);
    let lands = state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_land()).count() as u32;
    // The trigger's own card comes last: Karmic Guide returning itself under an
    // opposing Elesh Norn does so without end (CR 104.4b).
    let own = match state.pending_decision.as_ref().map(|d| &d.resume) {
        Some(crate::game::types::ResumeContext::TriggerTargetPick { pending, .. }) => Some(pending.source),
        _ => None,
    };
    let mut ranked: Vec<(CardId, bool, i64, u32)> = cards
        .iter()
        .map(|c| {
            let d = &c.definition;
            let mv = d.cost.cmc();
            if to_board {
                (c.id, d.is_creature(), i64::from(mv), mv)
            } else {
                (c.id, !d.is_land() && mv <= lands + 2, super::bot::card_value10(d), mv)
            }
        })
        .collect();
    ranked.sort_by_key(|&(id, first, worth, mv)| std::cmp::Reverse((Some(id) != own, first, worth, mv)));
    Some(DecisionAnswer::Cards(ranked.into_iter().take(max as usize).map(|(id, ..)| id).collect()))
}

/// The effect whose first target is being asked for, and its mode.
fn asking_effect(state: &GameState) -> Option<(&crate::effect::Effect, Option<usize>)> {
    use crate::game::types::{GameAction, ResumeContext};
    match &state.pending_decision.as_ref()?.resume {
        ResumeContext::TriggerTargetPick { pending, .. } => Some((&pending.effect, pending.mode)),
        ResumeContext::CastSlot0TargetPick { action, .. } => match &**action {
            GameAction::ActivateAbility { card_id, ability_index, mode, .. } => {
                Some((&state.find_card_anywhere(*card_id)?.definition.activated_abilities.get(*ability_index)?.effect, *mode))
            }
            GameAction::ActivateLoyaltyAbility { card_id, ability_index, .. } => {
                Some((&state.find_card_anywhere(*card_id)?.definition.loyalty_abilities.get(*ability_index)?.effect, None))
            }
            a => {
                let mode = match a {
                    GameAction::CastSpell { mode, .. } | GameAction::CastFlashback { mode, .. } => *mode,
                    _ => None,
                };
                Some((&state.find_card_anywhere(a.cast_card_id()?)?.definition.effect, mode))
            }
        },
        _ => None,
    }
}

/// The open ask names a graveyard card to return, not to exile. The engine
/// labels both a cost in a duel (`GameState::offboard_pick_value`).
pub(super) fn asks_for_a_return(state: &GameState) -> bool {
    asking_effect(state).is_some_and(|(e, mode)| !e.graveyard_slot_is_hostile(0, mode))
}

/// Whether the effect asking puts what it names onto the battlefield.
fn lands_on_the_battlefield(state: &GameState) -> bool {
    use crate::effect::{Effect, ZoneDest};
    asking_effect(state).is_some_and(|(e, _)| {
        e.any_nested(&|e| {
            matches!(
                e,
                Effect::Move { to: ZoneDest::Battlefield { .. } | ZoneDest::BattlefieldAttached { .. }, .. }
            )
        })
    })
}

/// A Commander seat is naming permanents to remove or steal, not to tap or shrink: what the card is worth decides,
/// not its power, and a tapped one is as good.
pub(super) fn takes_off_the_board(state: &GameState) -> bool {
    use crate::effect::{Effect, ZoneDest};
    use crate::game::types::ResumeContext;
    if !state.commander_game() {
        return false;
    }
    let effect = match state.pending_decision.as_ref().map(|d| &d.resume) {
        Some(ResumeContext::Spell { remaining, .. } | ResumeContext::Trigger { remaining, .. }) => remaining,
        _ => match asking_effect(state) {
            Some((e, _)) => e,
            None => return false,
        },
    };
    !effect.any_nested(&|e| matches!(e, Effect::Tap { .. }))
        && effect.any_nested(&|e| {
            matches!(
                e,
                Effect::Destroy { .. }
                    | Effect::Exile { .. }
                    | Effect::GainControl { .. }
                    | Effect::SacrificePermanent { .. }
                    | Effect::Move { to: ZoneDest::Exile | ZoneDest::Graveyard | ZoneDest::Hand(_) | ZoneDest::Library { .. }, .. }
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 601.2c — Eternal Witness's owner takes the best card it can cast
    /// soon, a reanimation the biggest body in any graveyard.
    #[test]
    fn a_commander_seat_returns_the_best_graveyard_card() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
        g.players[0].wants_ui = true;
        g.add_card_to_graveyard(0, catalog::forest());
        g.add_card_to_graveyard(0, catalog::llanowar_elves());
        let angel = g.add_card_to_graveyard(0, catalog::serra_angel());
        g.add_card_to_graveyard(0, catalog::craw_wurm());
        for _ in 0..3 {
            g.add_card_to_battlefield(0, catalog::forest());
        }
        let hydra = g.add_card_to_graveyard(1, catalog::craw_wurm());
        let w = super::super::bot::EvalWeights::default();
        let ask = |g: &mut GameState, def: crate::card::CardDefinition| {
            let id = g.add_card_to_hand(0, def);
            for c in crate::mana::Color::ALL {
                g.players[0].mana_pool.add(c, 5);
            }
            g.active_player_idx = 0;
            g.priority.player_with_priority = 0;
            g.step = crate::game::types::TurnStep::PreCombatMain;
            let cast = crate::game::types::GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
            g.perform_action(cast).expect("cast");
            for _ in 0..12 {
                if g.pending_decision.is_some() {
                    break;
                }
                g.perform_action(crate::game::types::GameAction::PassPriority).expect("pass");
            }
            let d = g.pending_decision.as_ref().expect("the graveyard ask").decision.clone();
            super::super::bot::decide_pending_policy(g, 0, &w, &d, true)
        };
        assert_eq!(ask(&mut g, catalog::eternal_witness()), DecisionAnswer::Cards(vec![angel]));
        g.pending_decision = None;
        g.players[0].graveyard.retain(|c| c.id == angel);
        assert_eq!(ask(&mut g, catalog::reanimate()), DecisionAnswer::Cards(vec![hydra]));
    }
    use crate::catalog;

    /// "Choose a nonland permanent an opponent controls. Exile it": the planeswalker, tapped or not, before a bear.
    #[test]
    fn a_removal_pick_goes_by_worth() {
        use crate::effect::{Effect, PlayerRef, Selector, ZoneDest, shortcut};
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::sigarda_host_of_herons()]);
        g.players[0].wants_ui = true;
        g.add_card_to_battlefield(1, catalog::grizzly_bears());
        let walker = g.add_card_to_battlefield(2, catalog::jace_the_mind_sculptor());
        let pool = Selector::EachPermanent(crate::card::SelectionRequirement::Nonland);
        let exile = Effect::Move { what: shortcut::chosen_one(), to: ZoneDest::Exile };
        let mut spell = catalog::lightning_bolt();
        spell.effect = shortcut::choose_one_then(pool, PlayerRef::You, exile);
        let id = g.add_card_to_hand(0, spell);
        g.players[0].mana_pool.add(crate::mana::Color::Red, 1);
        g.priority.player_with_priority = 0;
        let cast = crate::game::types::GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).expect("cast");
        while g.pending_decision.is_none() {
            g.perform_action(crate::game::types::GameAction::PassPriority).expect("pass");
        }
        let d = g.pending_decision.as_ref().expect("the pick").decision.clone();
        let w = super::super::bot::EvalWeights::default();
        assert_eq!(super::super::bot::decide_pending_policy(&g, 0, &w, &d, true), DecisionAnswer::Cards(vec![walker]));
    }

    /// A free pick from exile takes the biggest card, not nothing.
    #[test]
    fn a_gain_pick_from_exile_takes_the_biggest() {
        let mut g = crate::game::multi_player_game(3);
        let bolt = g.add_card_to_battlefield(0, catalog::lightning_bolt());
        let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
        for id in [bolt, wurm] {
            g.remove_from_battlefield_to_exile(id);
        }
        let cands = vec![(bolt, String::new()), (wurm, String::new())];
        assert_eq!(pick_from_exile_or_command(&g, 0, &cands, 1), Some(DecisionAnswer::Cards(vec![wurm])));
        let hand = g.add_card_to_hand(0, catalog::grizzly_bears());
        assert_eq!(pick_from_exile_or_command(&g, 0, &[(hand, String::new())], 1), None, "a pure own-hand pick is not ours");
        let theirs = g.add_card_to_hand(1, catalog::craw_wurm());
        let small = g.add_card_to_hand(1, catalog::grizzly_bears());
        let cands = vec![(small, String::new()), (theirs, String::new())];
        assert_eq!(
            pick_from_exile_or_command(&g, 0, &cands, 1),
            Some(DecisionAnswer::Cards(vec![theirs])),
            "a free cast out of an opponent's hand takes their biggest",
        );
    }

    fn ask(cands: &[CardId], max: u32, eligible: Option<Vec<CardId>>) -> crate::decision::Decision {
        crate::decision::Decision::ChooseCards {
            source: CardId(0),
            prompt: String::new(),
            candidates: cands.iter().map(|&id| (id, String::new())).collect(),
            min: 0,
            max,
            eligible,
            value: crate::decision::PickValue::Gain,
        }
    }

    /// Only `eligible` cards are picks: the bot used to rank all the revealed
    /// cards, offer ineligible ones, and lose them (an optional pick is final).
    #[test]
    fn a_gain_pick_keeps_to_the_eligible_cards() {
        let mut g = crate::game::multi_player_game(2);
        let wurm = g.add_card_to_library(0, catalog::craw_wurm());
        let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
        let bears = g.add_card_to_library(0, catalog::grizzly_bears());
        let w = super::super::bot::EvalWeights::default();
        let d = ask(&[wurm, bolt, bears], 1, Some(vec![bolt, bears]));
        assert_eq!(super::super::bot::decide_pending_policy(&g, 0, &w, &d, false), DecisionAnswer::Cards(vec![bears]));
    }

    /// A gain from an OPPONENT's library (Gonti) takes the best card, not the
    /// top one.
    #[test]
    fn a_gain_pick_from_an_opponents_library_takes_the_best() {
        let mut g = crate::game::multi_player_game(2);
        let bolt = g.add_card_to_library(1, catalog::lightning_bolt());
        let wurm = g.add_card_to_library(1, catalog::craw_wurm());
        let w = super::super::bot::EvalWeights::default();
        let mut d = ask(&[bolt, wurm], 1, None);
        if let crate::decision::Decision::ChooseCards { min, .. } = &mut d {
            *min = 1;
        }
        assert_eq!(super::super::bot::decide_pending_policy(&g, 0, &w, &d, false), DecisionAnswer::Cards(vec![wurm]));
    }

    /// Picking an opponent's discard takes their priciest spell.
    #[test]
    fn an_opponents_discard_loses_their_best_spell() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::grizzly_bears()]);
        let land = g.add_card_to_hand(1, catalog::forest());
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        let wurm = g.add_card_to_hand(1, catalog::craw_wurm());
        let hand: Vec<(CardId, String)> = [land, bolt, wurm].iter().map(|&id| (id, String::new())).collect();
        assert_eq!(pick_from_opponents_hand(&g, 0, &hand, 1), Some(DecisionAnswer::Discard(vec![wurm])));
    }
}
