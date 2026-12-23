//! `meta_sweep`'s relations for a player who leaves the game (CR 800.4).

use super::*;

/// The shared board from the chair of the seat that will leave, `def` theirs;
/// `None` leaves the card out.
fn leaver(def: Option<&CardDefinition>, ev: &str) -> Board {
    static B: std::sync::OnceLock<Board> = std::sync::OnceLock::new();
    let base = B.get_or_init(|| board(&catalog::grizzly_bears(), 2, false));
    let mut g = base.g.clone();
    g.decider = Box::new(Yes);
    let mut src = base.src;
    if let Some(def) = def {
        if matches!(ev, "etb" | "self") {
            src = g.add_card_to_hand(base.me, def.clone());
        } else {
            src = g.add_card_to_battlefield(base.me, def.clone());
            g.clear_sickness(src);
            if def.is_aura() || def.subtypes.artifact_subtypes.iter().any(|t| format!("{t:?}") == "Equipment") {
                let host = g.battlefield.iter().find(|c| c.controller == base.me && c.definition.is_creature()).map(|c| c.id);
                g.battlefield_find_mut(src).unwrap().attached_to = host;
            }
        }
    }
    Board { g, me: base.me, src, seat: base.seat }
}

fn go(b: &mut Board, ev: &str) -> Option<()> {
    if ev == "self" { cast_me(b) } else { fire(b, ev).map(|_| ()) }
}

/// The stack empties and the table plays on to the next turn's main phase.
fn play_on(g: &mut GameState) -> bool {
    if !drain(g) { return false; }
    let turn = g.turn_number;
    for _ in 0..80 {
        if g.is_game_over() || (g.turn_number > turn && g.step == TurnStep::PreCombatMain) { return true; }
        if pass(g).is_none() { return false; }
    }
    false
}

/// What the seats of `who` see, and whatever `gone` still has a hand in.
fn table(g: &GameState, who: &[usize], gone: usize, skip: &[CardId]) -> Vec<String> {
    let mut out = digest(g, who, skip);
    // A walk through the stack and the turns leaves mana behind by its length.
    for l in &mut out { if l.starts_with('p') { l.truncate(l.find(" mana ").unwrap_or(l.len())); } }
    for c in g.battlefield.iter().chain(g.exile.iter()).chain(g.players.iter().flat_map(|p| p.hand.iter().chain(p.library.iter()).chain(p.graveyard.iter()))) {
        if c.owner == gone { out.push(format!("left behind {}", c.definition.name)); }
    }
    for c in g.battlefield.iter().filter(|c| c.controller == gone) { out.push(format!("still held {}", c.definition.name)); }
    out
}

/// The leaver's card does `ev` and they concede with it on the stack: as if the
/// card had never been (CR 800.4a / 800.4d).
pub fn quit(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if ev == "damage" { return None; }
    let mut c = leaver(Some(def), ev);
    go(&mut c, ev)?;
    // Without the card, each event ends one way.
    static BARE: std::sync::Mutex<std::collections::BTreeMap<String, Vec<String>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
    let end = |mut b: Board| {
        b.g.concede(b.me);
        if !play_on(&mut b.g) { return vec!["stuck".into()]; }
        table(&b.g, &b.seat[1..], b.me, &[])
    };
    let quiet = matches!(ev, "etb" | "self") || ev.starts_with("act");
    let bare = if ev == "attack" {
        let mut a = leaver(Some(&blank_of(def)), ev);
        go(&mut a, ev)?;
        end(a)
    } else {
        let known = BARE.lock().unwrap().get(ev).cloned();
        match known {
            Some(v) => v,
            None => {
                let mut a = leaver(None, ev);
                if !quiet { go(&mut a, ev)?; }
                let v = end(a);
                BARE.lock().unwrap().insert(ev.to_string(), v.clone());
                v
            }
        }
    };
    diff(bare, end(c))
}

/// The leaver's card did `ev`; that it left the battlefield just before they
/// did makes no difference (CR 800.4a / 610.3).
pub fn parted(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = leaver(Some(def), ev);
    go(&mut b, ev)?;
    if !drain(&mut b.g) || b.g.battlefield_find(b.src).is_none() { return None; }
    let mut a = b.g.clone();
    a.decider = Box::new(Yes);
    bounce(&mut a, b.src);
    let mut c = b.g;
    for g in [&mut a, &mut c] {
        g.concede(b.me);
        if !play_on(g) { return Some(vec!["stuck".into()]); }
    }
    diff(table(&a, &b.seat[1..], b.me, &[]), table(&c, &b.seat[1..], b.me, &[]))
}

/// Seat 0's permanent, held a while by a seat that then left, is as it was.
pub fn returned(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |held: bool| {
        let mut b = with(def, ev);
        let thief = b.seat[3];
        if held {
            upon(&mut b.g, thief, b.src, Effect::GainControl { what: Selector::Target(0), to: None, duration: crabomination::effect::Duration::Permanent });
        }
        b.g.concede(thief);
        while !b.g.stack.is_empty() { b.g.stack.remove(0); }
        b.g.clear_sickness(b.src);
        let done = fire(&mut b, ev).is_some();
        if !drain(&mut b.g) { return None; }
        let mut out = table(&b.g, &b.seat[..3], thief, &[]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Seat 0's ability from a card the leaver owns: the card goes with them, the
/// ability is seat 0's and resolves as if it had been exiled (CR 113.7a).
pub fn willed(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, ev);
    let (src, owner) = (b.src, b.seat[3]);
    let c = b.g.battlefield_find_mut(src)?;
    c.owner = owner;
    c.add_counters(CounterType::PlusOnePlusOne, 3);
    fire(&mut b, ev)?;
    if !b.g.stack.iter().any(|i| matches!(i, StackItem::Trigger { source, .. } if *source == src)) { return None; }
    let mut a = b.g.clone();
    a.decider = Box::new(Yes);
    let mut c = b.g;
    bounce(&mut a, src);
    for g in [&mut a, &mut c] {
        g.concede(owner);
        if !play_on(g) { return Some(vec!["stuck".into()]); }
    }
    diff(table(&a, &b.seat[..3], owner, &[src]), table(&c, &b.seat[..3], owner, &[src]))
}

/// Whether anything on the stack names `seat` or a permanent of theirs.
fn names(g: &GameState, seat: usize) -> bool {
    g.stack.iter().any(|it| {
        let (StackItem::Trigger { target, additional_targets, .. } | StackItem::Spell { target, additional_targets, .. }) = it;
        target.iter().chain(additional_targets).any(|t| match t {
            Target::Player(p) => *p == seat,
            Target::Permanent(id) => g.battlefield_find(*id).is_some_and(|c| c.owner == seat || c.controller == seat)
                || g.players[seat].graveyard.iter().any(|c| c.id == *id),
        })
    })
}

/// A seat nothing names leaves in response, or left just before the event: what
/// resolves counts the same players (CR 800.4).
pub fn thinned(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |first: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        let gone = b.seat[2];
        if first { b.g.concede(gone); }
        go(&mut b, ev)?;
        if !first {
            if names(&b.g, gone) { return None; }
            b.g.concede(gone);
        }
        if !play_on(&mut b.g) { return Some(vec!["stuck".into()]); }
        Some(table(&b.g, &[b.seat[0], b.seat[1], b.seat[3]], gone, &[]))
    };
    diff(run(true)?, run(false)?)
}

/// Every target is the leaver or theirs: nothing happens (CR 608.2b).
pub fn vain(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    // `cast_me` hands a permanent spell its own trigger's aim.
    if ev == "self" && !(def.is_instant() || def.is_sorcery() || def.is_aura()) { return None; }
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let gone = b.seat[3];
    go(&mut b, ev)?;
    let mut mine = vec![];
    for (i, it) in b.g.stack.iter().enumerate() {
        let (src, target, more) = match it {
            StackItem::Trigger { source, target, additional_targets, .. } => (*source, target, additional_targets),
            StackItem::Spell { card, target, additional_targets, .. } => (card.id, target, additional_targets),
        };
        if src != b.src { continue; }
        target.as_ref()?;
        for t in target.iter().chain(more) {
            let theirs = match t {
                Target::Player(p) => *p == gone,
                Target::Permanent(id) => b.g.battlefield_find(*id).is_some_and(|c| c.owner == gone) || b.g.players[gone].graveyard.iter().any(|c| c.id == *id),
            };
            if !theirs { return None; }
        }
        mine.push(i);
    }
    if mine.len() != 1 { return None; }
    b.g.concede(gone);
    let at = b.g.stack.iter().position(|it| match it {
        StackItem::Trigger { source, .. } => *source == b.src,
        StackItem::Spell { card, .. } => card.id == b.src,
    })?;
    let mut a = b.g.clone();
    a.decider = Box::new(Yes);
    a.stack.remove(at);
    let mut c = b.g;
    if std::env::var_os("DBG").is_some() { for it in c.stack.iter() { eprintln!("{it:?}"); } }
    if !play_on(&mut a) || !play_on(&mut c) { return Some(vec!["stuck".into()]); }
    diff(table(&a, &b.seat[..3], gone, &[b.src]), table(&c, &b.seat[..3], gone, &[b.src]))
}

/// A card off the battlefield aimed at by a slot whose filter names no zone
/// (CR 109.2: "target creature" is a permanent).
pub fn astray(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    go(&mut b, ev)?;
    let g = &b.g;
    let mut out = vec![];
    for it in g.stack.iter() {
        let (src, effect, mode, target, more) = match it {
            StackItem::Trigger { source, effect, mode, target, additional_targets, .. } => (*source, &**effect, *mode, target, additional_targets),
            StackItem::Spell { card, mode, target, additional_targets, .. } => (card.id, &card.definition.effect, *mode, target, additional_targets),
        };
        if src != b.src { continue; }
        for (i, t) in target.iter().chain(more).enumerate() {
            let Target::Permanent(id) = t else { continue };
            let at = if g.exile.iter().any(|c| c.id == *id) { "exile" }
                else if g.players.iter().any(|p| p.graveyard.iter().any(|c| c.id == *id)) { "graveyard" }
                else { continue };
            let Some(f) = effect.target_filter_for_slot_in_mode(i as u8, Some(mode.unwrap_or(0))) else { continue };
            if !f.mentions_offboard_zone() { out.push(format!("slot {i} {at}: {f:?}")); }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The leaver's card did `ev`: they concede at once, or as the next turn
/// begins. A turn later the table is the same, whatever lasted "this turn"
/// gone with it (CR 514.2 / 800.4k).
pub fn faded(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    // What the card's own presence does to that turn is no leftover.
    if ev.starts_with("o-") || matches!(ev, "upkeep" | "end" | "combat" | "attack" | "blocked" | "damage") { return None; }
    let mut b = leaver(Some(def), ev);
    go(&mut b, ev)?;
    if !drain(&mut b.g) { return None; }
    upon(&mut b.g, b.me, b.src, Effect::Exile { what: Selector::Target(0) });
    b.g.check_state_based_actions();
    if !drain(&mut b.g) { return None; }
    let run = |later: bool| {
        let mut g = b.g.clone();
        g.decider = Box::new(Yes);
        if later && !play_on(&mut g) { return None; }
        g.concede(b.me);
        if !later && !play_on(&mut g) { return None; }
        if !play_on(&mut g) { return None; }
        let mut out = table(&g, &b.seat[1..], b.me, &[]);
        for c in g.battlefield.iter() {
            if let Some(cp) = g.computed_permanent(c.id) {
                out.push(format!("kw {} p{} {:?} {:?}", c.definition.name, c.controller, cp.keywords(), cp.card_types()));
            }
        }
        out.sort();
        Some(out)
    };
    diff(run(true)?, run(false)?)
}

/// Seat 0's permanent is its commander or isn't: the same unless its text
/// speaks of one, or it dies or is exiled (CR 903.3).
pub fn crowned(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |crown: bool| {
        let mut b = with(def, if ev == "self" { "etb" } else { ev });
        if crown { b.g.players[b.me].commanders.push(b.src); }
        let done = go(&mut b, ev).is_some();
        if !play_on(&mut b.g) { return None; }
        // It goes home where the card would lie in a graveyard or exile.
        let mut out = table(&b.g, &b.seat, usize::MAX, &[b.src]);
        out.push(portrait(&b.g, b.src));
        out.push(format!("done {done}"));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}

/// Mid-combat (CR 506.4 / 800.4a): the card (or its bearer) attacks the next
/// seat, and seat 3 leaves once blockers may be declared, a Serra Angel on it
/// (`attack`) or not. Or (`o-attack`) seat 3 is who attacked, and leaves.
pub fn midway(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let run = |both: bool| {
        let mut b = with(def, ev);
        let (me, foe, gone) = (b.me, b.seat[1], b.seat[3]);
        let angel = |g: &GameState, s: usize| g.battlefield.iter().find(|c| c.controller == s && c.definition.name == "Serra Angel").map(|c| c.id);
        let g = &mut b.g;
        let mut attacks = vec![];
        if ev == "attack" {
            let body = if g.battlefield_find(b.src)?.definition.is_creature() { b.src } else { g.battlefield_find(b.src)?.attached_to? };
            attacks.push(Attack { attacker: body, target: AttackTarget::Player(foe) });
            if both { attacks.push(Attack { attacker: angel(g, me)?, target: AttackTarget::Player(gone) }); }
        } else {
            g.active_player_idx = gone;
            g.priority.player_with_priority = gone;
            if both { attacks.push(Attack { attacker: angel(g, gone)?, target: AttackTarget::Player(me) }); }
        }
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(attacks)).ok()?;
        if !drain(g) { return None; }
        for _ in 0..10 { if g.step != TurnStep::DeclareAttackers { break; } pass(g)?; }
        g.concede(gone);
        if !play_on(g) { return Some(vec!["stuck".into()]); }
        let mut out = table(g, &b.seat[..3], gone, &[]);
        out.push(portrait(g, b.src));
        Some(out)
    };
    diff(run(false)?, run(true)?)
}
