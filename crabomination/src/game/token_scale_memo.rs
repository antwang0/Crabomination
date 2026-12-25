//! A bot token estimate's per-seat multipliers, read once. The estimates are
//! `&self`, so the board can't change under them, but each mint they price
//! walked the battlefield for doublers and triplers: a 3,000-Scute board
//! priced one landfall per Swarm and one stacked trigger per Swarm trigger,
//! and a 6-seat strict sweep block (seed 2942180) ran past 20 minutes.
//! The stack's pending token tally is read once too: the bot's board gate
//! priced it per cast candidate, O(candidates x stack) on a 2,000-trigger
//! Scute Swarm stack (pod seed 29732 game 48, 86 s).

use std::cell::RefCell;

use super::GameState;

/// Open scopes, the state they read, each seat's (doublers, triplers), and
/// the stack's pending token tally.
type Memo = (u32, usize, Vec<[Option<u32>; 3]>, Option<i64>);

thread_local! {
    static MEMO: RefCell<Memo> = const { RefCell::new((0, 0, Vec::new(), None)) };
}

/// Held for one estimate: while any is alive, [`cached`] serves the state it
/// was opened on, which it borrows so the board can't change under it.
/// Nested scopes share the outermost one's memo.
pub(crate) struct Scope<'a>(std::marker::PhantomData<&'a GameState>);

impl<'a> Scope<'a> {
    pub(crate) fn open(state: &'a GameState) -> Scope<'a> {
        MEMO.with_borrow_mut(|(depth, addr, _, _)| {
            if *depth == 0 {
                *addr = state as *const GameState as usize;
            }
            *depth += 1;
        });
        Scope(std::marker::PhantomData)
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        MEMO.with_borrow_mut(|(depth, _, seats, stack)| {
            *depth -= 1;
            if *depth == 0 {
                seats.clear();
                *stack = None;
            }
        });
    }
}

/// `compute()` for `seat`'s multiplier `kind` (0 doublers, 1 triplers, 2 halvers), from
/// the open scope's memo when one is open on `state`.
pub(crate) fn cached(state: &GameState, seat: usize, kind: usize, compute: impl FnOnce() -> u32) -> u32 {
    let addr = state as *const GameState as usize;
    let hit = MEMO.with_borrow(|(depth, a, seats, _)| {
        (*depth > 0 && *a == addr).then(|| seats.get(seat).and_then(|s| s[kind]))
    });
    match hit {
        None => compute(),
        Some(Some(v)) => v,
        Some(None) => {
            let v = compute();
            MEMO.with_borrow_mut(|(_, _, seats, _)| {
                if seats.len() <= seat {
                    seats.resize(seat + 1, [None; 3]);
                }
                seats[seat][kind] = Some(v);
            });
            v
        }
    }
}

/// `compute()` for the stack's pending token tally, from the open scope's
/// memo when one is open on `state`.
pub(crate) fn cached_stack(state: &GameState, compute: impl FnOnce() -> i64) -> i64 {
    let addr = state as *const GameState as usize;
    let hit = MEMO.with_borrow(|(depth, a, _, stack)| (*depth > 0 && *a == addr).then_some(*stack));
    match hit {
        None => compute(),
        Some(Some(v)) => v,
        Some(None) => {
            let v = compute();
            MEMO.with_borrow_mut(|(_, _, _, stack)| *stack = Some(v));
            v
        }
    }
}
