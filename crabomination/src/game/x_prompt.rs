//! CR 107.3a / 601.2b — the largest X a hand-paying seat is offered: what the
//! cost can really be paid at, taxes, reductions and colours included, found by
//! paying it on a clone. An offer past it was refused as often as it was
//! answered (Mimeoplasm and Rock Slide in a person pod, 64 times running).

use super::GameState;
use super::types::GameError;
use crate::mana::{ManaCost, ManaError, ManaSymbol};

impl GameState {
    /// Is the open question which objects pay for a cast or an activation?
    fn asks_a_cost_pick(&self) -> bool {
        use super::types::ResumeContext as R;
        self.pending_decision
            .as_ref()
            .is_some_and(|d| matches!(d.resume, R::ActivateAbilityChoice { .. } | R::CastAdditionalCost { .. }))
    }

    /// The largest payable X, `guess` a first bound from the board; `None` when
    /// not even X = 0 is. `pays` announces that X on the clone it is handed.
    pub(crate) fn payable_x<T>(
        &self,
        seat: usize,
        guess: u32,
        pays: impl Fn(&mut GameState, u32) -> Result<T, GameError>,
    ) -> Option<u32> {
        let any_mana = ManaCost { symbols: vec![ManaSymbol::Generic(1)] };
        // "Tap your mana for it" is said of any board with a source left to
        // choose, one that makes nothing included (a Gyre Sage with no
        // counters): only tapping all of them tells.
        let attempt = |x: u32| {
            let mut g = self.clone();
            let asked = pays(&mut g, x);
            // A cost pick (Fiend Artisan's sacrifice) comes before the mana, so
            // an ask for one said every X could be paid: let the engine pick.
            if asked.is_ok() && g.asks_a_cost_pick() {
                let mut g = self.clone();
                g.players[seat].let_the_engine_pay();
                return pays(&mut g, x).and_then(|_| g.settle_target_asks());
            }
            let first = asked.and_then(|_| {
                // Asked for another target: the mana comes after the answer.
                g.players[seat].let_the_engine_pay();
                g.settle_target_asks()
            });
            match first {
                Err(e @ GameError::ManualTapRequired { .. }) if !self.hand_mana_source_could_pay(seat, &any_mana) => {
                    let mut g = self.clone();
                    g.players[seat].let_the_engine_pay();
                    match pays(&mut g, x).and_then(|_| g.settle_target_asks()) {
                        Err(short @ GameError::Mana(ManaError::InsufficientGeneric { .. })) => Err(short),
                        _ => Err(e),
                    }
                }
                r => r,
            }
        };
        // "X target creatures" (Runed Arch) stops at the targets there are: a
        // refusal X = 0 doesn't meet is X's doing. One it does meet leaves the
        // guess: the cast itself reports it.
        let asks = |r: &Result<(), GameError>| matches!(r, Ok(_) | Err(GameError::ManualTapRequired { .. }));
        let short = |x: u32| match attempt(x) {
            Err(GameError::Mana(_)) => true,
            r => !asks(&r) && x > 0 && asks(&attempt(0)),
        };
        let (mut lo, mut hi);
        if short(guess) {
            if guess == 0 || short(0) {
                return None;
            }
            (lo, hi) = (0, guess);
        } else {
            // Sources that make more than one mana, and reductions.
            let found = |x: u32| asks(&attempt(x));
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
