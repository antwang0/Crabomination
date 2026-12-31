//! Kingdoms: a game for four to six in which everyone has a secret role. Only
//! the King is known, who goes first and has ten more life.
//!
//! The King and the Knight win once the Bandits and the Renegade are out. The
//! Bandits win when the King is, unless nobody but the Renegade is left: then
//! the Renegade has won. Whoever is out shows their role.
//!
//! Until then everyone is an opponent of everyone else by the rules. A bot goes
//! by its own role, and by who has been after the King ([`GameState::leaning`],
//! [`GameState::as_seen_by`]).

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::game::{GameEvent, GameState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    King,
    Knight,
    Bandit,
    Renegade,
}

/// How much more life the King has.
const CROWN: i32 = 10;

impl Role {
    /// Those of a table with so many seats.
    pub fn deal(seats: usize) -> Vec<Role> {
        use Role::{Bandit, King, Knight, Renegade};
        let all = [King, Bandit, Renegade, Bandit, Knight, Bandit];
        all.into_iter().cycle().take(seats).collect()
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::King => "King",
            Role::Knight => "Knight",
            Role::Bandit => "Bandit",
            Role::Renegade => "Renegade",
        }
    }

    /// When whoever has it wins.
    pub fn goal(self) -> &'static str {
        match self {
            Role::King => "Survive. You win once every Bandit and the Renegade are out.",
            Role::Knight => "Protect the King. You win together, even if you are out by then.",
            Role::Bandit => "Defeat the King. All the Bandits win when the King is out.",
            Role::Renegade => "Be the last one left: the King has to be the last of the others to go.",
        }
    }

    /// To whoever has it.
    pub fn told(self) -> String {
        // There are two Bandits at least.
        let one = if self == Role::Bandit { "a" } else { "the" };
        format!("You are {one} {}. {}", self.label(), self.goal())
    }
}

/// The roles of a game, by seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kingdom {
    pub roles: Vec<Role>,
    /// The combat damage each seat has dealt the King, which everyone saw.
    pub struck: Vec<u32>,
}

impl Kingdom {
    pub fn king(&self) -> usize {
        self.roles.iter().position(|role| *role == Role::King).unwrap_or(0)
    }
}

/// What a bot makes of an opponent it won't go for.
const NEVER: i64 = -100_000;

impl GameState {
    /// Deal the roles for a game that is about to begin.
    pub fn found_kingdom(&mut self) {
        let mut roles = Role::deal(self.players.len());
        roles.shuffle(&mut self.rng.draw());
        let kingdom = Kingdom { struck: vec![0; roles.len()], roles };
        let king = kingdom.king();
        self.kingdom = Some(kingdom);
        self.set_starting_player(king);
        let player = &mut self.players[king];
        player.starting_life += CROWN;
        player.life = player.starting_life;
        player.life_at_turn_start = player.starting_life;
    }

    /// The role of `seat` as `viewer` knows it: their own, the King's, that of
    /// a player who is out, and everyone's once the game is over.
    pub fn role_known(&self, seat: usize, viewer: usize) -> Option<Role> {
        let role = *self.kingdom.as_ref()?.roles.get(seat)?;
        let known = seat == viewer || role == Role::King || self.players[seat].eliminated || self.game_over.is_some();
        known.then_some(role)
    }

    /// `by` has dealt `victim` so much combat damage.
    pub(crate) fn note_struck(&mut self, by: usize, victim: usize, amount: u32) {
        if by == victim || self.kingdom.as_ref().is_none_or(|kingdom| kingdom.king() != victim) {
            return;
        }
        if let Some(struck) = self.kingdom.as_mut().and_then(|kingdom| kingdom.struck.get_mut(by)) {
            *struck = struck.saturating_add(amount);
        }
    }

    /// Who has won, if anyone has, as the seats of the winners with one that is
    /// still there first. `Some(vec![])`: nobody is left.
    fn kingdom_won_by(&self, kingdom: &Kingdom) -> Option<Vec<usize>> {
        let with = |wanted: &[Role]| -> Vec<usize> {
            let mut seats: Vec<usize> = (0..self.players.len()).filter(|s| wanted.contains(&kingdom.roles[*s])).collect();
            seats.sort_by_key(|seat| self.players[*seat].eliminated);
            seats
        };
        let left: Vec<usize> = (0..self.players.len()).filter(|seat| !self.players[*seat].eliminated).collect();
        let is_left = |role: Role| left.iter().any(|seat| kingdom.roles[*seat] == role);
        if is_left(Role::King) {
            let foes = is_left(Role::Bandit) || is_left(Role::Renegade);
            return (!foes).then(|| with(&[Role::King, Role::Knight]));
        }
        match left[..] {
            [] => Some(Vec::new()),
            [last] if kingdom.roles[last] == Role::Renegade => Some(vec![last]),
            _ => Some(with(&[Role::Bandit])),
        }
    }

    /// [`Self::settle_game_over_if_decided`] of a game with roles. Whoever wins
    /// together is a team from then on, which says so to all who look at how it
    /// ended.
    pub(crate) fn settle_kingdom(&mut self, events: &mut Vec<GameEvent>) {
        let Some(winners) = self.kingdom.as_ref().and_then(|kingdom| self.kingdom_won_by(kingdom)) else { return };
        let winner = winners.first().copied();
        self.game_over = Some(winner);
        self.drop_pending_choices_if_game_over();
        if winners.len() > 1 {
            let others = (0..self.players.len()).filter(|seat| !winners.contains(seat)).map(|seat| vec![seat]);
            let sides = others.chain([winners.clone()]).collect();
            self.assign_teams(sides).expect("every seat is on one side");
        }
        events.push(GameEvent::GameOver { winner });
    }

    /// How much sooner a bot in `seat` goes for `other` than the board says, by
    /// what it knows.
    pub(crate) fn leaning(&self, seat: usize, other: usize) -> i64 {
        let Some(kingdom) = &self.kingdom else { return 0 };
        let king = kingdom.king();
        let struck = i64::from(kingdom.struck.get(other).copied().unwrap_or(0).min(100));
        let role = kingdom.roles.get(seat).copied().unwrap_or(Role::Renegade);
        let duel = self.alive_count() == 2;
        match role {
            Role::Knight if other == king => NEVER,
            // Whoever is after the King, first of all.
            Role::King | Role::Knight => 20 * struck,
            // Bandits don't know each other, but whoever goes for the King too is
            // no enemy yet.
            Role::Bandit if other == king => 500,
            Role::Bandit => -20 * struck,
            // The King dies last, or the Bandits have won.
            Role::Renegade if other == king && !duel => NEVER / 2,
            Role::Renegade => 10 * struck,
        }
    }

    /// Whether a bot in `seat` leaves `other` alone.
    pub(crate) fn spares(&self, seat: usize, other: usize) -> bool {
        self.kingdom.is_some() && self.leaning(seat, other) <= NEVER / 2
    }

    /// The game as a bot in `seat` plays it: with whom it won't harm on its
    /// side. `None` where it is as it is.
    pub fn as_seen_by(&self, seat: usize) -> Option<GameState> {
        self.kingdom.as_ref().filter(|_| self.game_over.is_none())?;
        let friends: Vec<usize> = (0..self.players.len()).filter(|s| *s == seat || self.spares(seat, *s)).collect();
        if friends.len() == 1 {
            return None;
        }
        let mut seen = self.clone();
        let others = (0..self.players.len()).filter(|s| !friends.contains(s)).map(|s| vec![s]);
        let sides = others.chain([friends.clone()]).collect();
        seen.assign_teams(sides).ok()?;
        Some(seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::multi_player_game;
    use crate::variant::Variant;

    /// A game with these roles, by seat.
    fn game(roles: &[Role]) -> GameState {
        let mut game = multi_player_game(roles.len());
        Variant::Kingdoms.set_up(&mut game, 0, Default::default());
        game.kingdom = Some(Kingdom { roles: roles.to_vec(), struck: vec![0; roles.len()] });
        game
    }

    const FIVE: [Role; 5] = [Role::Bandit, Role::King, Role::Knight, Role::Renegade, Role::Bandit];

    #[test]
    fn everyone_gets_a_role_and_the_king_goes_first() {
        for (seats, counts) in [(4, [1, 0, 2, 1]), (5, [1, 1, 2, 1]), (6, [1, 1, 3, 1])] {
            let mut game = multi_player_game(seats);
            let life = game.players[0].starting_life;
            Variant::Kingdoms.set_up(&mut game, 0, Default::default());
            let kingdom = game.kingdom.clone().unwrap();
            let count = |role| kingdom.roles.iter().filter(|r| **r == role).count();
            assert_eq!([Role::King, Role::Knight, Role::Bandit, Role::Renegade].map(count), counts);
            let king = kingdom.king();
            assert_eq!((game.starting_player, game.players[king].life), (king, life + 10));
            for viewer in 0..seats {
                let known = |seat: &usize| game.role_known(*seat, viewer).is_some();
                assert_eq!((0..seats).filter(known).count(), if viewer == king { 1 } else { 2 });
            }
            assert_eq!((0..seats).filter(|seat| game.role_known(*seat, usize::MAX).is_some()).count(), 1, "a watcher");
        }
    }

    #[test]
    fn each_side_wins_as_its_role_says() {
        // Who goes out, one after another, and who has won then.
        for (out, winners) in [
            (&[1][..], &[0, 4][..]),
            (&[0, 1], &[0, 4]),
            (&[0, 3, 4], &[1, 2]),
            (&[2, 0, 3, 4], &[1, 2]),
            (&[0, 2, 4, 1], &[3]),
            (&[0, 4, 1], &[0, 4]),
        ] {
            let mut game = game(&FIVE);
            for (n, seat) in out.iter().enumerate() {
                assert_eq!(game.game_over, None, "{out:?} at {n}");
                game.adjust_life(*seat, -100);
                game.check_state_based_actions();
            }
            let winner = game.game_over.flatten().expect("someone has won");
            let won: Vec<usize> = (0..5).filter(|seat| game.same_team(*seat, winner)).collect();
            assert_eq!(won, winners, "{out:?}");
            assert!(game.role_known(2, 0).is_some(), "everyone's is out now");
        }
        let mut all = game(&FIVE);
        (0..5).for_each(|seat| _ = all.adjust_life(seat, -100));
        all.check_state_based_actions();
        assert_eq!(all.game_over, Some(None));
    }

    #[test]
    fn a_bot_goes_by_its_role_and_by_what_everyone_saw() {
        let mut game = game(&FIVE);
        let pick = |game: &GameState, seat| game.default_hostile_opponent(seat).unwrap();
        assert_eq!((pick(&game, 0), pick(&game, 4)), (1, 1), "Bandits go for the King");
        assert!(![2, 3].iter().any(|seat| pick(&game, *seat) == 1), "the others don't");
        assert!(game.as_seen_by(2).is_some_and(|seen| seen.same_team(2, 1) && !seen.same_team(2, 0)));
        assert!(game.as_seen_by(0).is_none());
        game.note_struck(4, 1, 5);
        game.note_struck(4, 2, 50);
        assert_eq!([1, 2].map(|seat| pick(&game, seat)), [4, 4], "after whoever struck the King");
        assert_eq!(game.kingdom.as_ref().unwrap().struck, [0, 0, 0, 0, 5]);
        for seat in [0, 2, 4] {
            game.adjust_life(seat, -100);
        }
        game.check_state_based_actions();
        assert_eq!((game.game_over, pick(&game, 3)), (None, 1), "only the King is left");
    }
}
