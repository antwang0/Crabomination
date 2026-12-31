//! `meta_sweep`'s relations for targets (CR 601.2c).

use super::*;
use crabomination::effect::Effect;

/// Everything a slot could name: each player, permanent, graveyard and exiled card.
fn everything(g: &GameState) -> Vec<(Target, String)> {
    let mut all: Vec<(Target, String)> = (0..g.players.len()).map(|p| (Target::Player(p), format!("p{p}"))).collect();
    let mut add = |c: &crabomination::card::CardInstance, at: &str| all.push((Target::Permanent(c.id), format!("{} p{} {at}", c.definition.name, c.controller)));
    for c in g.battlefield.iter() { add(c, "bf"); }
    for p in &g.players { for c in p.graveyard.iter() { add(c, "gy"); } }
    for c in g.exile.iter() { add(c, "ex"); }
    all
}

/// The targets offered for slot 0 are the targets a cast or activation takes.
pub fn agree(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && !(def.is_instant() || def.is_sorcery() || def.is_aura()) { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    b.g.add_card_to_exile(me, catalog::hill_giant());
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 8); }
    let effect = match act {
        Some(i) => b.g.battlefield_find(b.src)?.definition.activated_abilities.get(i)?.effect.clone(),
        None => def.effect.clone(),
    };
    if let Effect::ChooseMode(modes) = &effect {
        let out: Vec<String> = modes.iter().enumerate()
            .filter_map(|(m, one)| agree_on(&b, act, one, Some(m)).map(|rows| format!("mode {m}: {}", rows.join(", "))))
            .collect();
        return (!out.is_empty()).then_some(out);
    }
    if matches!(effect, Effect::ChooseN { .. } | Effect::ChooseModesCast { .. } | Effect::Spree { .. } | Effect::Tiered { .. }) { return None; }
    agree_on(&b, act, &effect, None)
}

/// One mode's, or the whole effect's, slot 0.
fn agree_on(b: &Board, act: Option<usize>, effect: &Effect, mode: Option<usize>) -> Option<Vec<String>> {
    let me = b.me;
    effect.target_filter_for_slot_in_mode(0, Some(0))?;
    let offered = b.g.enumerate_legal_targets_with_source(effect, me, Some(b.src));
    // The later slots as the engine would fill them.
    let mut out = vec![];
    let (mut took, mut why) = (0, String::new());
    let mut rows = vec![];
    for (t, name) in everything(&b.g) {
        let rest = b.g.auto_targets_for_effect_all_slots(effect, me, None).1;
        let mut ok = false;
        // A later slot that holds this very object takes another.
        let swaps = offered.iter().filter(|o| **o != t && !rest.contains(o)).map(|o| {
            rest.iter().map(|r| if *r == t { o.clone() } else { r.clone() }).collect()
        });
        let tries: Vec<Vec<Target>> = if rest.contains(&t) { swaps.chain([vec![]]).collect() } else { vec![rest.clone(), vec![]] };
        for more in tries {
            for x in [None, Some(0)] {
                let mut g = b.g.clone();
                g.decider = Box::new(Yes);
                let action = match act {
                    Some(i) => GameAction::ActivateAbility { card_id: b.src, ability_index: i, target: Some(t.clone()), additional_targets: more.clone(), x_value: x, mode },
                    None => GameAction::CastSpell { card_id: b.src, target: Some(t.clone()), additional_targets: more.clone(), mode, x_value: x },
                };
                match g.perform_action(action) { Ok(_) => { ok = true; break; } Err(e) => why = format!("{e:?}") }
            }
            if ok { break; }
        }
        took += ok as usize;
        rows.push((offered.contains(&t), ok, name));
    }
    // One nothing is taken for can't be paid here.
    if took == 0 { return None; }
    for (off, ok, name) in rows {
        if off && !ok { out.push(format!("offered, refused: {name}")); }
        if ok && !off { out.push(format!("taken, not offered: {name}")); }
    }
    if !out.is_empty() && !why.is_empty() { out.push(why); }
    (!out.is_empty()).then_some(out)
}

/// A trigger or ability of the source, resolving with a slot-0 target it was
/// never offered, does what one whose target is gone does (CR 608.2b).
pub fn heard(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    b.g.add_card_to_exile(b.me, catalog::hill_giant());
    b.g.add_card_to_exile(b.seat[1], catalog::hill_giant());
    fire(&mut b, ev)?;
    let src = b.src;
    let mine = |i: &StackItem| matches!(i, StackItem::Trigger { source, target: Some(_), additional_targets, .. } if *source == src && additional_targets.is_empty());
    let at = b.g.stack.iter().position(mine)?;
    let item = b.g.stack.get(at)?.clone();
    while !b.g.stack.is_empty() { b.g.stack.remove(0); }
    b.g.stack.push(item);
    let StackItem::Trigger { effect, controller, .. } = b.g.stack.iter().next()? else { return None };
    let (effect, controller) = (effect.as_ref().clone(), *controller);
    effect.target_filter_for_slot_in_mode(0, Some(0))?;
    let offered = b.g.enumerate_legal_targets_with_source(&effect, controller, Some(src));
    let run = |t: Target| {
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        for i in g.stack.iter_mut() { if let StackItem::Trigger { target, .. } = i { *target = Some(t.clone()); } }
        drain(&mut g).then(|| digest(&g, &b.seat, &[]))
    };
    let idle = run(Target::Permanent(CardId(9_999_999)))?;
    let out: Vec<String> = everything(&b.g).into_iter()
        .filter(|(t, _)| !offered.contains(t))
        .filter(|(t, _)| run(t.clone()).is_some_and(|d| d != idle))
        .map(|(_, name)| format!("acts on {name}")).collect();
    (!out.is_empty()).then_some(out)
}

/// A person names slot 0 and is asked for the rest: whatever the next prompt offers is taken, and
/// what it doesn't offer is refused (CR 601.2c).
pub fn next_slot(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && !(def.is_instant() || def.is_sorcery() || def.is_aura()) { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    b.g.add_card_to_exile(me, catalog::hill_giant());
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 8); }
    let effect = match act {
        Some(i) => b.g.battlefield_find(b.src)?.definition.activated_abilities.get(i)?.effect.clone(),
        None => def.effect.clone(),
    };
    let modes = match &effect { Effect::ChooseMode(m) => m.len(), _ => 0 };
    b.g.players[me].wants_ui = true;
    // An ability's later targets are asked of a person only.
    b.g.players[me].manual_mana = act.is_some();
    let mut out = vec![];
    for mode in (0..modes.max(1)).map(|m| (modes > 0).then_some(m)) {
        let one = match (&effect, mode) { (Effect::ChooseMode(all), Some(m)) => &all[m], _ => &effect };
        let first = b.g.auto_targets_for_effect_all_slots(one, me, None).0;
        for x in [None, Some(2)] {
            let mut g = b.g.clone();
            let action = match act {
                Some(i) => GameAction::ActivateAbility { card_id: b.src, ability_index: i, target: first.clone(), additional_targets: vec![], x_value: x, mode },
                None => GameAction::CastSpell { card_id: b.src, target: first.clone(), additional_targets: vec![], mode, x_value: x },
            };
            if g.perform_action(action).is_err() { continue; }
            // Down the prompts, first offer each time, every other tried on a copy.
            for depth in 1..5 {
                let Some(Decision::ChooseTarget { legal, .. }) = g.pending_decision.as_ref().map(|d| d.decision.clone()) else { break };
                for (t, name) in everything(&g) {
                    let mut h = g.clone();
                    let mut r = h.submit_decision(DecisionAnswer::Target(t.clone())).map(|_| ());
                    for _ in 0..4 {
                        let Some(Decision::ChooseTarget { legal, optional, .. }) = h.pending_decision.as_ref().map(|d| d.decision.clone()) else { break };
                        if r.is_err() { break; }
                        let a = match legal.first() { Some(t) if !optional => DecisionAnswer::Target(t.clone()), _ => DecisionAnswer::DeclineTarget };
                        r = h.submit_decision(a).map(|_| ());
                    }
                    let offered = legal.contains(&t);
                    if offered && let Err(e) = &r { out.push(format!("mode {mode:?} x {x:?} slot {depth} offered, refused: {name} {e:?}")); }
                    if !offered && r.is_ok() { out.push(format!("mode {mode:?} x {x:?} slot {depth} taken, not offered: {name}")); }
                }
                let Some(t) = legal.first() else { break };
                if g.submit_decision(DecisionAnswer::Target(t.clone())).is_err() { break; }
            }
        }
    }
    out.dedup();
    (!out.is_empty()).then_some(out)
}

/// Where `me`'s things are: `(id, zone, tapped)`, the stack and the spell aside.
fn holdings(g: &GameState, me: usize) -> Vec<(CardId, char, bool)> {
    let board = g.battlefield.iter().filter(|c| c.controller == me).map(|c| (c.id, 'b', c.tapped));
    let hand = g.players[me].hand.iter().map(|c| (c.id, 'h', false));
    let buried = g.players[me].graveyard.iter().map(|c| (c.id, 'g', false));
    board.chain(hand).chain(buried).collect()
}

/// A person casts or activates the card on a full board: an object of theirs that left its zone or was tapped for it
/// was offered to them, or no twin of it was left to choose instead (CR 601.2h, 602.2b).
pub fn paid(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && def.is_land() { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    for d in [catalog::llanowar_elves, catalog::hill_giant, catalog::ornithopter, catalog::memnite, catalog::sol_ring, catalog::glorious_anthem, catalog::forest, catalog::island, catalog::swamp, catalog::mountain, catalog::plains, catalog::kird_ape] {
        let id = b.g.add_card_to_battlefield(me, d());
        b.g.clear_sickness(id);
        b.g.add_card_to_hand(me, d());
        b.g.add_card_to_graveyard(me, d());
    }
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 12); }
    b.g.players[me].mana_pool.add_colorless(12);
    let (src, x) = (b.src, Some(2));
    let effect = match act {
        Some(i) => b.g.battlefield_find(src)?.definition.activated_abilities.get(i)?.effect.clone(),
        None => def.effect.clone(),
    };
    let (target, additional_targets) = b.g.auto_targets_for_effect_all_slots(&effect, me, None);
    let (t, a) = (|| target.clone(), || additional_targets.clone());
    let mut buried = b.g.clone();
    if act.is_none() && let Some(i) = buried.players[me].hand.iter().position(|c| c.id == src) {
        let card = buried.players[me].hand.remove(i);
        buried.players[me].graveyard.push(card);
    }
    let runs: Vec<(&str, &GameState, GameAction)> = match act {
        Some(i) => vec![("", &b.g, GameAction::ActivateAbility { card_id: src, ability_index: i, target: t(), additional_targets: a(), x_value: x, mode: None })],
        None => vec![
            ("cast", &b.g, GameAction::CastSpell { card_id: src, target: t(), additional_targets: a(), mode: None, x_value: x }),
            ("kicked", &b.g, GameAction::CastSpellKicked { card_id: src, target: t(), additional_targets: a(), mode: None, x_value: x }),
            ("alternative", &b.g, GameAction::CastSpellAlternative { card_id: src, pitch_card: None, target: t(), additional_targets: a(), mode: None, x_value: x }),
            ("flashback", &buried, GameAction::CastFlashback { card_id: src, target: t(), additional_targets: a(), mode: None, x_value: x }),
            ("aftermath", &buried, GameAction::CastAftermath { card_id: src, target: t(), additional_targets: a(), mode: None, x_value: x }),
        ],
    };
    let mut out = vec![];
    for (how, from, action) in runs {
        let mut g = from.clone();
        (g.players[me].wants_ui, g.players[me].manual_mana) = (true, true);
        g.decider = Box::new(AutoDecider);
        let before = holdings(&g, me);
        let mut offered: Vec<CardId> = vec![];
        let mut ok = g.perform_action(action).is_ok();
        for _ in 0..12 {
            let Some(d) = g.pending_decision.as_ref().map(|p| p.decision.clone()).filter(|_| ok) else { break };
            let reply = match &d {
                Decision::ChooseCards { candidates, min, .. } => {
                    offered.extend(candidates.iter().map(|c| c.0));
                    DecisionAnswer::Cards(candidates.iter().map(|c| c.0).take(*min as usize).collect())
                }
                Decision::ChooseTarget { legal, .. } => {
                    offered.extend(legal.iter().filter_map(|t| match t { Target::Permanent(id) => Some(*id), _ => None }));
                    legal.first().map_or(DecisionAnswer::DeclineTarget, |t| DecisionAnswer::Target(t.clone()))
                }
                Decision::Discard { hand, .. } => {
                    offered.extend(hand.iter().map(|c| c.0));
                    Yes.decide(&d)
                }
                _ => Yes.decide(&d),
            };
            ok = g.submit_decision(reply).is_ok();
        }
        // Refused, or resolved already (a mana ability): nothing to say.
        if !ok || g.stack.is_empty() { continue; }
        let after = holdings(&g, me);
        let name = |id: CardId| from.find_card_anywhere(id).map_or("", |c| c.definition.name);
        for &(id, zone, tapped) in before.iter().filter(|(id, ..)| *id != src) {
            if offered.contains(&id) || after.contains(&(id, zone, tapped)) { continue; }
            let other = before.iter().find(|(o, z, t)| {
                *o != id && *o != src && (*z, *t) == (zone, tapped) && after.contains(&(*o, *z, *t)) && name(*o) == name(id)
            });
            if other.is_some() {
                out.push(format!("{how} gave up {} ({zone}) unasked", name(id)));
                break;
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// What has become of `id`: zone, controller, tapped, damage, counters, body.
fn fate(g: &GameState, id: CardId) -> String {
    if let Some(c) = g.battlefield_find(id) {
        let body = g.computed_permanent(id).map(|c| (c.power, c.toughness, c.keywords().len(), c.card_types().len()));
        let counters: Vec<_> = c.counters.iter().collect();
        return format!("bf p{} t{} d{} {counters:?} {body:?} to {:?}", c.controller, c.tapped, c.damage, c.attached_to.is_some());
    }
    let zone = |p: &crabomination::player::Player| {
        if p.hand.iter().any(|c| c.id == id) { "hand" } else if p.graveyard.iter().any(|c| c.id == id) { "gy" } else if p.library.iter().any(|c| c.id == id) { "lib" } else { "" }
    };
    if g.exile.iter().any(|c| c.id == id) { return "exile".into(); }
    g.players.iter().map(zone).find(|z| !z.is_empty()).unwrap_or("gone").into()
}

/// Everyone is a person and has two of everything; whatever befalls one twin and not the other was a target, or was
/// offered to somebody (CR 608.2d). A row is a lead: an effect may read the cards' order (the top of a graveyard).
pub fn singled(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if !matches!(ev, "self" | "etb" | "act0" | "act1" | "act2" | "upkeep" | "combat" | "end" | "o-upkeep" | "o-end") { return None; }
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let mut twins: Vec<(CardId, CardId, &'static str)> = vec![];
    for s in 0..b.g.players.len() {
        let spare = |id: CardId| id != b.src && !b.g.players.iter().any(|p| p.commanders.contains(&id));
        let board: Vec<_> = b.g.battlefield.iter().filter(|c| c.controller == s && spare(c.id)).map(|c| (c.id, c.definition.arc())).collect();
        let hand: Vec<_> = b.g.players[s].hand.iter().filter(|c| spare(c.id)).map(|c| (c.id, c.definition.arc())).collect();
        let buried: Vec<_> = b.g.players[s].graveyard.iter().map(|c| (c.id, c.definition.arc())).collect();
        for (id, d) in board {
            let t = b.g.add_card_to_battlefield(s, (*d).clone());
            b.g.clear_sickness(t);
            twins.push((id, t, d.name));
        }
        for (id, d) in hand { twins.push((id, b.g.add_card_to_hand(s, (*d).clone()), d.name)); }
        for (id, d) in buried { twins.push((id, b.g.add_card_to_graveyard(s, (*d).clone()), d.name)); }
    }
    for p in &mut b.g.players { (p.wants_ui, p.manual_mana) = (true, true); }
    twins.retain(|(x, y, _)| fate(&b.g, *x) == fate(&b.g, *y));
    AIMS.with_borrow_mut(Vec::clear);
    OFFERED.with_borrow_mut(Vec::clear);
    SINGLED.set(true);
    REFUSED.set(None);
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    for _ in 0..200 {
        for it in b.g.stack.iter() {
            let (StackItem::Trigger { target, additional_targets, .. } | StackItem::Spell { target, additional_targets, .. }) = it;
            let ids = target.iter().chain(additional_targets).filter_map(|t| match t { Target::Permanent(id) => Some(*id), _ => None });
            OFFERED.with_borrow_mut(|o| o.extend(ids));
        }
        answer(&mut b.g)?;
        if b.g.stack.is_empty() || b.g.is_game_over() { break; }
        pass(&mut b.g)?;
    }
    let mut out = vec![];
    OFFERED.with_borrow(|offered| {
        for (x, y, name) in &twins {
            let (a, c) = (fate(&b.g, *x), fate(&b.g, *y));
            // Tapped for mana: which source pays isn't this sweep's question.
            let paid = |f: &str| f.replace("ttrue", "tfalse");
            let mana = matches!(*name, "Sol Ring" | "Forest" | "Island" | "Swamp" | "Mountain" | "Plains") && paid(&a) == paid(&c);
            // What the card itself is on.
            let host = b.g.battlefield_find(b.src).and_then(|c| c.attached_to).is_some_and(|h| h == *x || h == *y);
            if a != c && !mana && !host && !offered.contains(x) && !offered.contains(y) {
                out.push(format!("{name}: {a} | {c}"));
            }
        }
    });
    out.truncate(3);
    (!out.is_empty()).then_some(out)
}

/// How the table stands for `me`: life, cards and board, mine less the others' average.
fn standing(g: &GameState, me: usize) -> f64 {
    let worth = |p: usize| {
        let pl = &g.players[p];
        if pl.eliminated { return -60.0; }
        let board: f64 = g.battlefield.iter().filter(|c| c.controller == p).map(|c| match g.computed_permanent(c.id) {
            Some(cp) if cp.card_types().contains(&crabomination::card::CardType::Creature) => {
                let awake = if c.tapped { 0.0 } else { 0.3 };
                1.0 + awake + 0.7 * f64::from(cp.power.max(0)) + 0.5 * f64::from((cp.toughness - c.damage as i32).max(0)) + 0.3 * cp.keywords().len() as f64
            }
            _ => 2.0 + if c.tapped { 0.0 } else { 0.3 },
        }).sum();
        f64::from(pl.life) * 0.5 + 2.0 * pl.hand.len() as f64 - 2.0 * f64::from(pl.poison_counters) + board
    };
    let foes: Vec<usize> = (0..g.players.len()).filter(|&p| p != me).collect();
    worth(me) - foes.iter().map(|&p| worth(p)).sum::<f64>() / foes.len() as f64 * 1.0
}

/// The one target of a seat nobody answers for, against every other it could have had: a row
/// is an aim at the wrong side, one the seat would have been better off reversing.
pub fn aimed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> { aim(def, ev, false) }

/// ... and an aim that changes nothing yet, whichever side it is on: a gift that waits (a granted ability, a delayed
/// trigger) aimed as if it were a blow (`theirs`), or a burden taken for a gift (`own`). Read each against its text.
pub fn idle(def: &CardDefinition, ev: &str) -> Option<Vec<String>> { aim(def, ev, true) }

fn aim(def: &CardDefinition, ev: &str, idle: bool) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let me = b.me;
    b.g.players[me].hostile_player_targets = true;
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    let src = b.src;
    let chosen = b.g.stack.iter().find_map(|i| match i {
        StackItem::Trigger { source, target: Some(t), additional_targets, controller, .. } if *source == src && *controller == me && additional_targets.is_empty() => Some(t.clone()),
        StackItem::Spell { card, target: Some(t), additional_targets, .. } if card.id == src && additional_targets.is_empty() => Some(t.clone()),
        _ => None,
    })?;
    let effect = b.g.stack.iter().find_map(|i| match i {
        StackItem::Trigger { source, effect, .. } if *source == src => Some(effect.as_ref().clone()),
        StackItem::Spell { card, .. } if card.id == src => Some(card.definition.effect.clone()),
        _ => None,
    })?;
    let run = |t: &Target| {
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        for i in g.stack.iter_mut() {
            match i {
                StackItem::Trigger { source, target, .. } if *source == src => *target = Some(t.clone()),
                StackItem::Spell { card, target, .. } if card.id == src => *target = Some(t.clone()),
                _ => {}
            }
        }
        drain(&mut g).then(|| standing(&g, me))
    };
    let side = |t: &Target| match t {
        Target::Player(p) => *p == me,
        Target::Permanent(id) => b.g.battlefield_find(*id).map_or_else(|| b.g.players[me].graveyard.iter().any(|c| c.id == *id), |c| c.controller == me),
        #[allow(unreachable_patterns)]
        _ => true,
    };
    let now = run(&chosen)?;
    let mut best: Option<(f64, Target)> = None;
    for t in b.g.enumerate_legal_targets_with_source(&effect, me, Some(src)) {
        if side(&t) == side(&chosen) { continue; }
        if let Some(s) = run(&t) && best.as_ref().is_none_or(|(b, _)| s > *b) { best = Some((s, t)); }
    }
    let (s, t) = best?;
    if idle {
        let quiet = effect.requires_target() && matches!(chosen, Target::Permanent(_)) && (s - now).abs() < 0.05;
        let kind = format!("{effect:?}");
        return quiet.then(|| vec![if side(&chosen) { "own" } else { "theirs" }.into(), kind.chars().take(170).collect()]);
    }
    let name = |t: &Target| everything(&b.g).into_iter().find(|(o, _)| o == t).map_or_else(|| format!("{t:?}"), |(_, n)| n);
    (s > now + 1.5).then(|| vec![format!("{:.1}: {} at {now:.1}, {} at {s:.1}", s - now, name(&chosen), name(&t))])
}
