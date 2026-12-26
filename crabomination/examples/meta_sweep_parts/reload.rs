//! `meta_sweep reloaded`: a game saved and loaded is the same game. The card's ability waits on the stack, has resolved,
//! and a turn has gone by: at each point the reloaded game plays on as the one that was never put away.

use super::*;

fn put_away(g: &mut GameState) -> Option<()> {
    // The random stream is left out on purpose (`game/rng.rs`).
    let at = g.rng.position();
    let text = serde_json::to_string(&*g).ok()?;
    *g = serde_json::from_str(&text).unwrap_or_else(|e| panic!("does not load: {e}"));
    g.rng.reseed(at);
    g.decider = Box::new(Yes);
    Some(())
}

/// On through the rest of this turn and the next one, everybody attacking with nothing.
fn onward(b: &mut Board) -> Option<()> {
    let turn = b.g.turn_number;
    for _ in 0..120 {
        if b.g.is_game_over() || b.g.turn_number > turn + 1 { break; }
        answer(&mut b.g)?;
        pass(&mut b.g)?;
    }
    Some(())
}

fn play(def: &CardDefinition, ev: &str, reload: bool) -> Option<Vec<Vec<String>>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    if reload { put_away(&mut b.g)?; }
    if !drain(&mut b.g) { return None; }
    let first = digest(&b.g, &b.seat, &[]);
    if reload { put_away(&mut b.g)?; }
    onward(&mut b)?;
    Some(vec![first, digest(&b.g, &b.seat, &[])])
}

pub fn reloaded(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let kept = play(def, ev, false)?;
    let Some(back) = play(def, ev, true) else { return Some(vec!["the reloaded game got stuck".into()]) };
    for (when, (a, b)) in ["resolved", "a turn later"].iter().zip(kept.into_iter().zip(back)) {
        if let Some(d) = diff(a, b) { return Some(std::iter::once(when.to_string()).chain(d).collect()); }
    }
    None
}
