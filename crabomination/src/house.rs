//! House rules: what a table can agree on that changes neither the cards nor
//! the sides, for a game against bots or online ([`crate::net::TableSettings`]).

use serde::{Deserialize, Serialize};

use crate::game::GameState;

/// The rules a table plays with besides those of its format. All of them at
/// their default is the game as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HouseRules {
    /// The life everyone starts with, or what a team shares; an archenemy has
    /// theirs. `0`: what the format says.
    pub life: u16,
    /// The first mulligan costs no card in a game for two either.
    pub free_mulligan: bool,
    /// Commanders deal damage like any other creature.
    pub no_commander_damage: bool,
    /// How many minutes each player has for the whole game. Whoever has used
    /// them up is out. `0`: as many as they like.
    pub clock_minutes: u8,
}

impl HouseRules {
    /// The most life there is to choose.
    pub const MOST_LIFE: u16 = 999;
    /// The least and the most minutes a clock can have.
    pub const MINUTES: std::ops::RangeInclusive<u8> = 5..=120;

    pub fn is_plain(self) -> bool {
        self == Self::default()
    }

    /// With what can't be brought to what can. Only a Commander game has
    /// `commander` damage.
    pub fn tidy(self, commander: bool) -> Self {
        Self {
            life: self.life.min(Self::MOST_LIFE),
            free_mulligan: self.free_mulligan,
            no_commander_damage: self.no_commander_damage && commander,
            clock_minutes: match self.clock_minutes {
                0 => 0,
                n => n.clamp(*Self::MINUTES.start(), *Self::MINUTES.end()),
            },
        }
    }

    pub fn clock(self) -> Option<std::time::Duration> {
        (self.clock_minutes > 0).then(|| std::time::Duration::from_secs(60 * u64::from(self.clock_minutes)))
    }

    /// Each that isn't as usual, in a few words.
    pub fn lines(self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.life > 0 {
            lines.push(format!("{} life", self.life));
        }
        if self.free_mulligan {
            lines.push("Free first mulligan".into());
        }
        if self.no_commander_damage {
            lines.push("No commander damage".into());
        }
        if self.clock_minutes > 0 {
            lines.push(format!("{} minutes each", self.clock_minutes));
        }
        lines
    }

    /// Bring them to a game that is about to begin, after its variant
    /// ([`crate::variant::Variant::set_up`]). The clock is the match's.
    pub fn set_up(self, game: &mut GameState) {
        if self.is_plain() {
            return;
        }
        game.house = self;
        if self.life == 0 {
            return;
        }
        let life = i32::from(self.life);
        let archenemy = game.archenemy;
        for (seat, player) in game.players.iter_mut().enumerate().filter(|(seat, _)| Some(*seat) != archenemy) {
            debug_assert_eq!(player.id.0, seat);
            player.life = life;
            player.starting_life = life;
            player.life_at_turn_start = life;
        }
        for team in &mut game.teams {
            team.shared_life = team.shared_life.map(|_| life);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardId;
    use crate::game::{multi_player_game, two_player_game};
    use crate::variant::Variant;

    #[test]
    fn everyone_starts_with_the_life_the_table_chose() {
        let rules = HouseRules { life: 7, ..Default::default() };
        let mut duel = two_player_game();
        rules.set_up(&mut duel);
        assert_eq!([0, 1].map(|seat| (duel.effective_life(seat), duel.players[seat].starting_life)), [(7, 7); 2]);
        for (variant, life) in [(Variant::TwoHeadedGiant, [7; 4]), (Variant::Archenemy, [60, 7, 7, 7])] {
            let mut game = multi_player_game(4);
            variant.set_up(&mut game, 0, Default::default());
            rules.set_up(&mut game);
            assert_eq!([0, 1, 2, 3].map(|seat| game.effective_life(seat)), life, "{}", variant.label());
        }
    }

    #[test]
    fn the_first_mulligan_is_free_and_commanders_hit_like_others() {
        let mut game = two_player_game();
        let general = CardId(99);
        game.record_commander_damage(0, general, 3);
        assert_eq!((game.mulligan_cards_owed(1), game.commander_damage.len()), (1, 1));
        let rules = HouseRules { free_mulligan: true, no_commander_damage: true, ..Default::default() };
        let mut game = two_player_game();
        rules.set_up(&mut game);
        game.record_commander_damage(0, general, 30);
        assert_eq!(([1, 2].map(|n| game.mulligan_cards_owed(n)), game.commander_damage.len()), ([0, 1], 0));
        let kept: GameState = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(kept.house, rules);
    }

    #[test]
    fn a_table_gets_the_nearest_there_is() {
        let asked = HouseRules { life: 5000, no_commander_damage: true, clock_minutes: 1, ..Default::default() };
        let tidy = asked.tidy(false);
        assert_eq!((tidy.life, tidy.no_commander_damage, tidy.clock_minutes), (999, false, 5));
        assert!(asked.tidy(true).no_commander_damage);
        assert!(HouseRules::default().tidy(true).is_plain() && HouseRules::default().lines().is_empty());
        assert_eq!(asked.tidy(true).lines(), ["999 life", "No commander damage", "5 minutes each"]);
    }
}
