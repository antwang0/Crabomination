//! `meta_sweep`'s relations for what happens at once, off turn, after the source is gone, and whose damage it is.

use super::*;
use crabomination::card::Keyword;
use crabomination::effect::{Duration, PlayerRef, Value, ZoneDest};

/// What `batched`, `paired` and `tokened` do.
pub const AT_ONCE: &[&str] = &[
    "die", "o-die", "sacrifice", "o-sacrifice", "enter", "o-enter", "discard", "o-discard", "draw", "o-draw", "exile", "o-exile", "bounce", "o-bounce",
];

/// What only `batched` does beside them.
pub const TWO_OF: &[&str] = &[
    "lands", "o-lands", "drain", "o-drain", "burn", "tap", "o-tap", "untap", "o-untap", "counter", "o-counter", "hurt", "o-hurt", "exhume", "o-exhume", "mill", "o-mill", "mint", "o-mint",
];

fn seat_of(b: &Board, doing: &str) -> usize { if doing.starts_with("o-") { b.seat[1] } else { b.me } }

/// `effect` by `seat`, and what it sets off.
fn said(g: &mut GameState, seat: usize, effect: Effect) -> Option<()> {
    let ev = g.resolve_effect(&effect, &EffectContext::for_spell(seat, None, 0, 0)).ok()?;
    g.dispatch_triggers_for_events(&ev);
    Some(())
}

/// One effect that does `doing` to all of `ids`.
fn act(g: &mut GameState, doing: &str, seat: usize, ids: Vec<CardId>) -> Option<()> {
    let n = ids.len() as i32;
    if matches!(doing.trim_start_matches("o-"), "drain" | "burn") {
        // `ids` are seats here: all of them at once, or the one.
        let who = if n == 1 { Selector::Player(PlayerRef::Seat(ids[0].0 as usize)) } else { Selector::Player(PlayerRef::EachOpponent) };
        let amount = Value::ONE;
        return said(g, seat, if doing.ends_with("burn") { Effect::DealDamage { to: who, amount } } else { Effect::LoseLife { who, amount } });
    }
    let model = ids[..1].to_vec();
    let what = Selector::ExactObjects(ids);
    let you = || Selector::Player(PlayerRef::You);
    said(g, seat, match doing.trim_start_matches("o-") {
        "die" => Effect::Destroy { what },
        "sacrifice" => Effect::SacrificeSelected { what },
        "exile" => Effect::Exile { what },
        "bounce" => Effect::Move { what, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        "enter" | "lands" => Effect::Move { what, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } },
        "discard" => Effect::Discard { who: you(), amount: Value::Const(n), random: false },
        "draw" => Effect::Draw { who: you(), amount: Value::Const(n) },
        "tap" => Effect::Tap { what },
        "untap" => Effect::Untap { what, up_to: None },
        "counter" => Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, amount: Value::ONE },
        "hurt" => Effect::DealDamage { to: what, amount: Value::ONE },
        "exhume" => Effect::Move { what, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        "mill" => Effect::Mill { who: you(), amount: Value::Const(n) },
        "mint" => crabomination::effect::shortcut::token_copy_of(PlayerRef::You, Value::Const(n), Selector::ExactObjects(model)),
        _ => return None,
    })
}

/// Two cards of `seat`'s that `doing` can befall.
fn pair(g: &mut GameState, doing: &str, seat: usize) -> Vec<CardId> {
    if doing.ends_with("discard") { g.players[seat].hand.clear(); }
    if matches!(doing.trim_start_matches("o-"), "drain" | "burn") {
        return (0..g.players.len()).filter(|&s| s != seat).map(|s| CardId(s as u32)).collect();
    }
    let what = if doing.ends_with("lands") { [catalog::mountain as Card, catalog::forest] } else { [catalog::craw_wurm as Card, catalog::hill_giant] };
    let mut two = what.map(|d| match doing.trim_start_matches("o-") {
        "die" | "sacrifice" | "exile" | "bounce" => g.add_card_to_battlefield(seat, d()),
        "enter" | "exhume" | "lands" => g.add_card_to_graveyard(seat, d()),
        "tap" | "untap" | "counter" | "hurt" | "mint" => g.add_card_to_battlefield(seat, d()),
        "mill" => {
            let id = g.add_card_to_library(seat, d());
            let lib = &mut g.players[seat].library;
            if let Some(i) = lib.iter().position(|c| c.id == id) { let c = lib.remove(i); lib.insert(0, c); }
            id
        }
        _ => g.add_card_to_hand(seat, d()),
    });
    if doing.ends_with("untap") { for id in two { if let Some(c) = g.battlefield_find_mut(id) { c.tapped = true; } } }
    two.sort();
    two.to_vec()
}

/// Two creatures die (enter, are discarded, ..) by one effect, or by two in a row before anything they set off resolves: one that
/// doesn't say "one or more" hears two either way (CR 603.2c).
pub fn batched(def: &CardDefinition, doing: &str) -> Option<Vec<String>> {
    let run = |once: bool| {
        let mut b = with(def, doing);
        let seat = seat_of(&b, doing);
        let two = pair(&mut b.g, doing, seat);
        if once { act(&mut b.g, doing, seat, two.clone())?; } else { for c in two.iter() { act(&mut b.g, doing, seat, vec![if doing.ends_with("mint") { two[0] } else { *c }])?; } }
        b.g.check_state_based_actions();
        if !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src)) { return Some(vec!["no trigger".into()]); }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    diff(run(false)?, run(true)?)
}

/// The source dies (enters, ..) with another creature by one effect, named first or last: it hears the other either way, as one
/// that was there a moment before it left, or came, does (CR 603.6a, 603.10a).
pub fn paired(def: &CardDefinition, doing: &str) -> Option<Vec<String>> {
    if !def.is_permanent() || def.is_aura() || !matches!(doing.trim_start_matches("o-"), "die" | "sacrifice" | "enter" | "exile" | "bounce") { return None; }
    // A seat sacrifices its own, and an opponent's creature is put there by the same hand.
    if doing == "o-sacrifice" { return None; }
    let entering = doing.ends_with("enter");
    let run = |how: u8| {
        let mut b = with(def, if entering { "etb" } else { doing });
        let seat = seat_of(&b, doing);
        let (me, src) = (b.me, b.src);
        let g = &mut b.g;
        if entering {
            let i = g.players[me].hand.iter().position(|c| c.id == src)?;
            let card = g.players[me].hand.remove(i);
            g.players[me].graveyard.push(card);
        }
        let other = if entering { g.add_card_to_graveyard(seat, catalog::craw_wurm()) } else { g.add_card_to_battlefield(seat, catalog::craw_wurm()) };
        let to = || ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: false };
        let mut both = |ids: Vec<CardId>| {
            let what = Selector::ExactObjects(ids);
            said(g, me, match doing.trim_start_matches("o-") {
                "die" => Effect::Destroy { what },
                "sacrifice" => Effect::SacrificeSelected { what },
                "exile" => Effect::Exile { what },
                "bounce" => Effect::Move { what, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
                _ => Effect::Move { what, to: to() },
            })
        };
        match how {
            0 if entering => { both(vec![src])?; both(vec![other])?; }
            0 => { both(vec![other])?; both(vec![src])?; }
            1 => both(vec![src, other])?,
            _ => both(vec![other, src])?,
        }
        g.check_state_based_actions();
        let there = g.battlefield_find(src).is_some();
        if there != entering || g.battlefield_find(other).is_some() != entering { return None; }
        // (`ASK`: a person puts their triggers in order first.)
        answer(g)?;
        let n = g.stack.iter().filter(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)).count();
        if !drain(g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[]);
        out.push(format!("{n} triggers"));
        Some(out)
    };
    let (first, last) = (run(1)?, run(2)?);
    // What was put there with the source isn't "tapped", countered or counted by it, as what follows it is: only the order is held to.
    diff(first.clone(), last).or_else(|| if entering { None } else { diff(run(0)?, first) })
}

/// What dies is a token or a card: only one that says "nontoken", "token" or "card" may care (CR 111.8).
pub fn tokened(def: &CardDefinition, doing: &str) -> Option<Vec<String>> {
    if !matches!(doing.trim_start_matches("o-"), "die" | "sacrifice") { return None; }
    let run = |token: bool| {
        let mut b = with(def, doing);
        let seat = seat_of(&b, doing);
        let c = b.g.add_card_to_battlefield(seat, catalog::craw_wurm());
        b.g.battlefield_find_mut(c)?.is_token = token;
        act(&mut b.g, doing, seat, vec![c])?;
        b.g.check_state_based_actions();
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[c]))
    };
    diff(run(false)?, run(true)?)
}

/// Seat 0's `def` has done what it does and lost its abilities: then it is exiled (`orphaned`) or seat 1's (`resold`), or stays.
/// What it left behind goes on, two turns long, but for "as long as" and what speaks of the card itself (CR 603.7c, 611.2).
pub fn orphaned(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    // Out of the combat it was in, it deals no damage there.
    if ev.contains("attack") || matches!(ev, "damage" | "blocked" | "o-blocks") { return None; }
    let run = |gone: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        let (me, foe, src) = (b.me, b.seat[1], b.src);
        if b.g.battlefield_find(src).is_some() {
            upon(&mut b.g, me, src, Effect::LoseAllAbilities { what: Selector::Target(0), duration: Duration::Permanent });
            if gone && how == "resold" {
                upon(&mut b.g, foe, src, Effect::GainControl { what: Selector::Target(0), to: None, duration: Duration::Permanent });
            } else if gone {
                bounce(&mut b.g, src);
            }
        } else if how == "resold" || !def.is_permanent() && !gone {
            // Nothing to sell; a spell's card stays where it went.
            if how == "resold" { return None; }
        } else if gone {
            let _ = b.g.resolve_effect(&Effect::Move { what: Selector::This, to: ZoneDest::Exile }, &EffectContext::for_ability(src, me, None));
        }
        b.g.check_state_based_actions();
        if !drain(&mut b.g) { return None; }
        let start = b.g.active_player_idx;
        for _ in 0..150 { if b.g.step == TurnStep::Draw && b.g.active_player_idx != start { break; } pass(&mut b.g)?; }
        Some(digest(&b.g, &b.seat, &[src]))
    };
    diff(run(false)?, run(true)?)
}

/// An instant, or an ability, on the next seat's turn does what it does on its controller's (CR 117.1).
pub fn offturn(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev != "self" && !ev.starts_with("act") { return None; }
    let run = |theirs: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if theirs {
            b.g.active_player_idx = b.seat[1];
            b.g.priority.player_with_priority = b.me;
        }
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    diff(run(false)?, run(true)?)
}

/// `def` printed with infect: what it deals to a player is poison, to a creature -1/-1 counters. A row still loses life or is
/// still damaged: another source's damage, a loss of life, or an arm that lost the source (CR 702.90).
pub fn infected(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    // The events with damage of their own.
    if matches!(ev, "damage" | "blocked" | "o-blocks" | "attack" | "o-attack" | "cast" | "o-cast") { return None; }
    let run = |sick: bool| {
        let mut d = def.clone();
        if sick { d.keywords.push(Keyword::Infect); }
        let mut b = with(&d, if ev == "self" { "etb" } else { ev });
        let life = b.seat.map(|s| b.g.players[s].life);
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !drain(&mut b.g) { return None; }
        let lost: Vec<i32> = b.seat.iter().enumerate().map(|(l, &s)| life[l].saturating_sub(b.g.players[s].life)).collect();
        let hurt = b.g.battlefield.iter().filter(|c| c.damage > 0).count();
        Some((lost, hurt))
    };
    let ((was, _), (lost, hurt)) = (run(false)?, run(true)?);
    let mut out: Vec<String> = lost.iter().enumerate().filter(|&(l, n)| *n > 0 && was[l] > 0).map(|(l, n)| format!("p{l} still loses {n}")).collect();
    if hurt > 0 { out.push(format!("{hurt} still damaged")); }
    (!out.is_empty()).then_some(out)
}

/// Every other creature has protection from everything: what neither targets, damages, attaches nor blocks is no matter to it, and
/// nothing damages it (CR 702.16).
pub fn warded(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if matches!(ev, "attack" | "damage" | "blocked" | "o-blocks" | "o-attack") { return None; }
    let run = |ward: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if ward {
            let ids: Vec<CardId> = b.g.battlefield.iter().filter(|c| c.id != b.src && c.definition.is_creature()).map(|c| c.id).collect();
            let what = Selector::ExactObjects(ids);
            b.g.resolve_effect(&Effect::GrantKeyword { what, keyword: Keyword::ProtectionFromEverything, duration: Duration::Permanent }, &EffectContext::for_spell(b.seat[3], None, 0, 0)).ok()?;
        }
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        let aimed = b.g.stack.iter().any(|it| {
            let StackItem::Trigger { source: from, target, additional_targets, .. } = it else {
                let StackItem::Spell { card, target, additional_targets, .. } = it else { return false };
                return card.id == b.src && target.iter().chain(additional_targets).any(|t| matches!(t, Target::Permanent(_)));
            };
            *from == b.src && target.iter().chain(additional_targets).any(|t| matches!(t, Target::Permanent(_)))
        });
        if !drain(&mut b.g) { return None; }
        let mut out = digest(&b.g, &b.seat, &[]);
        if ward {
            let hurt: Vec<&str> = b.g.battlefield.iter().filter(|c| c.damage > 0 && c.id != b.src && c.definition.is_creature()).map(|c| c.definition.name).collect();
            if !hurt.is_empty() { return Some((aimed, vec![format!("damaged {}", hurt.join(","))])); }
        }
        out.retain(|l| !l.contains(" mana "));
        Some((aimed, out))
    };
    let ((aimed, a), (aimed_too, c)) = (run(false)?, run(true)?);
    if c.len() == 1 { return Some(c); }
    // One that aims at a permanent has another aim, or none, here.
    if aimed || aimed_too { return None; }
    diff(a, c)
}

/// Seat 3's artifact, whose ability does a little of everything to seat 3 alone.
fn busybody() -> CardDefinition {
    let you = || Selector::Player(PlayerRef::You);
    let two = || Value::Const(2);
    let body = Effect::Seq(vec![
        crabomination::effect::shortcut::mint_treasures(2),
        Effect::Discard { who: you(), amount: two(), random: false },
        Effect::Draw { who: you(), amount: two() },
        Effect::Mill { who: you(), amount: two() },
        Effect::SacrificeSelected { what: Selector::Take { inner: std::sync::Arc::new(Selector::EachPermanent(crabomination::card::SelectionRequirement::HasName("Treasure".into()).and(crabomination::card::SelectionRequirement::ControlledByYou))), count: std::sync::Arc::new(Value::ONE) } },
        Effect::DealDamage { to: you(), amount: two() },
        Effect::GainLife { who: you(), amount: two() },
        Effect::AddCounter { what: Selector::This, kind: CounterType::Charge, amount: two() },
        Effect::ExileTopOfLibrary { who: you(), amount: two(), link_to_source: false, face_down: false },
    ]);
    CardDefinition {
        name: "Busybody",
        card_types: vec![crabomination::card::CardType::Artifact],
        activated_abilities: vec![crabomination::card::ActivatedAbility { effect: body, ..Default::default() }],
        ..Default::default()
    }
}

/// `ev` puts seat 0's trigger, ability or spell on the stack; seat 3's Busybody does its business above it, or after it: "this way",
/// "that much" and "the exiled card" are each effect's own (CR 608.2c). What counts the turn or the table may differ.
pub fn interposed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |above: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let busy = b.g.add_card_to_battlefield(b.seat[3], busybody());
        b.g.clear_sickness(busy);
        if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
        if !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src) || matches!(i, StackItem::Spell { card, .. } if card.id == b.src)) { return None; }
        let seat = b.seat[3];
        let business = |g: &mut GameState| {
            answer(g)?;
            let n = g.stack.len();
            let had = g.priority.player_with_priority;
            g.priority.player_with_priority = seat;
            g.perform_action(GameAction::ActivateAbility { card_id: busy, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).ok()?;
            for _ in 0..60 { if g.stack.len() <= n { break; } pass(g)?; }
            g.priority.player_with_priority = had;
            Some(())
        };
        if above { business(&mut b.g)?; }
        if !drain(&mut b.g) { return None; }
        if !above { business(&mut b.g)?; if !drain(&mut b.g) { return None; } }
        Some(digest(&b.g, &b.seat, &[]).into_iter().filter(|l| !l.starts_with("p3 ") && !l.starts_with("ex p3")).collect::<Vec<_>>())
    };
    diff(run(false)?, run(true)?)
}

/// Seat 0's trigger or ability on the stack, its source is destroyed: "exile this creature", "return this to its owner's hand" find
/// nothing, and the card stays in the graveyard (CR 400.7). Only what speaks of the graveyard may move it.
pub fn rested(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev == "self" || !def.is_permanent() { return None; }
    let mut b = with(def, ev);
    fire(&mut b, ev)?;
    let (src, foe) = (b.src, b.seat[1]);
    if !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)) { return None; }
    let n = b.g.stack.len();
    let ctx = EffectContext::for_ability(src, foe, None);
    b.g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).ok()?;
    // Its own death set off nothing that matters here.
    while b.g.stack.len() > n { b.g.stack.pop(); }
    let rests = |g: &GameState| g.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == src));
    if !rests(&b.g) || !drain(&mut b.g) || rests(&b.g) { return None; }
    let at = if b.g.battlefield_find(src).is_some() { "the battlefield" } else if b.g.exile.iter().any(|c| c.id == src) { "exile" } else { "a hand or library" };
    Some(vec![format!("rose to {at}")])
}

/// What `was` had that `g` hasn't: where the cards of seat `me` went, its life, what it tapped.
fn spent(was: &GameState, g: &GameState, me: usize, src: CardId) -> Vec<String> {
    let mut out = vec![];
    let zones = |g: &GameState, id: CardId| {
        if g.battlefield_find(id).is_some() { "play" } else if g.exile.iter().any(|c| c.id == id) { "exile" }
        else if g.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == id)) { "graveyard" }
        else if g.players.iter().any(|p| p.hand.iter().any(|c| c.id == id)) { "hand" } else { "library" }
    };
    if was.battlefield_find(src).is_some() && zones(g, src) != "play" { out.push(format!("this to {}", zones(g, src))); }
    if let (Some(a), Some(c)) = (was.battlefield_find(src), g.battlefield_find(src)) {
        if a.tapped != c.tapped { out.push("tapped".into()); }
        let n = |c: &crabomination::card::CardInstance| c.counters.iter().map(|(_, n)| *n as i64).sum::<i64>();
        if n(a) != n(c) { out.push("counters".into()); }
    }
    let life = was.players[me].life - g.players[me].life;
    if life != 0 { out.push(format!("life {life}")); }
    let moved = |from: Vec<CardId>, name: &str, out: &mut Vec<String>| {
        for id in from { if id != src { let to = zones(g, id); if to != name { out.push(format!("{name} to {to}")); } } }
    };
    moved(was.battlefield.iter().map(|c| c.id).collect(), "play", &mut out);
    moved(was.players[me].hand.iter().map(|c| c.id).collect(), "hand", &mut out);
    moved(was.players[me].graveyard.iter().map(|c| c.id).collect(), "graveyard", &mut out);
    if was.battlefield.iter().any(|c| c.id != src && !c.tapped && g.battlefield_find(c.id).is_some_and(|n| n.tapped)) { out.push("others tapped".into()); }
    out.sort();
    out.dedup();
    if out.is_empty() { out.push("mana".into()); }
    out
}

/// What an activated ability has cost once it is on the stack, or a spell (`self`): `scripts/owed_rows.py` reads it beside what is
/// printed before the colon, or as an additional cost.
pub fn owed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev == "self" {
        if def.is_land() { return None; }
        let mut b = with(def, "etb");
        let was = b.g.clone();
        cast_me(&mut b)?;
        if !b.g.stack.iter().any(|i| matches!(i, StackItem::Spell { card, .. } if card.id == b.src)) { return None; }
        return Some(spent(&was, &b.g, b.me, b.src));
    }
    if !ev.starts_with("act") { return None; }
    let mut b = with(def, ev);
    let (me, src) = (b.me, b.src);
    for k in [CounterType::PlusOnePlusOne, CounterType::Charge] { b.g.battlefield_find_mut(src)?.add_counters(k, 5); }
    // `fire` refuses an ability whose source is gone as it goes on the stack.
    let idx = ev.as_bytes()[3] as usize - b'0' as usize;
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 8); }
    let eff = def.activated_abilities.get(idx)?.effect.clone();
    let (target, additional_targets) = b.g.auto_targets_for_effect_all_slots(&eff, me, None);
    let was = b.g.clone();
    b.g.perform_action(GameAction::ActivateAbility { card_id: src, ability_index: idx, target, additional_targets, x_value: Some(2), mode: None }).ok()?;
    // A mana ability is over already: what it did can't be told from what it cost.
    if b.g.stack.is_empty() { return None; }
    Some(spent(&was, &b.g, me, src))
}

/// Every seat has one: what one event sets off goes on the stack in turn order, the active player's first (CR 603.3b).
pub fn apnap(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev == "self" || ev == "etb" || ev.starts_with("act") || def.is_aura() { return None; }
    let mut b = with(def, ev);
    let mut whose = vec![(b.src, 0usize)];
    for l in 1..N {
        let id = b.g.add_card_to_battlefield(b.seat[l], def.clone());
        b.g.clear_sickness(id);
        whose.push((id, l));
    }
    b.g.check_state_based_actions();
    if !b.g.stack.is_empty() { return None; }
    fire(&mut b, ev)?;
    let active = b.seat.iter().position(|&s| s == b.g.active_player_idx)?;
    let turns = |l: usize| (l + N - active) % N;
    let order: Vec<usize> = b.g.stack.iter().filter_map(|i| match i {
        StackItem::Trigger { source, controller, .. } if whose.iter().any(|(id, _)| id == source) => b.seat.iter().position(|s| s == controller),
        _ => None,
    }).collect();
    (order.len() > 1 && !order.windows(2).all(|w| turns(w[0]) <= turns(w[1]))).then(|| vec![format!("turn of {active}: stacked {order:?}")])
}

/// How `swept` kills two at once: by one check of state-based actions (damage, or -60 toughness).
pub const SWEEPS: [&str; 4] = ["wither", "o-wither", "hurt", "o-hurt"];

/// `seat` casts a free sorcery that does `effect`, and everybody passes until nothing is left of it. Trigger and death are in one
/// check, as they are in a game.
fn cast_by(g: &mut GameState, seat: usize, effect: Effect) -> Option<()> {
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    let card = CardDefinition { name: "Calamity", card_types: vec![crabomination::card::CardType::Sorcery], effect, ..Default::default() };
    let id = g.add_card_to_hand(seat, card);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).ok()?;
    drain(g).then_some(())
}

/// The source and another creature are killed by one check of state-based actions: it hears the other as one destroyed with it does
/// (CR 704.3, 603.10a).
pub fn swept(def: &CardDefinition, how: &str) -> Option<Vec<String>> {
    if !def.is_creature() { return None; }
    let theirs = how.starts_with("o-");
    let run = |sweep: bool| {
        let mut b = with(def, "die");
        let (me, foe, src) = (b.me, b.seat[1], b.src);
        let seat = if theirs { foe } else { me };
        let g = &mut b.g;
        let other = g.add_card_to_battlefield(seat, catalog::craw_wurm());
        g.clear_sickness(other);
        let both = || Selector::ExactObjects(vec![src, other]);
        let effect = match how.trim_start_matches("o-") {
            _ if !sweep => Effect::Destroy { what: both() },
            "wither" => Effect::PumpPT { what: both(), power: Value::ZERO, toughness: Value::Const(-60), duration: Duration::EndOfTurn },
            "hurt" => Effect::DealDamage { to: both(), amount: Value::Const(60) },
            _ => return None,
        };
        cast_by(g, foe, effect)?;
        if g.battlefield_find(src).is_some() || g.battlefield_find(other).is_some() { return None; }
        Some(digest(&b.g, &b.seat, &[]))
    };
    diff(run(false)?, run(true)?)
}

/// A sorcery of seat 1's deals 2 to each creature and each player; the source dies of it, or is too
/// tough to. What it heard, it heard: it was there (CR 603.2, 704.4). Only its own death may tell the two apart.
pub fn last_breath(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev != "die" || !def.is_creature() { return None; }
    let run = |dies: bool| {
        let mut b = with(def, "die");
        let (me, foe, src) = (b.me, b.seat[1], b.src);
        let g = &mut b.g;
        let now = g.computed_permanent(src)?.toughness;
        upon(g, me, src, Effect::PumpPT { what: Selector::Target(0), power: Value::ZERO, toughness: Value::Const(if dies { 2 - now } else { 40 }), duration: Duration::Permanent });
        g.check_state_based_actions();
        g.battlefield_find(src)?;
        let all = |f| Selector::EachPermanent(f);
        let to = Selector::Both(std::sync::Arc::new(all(crabomination::card::SelectionRequirement::Creature)), std::sync::Arc::new(Selector::Player(PlayerRef::EachPlayer)));
        cast_by(g, foe, Effect::DealDamage { to, amount: Value::Const(2) })?;
        if g.battlefield_find(src).is_some() == dies { return None; }
        Some(digest(&b.g, &b.seat, &[src]))
    };
    diff(run(false)?, run(true)?)
}

/// The source and an Angel attack; a wall blocks the source, and kills it or doesn't. The Angel's damage was dealt in that same
/// moment: what the source hears of it, it hears (CR 510.2, 603.2).
pub fn fallen(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev != "attack" || !def.is_creature() || def.triggered_abilities.is_empty() { return None; }
    let run = |deadly: bool| {
        let mut b = with(def, ev);
        let (me, foe, src) = (b.me, b.seat[1], b.src);
        let g = &mut b.g;
        let wall = CardDefinition { name: "Wall", card_types: vec![crabomination::card::CardType::Creature], power: if deadly { 60 } else { 0 }, toughness: 60, keywords: vec![Keyword::Reach], ..Default::default() };
        let wall = g.add_card_to_battlefield(foe, wall);
        let angel = g.battlefield.iter().find(|c| c.controller == me && c.definition.name == "Serra Angel")?.id;
        g.step = TurnStep::DeclareAttackers;
        let target = AttackTarget::Player(foe);
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: src, target }, Attack { attacker: angel, target }])).ok()?;
        for _ in 0..40 {
            if g.step == TurnStep::DeclareBlockers && g.block_declaration_due(foe) { break; }
            pass(g)?;
        }
        g.perform_action(GameAction::DeclareBlockers(vec![(wall, src)])).ok()?;
        for _ in 0..60 { if g.step == TurnStep::PostCombatMain { break; } pass(g)?; }
        if !drain(g) || g.battlefield_find(src).is_some() == deadly { return None; }
        Some(digest(g, &b.seat, &[src, wall]))
    };
    diff(run(false)?, run(true)?)
}

/// "If a triggered ability of another permanent you control triggers, that ability triggers an additional time."
fn echoing_all() -> CardDefinition {
    use crabomination::card::{SelectionRequirement as R, StaticAbility};
    let effect = crabomination::effect::StaticEffect::DoubleControllerTriggersMatching { filter: R::OtherThanSource, include_spells: false };
    CardDefinition {
        name: "Echo",
        card_types: vec![crabomination::card::CardType::Artifact],
        static_abilities: vec![StaticAbility { description: "", effect }],
        ..Default::default()
    }
}

/// Under seat 0's Panharmonicon, Teysa Karlov, Isshin or Ancient Greenwarden, what the entry, death, attack or land set off
/// of `def`'s is on the stack twice over (CR 603.2d). "Whenever you attack" is an attack's too.
pub fn twice(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let (echo, ev): (Card, &str) = match ev {
        "etb" | "enter" => (catalog::panharmonicon, ev),
        "die" => (catalog::teysa_karlov, ev),
        "attack" => (catalog::isshin_two_heavens_as_one, ev),
        "land" => (catalog::ancient_greenwarden, ev),
        "self" | "act0" | "act1" | "act2" => return None,
        // Any other event: a Roaming Throne that has chosen everything.
        _ => (echoing_all, ev),
    };
    if def.name == echo().name { return None; }
    let run = |doubled: bool| {
        let mut b = with(def, ev);
        // Its body stands there either way: a creature more is no difference.
        let mut card = echo();
        if !doubled { card.static_abilities.clear(); }
        b.g.add_card_to_battlefield(b.me, card);
        b.g.check_state_based_actions();
        b.g.stack.clear();
        fire(&mut b, ev)?;
        Some(b.g.stack.iter().filter(|i| matches!(i, StackItem::Trigger { source, .. } if *source == b.src)).count())
    };
    let (one, two) = (run(false)?, run(true)?);
    (one > 0 && two != 2 * one).then(|| vec![format!("{one} triggers, then {two}")])
}

/// Two creatures attack, connect or are blocked where one does: how often the source triggers, for `scripts/pair_rows.py`
/// to hold to "a creature" or "one or more creatures" (CR 603.2c).
pub fn legion(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let (theirs, doing) = (ev.starts_with("o-"), ev.trim_start_matches("o-"));
    let run = |n: usize| {
        let mut b = with(def, if theirs { "o-attack" } else { "upkeep" });
        let (me, src) = (if theirs { b.seat[1] } else { b.me }, b.src);
        let foe = if theirs { b.me } else { b.seat[1] };
        let g = &mut b.g;
        let gang: Vec<CardId> = (0..n).map(|_| { let id = g.add_card_to_battlefield(me, catalog::craw_wurm()); g.clear_sickness(id); id }).collect();
        let wall = || CardDefinition { name: "Wall", card_types: vec![crabomination::card::CardType::Creature], power: 0, toughness: 60, ..Default::default() };
        let walls: Vec<CardId> = (0..n).map(|_| g.add_card_to_battlefield(foe, wall())).collect();
        g.active_player_idx = me;
        g.priority.player_with_priority = me;
        g.step = TurnStep::DeclareAttackers;
        let count = |g: &GameState| g.stack.iter().filter(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)).count();
        g.perform_action(GameAction::DeclareAttackers(gang.iter().map(|&attacker| Attack { attacker, target: AttackTarget::Player(foe) }).collect())).ok()?;
        if doing == "attack" { return Some(count(g)); }
        if !drain(g) { return None; }
        g.battlefield_find(src)?;
        for _ in 0..40 {
            if g.step == TurnStep::DeclareBlockers && g.block_declaration_due(foe) { break; }
            pass(g)?;
        }
        let blocks = if doing == "blocked" { walls.iter().copied().zip(gang.iter().copied()).collect() } else { vec![] };
        g.perform_action(GameAction::DeclareBlockers(blocks)).ok()?;
        if doing == "blocked" { return Some(count(g)); }
        if !drain(g) { return None; }
        g.battlefield_find(src)?;
        let was = g.players[foe].life;
        for _ in 0..40 { if g.players[foe].life < was || g.step == TurnStep::PostCombatMain { break; } pass(g)?; }
        (g.players[foe].life < was).then(|| count(g))
    };
    let (one, two) = (run(1)?, run(2)?);
    (one + two > 0).then(|| vec![format!("one {one}, two {two}")])
}
