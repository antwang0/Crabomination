//! CR 104.4b / 733.4 — a mandatory loop that never repeats a board because
//! every cycle adds an object (Gremlin Tamer under Secret Arcade: each Gremlin
//! token is an enchantment, so its arrival re-triggers Eerie) or a counter
//! (Heliod, Sun-Crowned with a lifelinking Shalai and Hallar), invisible to
//! `stack.rs`'s exact-state watch. This counts consecutive trigger
//! resolutions that put a permanent onto the battlefield (non-growing riders
//! carried, not counted) while the stack's trough per window never falls.
//! Holding it for [`GROWTH_LOOP_DRAW_RESOLUTIONS`] means the chain keeps
//! pushing successors — a loop, not a draining cascade.

use super::{GameEvent, GameState};

/// Far above any finite chain; below the simulators' board bound (1,024
/// permanents), which a one-token-per-cycle loop would otherwise reach first.
/// Fits `tagged`'s 10-bit count.
pub const GROWTH_LOOP_DRAW_RESOLUTIONS: u32 = 400;

/// A life total past this is a runaway number: a trigger gaining life above it
/// counts as growth (25x Commander's starting life; a finite chain that kills
/// from here would need 400 more cycles at the floor).
pub const RUNAWAY_LIFE: i32 = 1_000;

/// A trigger resolving this deep counts as growth on its own: the stack is
/// what grows. Syr Konrad under The Mindskinner beside Worldspine Wurm and
/// Kozilek (shuffle-backs) adds no permanent and repeats no board, yet its
/// stack hit the action cap (sweep seed 113, block 11352). A finite fan-out
/// this deep drains below the chain's floor on the next resolution.
pub const STACK_LOOP_DEPTH: usize = crate::recommend::MAX_BATTLEFIELD;

/// Growing resolutions per window of the chain's trough test: a loop's cycle
/// (the looping trigger plus the terminal siblings it pushes) must fit in one.
pub const GROWTH_LOOP_WINDOW: u32 = 32;

/// Depths are stored in 12 bits; a deeper one saturates (and only ever
/// misses a restart, never adds a draw). Also the open window's "no trough yet".
pub(crate) const TROUGH_MAX: u32 = 0xFFF;

impl GameState {
    /// The growing trigger chain the watch is counting in this step, in
    /// growing resolutions (0 idle): read by a bot that can end the chain by
    /// its own choices (`server/damage_pick.rs::runaway_face`).
    pub(crate) fn growth_chain_len(&self) -> u32 {
        let tagged = self.mandatory_loop_watch.1 >> 16;
        let tag = (self.turn_number.wrapping_mul(16).wrapping_add(self.step as u32)) & 0x3F;
        if tagged & 0x3F == tag { tagged >> 6 } else { 0 }
    }

    /// Called after each top-of-stack resolution with the watch's previous
    /// `(floor, tagged, trough)` and returns the next. `floor` is the last
    /// closed window's shallowest pre-resolution depth (the chain's start
    /// depth until its first window closes; 0 idle), `trough` the open
    /// window's, `tagged` a count over a 6-bit turn/step tag. A chain is
    /// consecutive trigger resolutions in one step; only those that grew the
    /// battlefield count, a non-growing rider between them is carried. Any
    /// [`GROWTH_LOOP_WINDOW`] consecutive growing resolutions of a loop hold a
    /// whole cycle, so every window's trough is the same — even a loop that
    /// dips under a terminal sibling resolving above it (Sapling Nursery's
    /// Treefolk beside Sporemound under Life and Limb). A window whose trough
    /// falls below the last one's is eating the stack beneath it: a cascade
    /// one event fanned out (450 Scute Swarm copies), or a finite base under a
    /// widening fan-out (15 Orvar copy triggers, each minting a Dovehawk that
    /// every Nesting Dovehawk counts; audit pod seed 3183910) — the chain
    /// restarts. A chain that only moves life totals is the exact watch's,
    /// unless the life lost is a seat's that is still in at 0 or less (the
    /// caller counts that).
    pub(crate) fn note_growth_loop(
        &mut self,
        was_trigger: bool,
        depth_before: usize,
        grew: bool,
        (floor, tagged, trough): (u32, u32, u32),
        events: &mut Vec<GameEvent>,
    ) -> (u32, u32, u32) {
        if !was_trigger || self.game_over.is_some() {
            return (0, 0, 0);
        }
        let tag = (self.turn_number.wrapping_mul(16).wrapping_add(self.step as u32)) & 0x3F;
        let depth = (depth_before as u32).clamp(1, TROUGH_MAX);
        let (count, chain_tag) = (tagged >> 6, tagged & 0x3F);
        // Depth growth counts as growth: the loop's depth oscillates (each
        // resolution pops one, every few push several).
        let deep_only = !grew && depth_before >= STACK_LOOP_DEPTH;
        // A deep resolution counts only against a deep floor: a chain that
        // began near the bottom and was fanned out past the bound is a cascade
        // draining back toward it (eight-seat sweep seed 930232: ~1,800 Agate
        // Instigator pings drawn as a loop at depth 1,622, floor 2).
        if deep_only && floor != 0 && (floor as usize) < STACK_LOOP_DEPTH / 2 {
            return (depth, tag, depth);
        }
        let grew = grew || deep_only;
        if floor == 0 || chain_tag != tag {
            return if grew { (depth, tag, depth) } else { (0, 0, 0) };
        }
        // A rider in the cycle that adds nothing (Doomwake Giant's -1/-1
        // beside a Ghostly Dancers token) keeps the chain without counting.
        if !grew {
            return (floor, tagged, trough);
        }
        let count = count + 1;
        if count >= GROWTH_LOOP_DRAW_RESOLUTIONS {
            self.game_over = Some(None);
            events.push(GameEvent::GameOver { winner: None });
            return (0, 0, 0);
        }
        let trough = trough.min(depth);
        if !(count + 1).is_multiple_of(GROWTH_LOOP_WINDOW) {
            return (floor, count << 6 | tag, trough);
        }
        // The window closes. The first one's trough becomes the floor; a later
        // one that fell below the last floor is draining.
        if count + 1 > GROWTH_LOOP_WINDOW && trough < floor {
            return (depth, tag, depth);
        }
        (trough, count << 6 | tag, TROUGH_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut GameState, depths: impl Iterator<Item = usize>) -> bool {
        let (mut w, mut events) = ((0, 0, 0), Vec::new());
        for d in depths {
            w = g.note_growth_loop(true, d, true, w, &mut events);
        }
        g.game_over.is_some()
    }

    /// CR 104.4b — a growing trigger that re-pushes at one depth is a loop.
    #[test]
    fn a_constant_depth_growing_chain_draws() {
        let mut g = crate::game::multi_player_game(2);
        assert!(run(&mut g, std::iter::repeat_n(1, GROWTH_LOOP_DRAW_RESOLUTIONS as usize + 1)));
        assert_eq!(g.game_over, Some(None));
    }

    /// CR 104.4b — a loop that dips under a terminal sibling every cycle
    /// (Sporemound's Saproling-Forest re-triggers it and Sapling Nursery,
    /// whose Treefolk resolves first) is still a loop (pod 31417).
    #[test]
    fn a_loop_dipping_under_a_terminal_sibling_draws() {
        let mut g = crate::game::multi_player_game(2);
        assert!(run(&mut g, [2, 1].into_iter().cycle().take(GROWTH_LOOP_DRAW_RESOLUTIONS as usize + 1)));
        assert_eq!(g.game_over, Some(None));
    }

    /// CR 104.4b — a chain that grows only the stack past `STACK_LOOP_DEPTH`
    /// (every third resolution pushes four, the others push none) is a loop.
    #[test]
    fn a_climbing_stack_with_no_board_growth_draws() {
        let mut g = crate::game::multi_player_game(2);
        let (mut w, mut events, mut d) = ((0, 0, 0), Vec::new(), STACK_LOOP_DEPTH);
        for i in 0..GROWTH_LOOP_DRAW_RESOLUTIONS as usize * 2 {
            w = g.note_growth_loop(true, d, false, w, &mut events);
            d = if i % 3 == 2 { d + 4 } else { d - 1 };
        }
        assert_eq!(g.game_over, Some(None));
    }

    /// A chain that began shallow and was fanned out deep drains without
    /// drawing: the deep-only resolutions don't count against its shallow
    /// floor (sweep seed 930232).
    #[test]
    fn a_fan_out_from_a_shallow_chain_drains_without_drawing() {
        let mut g = crate::game::multi_player_game(2);
        let (mut w, mut events) = ((0, 0, 0), Vec::new());
        w = g.note_growth_loop(true, 2, true, w, &mut events);
        for d in (STACK_LOOP_DEPTH..STACK_LOOP_DEPTH * 2).rev() {
            w = g.note_growth_loop(true, d, false, w, &mut events);
        }
        assert!(g.game_over.is_none());
    }

    /// A deep stack that only drains is a finite cascade, not a loop.
    #[test]
    fn a_draining_deep_stack_does_not_draw() {
        let mut g = crate::game::multi_player_game(2);
        let (mut w, mut events) = ((0, 0, 0), Vec::new());
        for d in (STACK_LOOP_DEPTH..STACK_LOOP_DEPTH * 2).rev() {
            w = g.note_growth_loop(true, d, false, w, &mut events);
        }
        assert!(g.game_over.is_none());
    }

    /// CR 104.4b — a finite fan-out that drains (450 Scute Swarm copies off
    /// one land) grows the board 450 times but is no loop.
    #[test]
    fn a_draining_growing_cascade_does_not_draw() {
        let mut g = crate::game::multi_player_game(2);
        assert!(!run(&mut g, std::iter::once(1).chain((1..=450).rev())));
    }

    /// CR 104.4b — a finite base under a growing fan-out is no loop: each of
    /// 42 base triggers pushes a fan-out two wider than the last, so every
    /// window climbs back to the chain's first peak (the old test), but each
    /// base trigger resolves one below the last, above a chain begun at depth
    /// 2 (Orvar copies minting Dovehawks that every Nesting Dovehawk counts;
    /// audit pod seed 3183910 was drawn with two seats alive).
    #[test]
    fn a_draining_base_under_a_widening_fan_out_does_not_draw() {
        let mut g = crate::game::multi_player_game(2);
        let mut depths = vec![2];
        for (i, base) in (3..=44usize).rev().enumerate() {
            depths.push(base);
            let width = 28 + 2 * i;
            depths.extend((base..base + width).rev());
        }
        assert!(depths.len() > GROWTH_LOOP_DRAW_RESOLUTIONS as usize);
        assert!(!run(&mut g, depths.into_iter()));
    }
}
