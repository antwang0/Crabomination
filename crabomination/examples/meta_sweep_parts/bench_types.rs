//! `meta_sweep shifted`: to a card that names a creature type, a changeling is one (CR 702.73a).

use super::*;
use crabomination::card::{CardInstance, CreatureType, Keyword};

/// The creature types `def` names, its own type line aside.
fn named_types(def: &CardDefinition) -> Vec<CreatureType> {
    let mut d = def.clone();
    d.subtypes.creature_types.clear();
    fn walk(n: &serde_json::Value, out: &mut Vec<CreatureType>) {
        match n {
            serde_json::Value::Object(m) => m.iter().for_each(|(k, v)| {
                // A token's own types are what it makes, not what it asks after.
                if k == "creature_types" { return; }
                if let Ok(t) = serde_json::from_value::<CreatureType>(v.clone()) { if !out.contains(&t) { out.push(t); } }
                walk(v, out);
            }),
            serde_json::Value::Array(a) => a.iter().for_each(|v| {
                if let Ok(t) = serde_json::from_value::<CreatureType>(v.clone()) { if !out.contains(&t) { out.push(t); } }
                walk(v, out);
            }),
            _ => {}
        }
    }
    let mut out = vec![];
    if let Ok(v) = serde_json::to_value(&d) { walk(&v, &mut out); }
    out
}

fn run(def: &CardDefinition, ev: &str, types: &[CreatureType], changeling: bool) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let src = b.src;
    let retype = |g: &mut GameState| {
        let on = |c: &mut CardInstance| {
            if c.id == src || !c.definition.is_creature() { return; }
            let d = c.definition_make_mut();
            if changeling {
                if !d.keywords.contains(&Keyword::Changeling) { d.keywords.push(Keyword::Changeling); }
            } else {
                for t in types { if !d.subtypes.creature_types.contains(t) { d.subtypes.creature_types.push(*t); } }
            }
        };
        g.battlefield.iter_mut().for_each(on);
        for p in 0..g.players.len() {
            let pl = &mut g.players[p];
            pl.hand.iter_mut().for_each(on);
            pl.library.iter_mut().for_each(on);
            pl.graveyard.iter_mut().for_each(on);
        }
    };
    retype(&mut b.g);
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    retype(&mut b.g);
    if !drain(&mut b.g) { return None; }
    retype(&mut b.g);
    Some(digest(&b.g, &b.seat, &[]))
}

pub fn shifted(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let types = named_types(def);
    if types.is_empty() { return None; }
    match (run(def, ev, &types, false), run(def, ev, &types, true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "printed" } else { "changelings" })]),
    }
}
