//! `meta_sweep`'s relations of the table with itself: no card is lost, doubled or in another player's zone, nothing is left
//! for the state-based actions to do, and no player is shown what is hidden from them.

use super::*;
use crabomination::card::{CardInstance, CardType, CreatureType, Subtypes};
use std::collections::HashMap;

type Placed<'g> = (CardId, &'static str, Option<usize>, &'g CardInstance);

/// Every card, with where it is and whose that is.
fn everywhere(g: &GameState) -> Vec<Placed<'_>> {
    fn add<'g>(v: &mut Vec<Placed<'g>>, c: &'g CardInstance, zone: &'static str, seat: Option<usize>) {
        v.push((c.id, zone, seat, c));
        v.extend(c.meld_parts.iter().chain(c.mutate_stack.iter()).map(|part| (part.id, zone, seat, part)));
    }
    let mut v = vec![];
    g.battlefield.iter().for_each(|c| add(&mut v, c, "battlefield", None));
    g.phased_out.iter().for_each(|c| add(&mut v, c, "phased", None));
    g.exile.iter().for_each(|c| add(&mut v, c, "exile", None));
    for (s, p) in g.players.iter().enumerate() {
        p.hand.iter().for_each(|c| add(&mut v, c, "hand", Some(s)));
        p.library.iter().for_each(|c| add(&mut v, c, "library", Some(s)));
        p.graveyard.iter().for_each(|c| add(&mut v, c, "graveyard", Some(s)));
        p.command.iter().for_each(|c| add(&mut v, c, "command", Some(s)));
        p.ante.iter().for_each(|c| add(&mut v, c, "ante", None));
    }
    for i in g.stack.iter() {
        if let StackItem::Spell { card, .. } = i { add(&mut v, card, "stack", None); }
    }
    v
}

/// The board with some of its permanents under the control of the player across from their owner.
pub fn crossed(def: &CardDefinition, ev: &str) -> Board {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let (me, foe) = (b.seat[0], b.seat[1]);
    for (name, from, to) in [("Serra Angel", foe, me), ("Sol Ring", foe, me), ("Forest", foe, me), ("Grizzly Bears", me, foe), ("Glorious Anthem", me, foe)] {
        let id = b.g.battlefield.iter().find(|c| c.owner == from && c.definition.name == name).map(|c| c.id);
        if let Some(c) = id.and_then(|id| b.g.battlefield_find_mut(id)) { c.controller = to; }
    }
    b.g.check_state_based_actions();
    b
}

pub fn go(b: &mut Board, ev: &str) -> Option<()> {
    if ev == "self" { cast_me(b)?; } else { fire(b, ev)?; }
    drain(&mut b.g).then_some(())
}

/// Each card's name, and whether it is a token's.
pub fn names(g: &GameState) -> HashMap<CardId, (&'static str, bool)> {
    everywhere(g).iter().map(|(id, _, _, c)| (*id, (c.definition.name, c.is_token))).collect()
}

/// Each card is in one place, its owner's if the zone is a player's (CR 400.3).
pub fn whole(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = crossed(def, ev);
    let names = names(&b.g);
    go(&mut b, ev)?;
    // A player who left took everything along (CR 800.4a).
    if b.g.players.iter().any(|p| !p.is_alive()) { return None; }
    let out = misplaced(&b.g, &names);
    (!out.is_empty()).then_some(out)
}

/// What is in two places, the wrong one, or none, of `names` and what came since.
pub fn misplaced(g: &GameState, names: &HashMap<CardId, (&'static str, bool)>) -> Vec<String> {
    let mut out = vec![];
    let now = everywhere(g);
    let mut seen: HashMap<CardId, &'static str> = HashMap::new();
    for (id, zone, seat, c) in &now {
        if let Some(other) = seen.insert(*id, zone) { out.push(format!("{} twice: {other}, {zone}", c.definition.name)); }
        if let Some(s) = seat && c.owner != *s { out.push(format!("{} of p{} in p{s}'s {zone}", c.definition.name, c.owner)); }
        if c.is_token && !matches!(*zone, "battlefield" | "phased" | "stack") { out.push(format!("token {} in {zone}", c.definition.name)); }
    }
    for (id, (name, token)) in names {
        if !token && !seen.contains_key(id) { out.push(format!("{name} is gone")); }
    }
    for c in g.battlefield.iter() {
        if let Some(host) = c.attached_to && g.battlefield_find(host).is_none() { out.push(format!("{} attached to nothing", c.definition.name)); }
    }
    out.sort();
    out
}

/// Nothing is left for a second look at the state-based actions (CR 704.3).
pub fn settled(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = crossed(def, ev);
    go(&mut b, ev)?;
    if b.g.is_game_over() { return None; }
    let was = digest(&b.g, &b.seat, &[]);
    b.g.check_state_based_actions();
    diff(was, digest(&b.g, &b.seat, &[]))
}

/// A secret card: seat and zone in its name.
fn secret(name: String) -> CardDefinition {
    CardDefinition {
        name: name.leak(),
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![CreatureType::Bear], ..Default::default() },
        power: 2,
        toughness: 2,
        ..Default::default()
    }
}

/// No seat's view names a card another player holds or a library does (read the rows whose text says "look" or "reveal").
pub fn leak(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    static SECRETS: std::sync::OnceLock<Vec<[CardDefinition; 2]>> = std::sync::OnceLock::new();
    let secrets = SECRETS.get_or_init(|| (0..N).map(|l| [secret(format!("Zzhand{l}")), secret(format!("Zzdeck{l}"))]).collect());
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    for l in 0..N {
        let s = b.seat[l];
        b.g.add_card_to_hand(s, secrets[l][0].clone());
        for _ in 0..4 {
            let id = b.g.add_card_to_library(s, secrets[l][1].clone());
            let at = b.g.players[s].library.iter().position(|c| c.id == id)?;
            let c = b.g.players[s].library.remove(at);
            b.g.players[s].library.insert(0, c);
        }
    }
    go(&mut b, ev)?;
    let mut out = vec![];
    for v in 0..N {
        let view = serde_json::to_string(&crabomination::server::view::project(&b.g, b.seat[v])).ok()?;
        for o in 0..N {
            let s = b.seat[o];
            let hidden = |name: &str| {
                // A player's own library lists what is left in it.
                o != v && b.g.players[s].hand.iter().chain(b.g.players[s].library.iter()).any(|c| c.definition.name == name)
            };
            // Is there one of the name anywhere a player may see it?
            let open = |name: &str| {
                b.g.battlefield.iter().chain(b.g.exile.iter()).any(|c| c.definition.name == name && !c.face_down)
                    || b.g.players.iter().any(|p| p.graveyard.iter().any(|c| c.definition.name == name))
                    || b.g.players[b.seat[v]].hand.iter().any(|c| c.definition.name == name)
            };
            for name in [format!("Zzhand{o}"), format!("Zzdeck{o}")] {
                if hidden(&name) && !open(&name) && view.contains(&name) {
                    if std::env::var_os("DBG").is_some() {
                        let at = view.find(&name).unwrap_or(0);
                        eprintln!("{}", view.get(at.saturating_sub(400)..at + 60).unwrap_or(""));
                    }
                    out.push(format!("p{v} sees {name}"));
                }
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Two against two: what a card does to its controller's teammate, who is no opponent (read the rows whose text speaks of
/// opponents alone; CR 102.3, 810.2).
pub fn ally(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |act: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let (a, c, d, e) = (b.seat[0], b.seat[2], b.seat[1], b.seat[3]);
        b.g.assign_teams(vec![vec![a, c], vec![d, e]]).ok()?;
        if act { go(&mut b, ev)?; }
        let all = digest(&b.g, &b.seat, &[b.src]);
        Some(all.into_iter().filter(|l| l.starts_with("p2 ") || l.contains(" p2 ")).collect::<Vec<_>>())
    };
    diff(run(false)?, run(true)?)
}
