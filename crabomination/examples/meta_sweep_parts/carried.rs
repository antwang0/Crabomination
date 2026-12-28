//! `meta_sweep carried`: every way to play a card that the client offers a person can be carried through. The action goes out as
//! the client sends it, no target named; each question is answered, with the first of what it offers and again with the last; and
//! the spell is cast (CR 601.2: a cast that can't be completed was never to be offered).

use super::*;

/// Each way of playing `id` that `seat` is offered.
fn ways(g: &GameState, seat: usize, id: CardId) -> Vec<(String, GameAction)> {
    use GameAction as A;
    let a = g.compute_hand_affordances(seat);
    let (card_id, target, mode, x_value) = (id, None, None, None);
    let additional_targets = Vec::new;
    let mut out: Vec<(String, GameAction)> = vec![];
    let mut on = |list: &[CardId], name: &str, act: GameAction| if list.contains(&id) { out.push((name.into(), act)); };
    on(&a.castable, "cast", A::CastSpell { card_id, target, additional_targets: additional_targets(), mode, x_value });
    on(&a.kickable, "kicked", A::CastSpellKicked { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.buyback, "buyback", A::CastSpellBuyback { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.adventurable, "adventure", A::CastAdventure { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.omenable, "omen", A::CastOmen { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.splittable_right, "right half", A::CastSplitRight { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.squadable, "squad", A::CastSpellSquad { card_id, times: 1, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.replicatable, "replicate", A::CastSpellReplicate { card_id, times: 1, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.multikickable, "multikicked", A::CastSpellMultikicked { card_id, times: 1, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.morphable, "face down", A::CastFaceDown { card_id });
    on(&a.back_castable, "back", A::CastSpellBack { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.prototypable, "prototype", A::CastPrototype { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    on(&a.free_castable, "free", A::CastFromZoneWithoutPaying { card_id, target: None, additional_targets: additional_targets(), mode, x_value });
    for list in [&a.alt_castable, &a.dashable, &a.blitzable, &a.warpable] {
        on(list, "alternative", A::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: additional_targets(), mode, x_value });
    }
    if a.bargainable.contains(&id) {
        let token = g.battlefield.iter().find(|c| c.controller == seat && c.definition.is_artifact()).map(|c| c.id);
        out.push(("bargained".into(), A::CastSpellBargain { card_id, sacrifice: token, target: None, additional_targets: vec![], mode, x_value }));
    }
    for (_, sets) in a.kicker_option_sets.iter().filter(|s| s.0 == id) {
        for kickers in sets { out.push((format!("kicked {kickers:?}"), A::CastSpellKickers { card_id, kickers: kickers.clone(), target: None, additional_targets: vec![], mode, x_value })); }
    }
    for (_, door) in a.room_castable.iter().filter(|r| r.0 == id) { out.push((format!("door {door}"), A::CastRoomDoor { card_id, right: *door == 1 })); }
    for w in a.play_ways.iter().filter(|w| w.card == id && !matches!(w.action, A::Cycle { .. } | A::Landcycle { .. } | A::SuspendX { .. } | A::Ninjutsu { .. })) {
        out.push((w.label.clone(), w.action.clone()));
    }
    for &(_, ability_index) in a.activatable_abilities.iter().filter(|x| x.0 == id && x.1 < g.find_card_anywhere(id).map_or(0, |c| c.definition.activated_abilities.len())) {
        out.push((format!("ability {ability_index}"), A::ActivateAbility { card_id, ability_index, target: None, additional_targets: vec![], x_value, mode }));
    }
    for &(_, ability_index) in a.activatable_loyalty.iter().filter(|x| x.0 == id) {
        out.push((format!("loyalty {ability_index}"), A::ActivateLoyaltyAbility { card_id, ability_index, target: None, x_value }));
    }
    if a.castable_graveyard.contains(&id) {
        let d = &g.find_card_anywhere(id).unwrap().definition;
        let act = if d.has_escape().is_some() {
            A::CastEscape { card_id, target: None, additional_targets: vec![], mode, x_value, exile_cards: vec![] }
        } else if d.keywords.iter().any(|k| matches!(k, crabomination::card::Keyword::Disturb(_))) {
            A::CastDisturb { card_id, target: None, additional_targets: vec![] }
        } else {
            A::CastFlashback { card_id, target: None, additional_targets: vec![], mode, x_value }
        };
        out.push(("flashback".into(), act));
    }
    out
}

/// `answer`'s, or the last of what is offered.
fn say(d: &Decision, last: bool) -> DecisionAnswer {
    match d {
        Decision::ChooseTarget { legal, .. } if last => DecisionAnswer::Target(legal.last().cloned().unwrap_or(Target::Player(0))),
        Decision::ChooseCards { candidates, eligible, min, max, .. } => {
            let ok = |id: &CardId| eligible.as_ref().is_none_or(|e| e.contains(id));
            let mut ids: Vec<CardId> = candidates.iter().map(|c| c.0).filter(ok).collect();
            if last { ids.reverse(); }
            ids.truncate((*min).max(1).min(*max) as usize);
            DecisionAnswer::Cards(ids)
        }
        Decision::ChooseOption { options, .. } if last => DecisionAnswer::Amount(options.len().saturating_sub(1) as u32),
        Decision::ChooseAmount { max, .. } => DecisionAnswer::Amount((*max).min(if last { 2 } else { 1 })),
        d => Yes.decide(d),
    }
}

pub fn carried(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.is_land() && ev != "upkeep" { return None; }
    let mut b = with(def, if ev == "upkeep" { ev } else { "etb" });
    match ev {
        "self" => {}
        "upkeep" => b.g.battlefield_find_mut(b.src)?.summoning_sick = false,
        "die" => {
            let i = b.g.players[b.me].hand.iter().position(|c| c.id == b.src)?;
            let c = b.g.players[b.me].hand.remove(i);
            b.g.players[b.me].graveyard.push(c);
        }
        _ => return None,
    }
    let p = &mut b.g.players[b.me];
    for c in crabomination::mana::Color::ALL { p.mana_pool.add(c, 9); }
    p.mana_pool.add_colorless(20);
    (p.wants_ui, p.manual_mana) = (true, true);
    let mut out = vec![];
    for (name, action) in ways(&b.g, b.me, b.src) {
        for last in [false, true] {
            let start = |action: GameAction| {
                let mut g = b.g.clone();
                g.decider = Box::new(Yes);
                let done = g.perform_action(action).map(|_| ()).map_err(|e| format!("{e:?}"));
                (g, done)
            };
            let drive = |(mut g, mut done): (GameState, Result<(), String>)| {
                let mut asked = 0;
                while done.is_ok() && let Some(d) = g.pending_decision.as_ref().map(|p| p.decision.clone()) {
                    asked += 1;
                    if asked > 60 { return Some(format!("asks without end: {d:?}")); }
                    let a = say(&d, last);
                    let about = || format!("{d:?}").chars().take(230).collect::<String>();
                    done = g.submit_decision(a.clone()).map(|_| ()).map_err(|e| format!("{e:?} after {a:?} to {}", about()));
                }
                let there = g.stack.iter().any(|i| matches!(i, StackItem::Spell { card, .. } if card.id == b.src)) || ev == "upkeep" || g.battlefield_find(b.src).is_some();
                done.err().or_else(|| (!there).then(|| "nothing cast".into()))
            };
            let mut wrong = drive(start(action.clone()));
            // The client asks for the first target of a card's front itself, and of an ability.
            let index = || name.split(' ').nth(1)?.parse::<usize>().ok();
            let effect = match name.split(' ').next() {
                Some("ability") => index().map(|i| &def.activated_abilities[i].effect),
                Some("loyalty") => index().map(|i| &def.loyalty_abilities[i].effect),
                _ => Some(&def.effect),
            }?;
            if wrong.is_some() && effect.requires_target() && (name.starts_with("ability") || name.starts_with("loyalty") || matches!(name.as_str(), "cast" | "kicked" | "buyback" | "bargained" | "free" | "flashback") || name.starts_with("kicked [")) {
                let mut legal = b.g.enumerate_legal_targets_with_source(effect, b.me, Some(b.src));
                if last { legal.reverse(); }
                let taken = legal.into_iter().find_map(|t| {
                    let mut aimed = action.clone();
                    *aimed.target_slot()? = Some(t);
                    Some(start(aimed)).filter(|s| s.1.is_ok())
                });
                if let Some(s) = taken { wrong = drive(s); }
            }
            let Some(wrong) = wrong else { continue };
            out.push(format!("{name}{}: {wrong}", if last { " (last)" } else { "" }));
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

pub const ZONES: [&str; 4] = ["hand", "grave", "exiled", "command"];

thread_local! {
    /// How often the Swiftspear beside it heard the last cast.
    static HEARD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The card in `zone`, castable from it, by a person with mana to spare, and the ways it can be.
fn rig(def: &CardDefinition, zone: &str) -> Option<(Board, Vec<(String, GameAction)>)> {
    if def.is_land() && def.back_face.is_none() { return None; }
    let mut b = with(def, "etb");
    let (me, id) = (b.me, b.src);
    if zone != "hand" {
        let i = b.g.players[me].hand.iter().position(|c| c.id == id)?;
        let c = b.g.players[me].hand.remove(i);
        match zone {
            "grave" => b.g.players[me].graveyard.push(c),
            "command" => {
                if !(def.is_creature() && def.supertypes.contains(&crabomination::card::Supertype::Legendary)) { return None; }
                b.g.players[me].commanders.push(id);
                b.g.players[me].command.push(c);
            }
            _ => {
                b.g.exile.push(c);
                let what = Selector::ExactObjects(vec![id]);
                let may = Effect::GrantMayPlay { what, duration: crabomination::card::MayPlayDuration::EndOfThisTurn, to_owner: false, exile_after: false, pay_own_cost: true, any_color: false };
                b.g.resolve_effect(&may, &EffectContext::for_spell(me, None, 0, 0)).ok()?;
            }
        }
    }
    b.g.add_card_to_battlefield(me, catalog::monastery_swiftspear());
    // Mana is what floats, and there is something to aim at.
    b.g.battlefield.retain(|c| c.controller != me || c.definition.is_creature() || c.definition.name == "Glorious Anthem");
    let p = &mut b.g.players[me];
    for c in crabomination::mana::Color::ALL { p.mana_pool.add(c, 9); }
    p.mana_pool.add_colorless(20);
    (p.wants_ui, p.manual_mana) = (true, true);
    let mut list = ways(&b.g, me, id);
    if zone == "command" {
        list.push(("command".into(), GameAction::CastFromCommandZone { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }));
    }
    Some((b, list))
}

/// The spell's name and what it took, once it is on the stack, with `lock` in play.
fn spent(b: &Board, lock: Option<(CardDefinition, Option<&'static str>)>, action: &GameAction) -> Option<(&'static str, u32)> {
    let (me, id) = (b.me, b.src);
    let mut g = b.g.clone();
    g.decider = Box::new(Yes);
    if let Some((lock, name)) = lock {
        let c = g.add_card_to_battlefield(b.seat[1], lock);
        g.battlefield_find_mut(c)?.named_card = name.map(Into::into);
        if name.is_none() && g.battlefield_find(c)?.definition.name == "Rule of Law" { g.players[me].spells_cast_this_game_turn = 1; }
    }
    let had = g.players[me].mana_pool.total();
    g.perform_action(action.clone()).ok()?;
    for _ in 0..40 {
        let Some(d) = g.pending_decision.as_ref().map(|p| p.decision.clone()) else { break };
        g.submit_decision(say(&d, false)).ok()?;
    }
    HEARD.set(g.stack.iter().filter(|i| matches!(i, StackItem::Trigger { source, .. } if g.battlefield_find(*source).is_some_and(|c| c.definition.name == "Monastery Swiftspear"))).count());
    let name = g.stack.iter().find_map(|i| match i { StackItem::Spell { card, .. } if card.id == id => Some(if card.face_down { "" } else { card.definition.name }), _ => None })?;
    Some((name, had.saturating_sub(g.players[me].mana_pool.total())))
}

/// `barred`: whichever way a card is cast, a rule about casting is asked: its name forbidden (Meddling Mage), one spell a turn (Rule of
/// Law), {1} more (Sphere of Resistance), three mana at the least (Trinisphere),
/// no alternative costs (Htbr). A row is a way round one (CR 601.2a, 601.2f, 601.3).
pub fn barred(def: &CardDefinition, zone: &str) -> Option<Vec<String>> {
    let (b, list) = rig(def, zone)?;
    let cast = |lock, action: &GameAction| spent(&b, lock, action);
    let mut out = vec![];
    for (what, action) in list {
        if what.starts_with("ability") || what.starts_with("loyalty") { continue; }
        let Some((name, n)) = cast(None, &action) else { continue };
        // Prowess and Thalia agree on what a noncreature spell is.
        let noncreature = HEARD.get() > 0;
        match cast(Some((catalog::thalia_guardian_of_thraben(), None)), &action) {
            Some((_, m)) if m == n + u32::from(noncreature) => {}
            m => out.push(format!("{what}: {n}, noncreature {noncreature}, under Thalia {:?}", m.map(|m| m.1))),
        }
        // An Adventure is cast by the name of that half: one of the card's names stops it.
        let mut names = vec![name, def.name];
        names.extend(def.has_adventure().map(|a| a.name));
        names.extend(def.has_omen().map(|a| a.name));
        names.extend([def.half_name(0), def.half_name(1)]);
        if !name.is_empty() && names.iter().all(|n| cast(Some((catalog::meddling_mage(), Some(n))), &action).is_some()) { out.push(format!("{what}: named {name}")); }
        if cast(Some((catalog::rule_of_law(), None)), &action).is_some() { out.push(format!("{what}: a second spell")); }
        // An alternative cost, or none, and nothing else (CR 118.9).
        let else_cost = ["alternative", "Cast for ", "flashback", "Flashback", "Bestow", "Mutate", "face down", "Cast it face down", "free", "Escape", "Cast it plotted", "Cast it foretold"]
            .iter()
            .any(|w| what.starts_with(w));
        if cast(Some((catalog::htbr_racetrack_referee(), None)), &action).is_some() == else_cost { out.push(format!("{what}: under Htbr")); }
        match cast(Some((catalog::sphere_of_resistance(), None)), &action) {
            Some((_, m)) if m == n + 1 => {}
            m => out.push(format!("{what}: {n}, under a Sphere {:?}", m.map(|m| m.1))),
        }
        match cast(Some((catalog::trinisphere(), None)), &action) {
            Some((_, m)) if m == n.max(3) => {}
            m => out.push(format!("{what}: {n}, under a Trinisphere {:?}", m.map(|m| m.1))),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `labelled`: the price a way to cast is offered at is the price it takes, with nothing about, {1} more on every spell, or {1} less.
pub fn labelled(def: &CardDefinition, zone: &str) -> Option<Vec<String>> {
    let (b, _) = rig(def, zone)?;
    let mut out = vec![];
    for (about, extra) in [("", None), ("Sphere", Some(catalog::sphere_of_resistance())), ("Helm", Some(catalog::helm_of_awakening()))] {
        let mut b = Board { g: b.g.clone(), ..b };
        if let Some(d) = extra { b.g.add_card_to_battlefield(b.seat[1], d); }
        let view = crabomination::server::view::project(&b.g, b.me);
        let hand = view.players.iter().find(|p| p.seat == b.me)?.hand.iter().find_map(|c| match c {
            crabomination::net::HandCardView::Known(k) if k.id == b.src => Some(k.clone()),
            _ => None,
        });
        for (what, action) in ways(&b.g, b.me, b.src) {
            // These name what is paid beside the cost.
            if ["Cast kicked", "Cast with", "Replicate"].iter().any(|w| what.starts_with(w)) { continue; }
            let label = match (&hand, what.as_str()) {
                (Some(k), "alternative") => k.alt_cost_label.clone(),
                (Some(k), "right half") => k.split_right_cost_label.clone(),
                (_, "face down") => format!("{{{}}}", view.face_down_cast_cost),
                _ => what.clone(),
            };
            // The last run of symbols in the label, if it is plain mana.
            let Some(from) = label.rfind("{").and_then(|end| label[..end].rfind(|c: char| c == ' ').map(|i| i + 1).or(Some(0))) else { continue };
            let price: u32 = label[from..].split(['{', '}']).filter(|t| !t.is_empty() && !t.contains(' ')).map(|t| t.parse().unwrap_or(if t == "X" { 0 } else { 1 })).sum();
            let Some((_, n)) = spent(&b, None, &action) else { continue };
            if n != price { out.push(format!("{what} [{label}] {about}: takes {n}")); }
        }
    }
    (!out.is_empty()).then_some(out)
}
