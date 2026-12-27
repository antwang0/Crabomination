//! `meta_sweep told`: what each card did, in words, for reading beside its text (`scripts/told_rows.py`).

use super::*;

/// One permanent: who has it, and everything a text could have changed.
fn permanents(g: &GameState) -> Vec<(CardId, String, Vec<String>)> {
    g.battlefield.iter().filter_map(|c| {
        let cp = g.computed_permanent(c.id)?;
        let mut kw: Vec<String> = cp.keywords().iter().map(|k| format!("{k:?}")).collect();
        kw.sort();
        let line = vec![
            format!("p{}", c.controller),
            if cp.card_types().contains(&crabomination::card::CardType::Creature) { format!("{}/{}", cp.power, cp.toughness) } else { "-".into() },
            format!("{:?}", cp.colors),
            format!("{:?}{:?}{:?}", cp.card_types(), cp.supertypes(), cp.subtypes().creature_types),
            kw.join(","),
            format!("{:?}", c.counters),
            if c.tapped { "tapped".into() } else { "untapped".into() },
            format!("dmg{}", c.damage),
            c.attached_to.map_or(String::new(), |h| format!("on {}", g.battlefield_find(h).map_or("?", |h| h.definition.name))),
            format!("abil {}a {}t", c.definition.activated_abilities.len(), c.definition.triggered_abilities.len()),
        ];
        Some((c.id, format!("{}{}", if c.is_token { "*" } else { "" }, c.definition.name), line))
    }).collect()
}

fn whereabouts(g: &GameState, id: CardId) -> String {
    for (s, p) in g.players.iter().enumerate() {
        if p.hand.iter().any(|c| c.id == id) { return format!("p{s} hand"); }
        if p.graveyard.iter().any(|c| c.id == id) { return format!("p{s} gy"); }
        if let Some(i) = p.library.iter().position(|c| c.id == id) { return format!("p{s} lib@{i}/{}", p.library.len()); }
    }
    if g.exile.iter().any(|c| c.id == id) { return "exile".into(); }
    "nowhere".into()
}

/// Where every card outside play is.
fn cards(g: &GameState) -> Vec<(CardId, String, String)> {
    let mut out = vec![];
    for (s, p) in g.players.iter().enumerate() {
        for (zone, cards) in [("hand", p.hand.iter().collect::<Vec<_>>()), ("gy", p.graveyard.iter().collect()), ("lib", p.library.iter().collect())] {
            out.extend(cards.iter().map(|c| (c.id, c.definition.name.to_string(), format!("p{s} {zone}"))));
        }
    }
    out.extend(g.exile.iter().map(|c| (c.id, c.definition.name.to_string(), "exile".to_string())));
    out
}

/// `RICH=1`?
pub fn rich() -> bool {
    static R: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *R.get_or_init(|| std::env::var_os("RICH").is_some())
}

/// Something of every kind in every zone of the first two seats, and a turn behind them.
fn enrich(b: &mut Board) {
    let g = &mut b.g;
    let was = (g.active_player_idx, g.step);
    for &s in &b.seat[..2] {
        for d in [catalog::avian_changeling, catalog::universal_automaton, catalog::smugglers_copter, catalog::oblivion_ring, catalog::chandra_torch_of_defiance, catalog::curiosity] as [Card; 6] {
            let id = g.add_card_to_battlefield(s, d());
            g.clear_sickness(id);
        }
        let bear = g.battlefield.iter().find(|c| c.controller == s && c.definition.name == "Grizzly Bears").map(|c| c.id);
        for c in g.battlefield.iter_mut().filter(|c| c.controller == s) {
            match c.definition.name {
                "Curiosity" => c.attached_to = bear,
                "Chandra, Torch of Defiance" => c.add_counters(CounterType::Loyalty, 4),
                "Avian Changeling" => c.add_counters(CounterType::PlusOnePlusOne, 2),
                "Sol Ring" => c.add_counters(CounterType::Charge, 2),
                _ => {}
            }
        }
        for d in [catalog::universal_automaton, catalog::oblivion_ring, catalog::chandra_torch_of_defiance, catalog::smugglers_copter, catalog::craw_wurm, catalog::avian_changeling, catalog::pacifism] as [Card; 7] {
            g.add_card_to_graveyard(s, d());
            g.add_card_to_hand(s, d());
        }
        for d in [catalog::craw_wurm, catalog::universal_automaton] as [Card; 2] {
            let id = g.add_card_to_battlefield(s, d());
            if let Ok(e) = g.resolve_effect(&Effect::Destroy { what: Selector::Target(0) }, &EffectContext::for_spell(s, Some(Target::Permanent(id)), 0, 0)) {
                g.dispatch_triggers_for_events(&e);
            }
        }
        let two = crabomination::effect::Value::Const(2);
        for e in [Effect::GainLife { who: Selector::You, amount: two.clone() }, Effect::LoseLife { who: Selector::You, amount: two.clone() }, Effect::Draw { who: Selector::You, amount: two }] {
            if let Ok(e) = g.resolve_effect(&e, &EffectContext::for_spell(s, None, 0, 0)) { g.dispatch_triggers_for_events(&e); }
        }
    }
    let me = b.me;
    for d in [catalog::lightning_bolt, catalog::giant_growth] as [Card; 2] {
        let id = g.add_card_to_hand(me, d());
        for c in crabomination::mana::Color::ALL { g.players[me].mana_pool.add(c, 1); }
        let target = if d().name == "Giant Growth" { g.battlefield.iter().find(|c| c.definition.name == "Serra Angel").map(|c| Target::Permanent(c.id)) } else { Some(Target::Player(b.seat[1])) };
        let _ = g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None });
        let _ = drain(g);
    }
    g.players[me].mana_pool.empty();
    (g.active_player_idx, g.step) = was;
    g.priority.player_with_priority = was.0;
}

pub fn told(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev == "self" && def.is_permanent() { return None; }
    // `worn`: what an Aura or Equipment does to a plain creature it is put on.
    let worn = ev == "worn";
    if worn && !def.is_aura() && def.equipped_bonus.is_none() { return None; }
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    if worn { b.g.battlefield_find_mut(b.src)?.attached_to = None; }
    for p in &mut b.g.players { p.poison_counters = 0; }
    if rich() { enrich(&mut b); }
    let was = b.g.clone();
    let aims = if worn {
        let host = b.g.battlefield.iter().find(|c| c.controller == b.me && c.definition.name == "Grizzly Bears")?.id;
        b.g.battlefield_find_mut(b.src)?.attached_to = Some(host);
        String::new()
    } else if ev == "self" { cast_me(&mut b)?; stack_aims(&b.g) } else { fire(&mut b, ev)?; stack_aims(&b.g) };
    if !drain(&mut b.g) { return None; }
    let g = &b.g;
    let mut out = vec![];
    if !aims.is_empty() { out.push(format!("AT {aims}")); }
    for (s, (p, q)) in was.players.iter().zip(&g.players).enumerate() {
        if p.life != q.life { out.push(format!("p{s} life {:+}", q.life as i64 - p.life as i64)); }
        if p.poison_counters != q.poison_counters { out.push(format!("p{s} poison {:+}", q.poison_counters as i64 - p.poison_counters as i64)); }
        if p.energy != q.energy { out.push(format!("p{s} energy {:+}", q.energy as i64 - p.energy as i64)); }
        let shuffled = p.library.iter().map(|c| c.id).filter(|i| q.library.iter().any(|c| c.id == *i)).ne(q.library.iter().map(|c| c.id).filter(|i| p.library.iter().any(|c| c.id == *i)));
        if shuffled { out.push(format!("p{s} library reordered")); }
    }
    let (old, new) = (permanents(&was), permanents(g));
    for (id, name, line) in &new {
        match old.iter().find(|o| o.0 == *id) {
            None if *id != b.src || ev != "etb" => out.push(format!("NEW {name} {}", line.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "))),
            None => {}
            Some((_, _, before)) => {
                let d: Vec<String> = before.iter().zip(line).filter(|(a, b)| a != b).map(|(a, b)| format!("{a} -> {b}")).collect();
                if !d.is_empty() { out.push(format!("{} {name}: {}", before[0], d.join(", "))); }
            }
        }
    }
    for (id, name, line) in &old {
        if !new.iter().any(|n| n.0 == *id) { out.push(format!("GONE {} {name} to {}", line[0], whereabouts(g, *id))); }
    }
    let before = cards(&was);
    for (id, name, at) in cards(g) {
        if old.iter().any(|o| o.0 == id) { continue; }
        match before.iter().find(|c| c.0 == id) {
            Some((_, _, from)) if *from != at => out.push(format!("CARD {name} {from} to {}", whereabouts(g, id))),
            None if !old.iter().any(|o| o.0 == id) => out.push(format!("CARD+ {name} {at}")),
            _ => {}
        }
    }
    if out.is_empty() { out.push("NOTHING".into()); }
    Some(out)
}

/// The targets of what is on the stack.
fn stack_aims(g: &GameState) -> String {
    let name = |t: &Target| match t {
        Target::Player(p) => format!("p{p}"),
        Target::Permanent(id) => g.battlefield_find(*id).map(|c| format!("p{} {}", c.controller, c.definition.name)).unwrap_or_else(|| whereabouts(g, *id)),
    };
    g.stack.iter().map(|s| {
        let (t, rest) = match s {
            StackItem::Spell { target, additional_targets, .. } => (target, additional_targets),
            StackItem::Trigger { target, additional_targets, .. } => (target, additional_targets),
        };
        t.iter().chain(rest.iter()).map(name).collect::<Vec<_>>().join(", ")
    }).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" | ")
}
