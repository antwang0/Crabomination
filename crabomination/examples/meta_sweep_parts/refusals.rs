//! `meta_sweep`'s "no": what a trigger does when everything it asks is declined, what it gives for a cost nobody can pay, and what a
//! regeneration shield doesn't stop.

use super::*;

/// Says no to whatever may be refused, and takes as little as it may.
#[derive(Clone)]
struct No;
impl Decider for No {
    fn decide(&mut self, d: &Decision) -> DecisionAnswer {
        match d {
            Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(false),
            Decision::ChooseCards { candidates, eligible, min, .. } => {
                let ok = |id: &CardId| eligible.as_ref().is_none_or(|e| e.contains(id));
                DecisionAnswer::Cards(candidates.iter().map(|c| c.0).filter(ok).take(*min as usize).collect())
            }
            _ => AutoDecider.decide(d),
        }
    }
}

/// The card's triggers of `ev` resolve, or were never there.
fn against_nothing(def: &CardDefinition, ev: &str, arrange: impl Fn(&mut Board), decider: Box<dyn Decider + Send + Sync>) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    arrange(&mut b);
    fire(&mut b, ev)?;
    let src = b.src;
    let mine = |i: &StackItem| matches!(i, StackItem::Trigger { source, .. } if *source == src);
    if !b.g.stack.iter().any(mine) { return None; }
    let mut a = b.g.clone();
    a.stack.retain(|i| !mine(i));
    a.decider = Box::new(Yes);
    b.g.decider = decider;
    if !drain(&mut a) || !drain(&mut b.g) { return None; }
    let look = |g: &GameState| { let mut out = digest(g, &b.seat, &[src]); out.push(portrait(g, src)); out };
    diff(look(&a), look(&b.g))
}

/// A trigger all of whose offers are declined: what it did anyway is what it doesn't say "may" of.
pub fn declined(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev.starts_with("act") || ev == "self" { return None; }
    against_nothing(def, ev, |_| (), Box::new(No))
}

/// "If you do" and "unless you pay" to one who says yes and has nothing: no untapped permanent, no hand, no graveyard, 1 life.
pub fn broke(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev.starts_with("act") || matches!(ev, "self" | "etb" | "attack" | "damage" | "blocked" | "o-blocks") { return None; }
    let poor = |b: &mut Board| {
        let (me, src) = (b.me, b.src);
        b.g.battlefield.retain(|c| c.controller != me || c.id == src);
        b.g.players[me].hand.clear();
        b.g.players[me].graveyard.clear();
        b.g.players[me].life = 1;
    };
    against_nothing(def, ev, poor, Box::new(Yes))
}

/// Every creature has a regeneration shield: a row is one destroyed all the same ("can't be regenerated"), or `kept`: by a card that says so.
pub fn regenerating(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |shield: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        for id in b.g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>() {
            if shield && id != b.src { upon(&mut b.g, b.me, id, Effect::Regenerate { what: Selector::Target(0) }); }
        }
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        let dead: Vec<usize> = b.seat.iter().map(|&s| b.g.players[s].graveyard.iter().filter(|c| c.definition.is_creature() && c.id != b.src).count()).collect();
        Some(dead.iter().sum::<usize>())
    };
    let (bare, shielded) = (run(false)?, run(true)?);
    // (Four Elves lie in the graveyards from the start.)
    (bare > 4 || shielded > 4).then(|| vec![format!("dead {} without shields, {} with", bare.saturating_sub(4), shielded.saturating_sub(4))])
}

/// Whatever was done to them, cards that left the battlefield are the cards that were printed (CR 400.7): after `ev` everything goes to its
/// owner's hand (or, by `how`, starts a new game: CR 728.2), and every card is what it was as the game began.
pub fn reprinted(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let every = |g: &GameState| -> Vec<(CardId, std::sync::Arc<CardDefinition>)> {
        let mut out: Vec<_> = g.battlefield.iter().chain(g.exile.iter()).filter(|c| !c.is_token).map(|c| (c.id, c.definition.arc())).collect();
        for p in &g.players {
            out.extend(p.hand.iter().chain(p.graveyard.iter()).chain(p.library.iter()).chain(p.command.iter()).filter(|c| !c.is_token).map(|c| (c.id, c.definition.arc())));
        }
        out
    };
    let was: std::collections::HashMap<_, _> = every(&b.g).into_iter().collect();
    if ev == "self" { cast_me(&mut b)?; } else { after(&mut b, ev)?; }
    if !drain(&mut b.g) || b.g.is_game_over() { return None; }
    let lost = was.keys().filter(|id| !every(&b.g).iter().any(|(k, _)| k == *id)).count();
    if how == "restarted" {
        b.g.restart_game(b.me, vec![], &mut vec![]);
    } else {
        for id in b.g.battlefield.iter().map(|c| c.id).collect::<Vec<_>>() {
            let owner = b.g.battlefield_find(id).map_or(b.me, |c| c.owner);
            upon(&mut b.g, owner, id, Effect::Move { what: Selector::Target(0), to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::OwnerOfMoved) });
        }
    }
    let mut rows = vec![];
    let now = every(&b.g);
    for (id, d) in &now {
        let Some(old) = was.get(id) else { continue };
        if **old != **d { rows.push(format!("{} is now {} ({}/{} {:?})", old.name, d.name, d.power, d.toughness, d.keywords)); }
    }
    if how == "restarted" {
        let gone = was.keys().filter(|id| !now.iter().any(|(k, _)| k == *id)).count();
        if gone != 0 { rows.push(format!("{gone} cards missing ({lost} before)")); }
    }
    (!rows.is_empty()).then_some(rows)
}

/// What is left on an instance that a new one of its card hasn't: the names of the fields and what they hold. `but`: no matter.
fn leftovers(c: &crabomination::card::CardInstance, new: &crabomination::card::CardInstance, but: &[&str]) -> Vec<String> {
    use serde_json::Value as V;
    let (Ok(V::Object(now)), Ok(V::Object(new))) = (serde_json::to_value(c), serde_json::to_value(new)) else { return vec![] };
    let row = |k: &str, v: &V| format!("{}.{k} {}", c.definition.name, v.to_string().chars().take(60).collect::<String>());
    let mut rows = vec![];
    for (k, v) in now.iter().filter(|(k, _)| !but.contains(&k.as_str())) {
        match (v, new.get(k)) {
            (V::Object(v), Some(V::Object(w))) if k == "rest" => rows.extend(v.iter().filter(|(k, v)| !but.contains(&k.as_str()) && w.get(*k) != Some(*v)).map(|(k, v)| row(k, v))),
            (v, w) => if w != Some(v) { rows.push(row(k, v)); }
        }
    }
    rows
}

/// A card that left and came back is a new object (CR 400.7): nothing it was, was given or did is still written on it. In its owner's
/// hand it is a card never played; `reentered`: exiled and returned, it is as another card of its name put there in its place.
pub fn fresh(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    use crabomination::card::CardInstance;
    use crabomination::effect::{PlayerRef, ZoneDest};
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    if ev == "self" { cast_me(&mut b)?; } else { after(&mut b, ev)?; }
    // `remanded`: the spell never resolves, but goes back to its owner's hand.
    if how == "remanded" {
        let what = Selector::ExactObjects(vec![b.src]);
        if ev != "self" || !b.g.stack.iter().any(|i| matches!(i, StackItem::Spell { card, .. } if card.id == b.src)) { return None; }
        let e = b.g.resolve_effect(&Effect::MoveSpellToZone { what, zone: crabomination::effect::CounteredSpellZone::OwnerHand }, &EffectContext::for_spell(b.seat[1], None, 0, 0)).ok()?;
        b.g.dispatch_triggers_for_events(&e);
    }
    if !drain(&mut b.g) || b.g.is_game_over() { return None; }
    let ids: Vec<CardId> = b.g.battlefield.iter().chain(b.g.exile.iter()).chain(b.g.players.iter().flat_map(|p| p.graveyard.iter())).filter(|c| !c.is_token).map(|c| c.id).collect();
    for &id in &ids {
        upon(&mut b.g, b.me, id, Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) });
    }
    let mut rows = vec![];
    if how != "reentered" {
        // The entry stamps are written anew as it enters; what it did this turn is last known information until then.
        let but = ["known_to", "hand_evidence", "summoning_sick", "live_def", "base_def", "battlefield_timestamp", "entered_turn", "entered_by_cast", "attacked_this_turn", "attacked_own_turn",
            "times_attacked_this_turn", "attacked_players", "tapped_this_turn", "tapped_again_this_turn", "blocked_this_turn", "tapped_at_turn_start", "attacked_last_turn"];
        for c in b.g.players.iter().flat_map(|p| p.hand.iter()).filter(|c| !c.is_token) {
            rows.extend(leftovers(c, &CardInstance::new(c.id, c.definition.arc(), c.owner), &but));
        }
    } else {
        let but = ["id", "battlefield_timestamp", "known_to", "hand_evidence", "live_def", "base_def"];
        // Nothing to hear, choose or replace an entry but the card itself.
        for id in ids {
            let Some((seat, card)) = b.g.players.iter().enumerate().find_map(|(s, p)| p.hand.iter().find(|c| c.id == id).map(|c| (s, CardDefinition::clone(&c.definition)))) else { continue };
            if !card.is_permanent() || card.is_aura() { continue; }
            let run = |g: &GameState, id: CardId| { let mut g = g.clone(); g.decider = Box::new(Yes); put(&mut g, seat, id)?; g.battlefield_find(id).cloned() };
            let mut g = b.g.clone();
            let other = g.add_card_to_hand(seat, card);
            if let (Some(back), Some(new)) = (run(&b.g, id), run(&g, other)) { rows.extend(leftovers(&back, &new, &but)); }
        }
    }
    rows.sort();
    rows.dedup();
    (!rows.is_empty()).then_some(rows)
}

/// The paths in `v` whose name says they are of the turn (or the combat), holding something.
fn of_the_turn(path: &str, v: &serde_json::Value, ends: &[&str], out: &mut Vec<String>) {
    use serde_json::Value as V;
    let empty = |v: &V| match v {
        V::Null => true,
        V::Bool(b) => !b,
        V::Number(n) => n.as_i64() == Some(0) || n.as_f64() == Some(0.0),
        V::String(s) => s.is_empty(),
        V::Array(a) => a.iter().all(|x| matches!(x, V::Null | V::Bool(false)) || x.as_i64() == Some(0)),
        V::Object(o) => o.is_empty(),
    };
    match v {
        V::Object(o) => for (k, v) in o {
            if k == "definition" || k.ends_with("_def") || k == "effect" { continue; }
            if ends.iter().any(|e| k.contains(e)) { if !empty(v) { out.push(format!("{path}.{k}")); } }
            else { of_the_turn(&format!("{path}.{k}"), v, ends, out); }
        },
        V::Array(a) => for v in a { of_the_turn(path, v, ends, out); },
        _ => {}
    }
}

/// Tallies of a seat's own last turn, and scratch the next resolution clears.
const KEPT: [&str; 3] = [".players.spells_cast_this_turn", ".players.attacked_players_this_turn", "_this_resolution"];

/// CR 514.2: what is kept "this turn" is gone as the next one begins; every field of the game that says so in its name is empty in the
/// next upkeep, but for those a plain creature's turn leaves too.
pub fn newday(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |def: &CardDefinition| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if ev == "self" { cast_me(&mut b)?; } else { after(&mut b, ev)?; }
        if !drain(&mut b.g) || b.g.is_game_over() { return None; }
        let was = b.g.turn_number;
        for _ in 0..80 { if b.g.turn_number > was && b.g.step == TurnStep::Upkeep { break; } pass(&mut b.g)?; }
        let mut out = vec![];
        of_the_turn("", &serde_json::to_value(&b.g).ok()?, &["_this_turn", "_eot", "_this_combat", "_this_resolution"], &mut out);
        out.sort();
        out.dedup();
        Some(out)
    };
    static PLAIN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let plain = PLAIN.get_or_init(|| {
        let mut b = with(&catalog::grizzly_bears(), "upkeep");
        let was = b.g.turn_number;
        for _ in 0..80 { if b.g.turn_number > was && b.g.step == TurnStep::Upkeep { break; } let _ = pass(&mut b.g); }
        let mut out = vec![];
        of_the_turn("", &serde_json::to_value(&b.g).expect("it saves"), &["_this_turn", "_eot", "_this_combat", "_this_resolution"], &mut out);
        if std::env::var_os("DBG").is_some() { eprintln!("plain: {out:?}"); }
        out
    });
    let rows: Vec<String> = run(def)?.into_iter().filter(|r| !plain.contains(r) && !KEPT.iter().any(|k| r.ends_with(k))).collect();
    (!rows.is_empty()).then_some(rows)
}
