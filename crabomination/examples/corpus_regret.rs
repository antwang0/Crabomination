//! Which kinds of decision cost a recorded bot the most games?
//!
//! Reads a corpus's records (`corpora/<name>/`, unpacked by `scripts/corpus.py unpack`), sorts every recorded action into a
//! class (a land drop, a cast by type and step, a pass, an attack, each kind of card question, ...), samples each class, and at
//! every sampled spot plays the recorded action and its alternatives out to the end of the game: the hidden cards redealt, the
//! scripted bot in both seats. The best alternative is picked on one set of playouts and measured on a fresh one, so its gain is
//! not flattered by the picking.
//!
//! ```text
//! corpus_regret --records DIR [--table "P0;P1"] [--versus-scripted [--rf adopted,landplan]] [--per-class 100] [--classes "a;b"] [--cards "A;B"] [--holding "A;B"] [--dying] [--one-in 8] [--threads 4] [--from 0] [--to 600] > rows.jsonl
//! ```
//!
//! `--versus-scripted` is the cheap question: only where the scripted bot (`fra-fixes`) would do something else, and against that
//! one move. A class with a negative mean gain is where the recorded bot's own judgement pays, a positive one where it costs.
//!
//! `--a PROFILE --b PROFILE` asks two search bots (`mcts-net67-menu-...`, as on the ladder) at every sampled spot and plays out
//! only the spots where they differ: `gain` is what A's move wins over B's. Both searches run on one seed a spot, so a rerun gives
//! the same rows. `CRAB_NET` and `CRAB_POLICY_NET` as for a ladder run. Spots with a single move are skipped, and the class
//! `play` stands for every class at once (sampled as they come up in games). One spot in eight is looked at; `--one-in 1` looks at
//! every one, for a class too rare to fill otherwise.
//!
//! `--table "P0;P1;..."` prices many versions of the search's double-check (`MctsConfig::verify`) on the same spots: P0 is asked at
//! every sampled spot, and where it searched, the rule bot's move, its own pick, its best other arms (`--arms`, 4) and the picks of
//! P1.. are each played out in shared worlds by several kinds of check (`CHECKS`), then to the end of the game in 64 other worlds
//! (`truth`). One row a searched spot, every playout's result in it, so that which check would have picked what, and what that is
//! worth, is read off afterwards (`scripts/check_table.py`). `--per-class` counts searched spots.
//!
//! `--rf` asks a scripted bot with other rating fixes (the names after `+rf:` on the ladder) for that move; the playouts keep
//! `fra-fixes`. That prices a new rule at the spots where it disagrees with the recorded bot.
//!
//! One JSON line a spot; the last lines (`"class_count"`) are how often each class came up. ⚠ The judge is the scripted bot: a
//! play whose follow-up only a better player finds reads low.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crabomination::card::{CardInstance, Keyword};
use crabomination::decision::Decision;
use crabomination::game::types::{PendingDecision, TurnStep};
use crabomination::game::{GameAction, GameState};
use crabomination::recommend::Pilot;
use crabomination::server::bot::{EvalWeights, rating_fix_mask};
use crabomination::server::decision_menu::{self, Keying};
use crabomination::server::game_record::{self, Line};
use crabomination::server::mcts::{MctsConfig, PinnedStreams, menu_profile, move_playouts, watch};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Whether the seat has more than one move here (a declaration window counts its declarations).
fn live(st: &GameState, seat: usize, w: &EvalWeights) -> bool {
    decision_menu::menu_with(st, seat, w, KEY).is_some_and(|m| m.moves.len() > 1)
}

const KEY: Keying = Keying { structural: false, state: true, side: true };

fn is_decl(a: &GameAction) -> bool {
    matches!(a, GameAction::DeclareAttackers(_) | GameAction::DeclareBlockers(_))
}

/// Whether the pending question names a card of `library`: a search, a look at
/// its top. Until 2026-12-25 any question counted, so a mulligan's
/// alternatives were played out with the real next draws, which made the
/// better ones look up to fifty points better.
fn shows_library(pending: &PendingDecision, library: &[CardInstance]) -> bool {
    let text = format!("{pending:?}");
    text.split("CardId(").skip(1).filter_map(|t| t.split(')').next()?.parse().ok()).any(|id: u32| library.iter().any(|c| c.id.0 == id))
}

/// Win (1), loss (0), draw or cap (0.5) for `seat` after `arm`, the cards
/// `seat` cannot see redealt.
fn playout(st: &GameState, seat: usize, arm: &GameAction, seed: u64, w: EvalWeights) -> Option<f64> {
    let mut r = StdRng::seed_from_u64(seed);
    let mut g = st.clone();
    let opp = 1 - seat;
    let n = g.players[opp].hand.len();
    let mut all: Vec<_> = g.players[opp].hand.iter().cloned().collect();
    all.extend(g.players[opp].library.iter().cloned());
    all.shuffle(&mut r);
    let lib = all.split_off(n);
    g.players[opp].hand = all.into();
    g.players[opp].library = lib.into();
    let mut own: Vec<_> = g.players[seat].library.iter().cloned().collect();
    // A scry or a search has already seen cards: leave the library alone.
    let known = match g.pending_decision.as_deref() {
        Some(p) => match &p.decision {
            Decision::Scry { cards, .. } => cards.len().min(own.len()),
            _ if shows_library(p, &own) => own.len(),
            _ => 0,
        },
        None => 0,
    };
    own[known..].shuffle(&mut r);
    g.players[seat].library = own.into();
    g.rng.reseed(r.random());
    crabomination::server::bot::set_jitter_seed(Some(r.random()));
    g.perform_action(arm.clone()).ok()?;
    if is_decl(arm) {
        let step = g.step;
        let mut fuel = 32;
        while fuel > 0 && g.step == step && !g.is_game_over() {
            fuel -= 1;
            if g.perform_action(GameAction::PassPriority).is_err() {
                break;
            }
        }
    }
    let mut bots = [Pilot::Scored(w).build(), Pilot::Scored(w).build()];
    let (mut acts, mut stale) = (0, 0);
    while !g.is_game_over() && acts < 4000 && stale < 8 {
        let mut any = false;
        for (s, bot) in bots.iter_mut().enumerate() {
            let Some(a) = bot.next_action(&g, s) else { continue };
            if g.perform_action(a).is_ok() {
                any = true;
                acts += 1;
                if g.is_game_over() {
                    break;
                }
            }
        }
        if any { stale = 0 } else { stale += 1 }
    }
    Some(match g.game_over {
        Some(Some(p)) => f64::from(u8::from(p == seat)),
        _ => 0.5,
    })
}

/// A search bot by its ladder name; `+evid` deals the hidden cards by evidence.
fn search_pilot(name: &str) -> MctsConfig {
    let (base, evid) = name.strip_suffix("+evid").map_or((name, false), |b| (b, true));
    let cfg = menu_profile(base).unwrap_or_else(|| panic!("unknown profile {name}"));
    if evid { cfg.with_evidence_redeal() } else { cfg }
}

/// `--holding`: `seat` has one of `names` in hand and the untapped lands for
/// its mana value (colours not checked).
fn could_cast(st: &GameState, seat: usize, names: &[String]) -> bool {
    let lands = st.battlefield.iter().filter(|c| c.controller == seat && !c.tapped && c.definition.is_land()).count();
    st.players[seat].hand.iter().any(|c| names.iter().any(|n| n == c.definition.name) && c.definition.cost.cmc() as usize <= lands)
}

/// `--dying`: blocks are in and the unblocked attackers kill `seat` (first and
/// double strike, trample over a blocker and poison are not counted).
fn dying(st: &GameState, seat: usize) -> bool {
    use crabomination::game::types::AttackTarget;
    if st.step != TurnStep::DeclareBlockers || !st.blockers_declared() || !st.stack.is_empty() {
        return false;
    }
    let unblocked = st.attacking().iter().filter(|a| {
        matches!(a.target, AttackTarget::Player(p) if p == seat) && !st.attacker_is_blocked(a.attacker)
    });
    let hit: i32 = unblocked.filter_map(|a| st.computed_permanent(a.attacker)).map(|c| c.power.max(0)).sum();
    hit > 0 && hit >= st.players[seat].life
}

/// The checks `--table` plays: its name, the turns a playout runs (0: the search's three), whether its bots play without the value
/// net, and in how many worlds.
const CHECKS: [(&str, u32, bool, u32); 4] = [("net3", 0, false, 64), ("mat3", 0, true, 64), ("mat6", 6, true, 64), ("matfull", 60, true, 64)];

/// `--table`: one searched spot, every check's playouts and the truth. `None` where P0 searched nothing (or a declaration the
/// fresh bot could not know was made already).
fn check_table(s: &Spot, pilots: &[MctsConfig], arms: usize, base: u64, w: EvalWeights) -> Option<serde_json::Value> {
    let ask = |cfg: &MctsConfig| {
        let _pin = PinnedStreams::install(base ^ 0xA5C);
        let t = std::time::Instant::now();
        let (a, spot) = watch::during(|| Pilot::Mcts(*cfg).build().next_action(&s.state, s.seat));
        (a.unwrap_or(GameAction::PassPriority), spot, t.elapsed().as_secs_f64())
    };
    let (_, spot, took) = ask(&pilots[0]);
    let spot = spot?;
    let mut secs = vec![took];
    let key = |x: &GameAction| decision_menu::key_with(&s.state, s.seat, x, KEY);
    // The candidates, as arms of P0's search: its pick, the rule bot's move, then the arms the halving kept longest.
    let mut of: Vec<usize> = vec![spot.search];
    of.extend(spot.rule.filter(|r| *r != spot.search));
    let mut rest: Vec<usize> = (0..spot.arms.len()).filter(|i| spot.visits[*i] > 0 && !of.contains(i)).collect();
    rest.sort_by(|&a, &b| spot.visits[b].cmp(&spot.visits[a]).then(spot.means[b].total_cmp(&spot.means[a])));
    let room = arms + usize::from(spot.rule.is_some_and(|r| r != spot.search));
    of.extend(rest.into_iter().take(room.saturating_sub(of.len())));
    for i in [spot.unchecked, spot.pick] {
        if !of.contains(&i) {
            of.push(i);
        }
    }
    let mut moves: Vec<GameAction> = of.iter().map(|&i| spot.arms[i].clone()).collect();
    let at = |i: usize| of.iter().position(|&x| x == i);
    let mut picks = vec![at(spot.pick)?];
    for p in &pilots[1..] {
        let (a, other, took) = ask(p);
        secs.push(took);
        // A hold is a pass whose playouts cast nothing: told apart from the plain one by which arm it was.
        let held = other.is_some_and(|o| o.hold == Some(o.pick));
        let twin = spot.hold.and_then(at).filter(|_| held);
        picks.push(twin.or_else(|| moves.iter().position(|m| key(m) == key(&a))).unwrap_or_else(|| {
            moves.push(a);
            moves.len() - 1
        }));
    }
    if !is_decl(&s.action) && moves.iter().any(is_decl) {
        return None;
    }
    // The rule bot's pass is a plain one, whichever arm carries it (`MctsBot::best_checked`).
    let hold = spot.hold.filter(|h| spot.rule != Some(*h)).and_then(at);
    let mut checks = serde_json::Map::new();
    let short = |v: Vec<Vec<f64>>| -> Vec<Vec<f64>> {
        v.into_iter().map(|a| a.into_iter().map(|x| (x * 1e4).round() / 1e4).collect()).collect()
    };
    for (n, (name, turns, material, worlds)) in CHECKS.into_iter().enumerate() {
        let cfg = MctsConfig { verify_turns: turns, verify_material: material, ..pilots[0] }.judge();
        let t = std::time::Instant::now();
        let seed = base.wrapping_mul(0xD6E8_FEB8_6659_FD93) ^ n as u64;
        let _pin = PinnedStreams::install(seed);
        checks.insert(name.into(), serde_json::json!(short(move_playouts(cfg, &s.state, s.seat, &moves, hold, worlds, seed))));
        secs.push(t.elapsed().as_secs_f64());
    }
    let truth: Vec<Vec<f64>> = moves
        .iter()
        .map(|a| {
            (1_000_000..1_000_064u64)
                .map(|j| playout(&s.state, s.seat, a, base ^ (j + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15), w))
                .collect::<Option<Vec<f64>>>()
        })
        .collect::<Option<_>>()?;
    Some(serde_json::json!({
        "class": s.class, "game": s.game, "line": s.line, "seat": s.seat, "turn": s.state.turn_number,
        "step": format!("{:?}", s.state.step), "moves": moves.iter().map(|a| game_record::describe(&s.state, a)).collect::<Vec<_>>(),
        "visits": of.iter().map(|&i| spot.visits[i]).collect::<Vec<_>>(),
        "means": of.iter().map(|&i| (spot.means[i] * 1e4).round() / 1e4).collect::<Vec<_>>(),
        "arms": spot.arms.len(), "hold": spot.hold.and_then(at), "rule": spot.rule.and_then(at), "search": 0, "unchecked": at(spot.unchecked),
        "picks": picks, "checks": checks, "truth": truth, "secs": secs,
    }))
}

/// The class of `action` taken by `seat` at `st`, and the card it is about.
fn class(st: &GameState, seat: usize, action: &GameAction) -> Option<(String, String)> {
    if let Some(p) = &st.pending_decision {
        if p.acting_player() != seat || !matches!(action, GameAction::SubmitDecision(_)) {
            return None;
        }
        return Some((format!("ask:{}", decision_menu::prompt_name(&p.decision)), String::new()));
    }
    let own = st.active_player_idx == seat;
    let when = match (own, st.step) {
        (true, TurnStep::PreCombatMain) => "main1",
        (true, TurnStep::PostCombatMain) => "main2",
        (true, _) => "own-turn",
        (false, _) => "their-turn",
    };
    let when = if st.stack.is_empty() { when.to_string() } else { format!("{when}, stack") };
    let named = |id| {
        let held = st.players.iter().flat_map(|p| p.hand.iter().chain(p.graveyard.iter()));
        held.chain(st.battlefield.iter()).find(|c| c.id == id).map(|c| &c.definition)
    };
    Some(match action {
        GameAction::DeclareAttackers(_) => ("attack".into(), String::new()),
        GameAction::DeclareBlockers(_) => ("block".into(), String::new()),
        GameAction::PassPriority => (format!("pass {when}"), String::new()),
        GameAction::PlayLand(id) => ("land".into(), named(*id)?.name.into()),
        GameAction::ActivateLoyaltyAbility { card_id, .. } => ("loyalty".into(), named(*card_id)?.name.into()),
        GameAction::ActivateAbility { card_id, .. } => (format!("ability {when}"), named(*card_id)?.name.into()),
        GameAction::CastSpell { card_id, .. } | GameAction::CastFlashback { card_id, .. } => {
            let d = named(*card_id)?;
            let kind = match (d.is_creature(), d.is_instant() || d.keywords.contains(&Keyword::Flash)) {
                (true, true) => "flash creature",
                (true, false) => "creature",
                (false, true) => "instant",
                (false, false) => "other spell",
            };
            (format!("{kind} {when}"), d.name.into())
        }
        other => {
            let s = format!("{other:?}");
            (format!("other {}", s.split([' ', '(', '{']).next()?), String::new())
        }
    })
}

struct Spot {
    game: usize,
    line: usize,
    state: GameState,
    seat: usize,
    action: GameAction,
    class: String,
    card: String,
    /// The class it was sampled for (`play` holds them all).
    group: String,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |f: &str| args.iter().position(|a| a == f).and_then(|j| args.get(j + 1)).cloned();
    let num = |f: &str, d: usize| get(f).map_or(d, |v| v.parse().expect("a number"));
    let dir = get("--records").expect("--records DIR");
    let (per, threads, one_in) = (num("--per-class", 100), num("--threads", 4), num("--one-in", 8).max(1));
    let (lo, hi) = (num("--from", 0), num("--to", 600));
    let only: Option<Vec<String>> = get("--classes").map(|v| v.split(';').map(str::to_string).collect());
    let cards: Option<Vec<String>> = get("--cards").map(|v| v.split(';').map(str::to_string).collect());
    let holding: Option<Vec<String>> = get("--holding").map(|v| v.split(';').map(str::to_string).collect());
    let last_chance = args.iter().any(|a| a == "--dying");
    let scripted = args.iter().any(|a| a == "--versus-scripted");
    let pair = get("--a").zip(get("--b")).map(|(a, b)| [search_pilot(&a), search_pilot(&b)]);
    let table: Option<Vec<MctsConfig>> = get("--table").map(|v| v.split(';').map(search_pilot).collect());
    let arms = num("--arms", 4);
    let searching = pair.is_some() || table.is_some();
    if searching {
        use crabomination::server::net_eval::{SLOT_BEST, SLOT_CANDIDATE, load_slot};
        for (slot, var) in [(SLOT_BEST, "CRAB_NET"), (SLOT_CANDIDATE, "CRAB_POLICY_NET")] {
            let net = std::env::var(var).unwrap_or_else(|_| panic!("--a / --b / --table need {var}"));
            load_slot(slot, std::path::Path::new(&net)).expect("a net");
        }
    }
    // One class of everything, for the two-bot question.
    let whole = searching && only.as_ref().is_some_and(|o| o.iter().any(|c| c == "play"));
    let w = EvalWeights::fra_fixes_on();
    let fixes = get("--rf").map_or(w.rating_fixes, |v| rating_fix_mask(&v).expect("known fix names"));
    let asked = EvalWeights { rating_fixes: fixes, ..w };

    // Pass 1: count every class, keep a uniform sample of each (the smallest
    // random tags win, so the threads' order does not matter).
    let next = AtomicUsize::new(lo);
    type Kept = BTreeMap<String, (usize, Vec<(u64, Spot)>)>;
    let all: Mutex<Kept> = Mutex::new(BTreeMap::new());
    // The two-bot question: spots looked at, and those with a choice.
    let (looked, chances) = (AtomicUsize::new(0), AtomicUsize::new(0));
    // A spot with one legal move is dropped in pass 2: oversample for it.
    let keep = per * 5;
    std::thread::scope(|sc| {
        for _ in 0..threads {
            let work = || {
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= hi {
                        return;
                    }
                    let rec = game_record::load(std::path::Path::new(&format!("{dir}/g{k:04}.jsonl"))).expect("a record");
                    let mut mine: Kept = BTreeMap::new();
                    let mut tags = StdRng::seed_from_u64(0xC0DE ^ k as u64);
                    let done = game_record::replay(&rec, rec.lines.len(), |i, st, line| {
                        let Line::Action { seat, action, .. } = line else { return };
                        let Some((class, card)) = class(st, *seat, action) else { return };
                        let known = |o: &Vec<String>| o.contains(&class) || (whole && !class.starts_with("ask:"));
                        if only.as_ref().is_some_and(|o| !known(o)) || cards.as_ref().is_some_and(|o| !o.contains(&card)) {
                            return;
                        }
                        if holding.as_ref().is_some_and(|h| !could_cast(st, *seat, h)) {
                            return;
                        }
                        if last_chance && !dying(st, *seat) {
                            return;
                        }
                        let tag: u64 = tags.random();
                        let group = if whole { "play".to_string() } else { class.clone() };
                        let (n, kept) = mine.entry(group.clone()).or_default();
                        *n += 1;
                        // Thin early: a game cannot fill a class alone.
                        let thin = tag <= u64::MAX / one_in as u64;
                        if searching {
                            if !thin {
                                return;
                            }
                            looked.fetch_add(1, Ordering::Relaxed);
                            if !live(st, *seat, &w) {
                                return;
                            }
                            chances.fetch_add(1, Ordering::Relaxed);
                        }
                        if thin || *n <= 2 {
                            kept.push((tag, Spot { game: k, line: i, state: st.clone(), seat: *seat, action: action.clone(), class, card, group }));
                        }
                    });
                    if let Err(e) = done {
                        eprintln!("g{k:04}: {e}");
                    }
                    let mut all = all.lock().unwrap();
                    for (c, (n, v)) in mine {
                        let (total, kept) = all.entry(c).or_default();
                        *total += n;
                        kept.extend(v);
                        kept.sort_by_key(|x| x.0);
                        kept.truncate(keep);
                    }
                }
            };
            std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(sc, work).expect("a worker");
        }
    });
    let all = all.into_inner().unwrap();
    let mut counts = Vec::new();
    // Interleaved, so a run cut short has seen every class.
    let mut jobs: Vec<(usize, Spot)> = Vec::new();
    for (c, (n, v)) in all {
        counts.push((c, n));
        jobs.extend(v.into_iter().enumerate().map(|(i, x)| (i, x.1)));
    }
    jobs.sort_by_key(|j| j.0);
    eprintln!("{} classes, {} sampled spots", counts.len(), jobs.len());
    if searching {
        let (l, c) = (looked.into_inner(), chances.into_inner());
        println!("{}", serde_json::json!({ "looked": l, "chances": c, "chances_a_game": (one_in * c) as f64 / (hi - lo) as f64 }));
    }
    for (c, n) in &counts {
        println!("{}", serde_json::json!({ "class_count": c, "n": n }));
    }

    // Pass 2: the playouts.
    let next = AtomicUsize::new(0);
    let state: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            let work = || {
                loop {
                    let Some((_, s)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                    if state.lock().unwrap().get(&s.group).is_some_and(|n| *n >= per) {
                        continue;
                    }
                    let row = |v: serde_json::Value| println!("{v}");
                    let base = (s.game as u64) << 32 | (s.line as u64) << 12;
                    let play = |a: &GameAction, from: u64, n: u64| -> Option<Vec<f64>> {
                        (from..from + n)
                            .map(|j| playout(&s.state, s.seat, a, base ^ (j + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15), w))
                            .collect()
                    };
                    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
                    let versus = |own: &GameAction, best: &GameAction, legal: usize, screen: Option<f64>| -> Option<()> {
                        let (c0, c1) = (play(own, 1_000_000, 64)?, play(best, 1_000_000, 64)?);
                        let d: Vec<f64> = c1.iter().zip(&c0).map(|(b, a)| b - a).collect();
                        let var = mean(&d.iter().map(|x| x * x).collect::<Vec<_>>()) - mean(&d) * mean(&d);
                        row(serde_json::json!({
                            "class": s.class, "card": s.card, "game": format!("g{:04}", s.game), "line": s.line, "seat": s.seat,
                            "turn": s.state.turn_number, "step": format!("{:?}", s.state.step), "alts": legal,
                            "life": [s.state.players[s.seat].life, s.state.players[1 - s.seat].life],
                            "chosen": game_record::describe(&s.state, own), "best": game_record::describe(&s.state, best),
                            "to": class(&s.state, s.seat, best).map(|c| c.0),
                            // The declarations themselves: who attacks what, not only who attacks.
                            "decl": is_decl(own).then(|| [own, best]),
                            "screen_gain": screen, "q": mean(&c0), "gain": mean(&d), "se": (var.max(0.0) / 64.0).sqrt(),
                        }));
                        *state.lock().unwrap().entry(s.group.clone()).or_default() += 1;
                        Some(())
                    };
                    let report = |best: &GameAction, legal: usize, screen: Option<f64>| versus(&s.action, best, legal, screen);
                    if let Some(pilots) = &table {
                        match check_table(s, pilots, arms, base, w) {
                            Some(v) => {
                                row(v);
                                *state.lock().unwrap().entry(s.group.clone()).or_default() += 1;
                            }
                            None => row(serde_json::json!({ "class": s.class, "unsearched": true })),
                        }
                        continue;
                    }
                    if let Some([a, b]) = &pair {
                        let ask = |cfg: &MctsConfig| {
                            let _pin = PinnedStreams::install(base ^ 0xA5C);
                            Pilot::Mcts(*cfg).build().next_action(&s.state, s.seat).unwrap_or(GameAction::PassPriority)
                        };
                        let (a, b) = (ask(a), ask(b));
                        let key = |x: &GameAction| decision_menu::key_with(&s.state, s.seat, x, KEY);
                        // A fresh bot does not know a declaration was already made this step.
                        let again = !is_decl(&s.action) && (is_decl(&a) || is_decl(&b));
                        if again || key(&a) == key(&b) {
                            row(serde_json::json!({ "class": s.class, "turn": s.state.turn_number, "step": format!("{:?}", s.state.step), "same": true }));
                            *state.lock().unwrap().entry(s.group.clone()).or_default() += 1;
                        } else {
                            versus(&b, &a, 1, None);
                        }
                        continue;
                    }
                    if scripted {
                        let theirs = Pilot::Scored(asked).build().next_action(&s.state, s.seat).unwrap_or(GameAction::PassPriority);
                        let key = |a: &GameAction| decision_menu::key_with(&s.state, s.seat, a, KEY);
                        if key(&theirs) == key(&s.action) {
                            row(serde_json::json!({ "class": s.class, "same": true }));
                        } else {
                            report(&theirs, 1, None);
                        }
                        continue;
                    }
                    let Some(m) = decision_menu::menu_with(&s.state, s.seat, &w, KEY) else { continue };
                    let key = |a: &GameAction| decision_menu::key_with(&s.state, s.seat, a, KEY);
                    let chosen = key(&s.action);
                    let mut alts: Vec<GameAction> = m
                        .moves
                        .iter()
                        .filter(|a| key(a) != chosen && is_decl(a) == is_decl(&s.action))
                        // A land drop is asked "which land", not "which play".
                        .filter(|a| s.class != "land" || matches!(a, GameAction::PlayLand(_)))
                        .cloned()
                        .collect();
                    let legal = alts.len();
                    if legal == 0 {
                        row(serde_json::json!({ "class": s.class, "forced": true }));
                        continue;
                    }
                    alts.shuffle(&mut StdRng::seed_from_u64(base));
                    alts.truncate(24);
                    let Some(mut own) = play(&s.action, 0, 8) else { continue };
                    let mut field: Vec<(GameAction, Vec<f64>)> =
                        alts.into_iter().filter_map(|a| play(&a, 0, 8).map(|q| (a, q))).collect();
                    for (left, more) in [(6, 16), (2, 24)] {
                        field.sort_by(|a, b| mean(&b.1).total_cmp(&mean(&a.1)));
                        field.truncate(left);
                        let from = own.len() as u64;
                        own.extend(play(&s.action, from, more).unwrap_or_default());
                        for (a, q) in &mut field {
                            q.extend(play(a, from, more).unwrap_or_default());
                        }
                    }
                    field.sort_by(|a, b| mean(&b.1).total_cmp(&mean(&a.1)));
                    let Some((best, screened)) = field.first() else { continue };
                    report(best, legal, Some(mean(screened) - mean(&own)));
                }
            };
            std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(sc, work).expect("a worker");
        }
    });
}
