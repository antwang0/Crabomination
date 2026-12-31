//! CR 730 — subgames.
//!
//! A subgame is a whole nested game played with the main game's players,
//! using the cards in their libraries as their decks (CR 730.2). It is
//! piloted end-to-end by bots — there is no way to hand priority in a nested
//! game back to a networked seat — and bounded by an action cap so a stalled
//! nest can't wedge the outer game. Shahrazad is the only card that starts
//! one.


use crate::game::GameState;
use crate::player::Player;
use crate::recommend::STALE_ROUNDS;
use crate::server::bot::{Bot, HeuristicBot};

/// CR 730.5 — a subgame may itself contain a subgame; the nest is capped so
/// a library full of Shahrazads terminates.
const MAX_DEPTH: u32 = 2;
/// Bounded pilot budget. A subgame that hasn't decided by here is a draw
/// (CR 104.4), which for Shahrazad means every player takes the payout.
const MAX_ACTIONS: usize = 4_000;

impl GameState {
    /// Play a subgame and return its winning **seat index in the outer game**,
    /// or `None` for a draw / stalled nest. Main-game zones are untouched: the
    /// subgame gets fresh instances of the library cards' definitions, and the
    /// outer libraries are shuffled afterwards (CR 730.6).
    pub(crate) fn play_subgame(&mut self) -> Option<usize> {
        if self.subgame_depth >= MAX_DEPTH {
            return None;
        }
        let seats = self.players.len();
        let mut sub = self.deal_subgame();
        sub.start_mulligan_phase();
        let mut bots: Vec<Box<dyn Bot>> =
            (0..seats).map(|_| Box::new(HeuristicBot::default()) as Box<dyn Bot>).collect();
        let (mut actions, mut stale) = (0usize, 0usize);
        while !sub.is_game_over() && actions < MAX_ACTIONS && stale < STALE_ROUNDS {
            let mut any = false;
            for (s, bot) in bots.iter_mut().enumerate() {
                let Some(a) = bot.next_action(&sub, s) else { continue };
                if sub.perform_action(a).is_ok() {
                    any = true;
                    actions += 1;
                    if sub.is_game_over() {
                        break;
                    }
                }
            }
            if any { stale = 0 } else { stale += 1 }
        }

        // CR 730.6 — the cards used in the subgame go back where they came
        // from and each player shuffles their library.
        let mut shuffle_events = Vec::new();
        for seat in 0..seats {
            self.shuffle_library(seat, &mut shuffle_events);
        }
        sub.game_over.flatten()
    }

    /// CR 730.2 — the subgame as it starts, before any mulligan: the libraries as decks, under the main game's variant.
    pub fn deal_subgame(&mut self) -> GameState {
        let seats = self.players.len();
        let mut sub = GameState::new(
            (0..seats).map(|i| Player::new(i, self.players[i].name.clone())).collect(),
        );
        sub.subgame_depth = self.subgame_depth + 1;
        // Derived from (and advancing) the outer stream, so a seeded game
        // stays seeded through a Shahrazad.
        sub.rng = self.rng.fork();
        for seat in 0..seats {
            let defs: Vec<crate::card::CardDefinition> =
                self.players[seat].library.iter().map(|c| (**c.definition).clone()).collect();
            // CR 730.3 — a player with no library can't play; they lose the
            // subgame immediately rather than deck out on the first draw.
            for def in defs {
                sub.add_card_to_library(seat, def);
            }
            sub.players[seat].library.shuffle(&mut sub.rng.draw());
            // A seat that left the main game isn't in this one (CR 730.1).
            sub.players[seat].eliminated = self.players[seat].eliminated;
            sub.players[seat].starting_life = self.players[seat].starting_life;
            sub.players[seat].life = self.players[seat].starting_life;
            sub.players[seat].is_emperor = self.players[seat].is_emperor;
            sub.players[seat].range_of_influence = self.players[seat].range_of_influence;
            // CR 730.2d — a commander in the command zone goes along.
            let leads = self.players[seat].command.iter().filter(|c| self.players[seat].commanders.contains(&c.id));
            let leads: Vec<_> = leads.map(|c| (**c.definition).clone()).collect();
            if !leads.is_empty() {
                sub.seat_worded_commanders(seat, leads);
                // Their eminence is in the starting life brought along.
                sub.players[seat].starting_life = self.players[seat].starting_life;
                sub.players[seat].life = self.players[seat].starting_life;
            }
        }
        // The variant is the main game's.
        sub.teams = self.teams_at_the_start();
        sub.shared_team_turns = self.shared_team_turns;
        sub.attack_option = self.attack_option;
        sub.attack_adjacent_only = self.attack_adjacent_only;
        sub.deploy_creatures = self.deploy_creatures;
        sub.range_of_influence = self.range_of_influence;
        sub.refresh_range_matrix();
        // CR 730.2 — who goes first is random.
        let living: Vec<usize> = (0..seats).filter(|&s| sub.players[s].is_alive()).collect();
        if let Some(&seat) = rand::seq::IndexedRandom::choose(&living[..], &mut sub.rng.draw()) {
            sub.set_starting_player(seat);
        }
        sub
    }
}
