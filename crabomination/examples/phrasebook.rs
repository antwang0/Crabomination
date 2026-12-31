//! What each card does with a printed phrase, for `scripts/phrasebook.py` to hold against every other card that prints
//! the same one: a card that stands alone in its group is misread, or is worded for a reason.
//!
//!   phrasebook targets   what "target ..." may name, of the zoo below
//!   phrasebook hears     which happenings set off "whenever ..."
//!   phrasebook lords     whom "... get +1/+1" and "... have flying" reach
//!   phrasebook eludes    which creatures may block it
//!   phrasebook shields   what can't aim at it, or hurt it
//!   phrasebook asks      which cards a person may take at each question ("search your library for a ..", "sacrifice a ..")
//!   phrasebook counts    what "for each ..", "the number of .." comes to
//!   phrasebook mints     the tokens it writes out
//!   phrasebook purse     what the mana it makes may be spent on
//!   phrasebook prices    which spells "... cost {1} less to cast" is for
//!
//! `phrasebook MODE ["Name|Name"]`, one tab-separated row an ability: name, kind (`s`pell, `a`ctivated, `t`riggered,
//! `l`oyalty, `c`hapter), index, mode, and what of the zoo it reached.

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword, Zone};
use crabomination::catalog;
use crabomination::decision::{AutoDecider, Decider, Decision, DecisionAnswer};
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{Attack, AttackTarget, GameAction, StackItem, Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

type Card = fn() -> CardDefinition;

/// Seat 0 is "you", seat 1 owns the same zoo, seat 2 looks on.
struct Zoo {
    g: GameState,
    label: HashMap<CardId, String>,
}

impl Zoo {
    fn id(&self, label: &str) -> CardId {
        *self.label.iter().find(|(_, l)| *l == label).unwrap_or_else(|| panic!("no {label}")).0
    }
}

fn beasts() -> Vec<(&'static str, Card)> {
    vec![
        ("bear", catalog::grizzly_bears), ("angel", catalog::serra_angel), ("orni", catalog::ornithopter),
        ("wurm", catalog::craw_wurm), ("hawk", catalog::vampire_nighthawk), ("goblin", catalog::raging_goblin),
        ("legend", catalog::isamaru_hound_of_konda), ("shifter", catalog::avian_changeling), ("wall", catalog::wall_of_stone),
        ("tapped", catalog::hill_giant), ("grown", catalog::runeclaw_bear), ("hurt", catalog::centaur_courser),
        ("nymph", catalog::courser_of_kruphix), ("gold", catalog::watchwolf), ("grey", catalog::kozileks_channeler),
        ("elf", catalog::llanowar_elves), ("human", catalog::elite_vanguard), ("token", catalog::walking_corpse),
        ("worn", catalog::goblin_piker), ("robot", catalog::alpha_myr),
    ]
}

fn things() -> Vec<(&'static str, Card)> {
    vec![
        ("copter", catalog::smugglers_copter), ("axe", catalog::bonesplitter), ("ring", catalog::sol_ring),
        ("rack", catalog::gilded_lotus), ("walker", catalog::chandra_torch_of_defiance), ("jace", catalog::jace_beleren),
        ("basic", catalog::forest), ("snow", catalog::snow_covered_forest), ("waste", catalog::wasteland),
        ("factory", catalog::mishras_factory), ("siege", catalog::invasion_of_zendikar), ("oring", catalog::oblivion_ring),
        ("aura", catalog::pacifism), ("enchantment", catalog::greater_good), ("treasure", catalog::sol_ring),
    ]
}

fn buried() -> Vec<(&'static str, Card)> {
    vec![
        ("creature", catalog::elvish_warrior), ("big", catalog::enormous_baloth), ("land", catalog::plains),
        ("instant", catalog::shock), ("sorcery", catalog::divination), ("artifact", catalog::mind_stone),
        ("enchantment", catalog::glorious_anthem), ("walker", catalog::jace_beleren), ("strip", catalog::strip_mine),
        ("flashback", catalog::think_twice), ("legend", catalog::thalia_guardian_of_thraben), ("robot", catalog::alpha_myr),
        ("aura", catalog::rancor),
    ]
}

/// The board of every phrase: quiet, seat 0 attacking seat 1 and blocked, or with spells on the stack.
fn zoo(board: usize) -> &'static Zoo {
    static Z: [OnceLock<Zoo>; 3] = [const { OnceLock::new() }; 3];
    Z[board].get_or_init(|| {
        let mut g = multi_player_game(3);
        let mut label = HashMap::new();
        for seat in 0..3 {
            g.players[seat].life = 40;
            for k in 0..20 {
                g.add_card_to_library(seat, if k % 2 == 0 { catalog::island() } else { catalog::grizzly_bears() });
            }
        }
        for seat in 0..2 {
            let who = ["my", "their"][seat];
            for (name, def) in beasts().into_iter().chain(things()) {
                let id = g.add_card_to_battlefield(seat, def());
                g.clear_sickness(id);
                label.insert(id, format!("{who} {name}"));
                let c = g.battlefield_find_mut(id).unwrap();
                match name {
                    "tapped" => c.tapped = true,
                    "grown" => { c.add_counters(CounterType::PlusOnePlusOne, 1); }
                    "hurt" => c.damage = 1,
                    "token" => c.is_token = true,
                    "walker" | "jace" => { c.add_counters(CounterType::Loyalty, 4); }
                    "treasure" => {
                        c.is_token = true;
                    }
                    _ => {}
                }
            }
            let named = |label: &HashMap<CardId, String>, n: &str| *label.iter().find(|(_, l)| **l == format!("{who} {n}")).unwrap().0;
            let (host, aura) = (named(&label, "worn"), named(&label, "aura"));
            g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
            for (name, def) in buried() {
                let id = g.add_card_to_graveyard(seat, def());
                label.insert(id, format!("{who} dead {name}"));
            }
            let id = g.add_card_to_exile(seat, catalog::elvish_warrior());
            label.insert(id, format!("{who} exiled"));
        }
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let mut z = Zoo { g, label };
        if board == 1 {
            let atk = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
            z.g.step = TurnStep::DeclareAttackers;
            let list = vec![atk(z.id("my bear")), atk(z.id("my angel")), atk(z.id("my goblin"))];
            z.g.perform_action(GameAction::DeclareAttackers(list)).unwrap();
            z.g.step = TurnStep::DeclareBlockers;
            z.g.priority.player_with_priority = 1;
            let pair = vec![(z.id("their bear"), z.id("my bear"))];
            z.g.perform_action(GameAction::DeclareBlockers(pair)).unwrap();
            z.g.priority.player_with_priority = 0;
        }
        if board == 2 {
            // Something of either side's on the stack.
            for seat in [1usize, 0] {
                let who = ["my", "their"][seat];
                let menu: [(&str, Card); 6] = [("wurm", catalog::craw_wurm), ("bear", catalog::grizzly_bears), ("shock", catalog::shock),
                    ("divination", catalog::divination), ("ring", catalog::sol_ring), ("anthem", catalog::glorious_anthem)];
                for (name, def) in menu {
                    for c in Color::ALL { z.g.players[seat].mana_pool.add(c, 5); }
                    let card_id = z.g.add_card_to_hand(seat, CardDefinition { keywords: [vec![Keyword::Flash], def().keywords].concat(), ..def() });
                    z.g.active_player_idx = seat;
                    z.g.priority.player_with_priority = seat;
                    let target = (name == "shock").then_some(Target::Player(1 - seat));
                    z.g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).unwrap();
                    z.label.insert(card_id, format!("{who} {name} spell"));
                }
                z.g.players[seat].mana_pool.empty();
            }
        }
        z
    })
}

/// `effect`'s modes, or itself.
fn modes(effect: &Effect) -> Vec<(usize, &Effect)> {
    match effect {
        Effect::ChooseMode(m) => m.iter().enumerate().collect(),
        Effect::ChooseN { modes, .. } | Effect::ChooseModesCast { modes, .. } => modes.iter().enumerate().collect(),
        Effect::Spree { modes, .. } => modes.iter().enumerate().map(|(i, m)| (i, &m.effect)).collect(),
        Effect::Tiered { modes } => modes.iter().enumerate().map(|(i, m)| (i, &m.effect)).collect(),
        Effect::Seq(all) if all.len() == 1 => modes(&all[0]),
        one => vec![(0, one)],
    }
}

fn units(def: &CardDefinition) -> Vec<(char, usize, &Effect)> {
    let mut out = vec![];
    if !def.is_permanent() || def.is_aura() { out.push(('s', 0, &def.effect)); }
    out.extend(def.activated_abilities.iter().enumerate().map(|(i, a)| ('a', i, &a.effect)));
    out.extend(def.triggered_abilities.iter().enumerate().map(|(i, a)| ('t', i, &a.effect)));
    out.extend(def.loyalty_abilities.iter().enumerate().map(|(i, a)| ('l', i, &a.effect)));
    out.extend(def.saga_chapters.iter().enumerate().map(|(i, a)| ('c', i, &a.1)));
    out
}

fn targets(def: &CardDefinition) -> Vec<String> {
    let mut rows = vec![];
    for (kind, i, effect) in units(def) {
        for (m, one) in modes(effect) {
            for slot in 0..6u8 {
            let Some(filter) = one.target_filter_for_slot_in_mode(slot, Some(0)) else { break };
            let mut seen: Vec<String> = vec![];
            for board in 0..3 {
                let z = zoo(board);
                let mut g = z.g.clone();
                let src = if kind == 's' { g.add_card_to_hand(0, def.clone()) } else { let id = g.add_card_to_battlefield(0, def.clone()); g.clear_sickness(id); id };
                let legal = if slot == 0 {
                    g.enumerate_legal_targets_with_source(one, 0, Some(src))
                } else {
                    let player = [Target::Player(0), Target::Player(1)].iter().any(|t| g.evaluate_requirement_static(filter, t, 0, Some(src)));
                    g.legal_targets_for_filter_scoped(filter, player, 0, Some(src), one.offboard_target_scope(filter))
                };
                for t in legal {
                    let l = match t {
                        Target::Player(p) => ["me", "foe", "other"][p].to_string(),
                        Target::Permanent(id) if id == src => "ITSELF".into(),
                        Target::Permanent(id) => z.label.get(&id).cloned().unwrap_or("?".into()),
                    };
                    if board == 2 && !l.ends_with(" spell") { continue; }
                    seen.push(if board == 1 { format!("+{l}") } else { l });
                }
            }
            seen.sort();
            rows.push(format!("{kind}\t{i}\t{m}.{slot}\t{}", seen.join(",")));
            }
        }
    }
    rows
}

fn upon(g: &mut GameState, seat: usize, at: Option<Target>, effect: Effect) {
    if let Ok(e) = g.resolve_effect(&effect, &EffectContext::for_spell(seat, at, 0, 0)) {
        g.dispatch_triggers_for_events(&e);
    }
}

fn flood(g: &mut GameState, seat: usize) {
    for c in Color::ALL { g.players[seat].mana_pool.add(c, 5); }
    g.players[seat].mana_pool.add_colorless(5);
}

fn arrive(g: &mut GameState, seat: usize, id: CardId) {
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    upon(g, seat, Some(Target::Permanent(id)), Effect::Move { what: Selector::Target(0), to });
}

fn cast(g: &mut GameState, seat: usize, card_id: CardId, target: Option<Target>) -> Option<()> {
    flood(g, seat);
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?;
    Some(())
}

type Deed = Box<dyn Fn(&mut GameState, &Zoo, CardId) -> Option<()> + Send + Sync>;

/// Everything that may set a trigger off; the last argument is the listener.
fn deeds() -> &'static Vec<(String, Deed)> {
    static D: OnceLock<Vec<(String, Deed)>> = OnceLock::new();
    D.get_or_init(|| {
        let mut v: Vec<(String, Deed)> = vec![];
        let mut add = |n: String, d: Deed| v.push((n, d));
        for (seat, who) in [(0usize, "my"), (1, "their")] {
            for (name, def) in beasts().into_iter().chain(things()) {
                if name == "siege" { continue; }
                let token = matches!(name, "token" | "treasure");
                add(format!("{who} {name} enters"), Box::new(move |g, _, _| {
                    let id = g.add_card_to_hand(seat, def());
                    if token { return None; }
                    arrive(g, seat, id);
                    Some(())
                }));
                for (verb, how) in [("dies", 0), ("sacrificed", 1), ("bounced", 2), ("exiled", 3)] {
                    if how > 0 && !matches!(name, "bear" | "token" | "ring" | "basic" | "treasure" | "enchantment" | "robot" | "legend") { continue; }
                    let label = format!("{who} {name}");
                    add(format!("{who} {name} {verb}"), Box::new(move |g, z, _| {
                        let t = Some(Target::Permanent(z.id(&label)));
                        let what = Selector::Target(0);
                        match how {
                            0 => upon(g, 1 - seat, t, Effect::Destroy { what }),
                            1 => upon(g, seat, t, Effect::SacrificePermanent { what }),
                            2 => upon(g, 1 - seat, t, Effect::Move { what, to: ZoneDest::Hand(PlayerRef::OwnerOf(Box::new(Selector::Target(0)).into())) }),
                            _ => upon(g, 1 - seat, t, Effect::Exile { what }),
                        }
                        Some(())
                    }));
                }
            }
            let spells: Vec<(&'static str, Card)> = beasts().into_iter().filter(|b| !matches!(b.0, "tapped" | "grown" | "hurt" | "worn" | "token"))
                .chain(things().into_iter().filter(|t| matches!(t.0, "copter" | "axe" | "ring" | "jace" | "enchantment")))
                .chain([("aura", catalog::pacifism as Card), ("bolt", catalog::lightning_bolt), ("divination", catalog::divination), ("opt", catalog::opt),
                    ("helix", catalog::lightning_helix), ("disfigure", catalog::disfigure), ("growth", catalog::giant_growth), ("wrath", catalog::damnation)])
                .collect();
            for (name, def) in spells {
                for zone in ["", " from exile", " from graveyard"] {
                    if !zone.is_empty() && !matches!(name, "bear" | "ring" | "opt" | "divination") { continue; }
                    add(format!("{who} {name} cast{zone}"), Box::new(move |g, z, _| {
                        let at = match name {
                            "bolt" | "helix" => Some(Target::Player(1 - seat)),
                            "disfigure" | "aura" => Some(Target::Permanent(z.id(if seat == 0 { "their wurm" } else { "my wurm" }))),
                            "growth" => Some(Target::Permanent(z.id(if seat == 0 { "my wurm" } else { "their wurm" }))),
                            _ => None,
                        };
                        if zone.is_empty() {
                            let id = g.add_card_to_hand(seat, def());
                            return cast(g, seat, id, at);
                        }
                        let from = if zone == " from exile" { Zone::Exile } else { Zone::Graveyard };
                        let id = if zone == " from exile" { g.add_card_to_exile(seat, def()) } else { g.add_card_to_graveyard(seat, def()) };
                        g.active_player_idx = seat;
                        upon(g, seat, Some(Target::Permanent(id)), Effect::CastWithoutPayingImmediate { what: Selector::Target(0), source_zone: from, exile_after: false, copy: false, reduce_generic: 0, pay_own_cost: false });
                        Some(())
                    }));
                }
            }
            for (name, def) in [("basic", catalog::forest as Card), ("waste", catalog::wasteland)] {
                add(format!("{who} {name} played"), Box::new(move |g, _, _| {
                    let id = g.add_card_to_hand(seat, def());
                    g.active_player_idx = seat;
                    g.priority.player_with_priority = seat;
                    g.perform_action(GameAction::PlayLand(id)).ok()?;
                    Some(())
                }));
            }
            for (name, def) in buried() {
                if !matches!(name, "creature" | "land" | "instant" | "sorcery" | "artifact" | "enchantment") { continue; }
                add(format!("{who} {name} discarded"), Box::new(move |g, _, _| {
                    g.add_card_to_hand(seat, def());
                    upon(g, seat, None, Effect::Discard { who: Selector::You, amount: Value::ONE, random: false });
                    Some(())
                }));
                add(format!("{who} {name} milled"), Box::new(move |g, _, _| {
                    g.add_card_to_library(seat, def());
                    g.players[seat].library.rotate_right(1);
                    upon(g, seat, None, Effect::Mill { who: Selector::You, amount: Value::ONE });
                    Some(())
                }));
                let label = format!("{who} dead {name}");
                add(format!("{who} {name} leaves graveyard"), Box::new(move |g, z, _| {
                    upon(g, seat, Some(Target::Permanent(z.id(&label))), Effect::Exile { what: Selector::Target(0) });
                    Some(())
                }));
            }
            let amount = |n| Value::Const(n);
            type Simple = (&'static str, fn(usize) -> Option<Target>, Effect);
            let simple: Vec<Simple> = vec![
                ("draw", |_| None, Effect::Draw { who: Selector::You, amount: amount(1) }),
                ("draw two", |_| None, Effect::Draw { who: Selector::You, amount: amount(2) }),
                ("gain", |_| None, Effect::GainLife { who: Selector::You, amount: amount(1) }),
                ("gain five", |_| None, Effect::GainLife { who: Selector::You, amount: amount(5) }),
                ("lose", |_| None, Effect::LoseLife { who: Selector::You, amount: amount(1) }),
                ("scry", |_| None, Effect::Scry { who: PlayerRef::You, amount: amount(1) }),
                ("surveil", |_| None, Effect::Surveil { who: PlayerRef::You, amount: amount(1) }),
                ("proliferate", |_| None, Effect::Proliferate),
                ("shot", |s| Some(Target::Player(1 - s)), Effect::DealDamage { to: Selector::Target(0), amount: amount(2) }),
            ];
            for (name, at, e) in simple {
                add(format!("{who} {name}"), Box::new(move |g, _, _| { upon(g, seat, at(seat), e.clone()); Some(()) }));
            }
            for (name, _) in beasts() {
                if !matches!(name, "bear" | "wurm" | "goblin" | "token" | "legend" | "orni" | "angel" | "shifter" | "human") { continue; }
                let label = format!("{who} {name}");
                let marks: [(&str, Effect); 6] = [
                    ("tapped", Effect::Tap { what: Selector::Target(0) }),
                    ("+1/+1", Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: amount(1) }),
                    ("-1/-1", Effect::AddCounter { what: Selector::Target(0), kind: CounterType::MinusOneMinusOne, amount: amount(1) }),
                    ("damaged", Effect::DealDamage { to: Selector::Target(0), amount: amount(1) }),
                    ("bitten", Effect::Fight { attacker: Selector::Target(0), defender: Selector::This }),
                    ("untapped", Effect::Untap { what: Selector::Target(0), up_to: None }),
                ];
                for (verb, e) in marks {
                    if verb == "bitten" { continue; }
                    let label = label.clone();
                    add(format!("{label} {verb}"), Box::new(move |g, z, _| {
                        let id = z.id(&label);
                        if verb == "untapped" { g.battlefield_find_mut(id)?.tapped = true; }
                        upon(g, 1 - seat, Some(Target::Permanent(id)), e.clone());
                        Some(())
                    }));
                }
                for alone in [true, false] {
                    for hits in [false, true] {
                        if !alone && (hits || name != "bear") { continue; }
                        let label = label.clone();
                        let friend = format!("{who} wurm");
                        add(format!("{label} {}{}", if hits { "hits" } else { "attacks" }, if alone { "" } else { " with another" }), Box::new(move |g, z, _| {
                            g.active_player_idx = seat;
                            g.priority.player_with_priority = seat;
                            g.step = TurnStep::DeclareAttackers;
                            let mut list = vec![z.id(&label)];
                            if !alone { list.push(z.id(&friend)); }
                            let list = list.into_iter().map(|attacker| Attack { attacker, target: AttackTarget::Player(1 - seat) }).collect();
                            g.perform_action(GameAction::DeclareAttackers(list)).ok()?;
                            if hits {
                                for _ in 0..80 {
                                    if g.step == TurnStep::PostCombatMain { return None; }
                                    if g.step == TurnStep::CombatDamage { break; }
                                    if g.stack.is_empty() || g.step == TurnStep::DeclareAttackers || g.step == TurnStep::DeclareBlockers {
                                        g.stack.clear();
                                        g.perform_action(GameAction::PassPriority).ok()?;
                                    } else { break; }
                                }
                            }
                            Some(())
                        }));
                    }
                }
            }
            for step in [TurnStep::Upkeep, TurnStep::Draw, TurnStep::PreCombatMain, TurnStep::BeginCombat, TurnStep::PostCombatMain, TurnStep::End] {
                add(format!("{who} {step:?}"), Box::new(move |g, _, _| {
                    g.active_player_idx = seat;
                    g.step = step;
                    g.fire_step_triggers(step);
                    Some(())
                }));
            }
        }
        v
    })
}

fn hears(def: &CardDefinition) -> Vec<String> {
    let mut rows = vec![];
    if !def.is_permanent() { return rows; }
    for i in 0..def.triggered_abilities.len() {
        let mut one = def.clone();
        one.triggered_abilities = vec![def.triggered_abilities[i].clone()];
        one.enters_as_copy = None;
        // What a trigger hears is its event's, whichever card prints it.
        static HEARD: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);
        let key = format!("{:?} {} {} {}", one.triggered_abilities[0].event, def.is_creature(), def.is_aura(), def.equipped_bonus.is_some());
        if let Some(known) = HEARD.lock().unwrap().get_or_insert_default().get(&key) {
            rows.push(format!("t\t{i}\t0\t{known}"));
            continue;
        }
        let z = zoo(0);
        let mut base = z.g.clone();
        let src = base.add_card_to_battlefield(0, one);
        base.clear_sickness(src);
        if def.is_planeswalker() { base.battlefield_find_mut(src).unwrap().add_counters(CounterType::Loyalty, 3); }
        if def.is_aura() || def.equipped_bonus.is_some() { base.battlefield_find_mut(src).unwrap().attached_to = Some(z.id("my human")); }
        let mut heard = vec![];
        for (name, deed) in deeds() {
            let mut g = base.clone();
            let ran = catch_unwind(AssertUnwindSafe(|| deed(&mut g, z, src)));
            if !matches!(ran, Ok(Some(()))) { continue; }
            let _ = catch_unwind(AssertUnwindSafe(|| { g.check_state_based_actions(); }));
            let n = g.stack.iter().filter(|s| matches!(s, StackItem::Trigger { source, .. } if *source == src)).count();
            if n > 0 { heard.push(if n > 1 { format!("{name} x{n}") } else { name.clone() }); }
        }
        rows.push(format!("t\t{i}\t0\t{}", heard.join(",")));
        HEARD.lock().unwrap().get_or_insert_default().insert(key, heard.join(","));
    }
    rows
}

/// Each beast's size and keywords beside the card, against those without it.
fn lords(def: &CardDefinition) -> Vec<String> {
    if !def.is_permanent() || def.static_abilities.is_empty() { return vec![]; }
    let mut rows = vec![];
    for i in 0..def.static_abilities.len() {
        let mut one = def.clone();
        one.static_abilities = vec![def.static_abilities[i].clone()];
        one.triggered_abilities.clear();
        let mut plain = one.clone();
        plain.static_abilities.clear();
        let mut out = vec![];
        for fight in [false, true] {
            let z = zoo(usize::from(fight));
            let read = |d: &CardDefinition| {
                let mut g = z.g.clone();
                let src = g.add_card_to_battlefield(0, d.clone());
                g.clear_sickness(src);
                if d.is_aura() || d.equipped_bonus.is_some() { g.battlefield_find_mut(src).unwrap().attached_to = Some(z.id("my human")); }
                g.battlefield.iter().filter_map(|c| {
                    let cp = g.computed_permanent(c.id)?;
                    let mut kw: Vec<String> = cp.keywords().iter().map(|k| format!("{k:?}")).collect();
                    kw.sort();
                    let label = if c.id == src { "ITSELF".to_string() } else { z.label.get(&c.id)?.clone() };
                    Some((label, (cp.power, cp.toughness, kw, cp.lost_all_abilities)))
                }).collect::<Vec<_>>()
            };
            let (a, b) = (read(&plain), read(&one));
            for ((l, x), (_, y)) in a.into_iter().zip(b) {
                if x != y { out.push(format!("{}{l}", if fight { "+" } else { "" })); }
            }
        }
        out.sort();
        if !out.is_empty() { rows.push(format!("k\t{i}\t0\t{}", out.join(","))); }
    }
    rows
}

fn eludes(def: &CardDefinition) -> Vec<String> {
    if !def.is_creature() { return vec![]; }
    let z = zoo(0);
    let mut g = z.g.clone();
    let src = g.add_card_to_battlefield(0, def.clone());
    g.clear_sickness(src);
    g.step = TurnStep::DeclareAttackers;
    if g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: src, target: AttackTarget::Player(1) }])).is_err() { return vec![]; }
    g.stack.clear();
    g.step = TurnStep::DeclareBlockers;
    let mut out: Vec<String> = g.legal_block_targets(1).into_iter().filter(|(_, a)| a.contains(&src)).filter_map(|(b, _)| z.label.get(&b).cloned()).collect();
    out.sort();
    vec![format!("k\t0\t0\t{}", out.join(","))]
}

/// What can't aim at it, and whose damage it doesn't take: abilities of the other side's zoo, spells of either hand.
fn shields(def: &CardDefinition) -> Vec<String> {
    if !def.is_permanent() || def.is_aura() { return vec![]; }
    let z = zoo(0);
    let mut g = z.g.clone();
    let src = g.add_card_to_battlefield(0, def.clone());
    g.clear_sickness(src);
    if !g.battlefield_find(src).is_some_and(|c| c.definition.is_creature()) { return vec![]; }
    let aim = Effect::Tap { what: Selector::TargetFiltered { slot: 0, filter: crabomination::card::SelectionRequirement::Creature } };
    let mut out = vec![];
    let sources: Vec<(CardId, String)> = z.g.battlefield.iter().filter(|c| c.controller == 1).map(|c| (c.id, z.label[&c.id].clone())).collect();
    let bite = Effect::DealDamage { to: Selector::ExactObjects(vec![src]), amount: Value::ONE };
    for (id, name) in sources {
        if !g.enumerate_legal_targets_with_source(&aim, 1, Some(id)).contains(&Target::Permanent(src)) { out.push(format!("aim {name}")); }
        let mut h = g.clone();
        let _ = h.resolve_effect(&bite, &EffectContext::for_ability(id, 1, None));
        let hurt = h.battlefield_find(src).is_none_or(|c| c.damage > 0 || c.counter_count(CounterType::MinusOneMinusOne) > 0);
        if !hurt { out.push(format!("hurt {name}")); }
    }
    let menu: [(&str, Card); 7] = [("bolt", catalog::lightning_bolt), ("disfigure", catalog::disfigure), ("growth", catalog::giant_growth),
        ("swords", catalog::swords_to_plowshares), ("unsummon", catalog::unsummon), ("devour", catalog::moonlace), ("helix", catalog::lightning_helix)];
    for (seat, who) in [(0, "my"), (1, "their")] {
        for (name, d) in menu {
            let mut h = g.clone();
            let id = h.add_card_to_hand(seat, d());
            if cast(&mut h, seat, id, Some(Target::Permanent(src))).is_none() { out.push(format!("cast {who} {name}")); }
        }
    }
    if out.is_empty() { return vec![]; }
    vec![format!("k\t0\t0\t{}", out.join(","))]
}

fn prices(def: &CardDefinition) -> Vec<String> {
    if !def.is_permanent() || def.static_abilities.is_empty() { return vec![]; }
    let z = zoo(0);
    let menu: Vec<(&str, Card)> = beasts().into_iter().chain(things()).filter(|t| !matches!(t.0, "basic" | "snow" | "waste" | "factory" | "treasure" | "tapped" | "grown" | "hurt"))
        .chain([("bolt", catalog::lightning_bolt as Card), ("divination", catalog::divination), ("helix", catalog::lightning_helix), ("disfigure", catalog::disfigure),
            ("growth", catalog::giant_growth), ("opt", catalog::opt), ("cancel", catalog::cancel), ("blaze", catalog::blaze)]).collect();
    let read = |d: &CardDefinition| {
        let mut g = z.g.clone();
        g.add_card_to_battlefield(0, d.clone());
        let mut out = vec![];
        for (seat, who) in [(0, "my"), (1, "their")] {
            for (zone, at) in [(Zone::Hand, ""), (Zone::Graveyard, " buried"), (Zone::Exile, " exiled")] {
                for (name, def) in &menu {
                    let id = match zone { Zone::Hand => g.add_card_to_hand(seat, def()), Zone::Graveyard => g.add_card_to_graveyard(seat, def()), _ => g.add_card_to_exile(seat, def()) };
                    let card = g.find_card_anywhere(id).unwrap().clone();
                    let price = g.cast_price(seat, &card, zone, &card.definition.cost);
                    out.push((format!("{who} {name}{at}"), price.cmc() as i32));
                }
            }
        }
        out
    };
    let mut plain = def.clone();
    plain.static_abilities.clear();
    let was = read(&plain);
    (0..def.static_abilities.len()).filter_map(|i| {
        let mut one = def.clone();
        one.static_abilities = vec![def.static_abilities[i].clone()];
        let out: Vec<String> = was.iter().zip(read(&one)).filter(|(a, b)| a.1 != b.1).map(|(a, b)| format!("{} {:+}", a.0, b.1 - a.1)).collect();
        (!out.is_empty()).then(|| format!("k\t{i}\t0\t{}", out.join(",")))
    }).collect()
}

/// What each question on the way offers, a seat-0 person asked: "search your library for a ..", "sacrifice a ..".
/// A row: which question, its variant and prompt, the cards that may be taken.
fn asks(def: &CardDefinition) -> Vec<String> {
    let z = zoo(0);
    let mut base = z.g.clone();
    let mut label = z.label.clone();
    // The same thirteen cards in hand and library as in the graveyard.
    for seat in 0..2 {
        let who = ["my", "their"][seat];
        base.players[seat].library.clear();
        for (name, d) in buried() {
            let id = base.add_card_to_library(seat, d());
            label.insert(id, format!("{who} dead {name}@lib"));
            let id = base.add_card_to_hand(seat, d());
            label.insert(id, format!("{who} dead {name}@hand"));
        }
    }
    base.players[0].wants_ui = true;
    let mut rows = vec![];
    for (kind, i, effect) in units(def) {
        for (m, one) in modes(effect) {
            let mut g = base.clone();
            let cast = kind == 's' && !matches!(effect, Effect::ChooseMode(_));
            // A trigger, a chapter or a mode is asked as an ability of the card that costs nothing.
            let mut body = def.clone();
            if !cast && kind != 'a' {
                body.activated_abilities = vec![crabomination::card::ActivatedAbility { effect: one.clone(), ..Default::default() }];
                if !def.is_permanent() { body = CardDefinition { activated_abilities: body.activated_abilities, ..catalog::sol_ring() }; }
            }
            let at = if kind == 'a' { i } else { 0 };
            let src = if cast { g.add_card_to_hand(0, body) } else { let id = g.add_card_to_battlefield(0, body); g.clear_sickness(id); id };
            flood(&mut g, 0);
            if let Some(c) = g.battlefield_find_mut(src) {
                for k in [CounterType::Loyalty, CounterType::Charge] { c.add_counters(k, 5); }
            }
            let (target, more) = g.auto_targets_for_effect_all_slots(one, 0, None);
            let act = if cast {
                GameAction::CastSpell { card_id: src, target, additional_targets: more, mode: None, x_value: Some(2) }
            } else {
                GameAction::ActivateAbility { card_id: src, ability_index: at, target, additional_targets: more, x_value: Some(2), mode: Some(m) }
            };
            let acted = g.perform_action(act).is_ok();
            if !acted { continue; }
            let mut n = 0;
            for _ in 0..40 {
                let Some(pd) = &g.pending_decision else {
                    if g.stack.is_empty() || g.is_game_over() { break; }
                    if g.perform_action(GameAction::PassPriority).is_err() { break; }
                    continue;
                };
                let d = pd.decision.clone();
                let asked: Option<(&str, String, Vec<CardId>)> = match &d {
                    Decision::ChooseCards { prompt, candidates, eligible, .. } => {
                        let may = |id: &CardId| eligible.as_ref().is_none_or(|e| e.contains(id));
                        Some(("cards", prompt.clone(), candidates.iter().map(|c| c.0).filter(may).collect()))
                    }
                    Decision::SearchLibrary { candidates, eligible, .. } => {
                        let may = |id: &CardId| eligible.as_ref().is_none_or(|e| e.contains(id));
                        Some(("search", String::new(), candidates.iter().map(|c| c.0).filter(may).collect()))
                    }
                    Decision::Discard { hand, .. } => Some(("discard", String::new(), hand.iter().map(|c| c.0).collect())),
                    _ => None,
                };
                if let Some((variant, prompt, ids)) = asked {
                    let mut names: Vec<String> = ids.iter().map(|id| if *id == src { "ITSELF".into() } else { label.get(id).cloned().unwrap_or("?".into()) }).collect();
                    names.sort();
                    rows.push(format!("{kind}\t{i}\t{m}.{n}\t{variant}\t{}\t{}", prompt.replace(['\t', '\n'], " "), names.join(",")));
                    n += 1;
                }
                let answer = match &d {
                    Decision::OptionalTrigger { .. } => DecisionAnswer::Bool(true),
                    Decision::ChooseCards { candidates, eligible, min, max, .. } => {
                        let ok = |id: &CardId| eligible.as_ref().is_none_or(|e| e.contains(id));
                        let k = (*max).min(1).max(*min) as usize;
                        DecisionAnswer::Cards(candidates.iter().map(|c| c.0).filter(ok).take(k).collect())
                    }
                    _ => AutoDecider.decide(&d),
                };
                if g.submit_decision(answer).is_err() { break; }
            }
        }
    }
    rows
}

/// What the mana it makes may be spent on: a spell of each kind at {1}, and an ability at {1} of a permanent of each kind.
fn purse(def: &CardDefinition) -> Vec<String> {
    let mut rows = vec![];
    let one = || crabomination::mana::cost(&[crabomination::mana::generic(1)]);
    let menu: Vec<(&str, Card)> = beasts().into_iter().chain(things())
        .filter(|t| !matches!(t.0, "basic" | "snow" | "waste" | "factory" | "treasure" | "tapped" | "grown" | "hurt" | "token" | "worn" | "siege" | "aura"))
        .chain([("divination", catalog::divination as Card), ("opt", catalog::opt), ("angel5", catalog::baneslayer_angel), ("dragon", catalog::shivan_dragon), ("blaze", catalog::blaze)]).collect();
    for (kind, i, effect) in units(def) {
        let mut g = multi_player_game(2);
        for seat in 0..2 { for _ in 0..9 { g.add_card_to_library(seat, catalog::island()); } }
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::PreCombatMain;
        let mut free = def.clone();
        for a in &mut free.activated_abilities {
            a.mana_cost = Default::default();
            a.life_cost = 0;
            a.condition = None;
        }
        let src = g.add_card_to_battlefield(0, free);
        g.clear_sickness(src);
        if let Some(c) = g.battlefield_find_mut(src) {
            for k in [CounterType::Loyalty, CounterType::Charge] { c.add_counters(k, 5); }
        }
        let paid = kind == 'a' && g.perform_action(GameAction::ActivateAbility { card_id: src, ability_index: i, target: None, additional_targets: vec![], x_value: Some(1), mode: None }).is_ok();
        if paid { let _ = drain_stack(&mut g); }
        if !paid { let _ = g.resolve_effect(effect, &EffectContext::for_ability(src, 0, None)); }
        g.stack.clear();
        // `total()` leaves restricted mana out.
        let empty = format!("{:?}", crabomination::mana::ManaPool::default());
        if g.pending_decision.is_some() || format!("{:?}", g.players[0].mana_pool) == empty { continue; }
        if let Some(c) = g.battlefield_find_mut(src) { c.tapped = true; }
        let mut out = vec![];
        for (name, base) in &menu {
            let printed = base();
            let colors: Vec<Color> = Color::ALL.into_iter().filter(|c| printed.printed_color_set().contains(*c)).collect();
            let cheap = CardDefinition { cost: one(), color_indicator: colors, ..printed };
            let mut h = g.clone();
            let card_id = h.add_card_to_hand(0, cheap.clone());
            let target = (*name == "blaze").then_some(Target::Player(1));
            if h.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: Some(0) }).is_ok() { out.push(format!("cast {name}")); }
            if !cheap.is_permanent() || cheap.is_aura() { continue; }
            let mut h = g.clone();
            let able = crabomination::card::ActivatedAbility {
                mana_cost: one(),
                effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
                ..Default::default()
            };
            let id = h.add_card_to_battlefield(0, CardDefinition { activated_abilities: vec![able], ..cheap });
            h.clear_sickness(id);
            let use_it = GameAction::ActivateAbility { card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
            if h.perform_action(use_it).is_ok() { out.push(format!("use {name}")); }
        }
        if out.len() == menu.len() * 2 - 4 { continue; }
        rows.push(format!("{kind}\t{i}\t0\t{}", out.join(",")));
    }
    rows
}

/// The outermost `Value`s of `node` that aren't written numbers.
fn values(node: &serde_json::Value, out: &mut Vec<Value>) {
    if node.is_object() || node.as_str().is_some_and(|s| s.contains(|c: char| c.is_lowercase()) && !s.contains(' ')) {
        if let Ok(v) = serde_json::from_value::<Value>(node.clone()) {
            if !matches!(v, Value::Const(_) | Value::XFromCost) { out.push(v); }
            return;
        }
    }
    match node {
        serde_json::Value::Object(m) => m.values().for_each(|v| values(v, out)),
        serde_json::Value::Array(a) => a.iter().for_each(|v| values(v, out)),
        _ => {}
    }
}

fn counts(def: &CardDefinition) -> Vec<String> {
    let mut nodes: Vec<(char, usize, serde_json::Value)> = units(def).into_iter().map(|(k, i, e)| (k, i, serde_json::to_value(e).unwrap())).collect();
    nodes.extend(def.static_abilities.iter().enumerate().map(|(i, s)| ('k', i, serde_json::to_value(&s.effect).unwrap())));
    let z = zoo(0);
    let mut g = z.g.clone();
    let src = if def.is_permanent() { g.add_card_to_battlefield(0, def.clone()) } else { g.add_card_to_hand(0, def.clone()) };
    let ctx = EffectContext::for_ability(src, 0, None);
    let mut rows = vec![];
    for (k, i, node) in nodes {
        let mut all = vec![];
        values(&node, &mut all);
        all.dedup();
        for (n, v) in all.iter().enumerate() {
            let mut h = g.clone();
            let was = h.players[0].life;
            let _ = h.resolve_effect(&Effect::GainLife { who: Selector::You, amount: v.clone() }, &ctx);
            rows.push(format!("{k}\t{i}\t{n}\t{}", h.players[0].life - was));
        }
    }
    rows
}

/// Every token written out in the card: size, colours, type line, keywords, how many abilities.
fn mints(def: &CardDefinition) -> Vec<String> {
    fn walk(n: &serde_json::Value, out: &mut Vec<crabomination::card::TokenDefinition>) {
        if let serde_json::Value::Object(m) = n {
            if m.contains_key("toughness") && m.contains_key("colors")
                && let Ok(t) = serde_json::from_value::<crabomination::card::TokenDefinition>(n.clone())
            {
                out.push(t);
            }
            m.values().for_each(|v| walk(v, out));
        } else if let serde_json::Value::Array(a) = n {
            a.iter().for_each(|v| walk(v, out));
        }
    }
    let mut all = vec![];
    for (_, _, e) in units(def) { walk(&serde_json::to_value(e).unwrap(), &mut all); }
    for s in &def.static_abilities { walk(&serde_json::to_value(&s.effect).unwrap(), &mut all); }
    let mut rows: Vec<String> = all.iter().map(|t| {
        let kw: Vec<String> = t.keywords.iter().map(|k| format!("{k:?}")).collect();
        format!("m\t0\t0\t{}\t{}/{}\t{:?}\t{:?} {:?} {:?} {:?} {:?} {:?}\t{}\t{}", t.name, t.power, t.toughness, t.colors, t.supertypes, t.card_types,
            t.subtypes.creature_types, t.subtypes.artifact_subtypes, t.subtypes.enchantment_subtypes, t.subtypes.land_types, kw.join(","),
            t.triggered_abilities.len() + t.activated_abilities.len() + t.static_abilities.len())
    }).collect();
    rows.sort();
    rows.dedup();
    rows
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let read: fn(&CardDefinition) -> Vec<String> = match a[1].as_str() {
        "targets" => targets,
        "hears" => hears,
        "lords" => lords,
        "eludes" => eludes,
        "shields" => shields,
        "prices" => prices,
        "counts" => counts,
        "purse" => purse,
        "asks" => asks,
        "mints" => mints,
        other => panic!("no mode {other}"),
    };
    let only = a.get(2).cloned();
    std::panic::set_hook(Box::new(|_| {}));
    let defs: Vec<_> = catalog::sets::all_factories::all_catalog_card_factories().collect();
    // `PART=1/8`: every eighth card, from the second.
    let part = std::env::var("PART").ok().and_then(|p| p.split_once('/').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))));
    let (part, parts) = part.unwrap_or((0usize, 1usize));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            let work = || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(f) = defs.get(i) else { break };
                if i % parts != part { continue; }
                let def = f();
                if only.as_ref().is_some_and(|o| !o.split('|').any(|o| o == def.name)) { continue; }
                let def = catalog::commander_text(&def).unwrap_or(def);
                match catch_unwind(AssertUnwindSafe(|| read(&def))) {
                    Ok(rows) => for r in rows { println!("{}\t{r}", def.name); },
                    Err(_) => println!("{}\tPANIC", def.name),
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).unwrap();
        }
    });
}
