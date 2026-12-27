//! Ways to play that change the table rather than the decks: Planechase (CR
//! 901), Archenemy (CR 904) and Emperor (CR 809).
//!
//! Archenemy is the one of Commander decks: the archenemy has 60 life and goes
//! first, and the others share 60. They take their turns one after another
//! instead of all at once (CR 805), so a round has the same turns in it, and
//! nobody has to wait for a teammate to be done with a step.

use serde::{Deserialize, Serialize};

use crate::catalog;
use crate::game::GameState;
use crate::game::challenge::ChallengeKind;

/// How a table plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Variant {
    #[default]
    None,
    Planechase,
    Archenemy,
    Emperor,
    /// A Theros challenge deck, which the last seat plays by itself (`game/challenge.rs`).
    Challenge(ChallengeKind),
}

/// The archenemy's life, and what the others share.
const ARCHENEMY_LIFE: i32 = 60;
/// Emperor is two teams of three.
const TEAMS: usize = 2;
const PER_TEAM: usize = 3;

impl Variant {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Planechase,
        Self::Archenemy,
        Self::Emperor,
        Self::Challenge(ChallengeKind::Hydra),
        Self::Challenge(ChallengeKind::Horde),
        Self::Challenge(ChallengeKind::God),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Planechase => "Planechase",
            Self::Archenemy => "Archenemy",
            Self::Emperor => "Emperor",
            Self::Challenge(kind) => kind.label(),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::None => "The game as it is.",
            Self::Planechase => {
                "The game takes place on a plane with a rule of its own. On your turn, roll the planar die to set off chaos or move on to the next."
            }
            Self::Archenemy => {
                "One player against all the others: 60 life, the first turn, and a scheme every turn. The others share their turns and 60 life, and win or lose together."
            }
            Self::Emperor => {
                "Two teams of three. The emperor sits in the middle, and a team is out when its emperor is. You attack the player beside you, and your spells only reach so far."
            }
            Self::Challenge(ChallengeKind::Hydra) => {
                "Everyone against a Hydra that plays itself. Attack its Heads directly; two more cards turn up for each that falls. End a turn with none left and you win."
            }
            Self::Challenge(ChallengeKind::Horde) => {
                "Everyone against a Horde of Minotaurs that attacks every turn. Its library is its life. You have three turns before its first."
            }
            Self::Challenge(ChallengeKind::God) => {
                "Everyone against Xenagos, who can't leave while a Reveler dances. Attack them directly, then him."
            }
        }
    }

    /// The seats a Commander table can have for it. With other decks it is
    /// always for two.
    pub fn seats(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Self::None | Self::Planechase | Self::Challenge(_) => 2..=4,
            Self::Archenemy => 3..=4,
            Self::Emperor => TEAMS * PER_TEAM..=TEAMS * PER_TEAM,
        }
    }

    /// Whether decks that aren't Commander ones can be played with it.
    pub fn for_two(self) -> bool {
        self.seats().contains(&2)
    }

    /// Whether people can play it at one table: a challenge's last seat is nobody's to sit in.
    pub fn online(self) -> bool {
        !matches!(self, Self::Challenge(_))
    }

    /// The side that `seat` is on, and whether it leads it: the archenemy is
    /// the one on theirs, and an emperor sits between their generals. `lead`: the
    /// archenemy, or either of the emperors. `None` where it is everyone for
    /// themselves.
    pub fn side(self, seat: usize, lead: usize) -> Option<(usize, bool)> {
        match self {
            Self::None | Self::Planechase | Self::Challenge(_) => None,
            Self::Archenemy => Some(if seat == lead { (0, true) } else { (1, false) }),
            Self::Emperor => {
                let table = TEAMS * PER_TEAM;
                let place = (seat + table + PER_TEAM / 2 - lead % table) % table;
                Some((place / PER_TEAM, place % PER_TEAM == PER_TEAM / 2))
            }
        }
    }

    /// Set the table for a game that is about to begin. `lead`: the seat of who
    /// leads ([`Self::side`]).
    pub fn set_up(self, game: &mut GameState, lead: usize) {
        use rand::RngExt;
        use rand::seq::SliceRandom;
        let mut rng = rand::rng();
        let seats = game.players.len();
        match self {
            Self::None => {}
            Self::Challenge(kind) => game.seat_challenge(seats - 1, kind, kind.usual_level()),
            Self::Planechase => {
                // A pile for everyone, all of it different.
                let mut planes = catalog::planes();
                planes.shuffle(&mut rng);
                let each = planes.len() / seats;
                for seat in 0..seats {
                    let pile = planes.split_off(planes.len() - each);
                    game.seat_planar_deck(seat, pile);
                }
                game.set_starting_plane(game.starting_player);
            }
            Self::Archenemy => {
                let lead = lead.min(seats - 1);
                let mut schemes = catalog::schemes();
                schemes.shuffle(&mut rng);
                game.seat_archenemy(lead, schemes);
                game.set_starting_player(lead);
                let others = (0..seats).filter(|seat| *seat != lead).collect();
                game.assign_teams(vec![vec![lead], others]).expect("every seat is on one side");
                game.teams[1].shared_life = Some(ARCHENEMY_LIFE);
                for player in &mut game.players {
                    player.life = ARCHENEMY_LIFE;
                    player.starting_life = ARCHENEMY_LIFE;
                    player.life_at_turn_start = ARCHENEMY_LIFE;
                }
            }
            Self::Emperor => {
                let place = |i: usize| (lead + seats - PER_TEAM / 2 + i) % seats;
                game.seat_emperors((0..TEAMS).map(|t| (0..PER_TEAM).map(|i| place(t * PER_TEAM + i)).collect()).collect());
                // CR 809.4: the emperor of one team, whichever, goes first.
                game.set_starting_player((lead + rng.random_range(0..TEAMS) * PER_TEAM) % seats);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::multi_player_game;

    /// CR 901.3, 901.5: everyone has planes of their own, no two the same, and
    /// the game begins on one of whoever goes first.
    #[test]
    fn planechase_deals_everyone_planes() {
        let mut game = multi_player_game(4);
        game.set_starting_player(2);
        Variant::Planechase.set_up(&mut game, 0);
        let up = game.face_up_planes();
        assert!(up.len() == 1 && game.players[2].command.iter().any(|c| c.id == up[0] && c.definition.is_plane()));
        let mut names: Vec<_> = game.players.iter().flat_map(|p| &p.planar_deck).map(|c| c.definition.name).collect();
        assert!(names.len() >= 39, "{} planes", names.len());
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    /// CR 904: the archenemy has schemes and goes first; what one of the others
    /// loses, they all lose.
    #[test]
    fn the_others_share_their_life_against_the_archenemy() {
        let mut game = multi_player_game(4);
        Variant::Archenemy.set_up(&mut game, 2);
        assert_eq!((game.archenemy, game.starting_player, game.active_player_idx), (Some(2), 2, 2));
        assert!(game.players[2].scheme_deck.len() >= 20);
        assert!(game.same_team(0, 3) && !game.same_team(0, 2));
        game.adjust_life(0, -15);
        assert_eq!([0, 1, 2, 3].map(|seat| game.effective_life(seat)), [45, 45, 60, 45]);
        game.adjust_life(3, -45);
        game.check_state_based_actions();
        assert_eq!(game.game_over, Some(Some(2)));
    }

    /// CR 809: the emperors sit in the middle of their teams, and the game is
    /// over with one of them.
    #[test]
    fn a_team_is_out_with_its_emperor() {
        for lead in 0..6 {
            let mut game = multi_player_game(6);
            Variant::Emperor.set_up(&mut game, lead);
            let other = (lead + 3) % 6;
            let side = |seat| Variant::Emperor.side(seat, lead).unwrap();
            assert!((0..6).all(|seat| game.players[seat].is_emperor == (seat == lead || seat == other)));
            assert!((0..6).all(|seat| game.players[seat].is_emperor == side(seat).1));
            assert!((0..36).all(|i| game.same_team(i / 6, i % 6) == (side(i / 6).0 == side(i % 6).0)));
            assert!(game.same_team(lead, (lead + 1) % 6) && game.same_team(lead, (lead + 5) % 6));
            assert!([lead, other].contains(&game.starting_player));
            game.adjust_life(other, -100);
            game.check_state_based_actions();
            assert!(game.game_over.flatten().is_some_and(|winner| game.same_team(winner, lead)), "{:?}", game.game_over);
        }
    }
}
