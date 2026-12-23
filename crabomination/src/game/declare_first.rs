//! CR 508.1 / 509.1 — declaring attackers and blockers opens its step, before
//! any player has priority. At three or more seats each player under attack
//! declares in turn order (CR 802.4a), and what no one blocked is settled once
//! the last has declared (CR 509.3g). A duel's defender is
//! [`GameState::defender_declares_first`]'s own case.

use super::{GameError, GameEvent, GameState};
use crate::card::CardId;
use crate::game::types::{GameAction, TurnStep};

/// The declaration the current step waits for. One byte, written once a step:
/// it fits `GameState`'s padding and is never in a cold group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Declaring(u8);

impl Declaring {
    const NONE: Self = Self(0);
    /// The attack. Commander and multiplayer games only.
    const ATTACK: Self = Self(u8::MAX);

    /// `seat`'s blocks. Multiplayer games only.
    fn blocks(seat: usize) -> Self {
        u8::try_from(seat + 1).map_or(Self::NONE, Self)
    }

    fn blocker(self) -> Option<usize> {
        (self != Self::NONE && self != Self::ATTACK).then(|| usize::from(self.0) - 1)
    }
}

impl GameState {
    /// Whether a spell or ability has to wait for the step's declaration. Not
    /// in the duel formats, whose pools and nets were trained acting first.
    pub(crate) fn declarations_come_first(&self) -> bool {
        self.players.len() > 2 || self.priority_to_actor
    }

    /// The declare attackers step begins: its declaration comes first.
    pub(crate) fn open_attack_declaration(&mut self) {
        self.declaring = if self.declarations_come_first() { Declaring::ATTACK } else { Declaring::NONE };
    }

    pub(crate) fn attack_owed_by(&self, seat: usize) -> bool {
        self.declaring == Declaring::ATTACK && self.attacking.is_empty() && self.may_declare_attack(seat)
    }

    /// The attack is declared, or passed on (an attack with nothing).
    pub(crate) fn attack_declared(&mut self) {
        if self.declaring == Declaring::ATTACK {
            self.declaring = Declaring::NONE;
        }
    }

    /// The declare blockers step of a multiplayer game begins: the first
    /// attacked player in turn order is up. `false` if nobody is to declare.
    pub(crate) fn open_block_declarations(&mut self) -> bool {
        if self.attacking.is_empty() {
            return false;
        }
        self.pass_blocks_on(0)
    }

    /// Seats from the active player's in turn order.
    fn turn_offset(&self, seat: usize) -> usize {
        let (n, a) = (self.players.len(), self.active_player_idx);
        if self.turn_order_reversed { (a + n - seat) % n } else { (seat + n - a) % n }
    }

    /// The next attacked seat past `offset` declares: one whose creatures
    /// aren't blocking yet (a caller may answer for several at once).
    fn pass_blocks_on(&mut self, offset: usize) -> bool {
        let blocking = |s: usize| self.block_map.keys().any(|&b| self.battlefield_find(b).is_some_and(|c| c.controller == s));
        let next = self
            .living_seats()
            .filter(|&s| self.turn_offset(s) > offset && self.may_declare_blocks(s) && !blocking(s))
            .min_by_key(|&s| self.turn_offset(s));
        self.declaring = next.map_or(Declaring::NONE, Declaring::blocks);
        match next {
            Some(s) => {
                self.priority.player_with_priority = s;
                self.priority.consecutive_passes = 0;
                true
            }
            None => false,
        }
    }

    /// Whether `seat` has a block declaration to make now.
    pub fn block_declaration_due(&self, seat: usize) -> bool {
        self.step == TurnStep::DeclareBlockers
            && !self.blockers_declared
            && !self.attacking.is_empty()
            && self.declaring.blocker().is_none_or(|s| s == seat)
            && self.may_declare_blocks(seat)
    }

    /// The seat a simulation declares blocks for: the one whose turn it is to,
    /// else (a duel, a hand-set step) the first that may.
    pub(crate) fn block_declarer_due(&self) -> Option<usize> {
        self.declaring.blocker().or_else(|| self.living_seats().find(|&s| self.may_declare_blocks(s)))
    }

    /// In a multiplayer game, some attacked player is still to declare.
    pub(crate) fn more_blocks_due(&self) -> bool {
        self.declaring.blocker().is_some()
    }

    /// Whether a named blocker's controller has declared already.
    pub(crate) fn blocks_out_of_turn(&self, assignments: &[(CardId, CardId)]) -> bool {
        self.declaring.blocker().is_some_and(|due| {
            let from = self.turn_offset(due);
            assignments
                .iter()
                .any(|(b, _)| self.battlefield_find(*b).is_some_and(|c| self.turn_offset(c.controller) < from))
        })
    }

    /// Whether the declaration being made is the last. A caller that isn't the
    /// one declaring (no blocks, out of turn) answers for the table.
    pub(crate) fn last_blocks(&mut self) -> bool {
        match self.declaring.blocker() {
            Some(due) if due == self.priority.player_with_priority => {}
            _ => self.declaring = Declaring::NONE,
        }
        !self.more_blocks_due()
    }

    /// One declaration is in: the next declarer's turn, or what nobody blocked
    /// is settled and the active player has priority (CR 509.2).
    pub(crate) fn blocks_are_in(&mut self, events: &mut Vec<GameEvent>) {
        if let Some(due) = self.declaring.blocker()
            && self.pass_blocks_on(self.turn_offset(due))
        {
            self.blockers_declared = false;
            return;
        }
        self.blockers_declared = true;
        self.sweep_unblocked_attackers(events);
        self.give_priority_to_active();
    }

    /// A player left the game while blocks were being declared (CR 800.4a):
    /// if it was the one declaring, the next is up.
    pub(crate) fn resettle_block_declarations(&mut self, events: &mut Vec<GameEvent>) {
        if self.step == TurnStep::DeclareBlockers
            && let Some(due) = self.declaring.blocker()
        {
            if self.attacking.is_empty() {
                self.declaring = Declaring::NONE;
            } else if self.players[due].is_alive() && self.may_declare_blocks(due) {
                self.priority.player_with_priority = due;
            } else {
                self.blocks_are_in(events);
            }
        }
    }

    /// An empty declaration the rules refuse (CR 509.1c): this seat forgoes it.
    pub(crate) fn forgo_blocks(&mut self) -> Vec<GameEvent> {
        let mut events = Vec::new();
        self.blocks_are_in(&mut events);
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
            TurnStep::DeclareAttackers => self.attack_owed_by(seat),
            TurnStep::DeclareBlockers => self.defender_declares_first(),
            _ => false,
        };
        (owed && (action.is_special_action() || self.split_second_blocks(action))).then_some(GameError::DeclareFirst)
    }
}
