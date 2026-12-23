//! CR 107.3a / 601.2b — the largest X a hand-paying seat is offered: what the
//! cost can really be paid at, taxes, reductions and colours included, found by
//! paying it on a clone. An offer past it was refused as often as it was
//! answered (Mimeoplasm and Rock Slide in a person pod, 64 times running).

use super::GameState;
use super::types::GameError;

impl GameState {
    /// The largest payable X, `guess` a first bound from the board; `None` when
    /// not even X = 0 is. `pays` announces that X on the clone it is handed.
    pub(crate) fn payable_x<T>(
        &self,
        guess: u32,
        pays: impl Fn(&mut GameState, u32) -> Result<T, GameError>,
    ) -> Option<u32> {
        let attempt = |x: u32| pays(&mut self.clone(), x);
        // An error that isn't the mana's leaves the guess: the cast itself
        // reports it.
        let short = |x: u32| matches!(attempt(x), Err(GameError::Mana(_)));
        let (mut lo, mut hi);
        if short(guess) {
            if guess == 0 || short(0) {
                return None;
            }
            (lo, hi) = (0, guess);
        } else {
            // Sources that make more than one mana, and reductions.
            let found = |x: u32| matches!(attempt(x), Ok(_) | Err(GameError::ManualTapRequired { .. }));
            let mut step = 1;
            lo = guess;
            while step <= 256 && found(lo + step) {
                lo += step;
                step *= 2;
            }
            hi = lo + step;
        }
        // `lo` can be paid, `hi` can't.
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if short(mid) { hi = mid } else { lo = mid }
        }
        Some(lo)
    }
}
