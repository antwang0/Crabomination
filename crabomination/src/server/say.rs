//! A move in words, as a thing to do: for a hint ([`super::hint`]), the moves beside
//! each other ([`super::options`]), and what was played in the place of a better one
//! ([`super::mistakes`]).

use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer, LearnChoice, OptionalKind};
use crate::game::{Attack, AttackTarget, GameAction, GameState, Target, TurnStep};

/// More names than this are counted.
const MOST_NAMED: usize = 4;

/// "A", "A and B", "A ×2, B and C", "A, B, C and 4 more".
pub fn several(names: &[String]) -> String {
    let mut each: Vec<(&str, usize)> = Vec::new();
    for name in names {
        match each.iter_mut().find(|(one, _)| one == name) {
            Some((_, times)) => *times += 1,
            None => each.push((name, 1)),
        }
    }
    let mut said: Vec<String> = each.iter().map(|(name, times)| if *times > 1 { format!("{name} ×{times}") } else { name.to_string() }).collect();
    if said.len() > MOST_NAMED {
        let more: usize = each[MOST_NAMED - 1..].iter().map(|(_, times)| times).sum();
        said.truncate(MOST_NAMED - 1);
        said.push(format!("{more} more"));
    }
    match &said[..] {
        [] => String::new(),
        [one] => one.clone(),
        [some @ .., last] => format!("{} and {last}", some.join(", ")),
    }
}

/// A card's name as `seat` knows it.
pub fn name_of(state: &GameState, seat: usize, id: CardId) -> String {
    match state.find_card_anywhere(id) {
        Some(card) if card.face_down && card.controller != seat => "a face-down card".into(),
        Some(card) => card.definition.name.to_string(),
        None => "a card".into(),
    }
}

fn of(state: &GameState, seat: usize, target: &Target) -> String {
    match target {
        Target::Player(player) if *player == seat => "yourself".into(),
        Target::Player(player) => state.players[*player].name.clone(),
        Target::Permanent(id) => name_of(state, seat, *id),
    }
}

/// "attack with Grizzly Bears", "cast Shock on Old Tobias", "do nothing".
pub fn say(state: &GameState, seat: usize, action: &GameAction) -> String {
    let name = |id: CardId| name_of(state, seat, id);
    let own_turn = state.active_player_idx == seat && state.stack.is_empty();
    match action {
        // There is another main phase after this one.
        GameAction::PassPriority if own_turn && state.step == TurnStep::PreCombatMain => "play nothing yet".into(),
        GameAction::PassPriority if own_turn => "play nothing more".into(),
        GameAction::PassPriority => "do nothing".into(),
        GameAction::DeclareAttackers(attacks) if attacks.is_empty() => "not attack".into(),
        GameAction::DeclareAttackers(attacks) => {
            let (players, walkers): (Vec<&Attack>, Vec<&Attack>) = attacks.iter().partition(|a| matches!(a.target, AttackTarget::Player(_)));
            let mut whom: Vec<usize> = players.iter().filter_map(|a| if let AttackTarget::Player(p) = a.target { Some(p) } else { None }).collect();
            whom.sort_unstable();
            whom.dedup();
            // Of two there is only the other one to attack.
            let at = if state.players.len() > 2 && !whom.is_empty() {
                let names: Vec<String> = whom.iter().map(|p| state.players[*p].name.clone()).collect();
                format!(", at {}{}", several(&names), if walkers.is_empty() { "" } else { " and a planeswalker" })
            } else if players.is_empty() {
                ", at a planeswalker".into()
            } else if !walkers.is_empty() {
                let names: Vec<String> = walkers.iter().map(|a| name(a.attacker)).collect();
                format!(", {} at a planeswalker", several(&names))
            } else {
                String::new()
            };
            format!("attack with {}{at}", several(&attacks.iter().map(|a| name(a.attacker)).collect::<Vec<_>>()))
        }
        GameAction::DeclareBlockers(blocks) if blocks.is_empty() => "not block".into(),
        GameAction::DeclareBlockers(blocks) => {
            let mut each: Vec<(CardId, Vec<String>)> = Vec::new();
            for (blocker, attacker) in blocks {
                match each.iter_mut().find(|(one, _)| one == attacker) {
                    Some((_, with)) => with.push(name(*blocker)),
                    None => each.push((*attacker, vec![name(*blocker)])),
                }
            }
            several(&each.iter().map(|(attacker, with)| format!("block {} with {}", name(*attacker), several(with))).collect::<Vec<_>>())
        }
        GameAction::SubmitDecision(answer) => match &state.pending_decision {
            Some(pending) => say_answer(state, seat, &pending.decision, answer),
            None => "answer".into(),
        },
        action => {
            let json = serde_json::to_value(action).unwrap_or_default();
            let fields = json.as_object().and_then(|one| one.values().next());
            let field = |name: &str| fields.and_then(|f| f.get(name)).cloned();
            let mut said = super::hint::imperative(&super::undo::action_label(state, action));
            if let Some(which) = which_of_it(state, action) {
                said = format!("{said} ({which})");
            }
            if let Some(x) = field("x_value").and_then(|x| x.as_u64()) {
                said = format!("{said} for X = {x}");
            }
            let first = field("target").and_then(|t| serde_json::from_value::<Option<Target>>(t).ok().flatten());
            let more = field("additional_targets").and_then(|t| serde_json::from_value::<Vec<Target>>(t).ok()).unwrap_or_default();
            let targets: Vec<String> = first.iter().chain(&more).map(|t| of(state, seat, t)).collect();
            if targets.is_empty() { said } else { format!("{said} on {}", several(&targets)) }
        }
    }
}

/// Which ability of several, and which mode.
fn which_of_it(state: &GameState, action: &GameAction) -> Option<String> {
    match action {
        GameAction::ActivateAbility { card_id, ability_index, mode, .. } => {
            let abilities = &state.battlefield_find(*card_id)?.definition.activated_abilities;
            let effect = &abilities.get(*ability_index)?.effect;
            if let Some(mode) = mode {
                return super::view::ability_mode_labels(effect).get(*mode).cloned();
            }
            let others = abilities.iter().filter(|a| !crate::game::actions::is_mana_ability(&a.effect)).count();
            (others > 1).then(|| super::view::ability_effect_text(effect))
        }
        GameAction::ActivateLoyaltyAbility { card_id, ability_index, .. } => {
            let abilities = crate::game::effective_loyalty_abilities(state, state.battlefield_find(*card_id)?);
            let one = abilities.get(*ability_index)?;
            let cost = if one.x_cost { "-X".to_string() } else { format!("{:+}", one.loyalty_cost) };
            Some(format!("{cost}: {}", super::view::ability_effect_text(&one.effect)))
        }
        GameAction::CastSpell { card_id, mode: Some(mode), .. } | GameAction::CastFlashback { card_id, mode: Some(mode), .. } => {
            super::view::ability_mode_labels(&state.find_card_anywhere(*card_id)?.definition.effect).get(*mode).cloned()
        }
        _ => None,
    }
}

/// The answer to a question, as a thing to do: "keep this hand", "take Forest".
fn say_answer(state: &GameState, seat: usize, asked: &Decision, answer: &DecisionAnswer) -> String {
    let name = |id: &CardId| name_of(state, seat, *id);
    let names = |ids: &[CardId]| several(&ids.iter().map(name).collect::<Vec<_>>());
    let mode = |texts: &[String], i: usize| texts.get(i).cloned().unwrap_or_else(|| format!("choice {}", i + 1));
    match answer {
        DecisionAnswer::Target(target) => format!("choose {}", of(state, seat, target)),
        DecisionAnswer::CancelAction => "take it back".into(),
        DecisionAnswer::DeclineTarget => "choose nothing".into(),
        DecisionAnswer::Mode(i) => match asked {
            Decision::ChooseMode { mode_texts, .. } => mode(mode_texts, *i),
            Decision::ChooseOption { options, .. } => mode(options, *i),
            _ => mode(&[], *i),
        },
        DecisionAnswer::Modes(which) => {
            let texts: &[String] = if let Decision::ChooseModes { mode_texts, .. } = asked { mode_texts } else { &[] };
            several(&which.iter().map(|i| mode(texts, usize::from(*i))).collect::<Vec<_>>())
        }
        DecisionAnswer::Color(color) => format!("choose {}", format!("{color:?}").to_lowercase()),
        DecisionAnswer::ScryOrder { kept_top, bottom } => match (&kept_top[..], &bottom[..]) {
            (top, []) => format!("keep {} on top", names(top)),
            ([], away) => format!("put {} away", names(away)),
            (top, away) => format!("keep {} on top, and put {} away", names(top), names(away)),
        },
        DecisionAnswer::Discard(cards) => format!("discard {}", names(cards)),
        DecisionAnswer::Search(Some(card)) => format!("take {}", name(card)),
        DecisionAnswer::Search(None) => "take nothing".into(),
        DecisionAnswer::Bool(yes) => match asked {
            Decision::OptionalTrigger { kind: OptionalKind::MayBody, .. } if *yes => "do it".into(),
            Decision::OptionalTrigger { kind: OptionalKind::MayBody, .. } => "not do it".into(),
            Decision::CommanderRedirect { .. } if *yes => "put it in the command zone".into(),
            Decision::CommanderRedirect { .. } => "leave it where it goes".into(),
            _ if *yes => "say yes".into(),
            _ => "say no".into(),
        },
        DecisionAnswer::PutOnLibrary(cards) => format!("put {} back", names(cards)),
        DecisionAnswer::Keep => "keep this hand".into(),
        DecisionAnswer::TakeMulligan => "take a mulligan".into(),
        DecisionAnswer::SerumPowder(_) => "use Serum Powder".into(),
        DecisionAnswer::CreatureType(one) => format!("choose {one:?}"),
        DecisionAnswer::CreatureTypePair(one, two) => format!("choose {one:?} and {two:?}"),
        DecisionAnswer::NamedCard(card) => format!("name {card}"),
        DecisionAnswer::DieRoll(_) => "roll".into(),
        DecisionAnswer::DamageOrder(cards) => format!("damage {} first", cards.first().map_or_else(String::new, name)),
        DecisionAnswer::Learn(LearnChoice::FetchLesson(card)) => format!("take {}", name(card)),
        DecisionAnswer::Learn(LearnChoice::Rummage { discard }) => format!("discard {} and draw a card", name(discard)),
        DecisionAnswer::Learn(LearnChoice::Decline) => "not learn".into(),
        DecisionAnswer::TriggerOrder(cards) => format!("have {} first", cards.first().map_or_else(String::new, name)),
        DecisionAnswer::DamageDivision(parts) => {
            let whom: &[Target] = if let Decision::DivideDamage { targets, .. } = asked { targets } else { &[] };
            let each: Vec<String> = parts.iter().zip(whom).filter(|(n, _)| **n > 0).map(|(n, t)| format!("{n} to {}", of(state, seat, t))).collect();
            several(&each)
        }
        DecisionAnswer::CombatDamageAssignment(parts) => {
            several(&parts.iter().filter(|(_, n)| *n > 0).map(|(id, n)| format!("{n} to {}", name(id))).collect::<Vec<_>>())
        }
        DecisionAnswer::KeptLegend(card) => format!("keep {}", name(card)),
        DecisionAnswer::Amount(amount) => format!("choose {amount}"),
        DecisionAnswer::Cards(cards) if cards.is_empty() => "choose nothing".into(),
        DecisionAnswer::Cards(cards) => format!("choose {}", names(cards)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_counted_and_cut() {
        let said = |names: &[&str]| several(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(said(&[]), "");
        assert_eq!(said(&["Bear"]), "Bear");
        assert_eq!(said(&["Bear", "Elf", "Bear"]), "Bear ×2 and Elf");
        assert_eq!(said(&["A", "B", "C", "D"]), "A, B, C and D");
        assert_eq!(said(&["A", "B", "C", "D", "D", "E"]), "A, B, C and 3 more");
    }
}
