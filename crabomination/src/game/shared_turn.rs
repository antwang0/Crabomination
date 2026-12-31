//! CR 805 — the shared team turns option (Two-Headed Giant, Archenemy): teams
//! take turns, every member is an active player, and the team makes one
//! combined attack. `active_player_idx` names one member (the primary player,
//! CR 805.2, or the member an extra turn was given to); "is it their turn" is
//! [`GameState::on_active_team`], and a turn-based action every active player
//! takes is walked with [`GameState::for_each_active_member`].

use super::types::{Attack, GameEvent, TurnStep};
use super::{GameError, GameState};
use crate::card::{CardId, Keyword};
use crate::effect::{Effect, Predicate};

/// The active team as a value, for closures that can't borrow the state.
#[derive(Clone, Copy)]
pub(crate) struct TurnTeam {
    active: usize,
    /// The other members' seat bits; 0 outside shared team turns.
    mates: u64,
}

impl TurnTeam {
    #[inline]
    pub(crate) fn has(self, seat: usize) -> bool {
        seat == self.active || (self.mates != 0 && self.mates & (1u64 << (seat & 63)) != 0)
    }
}

impl GameState {
    #[inline]
    pub(crate) fn turn_team(&self) -> TurnTeam {
        let mates = if self.shared_team_turns { self.team_mask(self.active_player_idx) } else { 0 };
        TurnTeam { active: self.active_player_idx, mates }
    }

    /// CR 810.6 — `a` and `b` are the two heads of one giant, who may look at
    /// each other's cards: teams of two that take their turns together.
    pub fn two_heads(&self, a: usize, b: usize) -> bool {
        self.teams_are_giants() && self.same_team(a, b)
    }

    /// CR 810.1 — whether this is Two-Headed Giant.
    pub(crate) fn teams_are_giants(&self) -> bool {
        self.shared_team_turns && self.teams.iter().all(|t| t.members.len() == 2)
    }

    /// `seat`'s living teammates as seat bits, `seat` excluded.
    fn team_mask(&self, seat: usize) -> u64 {
        self.teammates(seat).into_iter().filter(|&q| self.players[q].is_alive()).fold(0, |m, q| m | 1u64 << (q & 63))
    }

    /// Whether the turn has more than one active player.
    #[inline]
    pub(crate) fn turn_is_shared(&self) -> bool {
        self.shared_team_turns && self.team_mask(self.active_player_idx) != 0
    }

    /// CR 805.4 — run a per-active-player turn-based action once for each
    /// member of the active team, with that member as `active_player_idx`.
    /// One call outside shared team turns.
    #[inline]
    pub(crate) fn for_each_active_member(&mut self, mut f: impl FnMut(&mut Self)) {
        f(self);
        if self.turn_is_shared() {
            let primary = self.active_player_idx;
            for seat in self.active_team_members() {
                if seat != primary {
                    self.active_player_idx = seat;
                    f(self);
                }
            }
            self.active_player_idx = primary;
        }
    }

    /// CR 805.9 — the active player an effect refers to: the one its trigger
    /// was put on the stack for (CR 805.4d), else the primary player.
    pub(crate) fn the_active_player(&self, bound: Option<u8>) -> usize {
        match bound.map(usize::from).or(self.trigger_event_player_scratch) {
            Some(p) if self.shared_team_turns && self.on_active_team(p) => p,
            _ => self.active_player_idx,
        }
    }

    /// [`the_active_player`](Self::the_active_player) for a filter leaf, which
    /// sees no context: unbound, either active player matches.
    #[inline]
    pub(crate) fn is_the_active_player(&self, seat: usize) -> bool {
        match self.trigger_event_player_scratch {
            Some(p) if self.shared_team_turns && self.on_active_team(p) => p == seat,
            _ => self.on_active_team(seat),
        }
    }

    /// CR 805.8 — a skipped step, phase or turn is the whole team's: the
    /// member holding a charge that `held` reads, primary first.
    pub(crate) fn active_member_where(&self, held: impl Fn(&crate::player::Player) -> bool) -> Option<usize> {
        if held(&self.players[self.active_player_idx]) {
            return Some(self.active_player_idx);
        }
        if !self.shared_team_turns {
            return None;
        }
        self.active_team_members().into_iter().find(|&q| held(&self.players[q]))
    }

    /// CR 614.10 / 805.8 — [`step_skipped_for`](Self::step_skipped_for) any
    /// member of the active team.
    pub(crate) fn turn_step_skipped(&self, step: TurnStep) -> bool {
        self.step_skipped_for(self.active_player_idx, step)
            || (self.shared_team_turns && self.active_team_members().into_iter().any(|q| self.step_skipped_for(q, step)))
    }

    /// CR 805.4 — the seat whose (team's) turn follows `from`'s: the next
    /// living seat off `from`'s team, `from` itself when none is left.
    pub fn next_turn_seat(&self, from: usize) -> usize {
        let mut s = self.next_alive_seat(from);
        if self.shared_team_turns {
            for _ in 0..self.players.len() {
                if !self.same_team(s, from) {
                    return self.primary_player(s);
                }
                s = self.next_alive_seat(s);
            }
            return from;
        }
        s
    }

    /// CR 805.2 — who has the last word on `seat`'s team, such as on its one
    /// attack: a person before a bot, which would send their creatures too.
    /// `seat` itself outside shared team turns.
    pub(crate) fn primary_player(&self, seat: usize) -> usize {
        let person = |q: &usize| self.players[*q].manual_mana && self.players[*q].is_alive();
        if !self.shared_team_turns || person(&seat) {
            return seat;
        }
        self.teammates(seat).into_iter().find(person).unwrap_or(seat)
    }

    /// The next turn is `seat`'s (its team's), and this one isn't.
    pub fn takes_the_next_turn(&self, seat: usize) -> bool {
        !self.on_active_team(seat) && {
            let next = self.next_turn_seat(self.active_player_idx);
            next == seat || (self.shared_team_turns && self.same_team(next, seat))
        }
    }

    /// CR 805.4d — the active players a step trigger fires for: one unbound
    /// fire, or one bound to each member when its text names "that player".
    /// Only an ability of every player's (or each opponent's) step asks.
    pub(crate) fn step_trigger_fires(&self, effect: &Effect, filter: Option<&Predicate>) -> Vec<Option<usize>> {
        if !self.turn_is_shared() || !names_active_player(effect, filter) {
            return vec![None];
        }
        self.active_team_members().into_iter().filter(|&q| self.players[q].is_alive()).map(Some).collect()
    }

    /// CR 805.10c — the attacking player of `attacker`: its controller on a
    /// shared turn, the active player otherwise.
    pub(crate) fn attacking_player_of(&self, attacker: CardId) -> usize {
        if !self.shared_team_turns {
            return self.active_player_idx;
        }
        self.battlefield.find_by_id(attacker).map(|c| c.controller).filter(|&c| self.on_active_team(c)).unwrap_or(self.active_player_idx)
    }

    /// Half of each seat's life total, all read before any is lost; zeros
    /// dropped.
    pub(crate) fn half_life_each(&self, seats: Vec<usize>, rounded_up: bool) -> Vec<(usize, u32)> {
        seats
            .into_iter()
            .map(|p| {
                let life = self.players[p].life.max(0);
                (p, (if rounded_up { (life + 1) / 2 } else { life / 2 }) as u32)
            })
            .filter(|&(_, n)| n > 0)
            .collect()
    }

    /// CR 810.9 — "each player loses [a share of their life]" where teammates
    /// share a total: every seat's loss, sized before the first one moves it.
    /// `None` in any other game, or for any other body.
    pub(crate) fn shared_life_losses(
        &self,
        seats: &[usize],
        body: &Effect,
        ctx: &super::effects::EffectContext,
    ) -> Option<Vec<(usize, Effect)>> {
        let Effect::LoseLife { who: crate::effect::Selector::You, amount } = body else { return None };
        if self.teams.iter().all(|t| t.shared_life.is_none()) {
            return None;
        }
        let sized = seats.iter().map(|&p| {
            let sub = super::effects::EffectContext { controller: p, ..ctx.clone() };
            let n = self.evaluate_value(amount, &sub);
            (p, Effect::LoseLife { who: crate::effect::Selector::You, amount: crate::effect::Value::Const(n) })
        });
        Some(sized.collect())
    }

    /// `attack` belongs to `p`'s share of the declaration being made: all of
    /// it outside a team's combined attack.
    pub(crate) fn in_attack_share(&self, attack: &Attack, p: usize) -> bool {
        self.scratch.team_attack_share.is_none()
            || self.battlefield.find_by_id(attack.attacker).is_some_and(|c| c.controller == p)
    }

    /// CR 805.10b — the active team's one combined attack. Validated and
    /// committed member by member (costs are each controller's own), with the
    /// whole-declaration restrictions read here over the union.
    pub(crate) fn declare_team_attack(
        &mut self,
        attacks: Vec<Attack>,
        bands: Vec<Vec<CardId>>,
        exert: Option<Vec<CardId>>,
    ) -> Result<Vec<GameEvent>, GameError> {
        let controller = |g: &Self, id: CardId| g.battlefield.find_by_id(id).map(|c| c.controller);
        for a in &attacks {
            if !controller(self, a.attacker).is_some_and(|c| self.on_active_team(c)) {
                return Err(GameError::CardNotOnBattlefield(a.attacker));
            }
        }
        let has = |g: &Self, id: CardId, kws: &[Keyword]| {
            g.computed_permanent(id).is_some_and(|cp| kws.iter().any(|k| cp.keywords().contains(k)))
        };
        if attacks.len() > 1
            && let Some(a) = attacks.iter().find(|a| has(self, a.attacker, &[Keyword::AttacksAlone]))
        {
            return Err(GameError::CannotAttack(a.attacker));
        }
        if let [a] = attacks[..]
            && has(self, a.attacker, &[Keyword::CantAttackAlone, Keyword::CantAttackOrBlockAlone])
        {
            return Err(GameError::CannotAttack(a.attacker));
        }
        if let Some(a) = attacks.iter().find(|a| {
            self.computed_permanent(a.attacker)
                .is_some_and(|cp| super::combat::attack_partners(cp.keywords()) >= attacks.len())
        }) {
            return Err(GameError::CannotAttack(a.attacker));
        }
        for q in 0..self.players.len() {
            if let Some(cap) = self.attacker_cap_against(q)
                && attacks.iter().filter(|a| a.target == super::types::AttackTarget::Player(q)).count() > cap
            {
                return Err(GameError::InvalidAttackTarget(q));
            }
        }
        let primary = self.active_player_idx;
        let members = self.active_team_members();
        let mut events = Vec::new();
        let mut result = Ok(());
        let mut left = attacks.len();
        for seat in members {
            let mine: Vec<Attack> =
                attacks.iter().filter(|a| controller(self, a.attacker) == Some(seat)).cloned().collect();
            left -= mine.len();
            let my_bands: Vec<Vec<CardId>> = bands
                .iter()
                .filter(|b| b.first().is_some_and(|&m| controller(self, m) == Some(seat)))
                .cloned()
                .collect();
            self.active_player_idx = seat;
            self.scratch.team_attack_share = Some(left as u16);
            match self.declare_attackers_as_active(mine, my_bands, exert.as_deref()) {
                Ok(evs) => events.extend(evs),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        self.active_player_idx = primary;
        self.scratch.team_attack_share = None;
        result?;
        self.give_priority_to_active();
        Ok(events)
    }
}

/// Whether a step trigger's text names the player whose step it is.
fn names_active_player(effect: &Effect, filter: Option<&Predicate>) -> bool {
    let names = |s: String| ["ActivePlayer", "OathCatchUp", "DimensionalBreachReturn"].iter().any(|n| s.contains(n));
    names(format!("{effect:?}")) || filter.is_some_and(|f| names(format!("{f:?}")))
}
