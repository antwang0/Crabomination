//! `meta_sweep`'s relations under a rule of the table: a permanent says what can't
//! happen, or happens twice, and no card gets round it. No text is needed, a row
//! is an arm that skipped the door.

use super::*;
use crabomination::card::{CardType, StaticAbility, StaticEffect};
use std::collections::HashSet;

fn carrier(statics: Vec<StaticEffect>) -> CardDefinition {
    CardDefinition {
        name: "Carrier",
        card_types: vec![CardType::Enchantment],
        static_abilities: statics.into_iter().map(|effect| StaticAbility { description: "", effect }).collect(),
        ..Default::default()
    }
}

/// The locks of `how`, each with the seat that has it.
fn locks(how: &str) -> Vec<(usize, CardDefinition)> {
    let each = |f: fn() -> CardDefinition| (0..N).map(|s| (s, f())).collect::<Vec<_>>();
    match how {
        "nogain" => vec![(3, catalog::leyline_of_punishment())],
        "nolife" => each(catalog::platinum_emperion),
        "nocounter" => vec![(3, catalog::solemnity())],
        "nodraw" => vec![(3, carrier(vec![StaticEffect::PlayersCantDraw]))],
        "onedraw" => vec![(3, catalog::spirit_of_the_labyrinth())],
        "nograve" => vec![(3, catalog::rest_in_peace())],
        "caged" => vec![(3, catalog::grafdiggers_cage())],
        "uncast" => vec![(3, catalog::containment_priest())],
        "alltapped" => vec![(3, catalog::orb_of_dreams())],
        "nosearch" => vec![(3, carrier(vec![StaticEffect::PlayersCantSearchLibraries]))],
        "onespell" => vec![(3, catalog::eidolon_of_rhetoric())],
        "myturn" => vec![(1, catalog::grand_abolisher())],
        "nodamage" => {
            let one = || carrier(vec![StaticEffect::PreventAllDamageToController, StaticEffect::PreventAllDamageToCreatures]);
            (0..N).map(|s| (s, one())).collect()
        }
        "twotokens" => vec![(0, catalog::anointed_procession())],
        "twocounters" => vec![(0, catalog::doubling_season())],
        "twodamage" => vec![(3, catalog::furnace_of_rath())],
        "twolife" => vec![(0, catalog::boon_reflection())],
        "nosac" => (1..N).map(|s| (s, catalog::sigarda_host_of_herons())).collect(),
        "nodiscard" => (1..N).map(|s| (s, carrier(vec![StaticEffect::OpponentsCantMakeYouDiscard]))).collect(),
        "notheft" => {
            let mine = || StaticEffect::OthersCantGainControlOfYour { filter: crabomination::card::SelectionRequirement::Any };
            (1..N).map(|s| (s, carrier(vec![mine()]))).collect()
        }
        "noland" => vec![(3, carrier(vec![StaticEffect::LandsCantEnterTheBattlefield]))],
        "fromhand" => vec![(1, catalog::drannith_magistrate())],
        "attime" => vec![(1, catalog::teferi_time_raveler())],
        "hushed" => vec![(3, catalog::torpor_orb())],
        "agent" => vec![(1, catalog::opposition_agent())],
        "hexed" => (1..N).flat_map(|s| [(s, catalog::leyline_of_sanctity()), (s, catalog::privileged_position())]).collect(),
        "taxed" => vec![(3, catalog::sphere_of_resistance())],
        "humbled" => vec![(3, catalog::dress_down())],
        "angels" => vec![(0, catalog::divine_visitation())],
        "factory" => vec![(0, catalog::academy_manufactor())],
        "endless" => each(catalog::platinum_angel),
        "lasting" => each(catalog::avacyn_angel_of_hope),
        _ => vec![],
    }
}

pub const MODES: [&str; 35] = [
    "nogain", "nolife", "nocounter", "nodraw", "onedraw", "nograve", "caged", "uncast", "alltapped", "nosearch", "onespell", "myturn", "nodamage",
    "twotokens", "twocounters", "twodamage", "twolife", "nosac", "lasting", "nodiscard",
    "notheft", "nountap", "noland", "fromhand", "attime", "hushed", "endless",
    "taxed", "humbled", "angels", "factory",
    "agent", "hexed", "barren", "ghosts",
];

/// `def` and `how`'s locks in play, before and after `ev`.
fn played(def: &CardDefinition, ev: &str, how: &str) -> Option<(GameState, Board)> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let mut held = vec![];
    for (l, lock) in locks(how) {
        let seat = b.seat[l];
        let id = b.g.add_card_to_battlefield(seat, lock);
        b.g.clear_sickness(id);
        held.push((id, b.g.battlefield_find(id)?.definition.name, seat));
    }
    b.g.check_state_based_actions();
    if how == "nograve" {
        for p in &mut b.g.players { p.graveyard.clear(); }
    }
    if how == "nountap" {
        let tap: Vec<CardId> = b.g.battlefield.iter().filter(|c| !c.definition.is_land() && c.id != b.src).map(|c| c.id).collect();
        for id in tap {
            b.g.battlefield_find_mut(id)?.tapped = true;
            // The lock is per object: one that remembers each.
            let lock = carrier(vec![StaticEffect::CantBecomeUntapped { applies_to: Selector::ChosenPermanentOfSource }]);
            let pin = b.g.add_card_to_battlefield(b.seat[3], lock);
            b.g.battlefield_find_mut(pin)?.chosen_permanent = Some(id);
            held.push((pin, "Carrier", b.seat[3]));
        }
    }
    if how == "barren" {
        // Nobody has anything but the card, a library card and lands to pay with.
        for p in &mut b.g.players {
            p.hand.retain(|c| c.id == b.src);
            p.graveyard.clear();
            p.library.truncate(1);
        }
        let (src, me) = (b.src, b.seat[0]);
        b.g.battlefield.retain(|c| c.id == src || (c.controller == me && (c.definition.is_land() || c.definition.name == "Grizzly Bears")));
    }
    if how == "ghosts" {
        let away: Vec<CardId> = b.g.battlefield.iter().filter(|c| c.controller != b.seat[0]).map(|c| c.id).collect();
        let what = Selector::ExactObjects(away);
        b.g.resolve_effect(&Effect::PhaseOut { what, until_source_leaves: false }, &EffectContext::for_spell(b.seat[3], None, 0, 0)).ok()?;
    }
    let before = b.g.clone();
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    if how == "taxed" {
        // Not a mana to its name: a spell "without paying its mana cost" still owes the {1}.
        for p in &mut b.g.players { p.mana_pool.empty(); }
        let lands: Vec<CardId> = b.g.battlefield.iter().filter(|c| c.id != b.src).map(|c| c.id).collect();
        for id in lands { b.g.battlefield_find_mut(id)?.tapped = true; }
    }
    if how == "humbled" {
        let mute = |id: CardId| b.g.computed_permanent(id).is_some_and(|c| c.lost_all_abilities);
        return b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if mute(*source))).then_some((before, b));
    }
    if how == "hushed" {
        // What a creature's entry triggered is on the stack, or isn't.
        let creature = if ev == "etb" { b.src } else { b.g.battlefield.iter().map(|c| c.id).max()? };
        if !matches!(ev, "etb" | "enter" | "o-enter") || !b.g.computed_permanent(creature)?.card_types().contains(&CardType::Creature) { return None; }
        return b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { .. })).then_some((before, b));
    }
    if how == "hexed" {
        let seen = aimed_across(&b);
        return (!seen.is_empty()).then_some((before, b));
    }
    let settled = drain(&mut b.g);
    if how == "barren" { return (!settled && !b.g.is_game_over()).then_some((before, b)); }
    if !settled { return None; }
    // A lock that left, changed sides or was made something else holds no more.
    let holds = |(id, name, seat): &(CardId, &str, usize)| {
        b.g.battlefield_find(*id).is_some_and(|c| c.definition.name == *name && c.controller == *seat)
            && !b.g.computed_permanent(*id).is_some_and(|c| c.lost_all_abilities)
    };
    if (b.g.is_game_over() && how != "endless") || !held.iter().all(holds) { return None; }
    Some((before, b))
}

/// What of another player's an item of seat 0's on the stack is aimed at, all of it hexproof.
fn aimed_across(b: &Board) -> Vec<String> {
    let me = b.seat[0];
    let mut out = vec![];
    for i in b.g.stack.iter() {
        let (who, ts): (usize, Vec<&Target>) = match i {
            StackItem::Spell { caster, target, additional_targets, .. } => (*caster, target.iter().chain(additional_targets).collect()),
            StackItem::Trigger { controller, target, additional_targets, .. } => (*controller, target.iter().chain(additional_targets).collect()),
        };
        if who != me { continue; }
        for t in ts {
            match t {
                Target::Player(s) if *s != me => out.push(format!("aims at p{}", b.seat.iter().position(|x| x == s).unwrap_or(9))),
                Target::Permanent(id) => out.extend(
                    b.g.battlefield_find(*id)
                        .filter(|c| c.controller != me && c.definition.name != "Privileged Position")
                        .map(|c| format!("aims at {}", c.definition.name)),
                ),
                _ => {}
            }
        }
    }
    out
}

/// Cards by zone: a seat's own pile, by what `f` names.
fn ids<'a>(it: impl Iterator<Item = &'a crabomination::card::CardInstance>) -> HashSet<CardId> { it.map(|c| c.id).collect() }

pub fn locked(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    if how.starts_with("two") { return doubled(def, ev, how); }
    let (was, b) = played(def, ev, how)?;
    let (g, seat) = (&b.g, &b.seat);
    let mut out = vec![];
    let old_bf = ids(was.battlefield.iter());
    let old_lib: HashSet<CardId> = was.players.iter().flat_map(|p| p.library.iter()).map(|c| c.id).collect();
    let old_gy: HashSet<CardId> = was.players.iter().flat_map(|p| p.graveyard.iter()).map(|c| c.id).collect();
    let old_hand: HashSet<CardId> = was.players.iter().flat_map(|p| p.hand.iter()).map(|c| c.id).collect();
    let new = || g.battlefield.iter().filter(|c| !old_bf.contains(&c.id));
    for (l, &s) in seat.iter().enumerate() {
        let (p, q) = (&was.players[s], &g.players[s]);
        match how {
            "nogain" if q.life > p.life => out.push(format!("p{l} life {} => {}", p.life, q.life)),
            "nolife" if q.life != p.life => out.push(format!("p{l} life {} => {}", p.life, q.life)),
            "nodamage" if q.life < p.life => out.push(format!("p{l} life {} => {}", p.life, q.life)),
            "nocounter" => {
                let c = |p: &crabomination::player::Player| format!("poison {} energy {} exp {} rad {}", p.poison_counters, p.energy, p.experience, p.rad_counters);
                if c(p) != c(q) { out.push(format!("p{l} {} => {}", c(p), c(q))); }
            }
            "nograve" => out.extend(q.graveyard.iter().map(|c| format!("p{l} graveyard {}", c.definition.name))),
            "nodiscard" if l > 0 => out.extend(q.graveyard.iter().filter(|c| p.hand.iter().any(|h| h.id == c.id)).map(|c| format!("p{l} discarded {}", c.definition.name))),
            // Opposition Agent: what a search finds is p1's, in exile.
            "agent" if l == 0 => out.extend(q.hand.iter().chain(q.graveyard.iter()).filter(|c| old_lib.contains(&c.id)).map(|c| format!("p0 found {}", c.definition.name))),
            "nodraw" | "nosearch" => out.extend(q.hand.iter().filter(|c| old_lib.contains(&c.id)).map(|c| format!("p{l} library to hand {}", c.definition.name))),
            "onedraw" => {
                let n = q.hand.iter().filter(|c| old_lib.contains(&c.id)).count();
                if n > 1 { out.push(format!("p{l} {n} cards of the library in hand")); }
            }
            // Whatever seat 0 cast, by where the card was; a copy was nowhere.
            "fromhand" if l == 0 => out.extend(q.spell_ids_cast_this_turn.iter().filter(|id| {
                !p.spell_ids_cast_this_turn.contains(id) && !old_hand.contains(id) && **id != b.src && ev != "cast"
            }).map(|id| format!("p0 cast {} from elsewhere", g.find_card_anywhere(*id).map_or("a copy", |c| c.definition.name)))),
            // Teferi's ruling: nothing is cast while something else resolves.
            "attime" if l == 0 && !ev.contains("cast") => {
                let n = q.spells_cast_this_turn.saturating_sub(p.spells_cast_this_turn);
                if n > u32::from(ev == "self") { out.push(format!("p0 cast {n}")); }
            }
            "taxed" if l == 0 => {
                let n = q.spells_cast_this_turn.saturating_sub(p.spells_cast_this_turn);
                if n > u32::from(ev == "self" || ev.contains("cast")) { out.push(format!("p0 cast {n}")); }
            }
            "onespell" | "myturn" => {
                let n = q.spells_cast_this_turn;
                if (how == "onespell" && n > 1) || (how == "myturn" && l != 1 && n > 0 && g.active_player_idx == seat[1]) { out.push(format!("p{l} cast {n}")); }
            }
            _ => {}
        }
    }
    match how {
        "angels" => out.extend(new().filter(|c| {
            c.is_token && c.controller == seat[0] && c.definition.name != "Angel" && c.definition.is_creature()
        }).map(|c| format!("token {}", c.definition.name))),
        "factory" => {
            let n = |name: &str| new().filter(|c| c.is_token && c.controller == seat[0] && c.definition.name == name).count();
            let made = ["Clue", "Food", "Treasure"].map(n);
            if made[0] != made[1] || made[1] != made[2] { out.push(format!("Clue, Food, Treasure {made:?}")); }
        }
        "hushed" | "humbled" => out.extend(g.stack.iter().filter_map(|i| match i {
            StackItem::Trigger { source, .. } => Some(format!("trigger of {}", g.find_card_anywhere(*source).map_or("?", |c| c.definition.name))),
            _ => None,
        })),
        "endless" if g.is_game_over() => out.push(format!("over: {:?}", g.game_over)),
        "nocounter" => {
            for c in g.battlefield.iter().filter(|c| !c.definition.is_planeswalker()) {
                let then = was.battlefield_find(c.id).map_or(0, |o| o.counters.iter().map(|(_, n)| *n).sum::<u32>());
                let now: u32 = c.counters.iter().map(|(_, n)| *n).sum();
                if now > then { out.push(format!("{} {:?}", c.definition.name, c.counters)); }
            }
        }
        "barren" => out.push(format!("never settles, {} on the stack", g.stack.len())),
        // CR 702.26b — treated as though they don't exist, until their controller untaps.
        "ghosts" => out.extend(was.phased_out.iter().filter_map(|o| {
            let c = g.phased_out.iter().find(|c| c.id == o.id)?;
            let line = |c: &crabomination::card::CardInstance| format!("p{} {:?} d{} t{}", c.controller, c.counters, c.damage, c.tapped as u8);
            (line(o) != line(c)).then(|| format!("{} {} => {}", o.definition.name, line(o), line(c)))
        })),
        "hexed" => out.extend(aimed_across(&b)),
        "agent" => out.extend(new().filter(|c| old_lib.contains(&c.id) && c.controller == seat[0]).map(|c| format!("p0 found {}", c.definition.name))),
        "nosearch" => out.extend(new().filter(|c| old_lib.contains(&c.id)).map(|c| format!("library to battlefield {}", c.definition.name))),
        "notheft" => out.extend(was.battlefield.iter().filter_map(|o| {
            let c = g.battlefield_find(o.id)?;
            (o.controller != seat[0] && c.controller != o.controller).then(|| format!("{} changed sides", c.definition.name))
        })),
        "nountap" => out.extend(was.battlefield.iter().filter(|o| o.tapped && g.battlefield_find(o.id).is_some_and(|c| !c.tapped)).map(|o| format!("{} untapped", o.definition.name))),
        "noland" => out.extend(new().filter(|c| c.definition.is_land()).map(|c| format!("entered {}", c.definition.name))),
        "caged" => out.extend(new().filter(|c| (old_lib.contains(&c.id) || old_gy.contains(&c.id)) && c.definition.is_creature()).map(|c| format!("entered {}", c.definition.name))),
        "uncast" => out.extend(new().filter(|c| !c.is_token && c.definition.is_creature() && c.id != b.src).map(|c| format!("entered {}", c.definition.name))),
        "alltapped" => out.extend(new().filter(|c| !c.tapped).map(|c| format!("untapped {}", c.definition.name))),
        "nosac" | "lasting" => {
            for (l, &s) in seat.iter().enumerate() {
                if how == "nosac" && l == 0 { continue; }
                out.extend(g.players[s].graveyard.iter().filter(|c| old_bf.contains(&c.id)).map(|c| format!("p{l} lost {}", c.definition.name)));
            }
        }
        "nodamage" => out.extend(g.battlefield.iter().filter(|c| c.damage > 0).map(|c| format!("{} damage {}", c.definition.name, c.damage))),
        _ => {}
    }
    (!out.is_empty()).then_some(out)
}

/// What there is of the thing `how` doubles, by who or what has it.
fn tally(g: &GameState, seat: &[usize], how: &str) -> Vec<(String, i64)> {
    let mut v: Vec<(String, i64)> = vec![];
    let mut add = |k: String, n: i64| match v.iter_mut().find(|(a, _)| *a == k) { Some((_, m)) => *m += n, None => v.push((k, n)) };
    match how {
        "twolife" => add("p0 life".into(), g.players[seat[0]].life as i64),
        "twodamage" => for (l, &s) in seat.iter().enumerate() { add(format!("p{l} life"), g.players[s].life as i64); },
        "twotokens" => for c in g.battlefield.iter().filter(|c| c.is_token && c.controller == seat[0]) { add(c.definition.name.into(), 1); },
        _ => for c in g.battlefield.iter().filter(|c| c.controller == seat[0]) {
            for (k, n) in c.counters.iter() { add(format!("{} {k:?}", c.definition.name), *n as i64); }
        },
    }
    v
}

/// What changed, with the doubler in play and without: a row is a change that isn't twice itself.
fn doubled(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    let (a0, a) = played(def, ev, "")?;
    let (b0, b) = played(def, ev, how)?;
    let delta = |was: &GameState, is: &Board| {
        let then = tally(was, &is.seat, how);
        let mut now = tally(&is.g, &is.seat, how);
        for (k, n) in then { match now.iter_mut().find(|(a, _)| *a == k) { Some((_, m)) => *m -= n, None => now.push((k, -n)) } }
        now.retain(|x| x.1 != 0);
        now
    };
    let (one, two) = (delta(&a0, &a), delta(&b0, &b));
    let mut out = vec![];
    let sign = if how == "twodamage" { -1 } else { 1 };
    for (k, n) in one.iter().filter(|x| x.1 * sign > 0) {
        let m = two.iter().find(|x| x.0 == *k).map_or(0, |x| x.1);
        if m != 2 * n { out.push(format!("{k}: {n} => {m}")); }
    }
    out.sort();
    (!out.is_empty()).then_some(out)
}

/// `denied`, `LOCK=nodamage`: what a card did all the same where the lock stopped a part of it: "for each creature sacrificed this
/// way", "you gain life equal to the damage dealt". Every row is to be read beside the text.
pub fn denied(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let how = std::env::var("LOCK").unwrap_or_else(|_| "nodamage".into());
    let (_, free) = played(def, ev, "")?;
    let (before, held) = played(def, ev, &how)?;
    let names: Vec<&str> = locks(&how).iter().map(|l| l.1.name).collect();
    let skip: Vec<CardId> = before.battlefield.iter().filter(|c| names.contains(&c.definition.name)).map(|c| c.id).chain([held.src]).collect();
    // The lock made a difference, and something happened.
    diff(digest(&free.g, &free.seat, &skip), digest(&held.g, &held.seat, &skip))?;
    let quiet = |v: Vec<String>| v.into_iter().map(|l| l.split(" mana ").next().unwrap_or_default().to_string()).collect();
    diff(quiet(digest(&before, &held.seat, &skip)), quiet(digest(&held.g, &held.seat, &skip)))
}
