//! "Keep or mulligan?": an opening hand that bots play on many times, kept and not,
//! and which of the two won more often ([`Tally`]).

use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use crate::decision::{Decision, DecisionAnswer};
use crate::deck_test::Won;
use crate::game::{GameAction, GameState};
use crate::recommend::Pilot;
use crate::server::EvalWeights;

/// Cards in an opening hand.
pub const HAND: usize = 7;
/// The seat that has the hand: it is the first to be asked about it.
const SEAT: usize = 0;
/// What a bot may do in one game: enough for the longest there are.
const MOST_ACTIONS: usize = 8000;

/// What someone sees before the game: the cards, and whether they go first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub hand: Vec<&'static str>,
    pub first: bool,
}

impl Opening {
    /// A hand of this deck. The same `seed`, the same hand.
    pub fn deal(deck: &[&'static str], seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut hand = deck.to_vec();
        hand.shuffle(&mut rng);
        hand.truncate(HAND);
        Opening { hand, first: rng.random_bool(0.5) }
    }

    /// Bots play two games on from here, which differ in what the first seat does with this
    /// hand: keeps it, or draws another, which it judges like any bot. Whether it won
    /// each, `None` if nobody did. `state` has been dealt, and nobody has drawn yet.
    pub fn play(&self, state: &GameState, seed: u64) -> [Option<bool>; 2] {
        [DecisionAnswer::Keep, DecisionAnswer::TakeMulligan].map(|answer| {
            let mut state = self.sit_down(state.clone(), seed);
            state.perform_action(GameAction::SubmitDecision(answer)).ok()?;
            let seats = state.players.len();
            let weights = if seats > 2 { EvalWeights::commander() } else { EvalWeights::default().with_fra_fixes() };
            let pilots = vec![Pilot::Scored(weights); seats];
            let outcome = crate::pod::play_pod_game_observed(&state, &pilots, MOST_ACTIONS, seed, None, None, None);
            outcome.winner.map(|winner| winner == SEAT)
        })
    }

    /// The first seat holds this hand and is asked what to do with it. The others have
    /// drawn theirs.
    fn sit_down(&self, mut state: GameState, seed: u64) -> GameState {
        let mut rng = StdRng::seed_from_u64(seed);
        state.rng.reseed(seed.rotate_left(17));
        for player in &mut state.players {
            player.library.shuffle(&mut rng);
        }
        state.set_starting_player(if self.first { SEAT } else { SEAT + 1 });
        state.start_mulligan_phase();
        let player = &mut state.players[SEAT];
        let drawn = std::mem::take(&mut *player.hand);
        player.library.extend(drawn);
        player.library.shuffle(&mut rng);
        for name in &self.hand {
            if let Some(at) = player.library.iter().position(|card| card.definition.name == *name) {
                let card = player.library.remove(at);
                player.hand.push(card);
            }
        }
        let held = player.hand.iter().map(|card| (card.id, card.definition.name.to_string())).collect();
        if let Some(pending) = &mut state.pending_decision
            && let Decision::Mulligan { hand, .. } = &mut pending.decision
        {
            *hand = held;
        }
        state
    }
}

/// What the games say about a hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Too few games to say.
    TooEarly,
    /// Which one it is makes no difference that shows.
    Either,
    Keep { clearly: bool },
    Mulligan { clearly: bool },
}

/// How often the hand won, kept and not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    kept: Won,
    new: Won,
    /// The pairs of games that one of the two won and the other didn't.
    only_kept: u32,
    only_new: u32,
}

impl Tally {
    /// So many pairs of games before there is anything to say.
    const ENOUGH: u32 = 15;
    /// How far from an even split of the pairs that differ, in standard errors, is more
    /// than luck, and how far leaves little doubt.
    const LEANS: f64 = 1.0;
    const CLEAR: f64 = 1.96;

    /// The two games of [`Opening::play`]. A game nobody won wasn't won by this hand.
    pub fn add(&mut self, [kept, new]: [Option<bool>; 2]) {
        let (kept, new) = (kept == Some(true), new == Some(true));
        self.kept.add(kept);
        self.new.add(new);
        self.only_kept += u32::from(kept && !new);
        self.only_new += u32::from(new && !kept);
    }

    pub fn kept(&self) -> Won {
        self.kept
    }

    /// With another hand instead.
    pub fn new_hand(&self) -> Won {
        self.new
    }

    /// How many games were played each way.
    pub fn games(&self) -> u32 {
        self.kept.of
    }

    /// McNemar's test: the pairs that both won, or neither did, say nothing.
    pub fn verdict(&self) -> Verdict {
        if self.games() < Self::ENOUGH {
            return Verdict::TooEarly;
        }
        let (kept, new) = (f64::from(self.only_kept), f64::from(self.only_new));
        let far = (kept - new) / (kept + new).max(1.0).sqrt();
        let clearly = far.abs() >= Self::CLEAR;
        match far {
            _ if far.abs() < Self::LEANS => Verdict::Either,
            _ if far > 0.0 => Verdict::Keep { clearly },
            _ => Verdict::Mulligan { clearly },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::cube::{CardFactory, card_arc};
    use crate::player::Player;

    /// Quick, so that a slow start is punished: bears would only look at each other.
    const DECK: &[(CardFactory, usize)] =
        &[(catalog::mountain, 24), (catalog::goblin_guide, 18), (catalog::lightning_bolt, 18)];

    fn dealt() -> GameState {
        let mut state = GameState::new(vec![Player::new(0, "A"), Player::new(1, "B")]);
        for seat in 0..2 {
            for card in DECK.iter().flat_map(|(f, n)| std::iter::repeat_n(card_arc(*f), *n)) {
                state.add_card_to_library(seat, card);
            }
        }
        state
    }

    /// The hand is held as it was dealt, by who was to hold it, and the deck is whole.
    #[test]
    fn a_hand_is_held_and_asked_about() {
        for first in [true, false] {
            let opening = Opening { hand: [vec!["Mountain"; 5], vec!["Goblin Guide"; 2]].concat(), first };
            let state = opening.sit_down(dealt(), 3);
            let held: Vec<_> = state.players[SEAT].hand.iter().map(|c| c.definition.name).collect();
            assert_eq!(held, opening.hand);
            assert!(state.players.iter().all(|p| p.hand.len() == HAND && p.library.len() == 60 - HAND));
            assert_eq!(state.active_player_idx, usize::from(!first));
            let Some(Decision::Mulligan { player, hand, .. }) = state.pending_decision.map(|p| p.decision) else {
                panic!("nobody was asked")
            };
            assert_eq!((player, hand.len(), hand[6].1.as_str()), (SEAT, HAND, "Goblin Guide"));
        }
        let deck: Vec<_> = DECK.iter().flat_map(|(f, n)| std::iter::repeat_n(f().name, *n)).collect();
        assert_eq!(Opening::deal(&deck, 5), Opening::deal(&deck, 5));
        assert_eq!(Opening::deal(&deck, 5).hand.len(), HAND);
    }

    /// Seven lands are to be sent back; three with four spells aren't.
    #[test]
    fn the_games_tell_a_good_hand_from_a_bad_one() {
        let state = dealt();
        let play = |hand: Vec<&'static str>| {
            let opening = Opening { hand, first: true };
            let mut tally = Tally::default();
            (0..16).for_each(|seed| tally.add(opening.play(&state, seed)));
            tally
        };
        let bad = play(vec!["Mountain"; 7]);
        assert!(matches!(bad.verdict(), Verdict::Mulligan { .. }), "{bad:?}");
        let good = play([vec!["Mountain"; 3], vec!["Goblin Guide"; 2], vec!["Lightning Bolt"; 2]].concat());
        assert!(good.kept().won > bad.kept().won && matches!(good.verdict(), Verdict::Keep { .. }), "{good:?}");
    }

    #[test]
    fn a_verdict_needs_more_than_luck() {
        let tally = |pairs: &[(bool, bool, u32)]| {
            let mut tally = Tally::default();
            for (kept, new, times) in pairs {
                (0..*times).for_each(|_| tally.add([Some(*kept), Some(*new)]));
            }
            tally
        };
        assert_eq!(tally(&[(true, false, 14)]).verdict(), Verdict::TooEarly);
        assert_eq!(tally(&[(true, false, 15)]).verdict(), Verdict::Keep { clearly: true });
        assert_eq!(tally(&[(true, true, 40), (false, false, 40)]).verdict(), Verdict::Either);
        assert_eq!(tally(&[(true, false, 11), (false, true, 9)]).verdict(), Verdict::Either);
        assert_eq!(tally(&[(true, false, 13), (false, true, 7)]).verdict(), Verdict::Keep { clearly: false });
        let mut nobody = Tally::default();
        nobody.add([None, Some(true)]);
        assert_eq!((nobody.kept(), nobody.new_hand()), (Won { won: 0, of: 1 }, Won { won: 1, of: 1 }));
    }
}
