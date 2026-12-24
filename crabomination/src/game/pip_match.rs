//! Which mana sources pay a cost's coloured pips: a small bipartite matching
//! shared by the auto-tapper's spare list
//! ([`RF_TAP_PLAN`](crate::server::bot::RF_TAP_PLAN)) and the bot's two-turn
//! land picker ([`RF_LAND_PLAN`](crate::server::bot::RF_LAND_PLAN)).

use crate::mana::{ColorSet, ManaCost, ManaSymbol};

/// The colours each pip of `cost` takes, for the pips that name one: a hybrid
/// pip takes either half. A pip life or any mana can pay is not listed.
pub(crate) fn coloured_pips(cost: &ManaCost, out: &mut Vec<ColorSet>) {
    for sym in &cost.symbols {
        match sym {
            ManaSymbol::Colored(c) => out.push(ColorSet::single(*c)),
            ManaSymbol::Hybrid(a, b) => out.push(ColorSet::single(*a).union(ColorSet::single(*b))),
            _ => {}
        }
    }
}

/// The sources (bits into `sources`, of which the first 32 count) that pay
/// every pip, one source a pip, picked from `free`: a source that makes fewer
/// colours goes first. `None` when no assignment pays them all.
pub(crate) fn match_pips(pips: &[ColorSet], sources: &[ColorSet], free: u32) -> Option<u32> {
    fn augment(p: usize, pips: &[ColorSet], order: &[usize], sources: &[ColorSet], seen: &mut u32, owner: &mut [Option<usize>]) -> bool {
        for &s in order {
            if *seen & (1 << s) != 0 || !sources[s].intersects(pips[p]) {
                continue;
            }
            *seen |= 1 << s;
            if owner[s].is_none_or(|q| augment(q, pips, order, sources, seen, owner)) {
                owner[s] = Some(p);
                return true;
            }
        }
        false
    }
    let mut order: Vec<usize> = (0..sources.len().min(32)).filter(|&s| free & (1 << s) != 0).collect();
    order.sort_by_key(|&s| sources[s].len());
    let mut owner: Vec<Option<usize>> = vec![None; sources.len().min(32)];
    for p in 0..pips.len() {
        if !augment(p, pips, &order, sources, &mut 0, &mut owner) {
            return None;
        }
    }
    Some(owner.iter().enumerate().filter(|(_, o)| o.is_some()).fold(0, |m, (s, _)| m | 1 << s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mana::{Color, cost, g, generic, hybrid, w};

    #[test]
    fn pips_take_the_narrow_source_and_reassign_when_they_must() {
        let one = ColorSet::single;
        let (plains, forest) = (one(Color::White), one(Color::Green));
        let dual = plains.union(forest);
        let pips = |c: &ManaCost| {
            let mut v = Vec::new();
            coloured_pips(c, &mut v);
            v
        };
        let white = pips(&cost(&[generic(2), w()]));
        assert_eq!(white.len(), 1, "generic mana names no colour");
        assert_eq!(match_pips(&white, &[dual, plains], 0b11), Some(0b10), "the Plains before the dual");
        assert_eq!(match_pips(&white, &[dual, plains], 0b01), Some(0b01), "only what is free");
        let both = pips(&cost(&[w(), g()]));
        assert_eq!(match_pips(&both, &[dual, plains], 0b11), Some(0b11), "green moves white off the dual");
        assert_eq!(match_pips(&both, &[plains, plains], 0b11), None);
        let either = pips(&cost(&[hybrid(Color::White, Color::Green)]));
        assert_eq!(match_pips(&either, &[one(Color::Blue), forest], 0b11), Some(0b10));
        assert_eq!(match_pips(&[], &[], 0), Some(0));
    }
}
