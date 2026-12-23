//! CR 508.5 / 608.2h — what an attacker that has left combat was attacking.
//! "Defending player", "attacking that player" and "tapped and attacking" in
//! an attack trigger still name that player once the attacker is gone.

use super::GameState;
use super::types::{AttackTarget, TurnStep};
use crate::card::{CardId, CardInstance};

impl GameState {
    /// What `attacker` is attacking, or was as it left combat.
    pub(crate) fn attack_or_last_known(&self, attacker: CardId) -> Option<AttackTarget> {
        let of = |a: &super::types::Attack| (a.attacker == attacker).then_some(a.target);
        self.attacking
            .iter()
            .find_map(of)
            .or_else(|| self.left_while_attacking.iter().rev().find_map(of))
            .or_else(|| self.removed_attacks.iter().rev().find_map(of))
    }

    /// Whether attackers were declared this combat, some of them perhaps gone
    /// since (CR 506.4): a creature can still be put into it attacking.
    pub(crate) fn combat_has_attackers(&self) -> bool {
        !self.attacking.is_empty()
            || (matches!(
                self.step,
                TurnStep::DeclareAttackers
                    | TurnStep::DeclareBlockers
                    | TurnStep::FirstStrikeDamage
                    | TurnStep::CombatDamage
            ) && self.players.get(self.active_player_idx).is_some_and(|p| p.attacked_this_turn))
    }

    /// The resolving ability's source as it is on the battlefield, or as it
    /// last was there (CR 113.7a) — "a token that's a copy of this creature".
    pub(crate) fn source_or_last_known(&self, id: CardId) -> Option<&CardInstance> {
        self.battlefield_find(id).or_else(|| self.departed_snapshot(id))
    }

    /// The resolving ability's source or subject that left the battlefield as
    /// other than the card it is now (a Clone, a transformed face, a token): what a
    /// "token that's a copy of it" copies (Molten Echoes, 2015-06-22). Otherwise
    /// the card itself, whose values no other effect touched.
    pub(crate) fn departed_as_something_else(&self, id: CardId) -> Option<&CardInstance> {
        self.lki_snapshot(id)
            .filter(|l| self.find_card_anywhere(id).is_none_or(|c| c.definition.name != l.definition.name))
    }

    /// Where the resolving ability's choices ("choose a color", "choose a card
    /// type") are kept: its source, or that source's last known information
    /// once it has left (Rith, the Awakener killed in response).
    pub(crate) fn source_choices(&self, id: CardId) -> Option<&CardInstance> {
        self.source_or_last_known(id).or_else(|| self.find_card_anywhere(id))
    }

    /// [`Self::source_choices`] to write.
    pub(crate) fn source_choices_mut(&mut self, id: CardId) -> Option<&mut CardInstance> {
        if self.battlefield_find(id).is_some() {
            return self.battlefield_find_mut(id);
        }
        self.leaves_bf_lki.get_mut(&id)
    }

    fn departed_snapshot(&self, id: CardId) -> Option<&CardInstance> {
        self.leaves_bf_lki.get(&id).or_else(|| self.died_card_snapshots.get(&id))
    }
}
