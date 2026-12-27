//! `meta_sweep ways`: the same thing done another way, as a cost, by a state-based action, out of another zone, is heard all the same
//! (CR 118.12, 603.2e, 704.3). `EV=life:cost`: one of them alone.

use super::*;
use crabomination::card::{ActivatedAbility, CardType, SelectionRequirement as R, Supertype};
use crabomination::effect::{Duration, PlayerRef, Value, ZoneDest};

/// What is done, and the ways to do it; the first is what the others are held to.
const WAYS: &[(&str, &[&str])] = &[
    ("sacrifice", &["effect", "cost"]),
    ("discard", &["effect", "cost"]),
    ("life", &["effect", "cost", "damage", "drain"]),
    ("tap", &["effect", "cost"]),
    ("bounce", &["effect", "cost"]),
    ("mill", &["effect", "cost"]),
    ("exhume", &["effect", "cost"]),
    ("counter", &["effect", "proliferate"]),
    ("die", &["destroy", "wither", "damage", "sacrifice", "legend", "cost"]),
    ("enter", &["hand", "graveyard", "library", "exile", "token", "cast"]),
    ("land", &["play", "hand", "graveyard", "library"]),
];

/// `thing:way` and `o-thing:way` for every way but the first.
pub fn events() -> Vec<&'static str> {
    let all = WAYS.iter().flat_map(|(thing, ways)| ways[1..].iter().flat_map(move |w| [format!("{thing}:{w}"), format!("o-{thing}:{w}")]));
    all.map(|s| &*s.leak()).collect()
}

fn altar(effect: Effect, cost: &str) -> CardDefinition {
    let wurm = || R::HasName("Craw Wurm".into());
    let mut a = ActivatedAbility { effect, ..Default::default() };
    match cost {
        "sacrifice" => a.sac_other_filter = Some((wurm(), 1)),
        "discard" => a.discard_cost = Some((wurm(), 1)),
        "life" => a.life_cost = 2,
        "tap" => a.tap_other_filter = Some(wurm()),
        "bounce" => a.return_permanent_cost = Some((wurm(), 1)),
        "mill" => a.mill_cost = 1,
        "exhume" => a.exile_other_filter = Some((wurm(), 1)),
        _ => {}
    }
    CardDefinition { name: "Altar", card_types: vec![CardType::Artifact], activated_abilities: vec![a], ..Default::default() }
}

/// `seat` does `thing` in this `way`, and what it set off waits on the stack.
fn act(b: &mut Board, seat: usize, thing: &str, way: &str) -> Option<Vec<CardId>> {
    let g = &mut b.g;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    let wurm: Card = if thing == "land" { catalog::mountain } else { catalog::craw_wurm };
    let mut ids = vec![];
    let mine = |g: &mut GameState, d: Card| { let id = g.add_card_to_battlefield(seat, d()); g.clear_sickness(id); id };
    let c = match thing {
        "sacrifice" | "tap" | "bounce" | "counter" | "die" => mine(g, wurm),
        "discard" => { g.players[seat].hand.clear(); g.add_card_to_hand(seat, wurm()) }
        "exhume" => g.add_card_to_graveyard(seat, wurm()),
        "mill" => CardId(0),
        "enter" | "land" => {
            // One in each zone in every run, so that only the one that moves differs.
            let hand = g.add_card_to_hand(seat, wurm());
            let gy = g.add_card_to_graveyard(seat, wurm());
            let lib = g.add_card_to_library(seat, wurm());
            let ex = g.add_card_to_hand(seat, wurm());
            upon(g, seat, ex, Effect::Exile { what: Selector::Target(0) });
            ids.extend([hand, gy, lib, ex]);
            match way { "graveyard" => gy, "library" => lib, "exile" => ex, _ => hand }
        }
        _ => CardId(0),
    };
    ids.push(c);
    let it = || Selector::ExactObjects(vec![c]);
    let you = || Selector::Player(PlayerRef::You);
    if thing == "counter" { g.battlefield_find_mut(c)?.add_counters(CounterType::PlusOnePlusOne, 1); }
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    let effect = match (thing, way) {
        (_, "cost") if thing != "die" => Effect::Noop,
        ("die", "cost") => Effect::Noop,
        ("sacrifice", _) | ("die", "sacrifice") => Effect::SacrificeSelected { what: it() },
        ("discard", _) => Effect::Discard { who: you(), amount: Value::ONE, random: false },
        ("life", "effect") => Effect::LoseLife { who: you(), amount: Value::Const(2) },
        ("life", "damage") => Effect::DealDamage { to: you(), amount: Value::Const(2) },
        ("life", "drain") => Effect::Drain { from: you(), to: Selector::None, amount: Value::Const(2) },
        ("tap", _) => Effect::Tap { what: it() },
        ("bounce", _) => Effect::Move { what: it(), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        ("mill", _) => Effect::Mill { who: you(), amount: Value::ONE },
        ("exhume", _) => Effect::Exile { what: it() },
        ("counter", "effect") => Effect::AddCounter { what: it(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
        ("counter", _) => Effect::Proliferate,
        ("die", "destroy") => Effect::Destroy { what: it() },
        ("die", "wither") => Effect::PumpPT { what: it(), power: Value::ZERO, toughness: Value::Const(-60), duration: Duration::EndOfTurn },
        ("die", "damage") => Effect::DealDamage { to: it(), amount: Value::Const(60) },
        ("die", "legend") => {
            g.battlefield_find_mut(c)?.definition_make_mut().supertypes.push(Supertype::Legendary);
            let twin = mine(g, wurm);
            g.battlefield_find_mut(twin)?.definition_make_mut().supertypes.push(Supertype::Legendary);
            ids.push(twin);
            Effect::Noop
        }
        ("enter", "token") => crabomination::effect::shortcut::token_copy_of(PlayerRef::You, Value::ONE, it()),
        ("enter", "cast") => {
            for k in crabomination::mana::Color::ALL { g.players[seat].mana_pool.add(k, 8); }
            g.perform_action(GameAction::CastSpell { card_id: c, target: None, additional_targets: vec![], mode: None, x_value: None }).ok()?;
            let had = g.battlefield.len();
            for _ in 0..12 { if g.battlefield.len() > had { break; } pass(g)?; }
            g.players[seat].mana_pool = Default::default();
            return Some(ids);
        }
        ("land", "play") => { g.perform_action(GameAction::PlayLand(c)).ok()?; return Some(ids); }
        ("enter" | "land", _) => Effect::Move { what: it(), to },
        _ => return None,
    };
    // As people do it: an ability, whose effect or cost it is.
    let cost = if way == "cost" { if thing == "die" { "sacrifice" } else { thing } } else { "" };
    let a = g.add_card_to_battlefield(seat, altar(effect, cost));
    ids.push(a);
    g.perform_action(GameAction::ActivateAbility { card_id: a, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).ok()?;
    Some(ids)
}

pub fn ways(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let (thing, way) = ev.trim_start_matches("o-").split_once(':')?;
    let first = WAYS.iter().find(|(t, _)| *t == thing)?.1[0];
    let run = |way: &str| {
        let mut b = with(def, thing);
        let seat = if ev.starts_with("o-") { b.seat[1] } else { b.me };
        let ids = act(&mut b, seat, thing, way)?;
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = digest(&b.g, &b.seat, &[ids.clone(), vec![b.src]].concat());
        out.retain(|l| !l.contains(" Craw Wurm") && !(thing == "mill" && (l.contains(" lib ") || l.contains(" gy "))));
        out.push(portrait(&b.g, b.src));
        Some(out)
    };
    match (run(first), run(way)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { first } else { way })]),
    }
}
