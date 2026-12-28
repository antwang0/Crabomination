//! `meta_sweep shifted`: to a card that names a creature type, a changeling is one (CR 702.73a).
//! `meta_sweep deeds`: what each event changes, for `scripts/audit_same_text.py`.
//! `meta_sweep animated`: an artifact that became a creature is one, as if printed so (CR 205.1b).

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

/// `meta_sweep deeds`: what `ev` changed, the card's own name, size, cost and evergreen keywords taken off it, for
/// `scripts/audit_same_text.py`: two cards that print one ability do one thing.
pub fn deeds(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    use crabomination::card::Keyword as K;
    let mut d = def.clone();
    d.name = "Itself";
    d.cost = crabomination::mana::cost(&[crabomination::mana::generic(3)]);
    if d.is_creature() { (d.power, d.toughness) = (3, 3); }
    d.keywords.retain(|k| !matches!(k, K::Flying | K::Reach | K::Menace | K::Haste | K::Vigilance | K::FirstStrike | K::DoubleStrike | K::Trample
        | K::Deathtouch | K::Lifelink | K::Defender | K::Flash | K::Indestructible | K::Hexproof | K::Shroud | K::Fear | K::Intimidate | K::Shadow));
    let mut b = with(&d, if ev == "self" { "etb" } else { ev });
    let was = digest(&b.g, &b.seat, &[]);
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    if !drain(&mut b.g) { return None; }
    Some(diff(was, digest(&b.g, &b.seat, &[])).unwrap_or_else(|| vec!["nothing".into()]))
}

/// Every Bears and Angel in play a Vehicle that is a creature (or, not `awake`, isn't): printed so, or since become so.
fn moved(def: &CardDefinition, ev: &str, printed: bool, awake: bool) -> Option<Vec<String>> {
    use crabomination::card::CardType;
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let src = b.src;
    let ids: Vec<(CardId, usize)> = b.g.battlefield.iter()
        .filter(|c| c.id != src && matches!(c.definition.name, "Grizzly Bears" | "Serra Angel"))
        .map(|c| (c.id, c.controller))
        .collect();
    for (id, seat) in ids {
        let d = b.g.battlefield_find_mut(id)?.definition_make_mut();
        d.card_types = if printed == awake { vec![CardType::Artifact, CardType::Creature] } else { vec![CardType::Artifact] };
        // A Vehicle prints a size, and its own once it is a creature (CR 208.3).
        d.subtypes.artifact_subtypes = vec![crabomination::card::ArtifactSubtype::Vehicle];
        let wake = if printed { Effect::Noop } else if !awake { Effect::LoseCardTypeUntilEot { what: Selector::Target(0), card_type: CardType::Creature } } else { Effect::AnimateAsCreature { what: Selector::Target(0), duration: crabomination::effect::Duration::Permanent } };
        upon(&mut b.g, seat, id, wake);
    }
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    if !drain(&mut b.g) { return None; }
    Some(digest(&b.g, &b.seat, &[]))
}

pub fn animated(def: &CardDefinition, ev: &str, awake: bool) -> Option<Vec<String>> {
    match (moved(def, ev, true, awake), moved(def, ev, false, awake)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "printed" } else { "changed" })]),
    }
}
