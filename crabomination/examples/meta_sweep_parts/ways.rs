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
    ("spell", &["hand", "exile", "free"]),
    ("bolt", &["hand", "exile", "free", "flashback"]),
    ("activate", &["ability", "equip", "crew", "reconfigure", "saddle", "cycle", "landcycle", "reinforce", "graveyard"]),
    ("leave", &["exile", "hand", "enter", "library", "cost", "flashback"]),
    ("bin", &["discard", "mill", "die", "spell", "countered", "surveil"]),
    ("target", &["spell", "ability"]),
    ("strike", &["deal", "fight"]),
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

/// A card of no color for `act`'s other half.
fn prop(name: &'static str, card_types: Vec<CardType>) -> CardDefinition {
    CardDefinition { name, card_types, power: 1, toughness: 1, ..Default::default() }
}

/// The ways that are more than an effect or its cost: a spell cast out of a zone, an ability by its keyword, a card gone from a graveyard.
fn more(b: &mut Board, seat: usize, thing: &str, way: &str) -> Option<Vec<CardId>> {
    let src = b.src;
    let foe = if seat == b.me { b.seat[1] } else { b.me };
    let g = &mut b.g;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    let you = || Selector::Player(PlayerRef::You);
    let run = |g: &mut GameState, by: usize, effect: Effect, target: Option<Target>| {
        let e = g.resolve_effect(&effect, &EffectContext::for_spell(by, target, 0, 0)).ok()?;
        g.dispatch_triggers_for_events(&e);
        Some(())
    };
    let none = crabomination::mana::ManaCost::default;
    match thing {
        "spell" | "bolt" => {
            let id = g.add_card_to_hand(seat, if thing == "bolt" { catalog::lightning_bolt() } else { catalog::craw_wurm() });
            let target = (thing == "bolt").then_some(Target::Player(b.seat[2]));
            let pay = |g: &mut GameState| for c in crabomination::mana::Color::ALL { g.players[seat].mana_pool.add(c, 8); };
            let what = || Selector::ExactObjects(vec![id]);
            let away = |g: &mut GameState, to| { let _ = g.resolve_effect(&Effect::Move { what: what(), to }, &EffectContext::for_spell(seat, None, 0, 0)); };
            match way {
                "hand" => { pay(g); g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?; }
                "exile" => {
                    away(g, ZoneDest::Exile);
                    let may = Effect::GrantMayPlay { what: what(), duration: crabomination::card::MayPlayDuration::EndOfThisTurn, to_owner: false, exile_after: false, pay_own_cost: true, any_color: false };
                    g.resolve_effect(&may, &EffectContext::for_spell(seat, None, 0, 0)).ok()?;
                    pay(g);
                    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?;
                }
                "free" => {
                    away(g, ZoneDest::Exile);
                    let zone = crabomination::card::Zone::Exile;
                    run(g, seat, Effect::CastWithoutPayingImmediate { what: what(), source_zone: zone, exile_after: false, copy: false, reduce_generic: 0, pay_own_cost: false }, None)?;
                }
                _ => {
                    away(g, ZoneDest::Graveyard);
                    g.resolve_effect(&Effect::GrantFlashbackThisTurn { what: what() }, &EffectContext::for_spell(seat, None, 0, 0)).ok()?;
                    pay(g);
                    g.perform_action(GameAction::CastFlashback { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?;
                }
            }
            for p in &mut g.players { p.mana_pool = Default::default(); }
            Some(vec![id])
        }
        "activate" => {
            let mut d = prop("Gadget", vec![CardType::Artifact]);
            let helper = g.add_card_to_battlefield(seat, prop("Hand", vec![CardType::Creature]));
            g.clear_sickness(helper);
            let ability = |d: &mut CardDefinition, from_graveyard| d.activated_abilities.push(ActivatedAbility { effect: Effect::Noop, from_graveyard, ..Default::default() });
            use crabomination::card::Keyword;
            match way {
                "ability" => ability(&mut d, false),
                "graveyard" => ability(&mut d, true),
                "equip" => { d.keywords.push(Keyword::Equip(none())); d.subtypes.artifact_subtypes.push(crabomination::card::ArtifactSubtype::Equipment); }
                "reconfigure" => {
                    d.card_types.push(CardType::Creature);
                    d.keywords.push(Keyword::Reconfigure(none()));
                    d.subtypes.artifact_subtypes.push(crabomination::card::ArtifactSubtype::Equipment);
                }
                "crew" => { d.keywords.push(Keyword::Crew(1)); d.subtypes.artifact_subtypes.push(crabomination::card::ArtifactSubtype::Vehicle); }
                "saddle" => { d.card_types.push(CardType::Creature); d.keywords.push(Keyword::Saddle(1)); }
                "cycle" => d.keywords.push(Keyword::Cycling(none())),
                "landcycle" => d.keywords.push(Keyword::Landcycling(none(), crabomination::card::LandType::Forest)),
                _ => d.keywords.push(Keyword::Reinforce(1, none())),
            }
            let id = match way {
                "cycle" | "landcycle" | "reinforce" => g.add_card_to_hand(seat, d),
                "graveyard" => g.add_card_to_graveyard(seat, d),
                _ => g.add_card_to_battlefield(seat, d),
            };
            g.clear_sickness(id);
            g.perform_action(match way {
                "ability" | "graveyard" => GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None },
                "equip" => GameAction::Equip { equipment: id, target: helper },
                "reconfigure" => GameAction::Reconfigure { equipment: id, target: Some(helper) },
                "crew" => GameAction::Crew { vehicle: id, crew_creatures: vec![helper] },
                "saddle" => GameAction::Saddle { mount: id, creatures: vec![helper] },
                "cycle" => GameAction::Cycle { card_id: id, x_value: None },
                "landcycle" => GameAction::Landcycle { card_id: id },
                _ => GameAction::Reinforce { card_id: id, target: Target::Permanent(helper) },
            }).ok()?;
            Some(vec![id, helper])
        }
        "leave" => {
            let id = g.add_card_to_graveyard(seat, if way == "flashback" { catalog::lightning_bolt() } else { catalog::craw_wurm() });
            let what = Selector::ExactObjects(vec![id]);
            match way {
                "exile" => run(g, seat, Effect::Exile { what }, None)?,
                "hand" => run(g, seat, Effect::Move { what, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) }, None)?,
                "enter" => run(g, seat, Effect::Move { what, to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false } }, None)?,
                "library" => run(g, seat, Effect::Move { what, to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: crabomination::effect::LibraryPosition::Bottom } }, None)?,
                "cost" => {
                    let a = g.add_card_to_battlefield(seat, altar(Effect::Noop, "exhume"));
                    g.perform_action(GameAction::ActivateAbility { card_id: a, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).ok()?;
                    return Some(vec![id, a]);
                }
                _ => {
                    g.resolve_effect(&Effect::GrantFlashbackThisTurn { what }, &EffectContext::for_spell(seat, None, 0, 0)).ok()?;
                    g.players[seat].mana_pool.add(crabomination::mana::Color::Red, 1);
                    g.perform_action(GameAction::CastFlashback { card_id: id, target: Some(Target::Player(b.seat[2])), additional_targets: vec![], mode: None, x_value: None }).ok()?;
                }
            }
            Some(vec![id])
        }
        "bin" => {
            let id = match way {
                "die" => g.add_card_to_battlefield(seat, catalog::craw_wurm()),
                "mill" | "surveil" => {
                    let id = g.add_card_to_library(seat, catalog::craw_wurm());
                    let lib = &mut g.players[seat].library;
                    if let Some(i) = lib.iter().position(|c| c.id == id) { let c = lib.remove(i); lib.insert(0, c); }
                    id
                }
                "discard" => { g.players[seat].hand.clear(); g.add_card_to_hand(seat, catalog::craw_wurm()) }
                "spell" => g.add_card_to_hand(seat, CardDefinition { effect: Effect::Noop, ..prop("Craw Wurm", vec![CardType::Sorcery]) }),
                _ => g.add_card_to_hand(seat, catalog::craw_wurm()),
            };
            g.players[seat].hand.retain(|c| c.id == id);
            match way {
                "die" => run(g, seat, Effect::Destroy { what: Selector::ExactObjects(vec![id]) }, None)?,
                "mill" => run(g, seat, Effect::Mill { who: you(), amount: Value::ONE }, None)?,
                "surveil" => run(g, seat, Effect::Move { what: Selector::ExactObjects(vec![id]), to: ZoneDest::Graveyard }, None)?,
                "discard" => run(g, seat, Effect::Discard { who: you(), amount: Value::ONE, random: false }, None)?,
                _ => {
                    for c in crabomination::mana::Color::ALL { g.players[seat].mana_pool.add(c, 8); }
                    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).ok()?;
                    g.players[seat].mana_pool = Default::default();
                    if way == "countered" {
                        run(g, seat, Effect::CounterSpell { what: Selector::Target(0) }, Some(Target::Permanent(id)))?;
                    }
                }
            }
            Some(vec![id])
        }
        "target" => {
            g.battlefield_find(src).filter(|c| c.definition.is_creature())?;
            let touch = || Effect::PumpPT { what: Selector::TargetFiltered { slot: 0, filter: R::Creature }, power: Value::ONE, toughness: Value::ONE, duration: Duration::EndOfTurn };
            let target = Some(Target::Permanent(src));
            Some(vec![match way {
                "spell" => {
                    let id = g.add_card_to_hand(seat, CardDefinition { effect: touch(), ..prop("Touch", vec![CardType::Instant]) });
                    g.perform_action(GameAction::CastSpell { card_id: id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?;
                    id
                }
                "ability" => {
                    let id = g.add_card_to_battlefield(seat, altar(touch(), ""));
                    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target, additional_targets: vec![], x_value: None, mode: None }).ok()?;
                    id
                }
                _ => {
                    let id = g.add_card_to_battlefield(seat, prop("Altar", vec![CardType::Artifact]));
                    g.push_stack(TriggerPush::new(id, seat, touch()).target(target).build());
                    id
                }
            }])
        }
        "strike" => {
            if foe == b.me { return None; }
            let power = g.computed_permanent(src)?.power;
            g.battlefield_find(src).filter(|c| c.definition.is_creature())?;
            let wall = g.add_card_to_battlefield(foe, CardDefinition { power: 0, toughness: 60, ..prop("Wall", vec![CardType::Creature]) });
            let (a, w) = (Selector::ExactObjects(vec![src]), Selector::ExactObjects(vec![wall]));
            run(g, seat, if way == "fight" { Effect::Fight { attacker: a, defender: w } } else { Effect::DealDamageFrom { source: a, to: w, amount: Value::Const(power) } }, None)?;
            Some(vec![wall])
        }
        _ => None,
    }
}

/// `seat` does `thing` in this `way`, and what it set off waits on the stack.
fn act(b: &mut Board, seat: usize, thing: &str, way: &str) -> Option<Vec<CardId>> {
    if matches!(thing, "spell" | "bolt" | "activate" | "leave" | "bin" | "target" | "strike") { return more(b, seat, thing, way); }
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
        if std::env::var_os("DBG").is_some() {
            eprintln!("== {way}");
            for i in b.g.stack.iter() { eprintln!("{}", format!("{i:?}").chars().take(700).collect::<String>()); }
        }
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

/// A card the engine calls castable, on a board with something of everything, that a pod's bot never weighs casting.
pub fn unbotted(def: &CardDefinition) -> Option<Vec<String>> {
    let (weighed, _) = weighed(def)?;
    weighed.is_empty().then(|| vec!["never weighed".into()])
}

/// Whose thing each target of the casts a pod's bot weighs is: a boon aimed at them, or a curse at itself, is for a reader to spot.
pub fn sided(def: &CardDefinition) -> Option<Vec<String>> {
    let (weighed, b) = weighed(def)?;
    let whose = |t: &Target| match t {
        Target::Player(p) => if *p == b.me { "me".to_string() } else { "foe".into() },
        Target::Permanent(id) => {
            let c = b.g.battlefield_find(*id).or_else(|| b.g.find_card_anywhere(*id));
            c.map_or("?".into(), |c| format!("{}'s {}", if c.controller == b.me { "my" } else { "foe" }, c.definition.name))
        }
    };
    let mut rows: Vec<String> = weighed
        .iter()
        .filter_map(|a| {
            let (first, rest) = a.targets();
            let all: Vec<String> = first.into_iter().chain(rest).map(whose).collect();
            (!all.is_empty()).then(|| all.join(" + "))
        })
        .collect();
    rows.sort();
    rows.dedup();
    (!rows.is_empty()).then_some(rows)
}

/// A way of playing it the engine offers a person, from the hand, the graveyard or the command zone, that a pod's bot never weighs.
pub fn shunned(def: &CardDefinition) -> Option<Vec<String>> {
    let mut rows = vec![];
    for zone in ["hand", "graveyard", "command"] {
        let mut b = with(def, "etb");
        let g = &mut b.g;
        if zone != "hand" {
            let at = g.players[b.me].hand.iter().position(|c| c.id == b.src)?;
            let card = g.players[b.me].hand.remove(at);
            if zone == "graveyard" { g.players[b.me].graveyard.push(card); } else {
                g.players[b.me].commanders.push(b.src);
                g.players[b.me].command.push(card);
            }
        }
        rich(&mut b);
        let id = format!("{:?}", b.src);
        let kind = |a: &GameAction| format!("{a:?}").split([' ', '(']).next().unwrap_or_default().to_string();
        let weighed: Vec<String> = crabomination::server::bot::cast_proposals(&b.g, b.me)
            .iter()
            .filter(|a| format!("{a:?}").contains(&id))
            .map(kind)
            .collect();
        for w in b.g.compute_hand_affordances(b.me).play_ways {
            let row = format!("{zone} {}", kind(&w.action));
            // Pickers of their own: `cycling.rs`, `helper_cast.rs`.
            if matches!(&*kind(&w.action), "Cycle" | "Landcycle" | "CastSpellConvoke" | "CastSpellDelve") { continue; }
            if w.card == b.src && !weighed.contains(&kind(&w.action)) && !rows.contains(&row) { rows.push(row); }
        }
    }
    (!rows.is_empty()).then_some(rows)
}

/// Main phase, mana of every color.
fn rich(b: &mut Board) {
    for c in crabomination::mana::Color::ALL { b.g.players[b.me].mana_pool.add(c, 6); }
    b.g.step = TurnStep::PreCombatMain;
    b.g.active_player_idx = b.me;
    b.g.priority.player_with_priority = b.me;
}

/// The casts of a card in hand that a pod's bot weighs on a rich board; `None` when the engine wouldn't call it castable.
fn weighed(def: &CardDefinition) -> Option<(Vec<GameAction>, Board)> {
    if def.is_land() { return None; }
    let mut b = with(def, "etb");
    rich(&mut b);
    if !b.g.compute_hand_affordances(b.me).castable.contains(&b.src) { return None; }
    let id = format!("card_id: {:?}", b.src);
    let mut weighed = crabomination::server::bot::cast_proposals(&b.g, b.me);
    weighed.retain(|a| format!("{a:?}").contains(&id));
    Some((weighed, b))
}

/// `hoarded`: the one card in hand, castable with the lands out, that a table of bots plays two rounds of without its owner casting it.
pub fn hoarded(def: &CardDefinition) -> Option<Vec<String>> {
    use crabomination::server::bot::{Bot, EvalWeights, HeuristicBot};
    if def.is_land() { return None; }
    let mut b = with(def, "etb");
    let me = b.me;
    b.g.players[me].hand.retain(|c| c.id == b.src);
    for land in [catalog::forest, catalog::island, catalog::swamp, catalog::mountain, catalog::plains] as [Card; 5] {
        for _ in 0..2 { b.g.add_card_to_battlefield(me, land()); }
    }
    b.g.step = TurnStep::PreCombatMain;
    b.g.active_player_idx = me;
    b.g.priority.player_with_priority = me;
    if !b.g.compute_hand_affordances(me).castable.contains(&b.src) { return None; }
    let mut bots: Vec<HeuristicBot> = (0..b.g.players.len()).map(|_| HeuristicBot::with_weights(EvalWeights::commander())).collect();
    let last = b.g.turn_number + b.g.players.len() as u32 + 1;
    for _ in 0..3000 {
        if b.g.turn_number >= last || b.g.is_game_over() { break; }
        let a = (0..bots.len()).find_map(|s| bots[s].next_action(&b.g, s))?;
        if std::env::var_os("DBG").is_some() { eprintln!("{} {:?} {a:?}", b.g.turn_number, b.g.step); }
        if b.g.perform_action(a).is_err() && b.g.perform_action(GameAction::PassPriority).is_err() { return None; }
        if !b.g.players[me].hand.iter().any(|c| c.id == b.src) { return None; }
    }
    Some(vec!["still in hand".into()])
}
