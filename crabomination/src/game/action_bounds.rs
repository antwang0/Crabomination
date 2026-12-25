//! What no rule asks for and no client sends, refused before anything expands
//! or indexes it (a server takes both from the network): a seat that isn't
//! there, an X or a repeat count past anything payable, one helper named twice,
//! amounts that wrap when summed, an answer of a kind its question doesn't take.

use super::types::{AttackTarget, GameAction, Target};
use super::{GameError, GameState};
use crate::card::CardId;
use crate::decision::{Decision, DecisionAnswer};

/// Past any mana a game can make.
const MAX_X: u32 = 1_000_000;
/// Kicks, squads and replications of one cast; targets of one announcement.
const MAX_REPEATS: usize = 1_000;

fn repeats(ids: &[CardId]) -> bool {
    ids.len() > 1 && {
        let mut seen: Vec<CardId> = ids.to_vec();
        seen.sort_unstable();
        seen.windows(2).any(|w| w[0] == w[1])
    }
}

/// The permanents and cards an action pays with, each of which pays once.
fn payers(action: &GameAction) -> [&[CardId]; 2] {
    use GameAction as A;
    match action {
        A::CastSpellConvoke { convoke_creatures, .. } => [convoke_creatures, &[]],
        A::CastSpellConvokeDelve { convoke_creatures, delve_cards, .. } => [convoke_creatures, delve_cards],
        A::CastSpellDelve { delve_cards, .. } => [delve_cards, &[]],
        A::CastSpellWaterbend { helpers, .. } | A::ActivateAbilityWaterbend { helpers, .. } => [helpers, &[]],
        A::CastSpellSacrificeReduce { sacrifices, .. } => [sacrifices, &[]],
        A::CastSpellSpliced { splice_cards, .. } => [splice_cards, &[]],
        A::CastFlashbackTap { tap_creatures, .. } => [tap_creatures, &[]],
        A::CastEscape { exile_cards, .. } => [exile_cards, &[]],
        A::Crew { crew_creatures, .. } => [crew_creatures, &[]],
        A::Saddle { creatures, .. } => [creatures, &[]],
        _ => [&[], &[]],
    }
}

impl GameState {
    fn target_seat_exists(&self, t: &Target) -> bool {
        !matches!(t, Target::Player(p) if *p >= self.players.len())
    }

    pub(super) fn action_in_bounds(&self, action: &GameAction) -> Result<(), GameError> {
        use GameAction as A;
        let (first, rest) = action.targets();
        if rest.len() > MAX_REPEATS || !first.into_iter().chain(rest).all(|t| self.target_seat_exists(t)) {
            return Err(GameError::InvalidTarget);
        }
        if action.announced_x().is_some_and(|x| x > MAX_X) || payers(action).into_iter().any(repeats) {
            return Err(GameError::SelectionRequirementViolated);
        }
        match action {
            A::CastSpellSquad { times, .. }
            | A::CastSpellMultikicked { times, .. }
            | A::CastSpellReplicate { times, .. }
                if *times as usize > MAX_REPEATS =>
            {
                Err(GameError::SelectionRequirementViolated)
            }
            A::DeclareAttackers(attacks)
            | A::DeclareAttackersBanded { attacks, .. }
            | A::DeclareAttackersExerting { attacks, .. }
                if attacks.iter().any(|a| matches!(a.target, AttackTarget::Player(p) if p >= self.players.len())) =>
            {
                Err(GameError::InvalidTarget)
            }
            A::Reinforce { target, .. } if !self.target_seat_exists(target) => Err(GameError::InvalidTarget),
            _ => Ok(()),
        }
    }

    pub(super) fn answer_in_bounds(&self, answer: &DecisionAnswer) -> Result<(), GameError> {
        let fits = match answer {
            DecisionAnswer::Target(t) if !self.target_seat_exists(t) => return Err(GameError::InvalidTarget),
            DecisionAnswer::DamageDivision(parts) => sums(parts.iter().copied()),
            DecisionAnswer::CombatDamageAssignment(parts) => sums(parts.iter().map(|(_, n)| *n)),
            _ => true,
        };
        let asked = self.pending_decision.as_ref().map(|d| &d.decision);
        let fits = fits
            && match (asked, answer) {
                // The London mulligan's bottoming is no second mulligan.
                (Some(Decision::PutOnLibrary { .. }), a) => {
                    matches!(a, DecisionAnswer::PutOnLibrary(_) | DecisionAnswer::CancelAction)
                }
                (Some(Decision::Mulligan { .. }), DecisionAnswer::PutOnLibrary(_)) => false,
                (Some(Decision::ChooseColor { legal, .. }), DecisionAnswer::Color(c)) => {
                    legal.is_empty() || legal.contains(c)
                }
                // With every mode spent (Henrika Domnathi's third combat) the
                // question still stands, and mode 0 answers it with nothing.
                (Some(Decision::ChooseMode { num_modes, .. }), DecisionAnswer::Mode(m)) => {
                    *num_modes == 0 || m < num_modes
                }
                _ => true,
            };
        if fits { Ok(()) } else { Err(GameError::DecisionAnswerMismatch) }
    }
}

/// Do these add up without wrapping?
fn sums(mut parts: impl Iterator<Item = u32>) -> bool {
    parts.try_fold(0u32, u32::checked_add).is_some()
}
