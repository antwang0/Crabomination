//! Ways to play that change the table rather than the decks: Planechase (CR
//! 901), Archenemy (CR 904), Emperor (CR 809), Two-Headed Giant (CR 810) and
//! [Kingdoms](crate::kingdoms).
//!
//! Archenemy is the one of Commander decks: the archenemy has 60 life and goes
//! first, and the others share 60. They take their turns one after another
//! instead of all at once (CR 805), so a round has the same turns in it, and
//! nobody has to wait for a teammate to be done with a step.

use serde::{Deserialize, Serialize};

use crate::catalog;
use crate::format::Format;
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
    TwoHeadedGiant,
    Kingdoms,
    /// The Theros challenge decks (`game/challenge.rs`): one seat's deck plays itself.
    Hydra,
    Horde,
    Xenagos,
}

/// How hard a challenge deck is to beat, as its playmat has it: the Hydra begins with two, three or four Heads, the Horde
/// after four, three or two turns, and Xenagos with one, two or three Rollicking Throngs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Self; 3] = [Self::Easy, Self::Normal, Self::Hard];

    pub fn label(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Normal => "Normal",
            Self::Hard => "Hard",
        }
    }
}

/// The archenemy's life, and what the others share.
const ARCHENEMY_LIFE: i32 = 60;
/// What two heads have between them: with decks of sixty or forty (CR 810.4),
/// and with Commander ones.
const TWO_HEADS_LIFE: i32 = 30;
const TWO_COMMANDERS_LIFE: i32 = 60;
/// Emperor is two teams of three.
const TEAMS: usize = 2;
const PER_TEAM: usize = 3;

impl Variant {
    pub const ALL: [Self; 9] = [
        Self::None,
        Self::Planechase,
        Self::TwoHeadedGiant,
        Self::Archenemy,
        Self::Emperor,
        Self::Kingdoms,
        Self::Hydra,
        Self::Horde,
        Self::Xenagos,
    ];

    /// The protocol it first appeared in ([`crate::net::PROTOCOL`]): an older
    /// peer can't read the settings of a table that has it.
    pub fn since(self) -> u32 {
        match self {
            Self::None | Self::Planechase | Self::Archenemy | Self::Emperor => 0,
            Self::TwoHeadedGiant => 12,
            Self::Kingdoms => 13,
            Self::Hydra | Self::Horde | Self::Xenagos => 14,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Planechase => "Planechase",
            Self::Archenemy => "Archenemy",
            Self::Emperor => "Emperor",
            Self::TwoHeadedGiant => "Two-Headed Giant",
            Self::Kingdoms => "Kingdoms",
            Self::Hydra => "Face the Hydra",
            Self::Horde => "Battle the Horde",
            Self::Xenagos => "Defeat a God",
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
            Self::TwoHeadedGiant => {
                "Two teams of two. Teammates take their turn together, attack and block together, and share one life total. They can see each other's hands."
            }
            Self::Emperor => {
                "Two teams of three. The emperor sits in the middle, and a team is out when its emperor is. You attack the player beside you, and your spells only reach so far."
            }
            Self::Kingdoms => {
                "Everyone has a secret role, and only the King's is known. The Knight wins with the King, the Bandits when the King is out, and the Renegade by being the last one left."
            }
            Self::Hydra => {
                "A deck that plays itself against everyone else. The Hydra has a Head on the battlefield for every way to bite: attack them, and end a turn with none left. Everyone starts with two Hero cards."
            }
            Self::Horde => {
                "A deck that plays itself against everyone else, after three turns of theirs. Damage to the Horde mills its library: empty it and clear the battlefield. Everyone starts with three Hero cards."
            }
            Self::Xenagos => {
                "A deck that plays itself against everyone else. Xenagos can't leave while a Reveler dances: attack them, then him. Everyone starts with three Hero cards."
            }
        }
    }

    /// The seats a Commander table can have for it.
    pub fn seats(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Self::None | Self::Planechase => 2..=6,
            Self::Hydra | Self::Horde | Self::Xenagos => 2..=4,
            Self::Archenemy => 3..=4,
            Self::TwoHeadedGiant => 4..=4,
            Self::Emperor => TEAMS * PER_TEAM..=TEAMS * PER_TEAM,
            Self::Kingdoms => 4..=6,
        }
    }

    /// The seats a table can have for it that isn't one for Commander.
    pub fn limited_seats(self) -> std::ops::RangeInclusive<usize> {
        match self {
            Self::TwoHeadedGiant => 4..=4,
            Self::Hydra | Self::Horde | Self::Xenagos => self.seats(),
            _ => 2..=6,
        }
    }

    /// Whether a game for two can have it.
    pub fn for_two(self) -> bool {
        self.seats().contains(&2)
    }

    /// Whether a game that isn't Commander can have it.
    pub fn for_limited(self) -> bool {
        self.for_two() || self == Self::TwoHeadedGiant
    }

    /// The side that `seat` is on, and whether it leads it: the archenemy is
    /// the one on theirs, and an emperor sits between their generals. `lead`: the
    /// archenemy, or either of the emperors, or in a Two-Headed Giant the first
    /// seat's partner. `None` where it is everyone for themselves.
    pub fn side(self, seat: usize, lead: usize) -> Option<(usize, bool)> {
        match self {
            Self::None | Self::Planechase | Self::Kingdoms => None,
            Self::Archenemy | Self::Hydra | Self::Horde | Self::Xenagos => Some(if seat == lead { (0, true) } else { (1, false) }),
            Self::TwoHeadedGiant => Some((usize::from(seat != 0 && seat != Self::partner(lead)), false)),
            Self::Emperor => {
                let table = TEAMS * PER_TEAM;
                let place = (seat + table + PER_TEAM / 2 - lead % table) % table;
                Some((place / PER_TEAM, place % PER_TEAM == PER_TEAM / 2))
            }
        }
    }

    /// The challenge deck a seat plays itself from.
    pub fn challenge(self) -> Option<ChallengeKind> {
        match self {
            Self::Hydra => Some(ChallengeKind::Hydra),
            Self::Horde => Some(ChallengeKind::Horde),
            Self::Xenagos => Some(ChallengeKind::Xenagos),
            _ => None,
        }
    }

    /// Who the first seat plays with in a Two-Headed Giant, if that is `lead`.
    fn partner(lead: usize) -> usize {
        lead.clamp(1, 3)
    }

    /// Set the table for a game that is about to begin. `lead`: the seat of who
    /// leads ([`Self::side`]).
    pub fn set_up(self, game: &mut GameState, lead: usize, difficulty: Difficulty) {
        use rand::RngExt;
        use rand::seq::SliceRandom;
        let mut rng = rand::rng();
        let seats = game.players.len();
        match self {
            Self::None => {}
            Self::Hydra | Self::Horde | Self::Xenagos => {
                let Some(kind) = self.challenge() else { return };
                let lead = lead.min(seats - 1);
                game.seat_challenge(kind, difficulty, lead);
                for (seat, def) in draw_heroes(kind, lead, seats, &mut rng) {
                    game.seat_hero(seat, def);
                }
            }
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
                let mut schemes = [catalog::schemes(), catalog::more_schemes()].concat();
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
            Self::TwoHeadedGiant => {
                let life = if game.players[0].starting_life > 20 { TWO_COMMANDERS_LIFE } else { TWO_HEADS_LIFE };
                let first = game.starting_player;
                game.apply_format(Format::TwoHeadedGiant);
                game.priority_to_actor = true;
                let (ours, theirs) = (0..seats).partition(|seat| self.side(*seat, lead) == Some((0, false)));
                game.assign_teams(vec![ours, theirs]).expect("every seat is on one side");
                for player in &mut game.players {
                    player.life = life;
                    player.starting_life = life;
                    player.life_at_turn_start = life;
                }
                for team in &mut game.teams {
                    team.shared_life = Some(life);
                }
                game.set_starting_player(first);
            }
            Self::Emperor => {
                let place = |i: usize| (lead + seats - PER_TEAM / 2 + i) % seats;
                game.seat_emperors((0..TEAMS).map(|t| (0..PER_TEAM).map(|i| place(t * PER_TEAM + i)).collect()).collect());
                // CR 809.4: the emperor of one team, whichever, goes first.
                game.set_starting_player((lead + rng.random_range(0..TEAMS) * PER_TEAM) % seats);
            }
            Self::Kingdoms => game.found_kingdom(),
        }
    }
}

/// The Hero cards every seat but `boss` starts with: as many as it may, all different, drawn at random.
pub(crate) fn draw_heroes(
    kind: ChallengeKind,
    boss: usize,
    seats: usize,
    rng: &mut impl rand::Rng,
) -> Vec<(usize, crate::card::CardDefinition)> {
    use rand::seq::SliceRandom;
    let mut out = Vec::new();
    for seat in (0..seats).filter(|&s| s != boss) {
        let mut cards = catalog::hero_cards();
        cards.shuffle(rng);
        out.extend(cards.into_iter().take(kind.heroes_allowed()).map(|def| (seat, def)));
    }
    out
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
        Variant::Planechase.set_up(&mut game, 0, Difficulty::Normal);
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
        Variant::Archenemy.set_up(&mut game, 2, Difficulty::Normal);
        assert_eq!((game.archenemy, game.starting_player, game.active_player_idx), (Some(2), 2, 2));
        assert!(game.players[2].scheme_deck.len() >= 20);
        assert!(game.same_team(0, 3) && !game.same_team(0, 2));
        game.adjust_life(0, -15);
        assert_eq!([0, 1, 2, 3].map(|seat| game.effective_life(seat)), [45, 45, 60, 45]);
        game.adjust_life(3, -45);
        game.check_state_based_actions();
        assert_eq!(game.game_over, Some(Some(2)));
    }

    /// CR 810: two against two, whoever the first seat plays with. A team has one
    /// life total and one turn, sees each other's cards, and loses together.
    #[test]
    fn two_heads_share_their_life_and_their_turn() {
        use crate::net::HandCardView;
        for (commander, life) in [(true, 60), (false, 30)] {
            for lead in 0..4 {
                let mut game = multi_player_game(4);
                for player in &mut game.players {
                    player.starting_life = if commander { 40 } else { 20 };
                }
                for seat in 0..4 {
                    game.add_card_to_hand(seat, catalog::forest());
                }
                game.set_starting_player(2);
                Variant::TwoHeadedGiant.set_up(&mut game, lead, Difficulty::Normal);
                let partner = lead.max(1);
                let foe = (1..4).find(|seat| *seat != partner).unwrap();
                let side = |seat| Variant::TwoHeadedGiant.side(seat, lead).unwrap().0;
                assert!((0..16).all(|i| game.same_team(i / 4, i % 4) == (side(i / 4) == side(i % 4))));
                assert!(game.same_team(0, partner));
                assert_eq!((game.starting_player, game.active_player_idx), (2, 2));
                assert!(game.skip_first_draw && (0..4).all(|seat| game.effective_life(seat) == life));
                assert!((0..4).all(|seat| game.on_active_team(seat) == game.same_team(seat, 2)));
                let view = crate::server::view::project(&game, 0);
                let open = |seat: usize| matches!(view.players[seat].hand[0], HandCardView::Known(_));
                assert!((0..4).all(|seat| open(seat) == game.same_team(0, seat)), "their hands, and no others");
                game.adjust_life(partner, -5);
                assert_eq!((game.effective_life(0), game.effective_life(foe)), (life - 5, life));
                game.adjust_life(foe, -life);
                game.check_state_based_actions();
                assert!(game.game_over.flatten().is_some_and(|winner| game.same_team(winner, 0)));
            }
        }
    }

    /// CR 809: the emperors sit in the middle of their teams, and the game is
    /// over with one of them.
    #[test]
    fn a_team_is_out_with_its_emperor() {
        for lead in 0..6 {
            let mut game = multi_player_game(6);
            Variant::Emperor.set_up(&mut game, lead, Difficulty::Normal);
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
