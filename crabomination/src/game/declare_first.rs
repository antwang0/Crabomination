//! CR 508.1 / 509.1 — declaring attackers and blockers opens its step, before
//! any player has priority. At three or more seats each player under attack
//! declares in turn order (CR 802.4a), and what no one blocked is settled once
//! the last has declared (CR 509.3g). A duel's defender is
//! [`GameState::defender_declares_first`]'s own case.

use super::{GameError, GameEvent, GameState};
use crate::game::types::{GameAction, TurnStep};

/// Declarations the current step still waits for. Plain scalars, written once
/// a step: never in a cold group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Declaring {
    /// The attack is not declared yet. Commander and multiplayer games only.
    pub attack: bool,
    /// Seats still to declare blocks, one bit each. Always 0 in a duel.
    pub blocks: u32,
}

fn bit(seat: usize) -> u32 {
    1u32.checked_shl(seat as u32).unwrap_or(0)
}

impl GameState {
    /// Whether a spell or ability has to wait for the step's declaration. Not
    /// in the duel formats, whose pools and nets were trained acting first.
    pub(crate) fn declarations_come_first(&self) -> bool {
        self.players.len() > 2 || self.priority_to_actor
    }

    /// The declare attackers step begins: its declaration comes first.
    pub(crate) fn open_attack_declaration(&mut self) {
        self.declaring.attack = self.declarations_come_first();
    }

    /// The declare blockers step of a multiplayer game begins: the first
    /// attacked player in turn order is up. `false` if nobody is to declare.
    pub(crate) fn open_block_declarations(&mut self) -> bool {
        self.declaring.blocks = if self.attacking.is_empty() {
            0
        } else {
            self.living_seats().filter(|&s| self.may_declare_blocks(s)).fold(0, |m, s| m | bit(s))
        };
        let Some(first) = self.next_block_declarer() else {
            self.declaring.blocks = 0;
            return false;
        };
        self.priority.player_with_priority = first;
        self.priority.consecutive_passes = 0;
        true
    }

    /// The next seat, in turn order from the active player, still to declare.
    fn next_block_declarer(&self) -> Option<usize> {
        if self.declaring.blocks == 0 {
            return None;
        }
        self.seats_in_turn_order_from(self.active_player_idx)
            .into_iter()
            .find(|&s| self.declaring.blocks & bit(s) != 0 && self.may_declare_blocks(s))
    }

    /// Whether `seat` has a block declaration to make now.
    pub fn block_declaration_due(&self, seat: usize) -> bool {
        self.step == TurnStep::DeclareBlockers
            && !self.blockers_declared
            && !self.attacking.is_empty()
            && (self.declaring.blocks == 0 || self.declaring.blocks & bit(seat) != 0)
            && self.may_declare_blocks(seat)
    }

    /// The seat a simulation declares blocks for: the one whose turn it is to,
    /// else (a duel, a hand-set step) the first that may.
    pub(crate) fn block_declarer_due(&self) -> Option<usize> {
        self.next_block_declarer().or_else(|| self.living_seats().find(|&s| self.may_declare_blocks(s)))
    }

    /// In a multiplayer game, blocks are still owed after some were declared.
    pub(crate) fn more_blocks_due(&self) -> bool {
        self.declaring.blocks != 0
    }

    /// Whether a named blocker's controller has already declared, or never may.
    pub(crate) fn blocks_out_of_turn(&self, assignments: &[(crate::card::CardId, crate::card::CardId)]) -> bool {
        self.declaring.blocks != 0
            && assignments.iter().any(|(b, _)| {
                self.battlefield_find(*b).is_some_and(|c| self.declaring.blocks & bit(c.controller) == 0)
            })
    }

    /// The priority holder has declared, and so has everyone whose creature the
    /// batch names. `true` once nobody is left to.
    pub(crate) fn note_blocks_declared(&mut self, assignments: &[(crate::card::CardId, crate::card::CardId)]) -> bool {
        if self.declaring.blocks == 0 {
            return true;
        }
        let holder = bit(self.priority.player_with_priority);
        // A caller that isn't one of the declarers answers for them all.
        if assignments.is_empty() && self.declaring.blocks & holder == 0 {
            self.declaring.blocks = 0;
            return true;
        }
        let done = assignments
            .iter()
            .filter_map(|(b, _)| self.battlefield_find(*b))
            .fold(holder, |m, c| m | bit(c.controller));
        self.declaring.blocks &= !done;
        if self.next_block_declarer().is_none() {
            self.declaring.blocks = 0;
        }
        self.declaring.blocks == 0
    }

    /// After a declaration: the next declarer's turn, or the active player's
    /// priority (CR 509.2).
    pub(crate) fn priority_after_blocks(&mut self) {
        match self.next_block_declarer() {
            Some(s) => {
                self.priority.player_with_priority = s;
                self.priority.consecutive_passes = 0;
            }
            None => self.give_priority_to_active(),
        }
    }

    /// A player left the game while blocks were being declared (CR 800.4a):
    /// the next declarer is up, or the declaration is complete.
    pub(crate) fn resettle_block_declarations(&mut self, events: &mut Vec<GameEvent>) {
        if self.declaring.blocks == 0 || self.step != TurnStep::DeclareBlockers {
            return;
        }
        if self.next_block_declarer().is_none() {
            self.declaring.blocks = 0;
            if !self.attacking.is_empty() {
                self.blockers_declared = true;
                self.sweep_unblocked_attackers(events);
            }
        }
        self.priority_after_blocks();
    }

    /// An empty declaration the rules refuse (CR 509.1c): this seat forgoes it.
    pub(crate) fn forgo_blocks(&mut self) -> Vec<GameEvent> {
        let mut events = Vec::new();
        self.declaring.blocks &= !bit(self.priority.player_with_priority);
        if self.declaring.blocks == 0 {
            self.blockers_declared = true;
            self.sweep_unblocked_attackers(&mut events);
            self.give_priority_to_active();
        } else {
            self.resettle_block_declarations(&mut events);
        }
        events
    }

    /// CR 508.1 / 509.1 — the priority holder owes a declaration, and `action`
    /// is a spell, a non-mana ability or a special action: it has to wait.
    pub(crate) fn declaration_comes_first(&self, action: &GameAction) -> Option<GameError> {
        if !matches!(self.step, TurnStep::DeclareAttackers | TurnStep::DeclareBlockers) || !self.declarations_come_first() {
            return None;
        }
        let seat = self.priority.player_with_priority;
        let owed = match self.step {
            TurnStep::DeclareAttackers => {
                self.declaring.attack && self.attacking.is_empty() && self.may_declare_attack(seat)
            }
            TurnStep::DeclareBlockers => self.defender_declares_first(),
            _ => false,
        };
        (owed && (action.is_special_action() || self.split_second_blocks(action))).then_some(GameError::DeclareFirst)
    }
}
