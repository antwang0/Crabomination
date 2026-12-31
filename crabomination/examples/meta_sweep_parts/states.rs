//! `meta_sweep`'s relations over what a permanent has been through: turned over, used on
//! an earlier turn, shrunk below nothing.

use super::*;
use crabomination::card::{CardType, SelectionRequirement as R, StaticAbility, StaticEffect};

/// A double-faced permanent that transformed is one printed as its back is (CR 712.8d); `returned`, turned twice, as its front.
pub fn turned(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if !def.is_transforming_dfc() { return None; }
    let mut back = def.back_face.as_deref()?.clone();
    if !back.is_permanent() { return None; }
    // Its mana value is the front's (CR 712.8e).
    back.back_face = None;
    let run = |real: bool| {
        let mut b = with(if real { def } else { &back }, ev);
        let src = b.src;
        b.g.battlefield.retain(|c| c.definition.name != "Bonesplitter");
        if real {
            upon(&mut b.g, b.me, src, Effect::Transform { what: Selector::Target(0) });
            b.g.battlefield_find(src).filter(|c| c.definition.name == back.name)?;
        }
        while !b.g.stack.is_empty() { b.g.stack.remove(0); }
        b.g.clear_sickness(src);
        b.g.battlefield_find_mut(src)?.add_counters(CounterType::PlusOnePlusOne, 1);
        let done = after(&mut b, ev);
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = digest(&b.g, &b.seat, &[src]);
        out.push(portrait(&b.g, src));
        out.push(format!("done {}", done.is_some()));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

fn on_the_stack(g: &GameState, src: CardId) -> usize {
    g.stack.iter().filter(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)).count()
}

/// Passes to the first main phase of seat 0's (`mine`) or the next seat's turn.
fn turn_of(b: &mut Board, mine: bool) -> Option<()> {
    let who = if mine { b.seat[0] } else { b.seat[1] };
    let turn = b.g.turn_number;
    for _ in 0..200 {
        if b.g.turn_number != turn && b.g.active_player_idx == who && b.g.step == TurnStep::PreCombatMain { return drain(&mut b.g).then_some(()); }
        if b.g.is_game_over() { return None; }
        pass(&mut b.g)?;
    }
    None
}

/// What the source did on an earlier turn takes nothing from what it can do on this one: "once each turn", "the first time each turn"
/// (CR 603.2h, 602.5b). `anew`: used on seat 0's turn, and again on its next. `nextday`: again on the next seat's.
pub fn anew(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    let same = how == "anew";
    if ev.starts_with("o-") { return None; }
    let again = if same { ev.to_string() } else { format!("o-{ev}") };
    let run = |used: bool| {
        let mut b = with(def, ev);
        let src = b.src;
        if used {
            // Whatever it did to the board is undone; what is remembered of it isn't.
            let n = { fire(&mut b, ev)?; if ev.starts_with("act") { 1 } else { on_the_stack(&b.g, src) } };
            if n == 0 { return None; }
            if !drain(&mut b.g) { return None; }
            b.g.battlefield_find(src)?;
        }
        turn_of(&mut b, same)?;
        b.g.battlefield_find(src)?;
        b.g.battlefield_find_mut(src)?.tapped = false;
        for p in &mut b.g.players { p.mana_pool = Default::default(); }
        let done = fire(&mut b, &again).is_some();
        Some((done, on_the_stack(&b.g, src)))
    };
    let (fresh, used) = (run(false)?, run(true)?);
    (fresh != used).then(|| vec![format!("fresh {fresh:?}, used {used:?}")])
}

/// Power below 0 counts as 0 in whatever isn't a power (CR 107.1b): every creature's is -5 in one run, 0 in the other.
pub fn minus(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |power: i32| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let effect = StaticEffect::SetBasePowerForMatching { applies_to: Selector::EachPermanent(R::Creature), power };
        // Glorious Anthem and Bonesplitter would lift it.
        b.g.battlefield.retain(|c| !matches!(c.definition.name, "Glorious Anthem" | "Bonesplitter"));
        let lens = CardDefinition { name: "Lens", card_types: vec![CardType::Enchantment], static_abilities: vec![StaticAbility { description: "", effect }], ..Default::default() };
        let lens = b.g.add_card_to_battlefield(b.seat[3], lens);
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        // The sizes in play are the point of departure, not a finding.
        let bare = |l: String| if l.starts_with("bf") { let mut w: Vec<&str> = l.split(' ').collect(); if let Some(i) = w.iter().position(|w| w.contains('/') && w.trim_start_matches('-').starts_with(|c: char| c.is_ascii_digit())) { w.remove(i); } w.join(" ") } else { l };
        Some(digest(&b.g, &b.seat, &[lens]).into_iter().map(bare).collect::<Vec<_>>())
    };
    let sorted = |mut v: Vec<String>| { v.sort(); v };
    diff(sorted(run(0)?), sorted(run(-5)?))
}

/// Seat 0's triggers are countered: they did nothing (CR 701.6a). Held to the same event with a card that prints none of them.
pub fn snuffed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev == "self" || ev == "etb" || ev.starts_with("act") { return None; }
    let run = |def: &CardDefinition| {
        let mut b = with(def, ev);
        fire(&mut b, ev)?;
        let (n, src) = (on_the_stack(&b.g, b.src), b.src);
        while let Some(i) = b.g.stack.iter().position(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)) { b.g.stack.remove(i); }
        drain(&mut b.g).then_some((n, b))
    };
    let mut mute = def.clone();
    mute.triggered_abilities.clear();
    let (n, held) = run(def)?;
    if n == 0 { return None; }
    diff(seen_all(&run(&mute)?.1), seen_all(&held))
}

fn seen_all(b: &Board) -> Vec<String> {
    let mut out = digest(&b.g, &b.seat, &[]);
    out.push(portrait(&b.g, b.src));
    out
}

/// Every way to activate an ability of `src` there is, with what a helper creature can do for it.
fn activations(g: &GameState, me: usize, src: CardId, def: &CardDefinition) -> Vec<(String, GameAction)> {
    let mut out = vec![];
    for (i, a) in def.activated_abilities.iter().enumerate() {
        let (target, additional_targets) = g.auto_targets_for_effect_all_slots_sourced(&a.effect, me, None, Some(src));
        let mana = if format!("{:?}", a.effect).contains("Mana") { "mana " } else { "" };
        out.push((format!("{mana}ability {i}"), GameAction::ActivateAbility { card_id: src, ability_index: i, target, additional_targets, x_value: Some(1), mode: None }));
    }
    for (i, a) in def.loyalty_abilities.iter().enumerate() {
        let (target, _) = g.auto_targets_for_effect_all_slots_sourced(&a.effect, me, None, Some(src));
        out.push((format!("loyalty {i}"), GameAction::ActivateLoyaltyAbility { card_id: src, ability_index: i, target, x_value: Some(1) }));
    }
    let mine: Vec<CardId> = g.battlefield.iter().filter(|c| c.controller == me && c.definition.is_creature() && c.id != src).map(|c| c.id).collect();
    let bear = *mine.first().unwrap_or(&src);
    out.push(("equip".into(), GameAction::Equip { equipment: src, target: bear }));
    out.push(("reconfigure".into(), GameAction::Reconfigure { equipment: src, target: Some(bear) }));
    out.push(("crew".into(), GameAction::Crew { vehicle: src, crew_creatures: mine.clone() }));
    out.push(("saddle".into(), GameAction::Saddle { mount: src, creatures: mine }));
    out.push(("cycle".into(), GameAction::Cycle { card_id: src, x_value: Some(1) }));
    out.push(("landcycle".into(), GameAction::Landcycle { card_id: src }));
    out.push(("reinforce".into(), GameAction::Reinforce { card_id: src, target: Target::Permanent(bear) }));
    out.push(("discard ability".into(), GameAction::ActivateDiscardAbility { card_id: src }));
    out
}

/// "Activated abilities can't be activated" is for every ability there is, cycling, equip and crew too (CR 602.5a); a row is one that can.
pub fn shut(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    // `upkeep`: in play; `etb`: in the hand; `die`: in the graveyard.
    let mut b = with(def, if ev == "die" { "etb" } else { ev });
    let (me, src) = (b.me, b.src);
    if ev == "die" {
        let i = b.g.players[me].hand.iter().position(|c| c.id == src)?;
        let c = b.g.players[me].hand.remove(i);
        b.g.players[me].graveyard.push(c);
    }
    if ev == "upkeep" { b.g.battlefield_find_mut(src)?.attached_to = None; }
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 9); }
    b.g.players[me].mana_pool.add_colorless(20);
    let ways = activations(&b.g, me, src, def);
    let open: Vec<&(String, GameAction)> = ways.iter().filter(|(_, a)| b.g.clone().perform_action(a.clone()).is_ok()).collect();
    if open.is_empty() { return None; }
    let play = ev == "upkeep";
    let is = |t| def.card_types.contains(&t);
    // The lock, what it is for, and whether mana abilities are let through.
    let locks: [(&str, Card, bool, bool); 9] = [
        ("totem", catalog::cursed_totem, play && is(CardType::Creature), false),
        ("rod", catalog::null_rod, play && is(CardType::Artifact), false),
        ("matrix", catalog::damping_matrix, play && (is(CardType::Artifact) || is(CardType::Creature)), true),
        ("sun", catalog::the_immortal_sun, play && is(CardType::Planeswalker), true),
        ("needle", catalog::pithing_needle, true, true),
        ("revoker", catalog::phyrexian_revoker, !is(CardType::Land), false),
        ("karn", catalog::karn_the_great_creator, play && is(CardType::Artifact), false),
        ("linvala", catalog::linvala_keeper_of_silence, play && is(CardType::Creature), false),
        ("stabilizer", catalog::stabilizer, ev == "etb", true),
    ];
    let mut out = vec![];
    for (name, lock, holds, mana_free) in locks {
        if !holds { continue; }
        let mut g = b.g.clone();
        let lock = lock();
        let id = g.add_card_to_battlefield(b.seat[1], catalog::commander_text(&lock).unwrap_or(lock));
        let c = g.battlefield_find_mut(id)?;
        c.named_card = Some(def.name.into());
        for (what, a) in &open {
            if mana_free && what.starts_with("mana") { continue; }
            if name == "stabilizer" && !what.contains("cycle") { continue; }
            if g.clone().perform_action(a.clone()).is_ok() { out.push(format!("{name}: {what}")); }
        }
    }
    // CR 702.61: a spell with split second lets only mana abilities through.
    let mut g = b.g.clone();
    let shock = g.add_card_to_hand(me, catalog::sudden_shock());
    g.perform_action(GameAction::CastSpell { card_id: shock, target: Some(Target::Player(b.seat[1])), additional_targets: vec![], mode: None, x_value: None }).ok()?;
    for (what, a) in &open {
        if !what.starts_with("mana") && g.clone().perform_action(a.clone()).is_ok() { out.push(format!("split second: {what}")); }
    }
    (!out.is_empty()).then_some(out)
}

/// What activating an ability costs more, or less, is asked of equip, crew, cycling and loyalty too (CR 118.7, 602.2b): with nothing to
/// pay it, a Suppression Field stops what was free; Zirda takes {2} off what costs three or more.
pub fn fees(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "die" { "etb" } else { ev });
    let (me, src) = (b.me, b.src);
    if ev == "die" {
        let i = b.g.players[me].hand.iter().position(|c| c.id == src)?;
        let c = b.g.players[me].hand.remove(i);
        b.g.players[me].graveyard.push(c);
    }
    if ev == "upkeep" { b.g.battlefield_find_mut(src)?.attached_to = None; }
    // Nothing else makes mana.
    b.g.battlefield.retain(|c| c.id == src || c.definition.is_creature());
    let ways: Vec<(String, GameAction)> = activations(&b.g, me, src, def).into_iter().filter(|(n, _)| !n.starts_with("mana")).collect();
    let mut out = vec![];
    let beside = |g: &GameState, lock: CardDefinition, seat: usize| {
        let mut g = g.clone();
        let id = g.add_card_to_battlefield(seat, lock);
        g.clear_sickness(id);
        g
    };
    let field = beside(&b.g, catalog::suppression_field(), b.seat[1]);
    for (what, a) in &ways {
        if b.g.clone().perform_action(a.clone()).is_ok() && field.clone().perform_action(a.clone()).is_ok() { out.push(format!("untaxed: {what}")); }
    }
    let mut rich = b.g.clone();
    for c in crabomination::mana::Color::ALL { rich.players[me].mana_pool.add(c, 9); }
    rich.players[me].mana_pool.add_colorless(20);
    let spent = |g: &GameState, a: &GameAction| {
        let mut g = g.clone();
        let had = g.players[me].mana_pool.total();
        g.perform_action(a.clone()).ok()?;
        had.checked_sub(g.players[me].mana_pool.total())
    };
    // Zirda sets {1} as the least there is.
    let zirda = beside(&rich, catalog::zirda_the_dawnwaker(), me);
    for (what, a) in &ways {
        if let (Some(n), Some(m)) = (spent(&rich, a), spent(&zirda, a)) && n >= 3 && m == n { out.push(format!("undiscounted: {what} {n}")); }
    }
    (!out.is_empty()).then_some(out)
}

/// `tagged`: what the client says an ability of a permanent costs is what it takes, with nothing about, {2} more on it, or {2} less.
pub fn tagged(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    let (me, src) = (b.me, b.src);
    b.g.battlefield_find_mut(src)?.attached_to = None;
    b.g.battlefield.retain(|c| c.id == src || c.definition.is_creature());
    let mut out = vec![];
    for (about, extra) in [("", None), ("under a Suppression Field", Some(catalog::suppression_field())), ("by Zirda", Some(catalog::zirda_the_dawnwaker()))] {
        let mut g = b.g.clone();
        if let Some(d) = extra { g.add_card_to_battlefield(me, d); }
        for c in crabomination::mana::Color::ALL { g.players[me].mana_pool.add(c, 9); }
        g.players[me].mana_pool.add_colorless(20);
        let view = crabomination::server::view::project(&g, me);
        let seen = view.battlefield.iter().find(|c| c.id == src)?;
        for (what, a) in activations(&g, me, src, def) {
            if what.starts_with("mana") { continue; }
            let label = match &a {
                GameAction::ActivateAbility { ability_index, .. } => {
                    let Some(v) = seen.abilities.iter().find(|v| v.index == *ability_index && !v.is_mana) else { continue };
                    v.cost_label.split(", ").next().unwrap_or("").to_string()
                }
                GameAction::Equip { .. } => seen.equip_label.trim_start_matches("Equip ").trim_start_matches("Fortify ").to_string(),
                _ => continue,
            };
            let symbols = label.split(['{', '}']).filter(|t| !t.is_empty());
            let price: u32 = symbols.map(|t| t.parse().unwrap_or(if matches!(t, "W" | "U" | "B" | "R" | "G" | "C" | "S" | "X") || t.contains('/') { 1 } else { 0 })).sum();
            let mut h = g.clone();
            let had = h.players[me].mana_pool.total();
            if h.perform_action(a.clone()).is_err() { continue; }
            let Some(n) = had.checked_sub(h.players[me].mana_pool.total()) else { continue };
            // One for X, which Zirda can take off again.
            if n != price && !(about == "by Zirda" && label.contains('X')) { out.push(format!("{what} [{label}] {about}: takes {n}")); }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `offered`: what the engine takes from a seat, at some target, mode and X, is in what the client offers a person there (CR 601.2, 602.2).
pub fn offered(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "die" { "etb" } else { ev });
    let (me, src) = (b.me, b.src);
    if ev == "die" {
        let i = b.g.players[me].hand.iter().position(|c| c.id == src)?;
        let c = b.g.players[me].hand.remove(i);
        b.g.players[me].graveyard.push(c);
    }
    if ev == "upkeep" { b.g.battlefield_find_mut(src)?.attached_to = None; }
    let p = &mut b.g.players[me];
    for c in crabomination::mana::Color::ALL { p.mana_pool.add(c, 9); }
    p.mana_pool.add_colorless(20);
    (p.wants_ui, p.manual_mana) = (true, true);
    let g = &b.g;
    let mut acts: Vec<(String, GameAction)> = activations(g, me, src, def).into_iter().filter(|(n, _)| !n.starts_with("mana")).collect();
    let modes = |e: &Effect| if let Effect::ChooseMode(m) = e { (0..m.len()).map(Some).chain([None]).collect() } else { vec![None] };
    for x in [None, Some(1), Some(2)] {
        for (i, a) in def.activated_abilities.iter().enumerate().filter(|(_, a)| !format!("{:?}", a.effect).contains("Mana")) {
            for mode in modes(&a.effect) {
                let (target, additional_targets) = g.auto_targets_for_effect_all_slots_sourced(&a.effect, me, mode, Some(src));
                acts.push((format!("ability {i}"), GameAction::ActivateAbility { card_id: src, ability_index: i, target, additional_targets, x_value: x, mode }));
            }
        }
        if ev != "etb" { continue; }
        for mode in modes(&def.effect) {
            let (target, additional_targets) = g.auto_targets_for_effect_all_slots_sourced(&def.effect, me, mode, Some(src));
            acts.push(("cast".into(), GameAction::CastSpell { card_id: src, target, additional_targets, mode, x_value: x }));
        }
    }
    let v = crabomination::server::view::project(g, me);
    let mut out: Vec<String> = vec![];
    for (what, a) in acts {
        let listed = match &a {
            GameAction::ActivateAbility { ability_index, .. } => {
                [&v.activatable_abilities, &v.activatable_graveyard].iter().any(|l| l.contains(&(src, *ability_index))) || v.hand_activatable.contains(&src)
            }
            GameAction::ActivateLoyaltyAbility { ability_index, .. } => v.activatable_loyalty.contains(&(src, *ability_index)),
            _ => v.offers(src, true),
        };
        if listed || out.iter().any(|o| o.starts_with(&what)) { continue; }
        let mut h = g.clone();
        (h.players[me].wants_ui, h.players[me].manual_mana) = (false, false);
        if h.perform_action(a.clone()).is_ok() { out.push(format!("{what}: {}", format!("{a:?}").chars().take(230).collect::<String>())); }
    }
    (!out.is_empty()).then_some(out)
}

/// The permission a card gives, given: a main phase, an empty stack and mana for anything. `None` for a card that gives none.
fn permitted(def: &CardDefinition, ev: &str) -> Option<Board> {
    let said = format!("{def:?}");
    if !["MayPlay", "PlayFrom", "CastFrom", "Flashback", "Harmonize", "LibraryTop", "FromTop", "FromGraveyard", "HandOf", "Playable", "Escape", "Retrace", "Foretell", "Plot"].iter().any(|w| said.contains(w)) {
        return None;
    }
    let mut b = with(def, ev);
    let me = b.me;
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 9); }
    if def.is_instant() || def.is_sorcery() {
        if ev != "etb" { return None; }
        let mode = matches!(def.effect, Effect::ChooseMode(_)).then_some(0);
        let (target, additional_targets) = b.g.auto_targets_for_effect_all_slots_sourced(&def.effect, me, mode, Some(b.src));
        b.g.perform_action(GameAction::CastSpell { card_id: b.src, target, additional_targets, mode, x_value: Some(3) }).ok()?;
    } else {
        fire(&mut b, ev)?;
    }
    if !drain(&mut b.g) { return None; }
    for _ in 0..60 {
        if b.g.active_player_idx == me && matches!(b.g.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) && b.g.stack.is_empty() && b.g.player_with_priority() == me { break; }
        pass(&mut b.g)?;
    }
    if !matches!(b.g.step, TurnStep::PreCombatMain | TurnStep::PostCombatMain) || b.g.active_player_idx != me { return None; }
    let g = &mut b.g;
    let p = &mut g.players[me];
    p.mana_pool = Default::default();
    for c in crabomination::mana::Color::ALL { p.mana_pool.add(c, 9); }
    p.mana_pool.add_colorless(20);
    p.lands_played_this_turn = 0;
    (p.wants_ui, p.manual_mana) = (true, true);
    Some(b)
}

/// `spurned`: a zone it lets a person play cards from, of which a pod's bot with nothing else to do plays none the whole turn.
pub fn spurned(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    use crabomination::server::bot::{Bot, EvalWeights, HeuristicBot};
    let mut b = permitted(def, ev)?;
    let me = b.me;
    b.g.players[me].hand.clear();
    let v = crabomination::server::view::project(&b.g, me);
    // A Giant Growth is held for a fight.
    let there = |g: &GameState| {
        let mut there: Vec<(&'static str, CardId)> = g.exile.iter().map(|c| ("exile", c.id)).collect();
        for (i, p) in g.players.iter().enumerate() {
            let mine = i == me;
            there.extend(p.graveyard.iter().map(|c| (if mine { "graveyard" } else { "their graveyard" }, c.id)));
            there.extend(p.library.first().map(|c| (if mine { "library" } else { "their library" }, c.id)));
            if !mine { there.extend(p.hand.iter().map(|c| ("their hand", c.id))); }
        }
        there
    };
    let mut open: Vec<(&str, CardId)> = there(&b.g);
    open.retain(|(_, id)| *id != b.src && v.offers(*id, true) && b.g.find_card_anywhere(*id).is_some_and(|c| c.definition.name != "Giant Growth"));
    if open.is_empty() { return None; }
    let p = &mut b.g.players[me];
    (p.wants_ui, p.manual_mana) = (false, false);
    let mut bots: Vec<HeuristicBot> = (0..b.g.players.len()).map(|_| HeuristicBot::with_weights(EvalWeights::commander())).collect();
    let turn = b.g.turn_number;
    if std::env::var_os("DBG").is_some() { eprintln!("{open:?} {:?}", crabomination::server::bot::cast_proposals(&b.g, me)); }
    for _ in 0..200 {
        if b.g.turn_number != turn || b.g.is_game_over() { break; }
        let Some((_, a)) = (0..bots.len()).find_map(|s| bots[s].next_action(&b.g, s).map(|a| (s, a))) else { break };
        if std::env::var_os("DBG").is_some() { eprintln!("{:?} {a:?}", b.g.step); }
        let id = match &a { GameAction::PlayLand(id) | GameAction::PlayLandFromGraveyard(id) | GameAction::Plot { card_id: id } => Some(*id), a => a.announced_card() };
        if let Some(zone) = open.iter().find(|(_, o)| Some(*o) == id).map(|o| o.0) { open.retain(|o| o.0 != zone); }
        if b.g.perform_action(a).is_err() && b.g.perform_action(GameAction::PassPriority).is_err() { break; }
    }
    let mut rows: Vec<String> = open.iter().map(|(z, id)| format!("{z}: {}", b.g.find_card_anywhere(*id).map_or("?", |c| c.definition.name))).collect();
    rows.sort();
    rows.dedup();
    (!rows.is_empty()).then_some(rows)
}

/// `permits`: after what it does, every other card the engine now lets a seat play, from any player's zones, is offered to a person there.
pub fn permits(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let b = permitted(def, ev)?;
    let me = b.me;
    let g = &b.g;
    let mut there: Vec<(&str, CardId)> = g.exile.iter().map(|c| ("exile", c.id)).collect();
    for (i, p) in g.players.iter().enumerate() {
        let mine = i == me;
        there.extend(p.graveyard.iter().map(|c| (if mine { "graveyard" } else { "their graveyard" }, c.id)));
        there.extend(p.library.first().map(|c| (if mine { "library" } else { "their library" }, c.id)));
        if !mine { there.extend(p.hand.iter().map(|c| ("their hand", c.id))); }
    }
    let v = crabomination::server::view::project(g, me);
    let mut out: Vec<String> = vec![];
    for (zone, id) in there {
        if v.offers(id, true) { continue; }
        let c = g.find_card_anywhere(id)?;
        let effect = &c.definition.effect;
        let mode = matches!(effect, Effect::ChooseMode(_)).then_some(0);
        let (target, additional_targets) = g.auto_targets_for_effect_all_slots_sourced(effect, me, mode, Some(id));
        let (card_id, x_value) = (id, None);
        let more = || additional_targets.clone();
        let acts = if c.definition.is_land() {
            vec![GameAction::PlayLand(id), GameAction::PlayLandFromGraveyard(id)]
        } else {
            vec![
                GameAction::CastSpell { card_id, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastFromZoneWithoutPaying { card_id, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastFlashback { card_id, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastSpellAlternative { card_id, pitch_card: None, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastRetrace { card_id, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastHarmonize { card_id, tap_creature: None, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastPlotted { card_id, target: target.clone(), additional_targets: more(), mode, x_value },
                GameAction::CastForetold { card_id, target, additional_targets: more(), mode, x_value },
            ]
        };
        for a in acts {
            let mut h = g.clone();
            (h.players[me].wants_ui, h.players[me].manual_mana) = (false, false);
            let what = format!("{a:?}");
            if h.perform_action(a).is_ok() {
                out.push(format!("{} {zone}: {}", c.definition.name, what.split([' ', '(']).next().unwrap_or("")));
                break;
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// A creature that isn't one just now is what it is to everything that asks: beside `def`, a bestowed Boon Satyr (CR 702.103b), an
/// impending Overlord (CR 702.176a) and an attached Lizard Blades (CR 702.151b) are as cards printed so.
pub fn guised(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |real: bool| {
        let mut b = with(def, ev);
        let host = b.g.battlefield.iter().find(|c| c.controller == b.me && c.definition.name == "Grizzly Bears")?.id;
        let mut there = vec![];
        for (n, d) in [catalog::boon_satyr(), catalog::overlord_of_the_hauntwoods(), catalog::lizard_blades()].into_iter().enumerate() {
            let mut d = d;
            if !real {
                d.card_types.retain(|t| *t != CardType::Creature);
                d.subtypes.creature_types.clear();
                if n == 0 { d.subtypes.enchantment_subtypes.push(crabomination::card::EnchantmentSubtype::Aura); }
            }
            for seat in [b.me, b.seat[1]] {
                let id = b.g.add_card_to_battlefield(seat, d.clone());
                b.g.clear_sickness(id);
                let c = b.g.battlefield_find_mut(id)?;
                if n != 1 { c.attached_to = Some(host); }
                if real { c.bestowed = n == 0; }
                if n == 1 { c.add_counters(CounterType::Time, 3); }
                there.push(id);
            }
        }
        b.g.check_state_based_actions();
        let done = after(&mut b, ev);
        if !drain(&mut b.g) { return Some(vec!["stuck".into()]); }
        let mut out = digest(&b.g, &b.seat, &there);
        // How each of them fared.
        for id in &there {
            let c = b.g.battlefield_find(*id);
            out.push(c.map_or("gone".into(), |c| format!("{} p{} t{} {:?} {}", c.definition.name, c.controller, c.tapped as u8, c.counters, c.attached_to.is_some())));
        }
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {}", done.is_some()));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}
