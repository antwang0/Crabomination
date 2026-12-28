//! `meta_sweep`'s relations between one game and the same game arranged another way: hands held in another order, other ids, designations
//! nobody's card speaks of, a source brought to life, and the next turn come at once.

use super::*;
use crabomination::effect::{Duration, PlayerRef, Value};

/// What `ev` does, on the board as it is and as `change` left it.
fn alike(def: &CardDefinition, ev: &str, change: impl Fn(&mut Board)) -> Option<Vec<String>> {
    let run = |changed: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if changed { change(&mut b); }
        let done = if ev == "self" { cast_me(&mut b).is_some() } else { after(&mut b, ev).is_some() };
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// A hand has no order (CR 402.3): each is held the other way round.
pub fn rearranged(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    alike(def, ev, |b| for p in &mut b.g.players { p.hand.reverse(); })
}

/// Cards made since are further on: an id says nothing.
pub fn renumbered(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    alike(def, ev, |b| for _ in 0..1000 { b.g.next_id(); })
}

/// It is day, and the third seat is the monarch and has the initiative: only a card that speaks of them cares.
pub fn designated(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    alike(def, ev, |b| {
        let (seat, src) = (b.seat[2], b.src);
        b.g.monarch = Some(seat);
        b.g.initiative = Some(seat);
        upon(&mut b.g, seat, src, Effect::BecomeDay);
        b.g.stack.clear();
    })
}

/// A noncreature permanent that an effect made a 0/9 creature does what it did (CR 205.1b).
pub fn quickened(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.is_creature() || def.is_aura() || matches!(ev, "etb" | "self") { return None; }
    let row = alike(def, ev, |b| {
        let (seat, src) = (b.me, b.src);
        let wake = Effect::BecomeCreature {
            what: Selector::Target(0), power: Value::ZERO, toughness: Value::Const(9), creature_types: vec![], keywords: vec![], duration: Duration::Permanent,
        };
        upon(&mut b.g, seat, src, wake);
    })?;
    let rest: Vec<String> = row.into_iter().filter(|r| !r[1..].starts_with("src")).collect();
    (!rest.is_empty()).then_some(rest)
}

/// "Until your next turn", and whatever else ends by then: the next turn come at once, an extra one, or after the others' turns. (Only
/// what is in play is compared: they draw, and untap, in between.)
pub fn overtime(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev.starts_with("o-") { return None; }
    let run = |at_once: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let (me, src) = (b.me, b.src);
        if at_once { upon(&mut b.g, me, src, Effect::TakeExtraTurn { who: PlayerRef::You, count: Value::ONE }); }
        if ev == "self" { cast_me(&mut b)?; } else { after(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        let was = b.g.turn_number;
        for _ in 0..400 {
            if b.g.turn_number > was && b.g.active_player_idx == me && b.g.step == TurnStep::PreCombatMain && b.g.stack.is_empty() { break; }
            pass(&mut b.g)?;
        }
        let mut out: Vec<String> = digest(&b.g, &b.seat, &[src]).into_iter().filter(|l| l.starts_with("bf")).collect();
        out.push(portrait(&b.g, src));
        for l in &mut out { *l = l.replace(" t1", " t0"); }
        out.sort();
        Some(out)
    };
    diff(run(false)?, run(true)?)
}
