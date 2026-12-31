//! Bot-vs-bot ladder: play two evaluation profiles head to head and report
//! the win rate with an honest error bar.
//!
//! The bot's unit tests assert individual decisions in hand-built states.
//! That catches "did this rule fire", but it cannot answer "is the bot
//! stronger", which is the only question that matters for an evaluation
//! change — weights are not right or wrong in isolation, they are better or
//! worse than the weights they replace. This binary is that measurement.
//!
//! Design notes, in decreasing order of how easy they are to get wrong:
//!
//! * **Mirror matches.** Both profiles play the *same* decklist, so deck
//!   strength cancels and the only difference between the seats is the
//!   pilot.
//! * **Seats swapped every game.** Turn order is worth real win rate on its
//!   own; `simulate_match_games_piloted` alternates which side starts, so
//!   it can't be confounded with the profile under test.
//! * **Antithetic seat pairs** (default; `--unpaired` for the old
//!   behaviour). Swapping seats across *independently shuffled* games
//!   averages deal luck away; replaying one shuffle from both seats
//!   *cancels* it. In a 40-card mirror the deal is most of the variance,
//!   so this buys real precision for free — see
//!   `simulate_match_pairs_piloted`. The realized efficiency is measured
//!   and printed rather than assumed, and the unpaired win rate is still
//!   reported next to it as the control.
//! * **Several archetypes.** A single deck measures "is this profile better
//!   at mono-red", which is how a weight set gets overfit. The deck list
//!   below deliberately spans aggro / fliers / midrange / control so a
//!   change that only helps one style shows up as a split result.
//! * **Wilson intervals**, not the normal approximation: well-behaved at
//!   small n and at the extremes, where the naive interval collapses to
//!   zero width and claims certainty it hasn't earned.
//! * **Undecided games are excluded** from the win rate and reported
//!   separately. A profile that stalls more games isn't winning them.
//!
//! ```text
//! cargo run --bin bot_ladder -- --games 200
//! cargo run --bin bot_ladder -- --a baseline --b v2 --games 400 --seed 7
//! ```

// Allocator swap, on by default. The bench workload spends ~16 % of its
// instructions in malloc/free/memcpy; the swap is worth +21.9 % here and
// more as actors scale (PERF.md). `--no-default-features` restores the
// system allocator, which is how the A/B is run. A `#[global_allocator]` is
// a whole-program choice, so it lives in the binary rather than the library.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crabomination::game::MAX_SEATS;
use crabomination::cube::{CardFactory, color_pair_name, cube_deck, random_color_pair};
use rand::SeedableRng;
use rand::rngs::StdRng;
use crabomination::crossplay::{CrossGame, CrossLink, Msg};
use crabomination::recommend::{
    Pilot, SimCost, paired_stat, simulate_match_games_cross, simulate_match_pairs_cross, wilson,
};
use crabomination::server::{EvalWeights, MctsConfig};
use crabomination::sos_mode::{College, sos_deck};

/// One archetype in the ladder. Mirror-matched, so this is the deck *both*
/// profiles pilot.
struct Archetype {
    name: &'static str,
    deck: Vec<CardFactory>,
}

fn deck(spec: &[(CardFactory, usize)]) -> Vec<CardFactory> {
    let mut d = Vec::new();
    for &(f, n) in spec {
        for _ in 0..n {
            d.push(f);
        }
    }
    d
}

/// The ladder field. Each is a legal-ish 40-card limited-style deck built
/// from staples, chosen so the profiles under test are exercised on more
/// than one axis:
///
/// * `mono_red_aggro` — races and burns, so the *life* term dominates.
/// * `azorius_skies` — evasion and lifelink, so the *keyword* term
///   dominates: the whole point of scoring flying by power is that these
///   boards get evaluated differently.
/// * `golgari_midrange` — ground stalls and trades, where creature-body
///   valuation decides blocks and removal targets.
/// * `dimir_control` — removal, counters, card draw; the profile has to
///   value cards in hand and the board it is answering.
fn archetypes() -> Vec<Archetype> {
    use crabomination::catalog as c;
    vec![
        Archetype {
            name: "mono-red aggro",
            deck: deck(&[
                (c::mountain as CardFactory, 17),
                (c::lightning_bolt, 4),
                (c::shock, 3),
                (c::goblin_guide, 4),
                (c::monastery_swiftspear, 3),
                (c::gray_ogre, 3),
                (c::hill_giant, 3),
                (c::fire_elemental, 2),
                (c::shivan_dragon, 1),
            ]),
        },
        Archetype {
            name: "azorius skies",
            deck: deck(&[
                (c::plains as CardFactory, 9),
                (c::island, 8),
                (c::wind_drake, 4),
                (c::air_elemental, 3),
                (c::serra_angel, 2),
                (c::baneslayer_angel, 1),
                (c::wall_of_omens, 3),
                (c::pacifism, 3),
                (c::swords_to_plowshares, 3),
                (c::divination, 2),
                (c::counterspell, 2),
            ]),
        },
        Archetype {
            name: "golgari midrange",
            deck: deck(&[
                (c::forest as CardFactory, 9),
                (c::swamp, 8),
                (c::llanowar_elves, 4),
                (c::elvish_mystic, 3),
                (c::grizzly_bears, 3),
                (c::centaur_courser, 3),
                (c::craw_wurm, 2),
                (c::ambush_viper, 3),
                (c::vampire_nighthawk, 2),
                (c::sengir_vampire, 1),
                (c::doom_blade, 3),
                (c::rancor, 2),
                (c::giant_growth, 2),
            ]),
        },
        Archetype {
            name: "dimir control",
            deck: deck(&[
                (c::island as CardFactory, 9),
                (c::swamp, 9),
                (c::counterspell, 4),
                (c::doom_blade, 4),
                (c::divination, 4),
                (c::prodigal_sorcerer, 3),
                (c::vampire_nighthawk, 3),
                (c::sengir_vampire, 2),
                (c::air_elemental, 2),
            ]),
        },
    ]
}

/// Seeded random two-color decks drawn from the full cube pool.
///
/// The four hand-built archetypes above are a narrow slice: vanilla
/// creatures, basic removal, and — importantly — not one card that scries,
/// mills, makes a token or ticks a planeswalker. A change can only be
/// measured on cards the deck set actually contains, so measuring solely
/// on them both risks overfitting to that slice and leaves whole families
/// of known bot gaps unexercised.
///
/// Seeded from `--seed` so a run is reproducible, and each pair plays a
/// mirror of itself for the same reason the fixed decks do: deck strength
/// cancels and only the pilots differ.
fn cube_archetypes(seed: u64, count: usize) -> Vec<Archetype> {
    let mut rng = StdRng::seed_from_u64(seed ^ 0xC0BE_5EED);
    (0..count)
        .map(|_| {
            let colors = random_color_pair(&mut rng);
            Archetype {
                name: Box::leak(format!("cube {}", color_pair_name(colors)).into_boxed_str()),
                deck: cube_deck(colors, &mut rng),
            }
        })
        .collect()
}

/// Seeded SOS college mirrors — one 60-card `sos_mode` deck per college.
///
/// The fixed and cube decks measure the bot on the staple catalog; none of
/// them contain a prepare creature, a ward body, an Opus payoff, or a
/// school land's surveil. A change aimed at Secrets of Strixhaven play can
/// only be measured on decks that hold those cards, and per-college rows
/// give the same split view the four fixed archetypes do — a change that
/// only helps Prismari shows up as a split result.
///
/// Seeded from `--seed`, and each college plays a mirror of itself for the
/// same reason the fixed decks do: deck strength cancels and only the
/// pilots differ.
fn sos_archetypes(seed: u64) -> Vec<Archetype> {
    let mut rng = StdRng::seed_from_u64(seed ^ 0x0505_ACAD);
    College::ALL
        .into_iter()
        .map(|college| Archetype {
            name: Box::leak(format!("sos {}", college.name()).into_boxed_str()),
            deck: sos_deck(college, &mut rng),
        })
        .collect()
}

/// The Modern lobby's two decklists (`demo::build_demo_state`: BRG combo
/// vs Goryo's Vengeance), each played as a mirror like every other row, so
/// the two rows read how a pilot plays each deck. The lobby's own match is
/// the cross pairing, which a mirror field cannot seat-balance.
fn modern_archetypes() -> Vec<Archetype> {
    vec![
        Archetype { name: "modern brg combo", deck: crabomination::demo::brg_combo_deck().to_vec() },
        Archetype { name: "modern goryo's", deck: crabomination::demo::goryos_vengeance_deck().to_vec() },
    ]
}

/// Seeded sealed mirror decks — the learned-eval gate. Each row is one
/// 6-pack SOS sealed pool built by the heuristic builder, played as a
/// mirror: both pilots get the *same 40 cards*, so deck strength and build
/// quality cancel and the row measures piloting alone. That is the honest
/// comparison for the value net, which trains on sealed self-play — the
/// college mirrors are constructed 60-card decks it never sees.
fn sealed_archetypes(seed: u64, count: usize) -> Vec<Archetype> {
    let builder = std::env::var("CRAB_SEALED_BUILDER").unwrap_or_default();
    (0..count as u64)
        .map(|i| {
            let (pool, deck) = sealed_deal(seed, i, &builder);
            // `CRAB_SEALED_PRINT=1`: each pool and the deck built from it, on
            // stderr, for reading a field by eye.
            if std::env::var_os("CRAB_SEALED_PRINT").is_some() {
                let names = |v: &[crabomination::cube::CardFactory]| {
                    let mut n: Vec<&str> = v.iter().map(|f| f().name).collect();
                    n.sort_unstable();
                    n.join("; ")
                };
                eprintln!("sealed #{i} pool ({}): {}", pool.len(), names(&pool));
                eprintln!("sealed #{i} deck ({}): {}", deck.len(), names(&deck));
            }
            Archetype {
                name: Box::leak(format!("sealed #{i}").into_boxed_str()),
                deck,
            }
        })
        .collect()
}

/// Sealed pool `i` of `seed` and the 40 cards `builder` makes of it:
/// - `rated` (`CRAB_SEALED_BUILDER`): the rated builder on a pool the ratings
///   cover (what round 84's actors build), one noisy sample;
/// - `client`: the client opponent's recipe (`sealed_opponent_build`, best
///   of 16);
/// - anything else: the heuristic builder.
fn sealed_deal(seed: u64, i: u64, builder: &str) -> (Vec<CardFactory>, Vec<CardFactory>) {
    use crabomination::selfplay;
    let salt = |k: u64| seed ^ i.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(k * 0x5E_A1ED);
    let pool = selfplay::sealed_pool(salt(1));
    let deck = if builder == "client" {
        selfplay::sealed_opponent_build(&pool, 16, salt(2), Default::default())
    } else if builder == "rated" && crabomination::card_ratings::rates_pool(&pool) {
        selfplay::heuristic_sealed_build_rated(&pool, salt(2))
    } else {
        selfplay::heuristic_sealed_build(&pool, salt(2))
    };
    (pool, deck)
}

/// Who meets whom in a corpus: `rounds` rounds of `pools / 2` games by the
/// circle method over a shuffled order, so no two decks meet twice (while
/// `rounds < pools`) and seat 0, who plays first, alternates.
fn corpus_schedule(pools: usize, rounds: usize, seed: u64) -> Vec<[usize; 2]> {
    use rand::seq::SliceRandom;
    let mut order: Vec<usize> = (0..pools).collect();
    order.shuffle(&mut StdRng::seed_from_u64(seed));
    let mut games = Vec::with_capacity(rounds * pools / 2);
    for round in 0..rounds {
        for i in 0..pools / 2 {
            let (a, b) = (order[i], order[pools - 1 - i]);
            games.push(if (round + i) % 2 == 0 { [a, b] } else { [b, a] });
        }
        order[1..].rotate_right(1);
    }
    games
}

/// `--corpus DIR`: sealed decks and games to analyse later, on any machine.
/// `--pools N` pools of the process's sealed set (`CRAB_SEALED_SET`), each
/// built by the client opponent's recipe (`CRAB_SEALED_BUILDER` overrides),
/// then `--rounds R` rounds of deck against deck, `--a` in seat 0 and `--b`
/// (default: the same pilot) in seat 1. Every game is seeded by its index.
/// `--both-seats` plays each meeting a second time, right after, with the
/// decks in each other's seats: a deck's result without who plays first.
///
/// Writes `decks.jsonl` (each pool and its deck), `games.tsv`,
/// `records/gNNNN.jsonl` (`server::game_record`, for `--replay`; tied to
/// this engine) and `traces/gNNNN.txt` (text, tied to nothing). Each record
/// is replayed as soon as its game ends; the exit code is 1 if any fails.
fn run_corpus(args: &Args, dir: &std::path::Path, threads: usize) -> Result<bool, String> {
    use crabomination::recommend::{StopReason, record_game};
    use std::fmt::Write as _;
    let (pools, rounds) = (args.pools, args.rounds);
    if pools < 2 || pools % 2 == 1 || rounds == 0 || rounds >= pools {
        return Err(format!("--corpus wants an even --pools and 0 < --rounds < --pools, got {pools} and {rounds}"));
    }
    let (records, traces) = (dir.join("records"), dir.join("traces"));
    for d in [&records, &traces] {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let write = |path: std::path::PathBuf, text: String| std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()));
    let builder = std::env::var("CRAB_SEALED_BUILDER").unwrap_or_else(|_| "client".into());
    // A deck and the pool it was built from; a cube deck is dealt whole.
    let decks: Vec<(Vec<CardFactory>, Vec<CardFactory>)> = match args.deck_set.as_str() {
        "cube" => cube_archetypes(args.seed, pools).into_iter().map(|a| (vec![], a.deck)).collect(),
        _ => (0..pools as u64).map(|i| sealed_deal(args.seed, i, &builder)).collect(),
    };
    let names = |v: &[CardFactory]| {
        let mut n: Vec<&str> = v.iter().map(|f| f().name).collect();
        n.sort_unstable();
        n
    };
    let mut text = String::new();
    for (i, (pool, deck)) in decks.iter().enumerate() {
        let _ = writeln!(text, "{}", serde_json::json!({ "deck": i, "main": names(deck), "pool": names(pool) }));
    }
    write(dir.join("decks.jsonl"), text)?;

    let mut schedule = corpus_schedule(pools, rounds, args.seed);
    if args.both_seats {
        schedule = schedule.into_iter().flat_map(|[a, b]| [[a, b], [b, a]]).collect();
    }
    let pilots = [args.a, if args.b_given { args.b } else { args.a }];
    let next = AtomicUsize::new(0);
    type Row = Option<(String, Option<String>)>;
    let rows: Mutex<Vec<Row>> = Mutex::new(vec![None; schedule.len()]);
    let started = std::time::Instant::now();
    std::thread::scope(|s| {
        for _ in 0..threads.min(schedule.len()) {
            let work = || {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&[d0, d1]) = schedule.get(n) else { break };
                    let seed = args.seed.wrapping_add((n as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    let file = records.join(format!("g{n:04}.jsonl"));
                    let g = record_game([&decks[d0].1, &decks[d1].1], pilots, seed, 50_000, &file);
                    let fault = std::fs::write(traces.join(format!("g{n:04}.txt")), &g.trace)
                        .map_err(|e| e.to_string())
                        .and_then(|()| replays_to(&file, Some(g.winner)))
                        .err();
                    let stop = match g.stop {
                        StopReason::GameOver => "over",
                        StopReason::ActionCap => "action-cap",
                        StopReason::BoardCap => "board-cap",
                        StopReason::NoLegalMove => "stuck",
                    };
                    let (seat, deck) = match g.winner {
                        Some(w) => (w.to_string(), [d0, d1][w].to_string()),
                        None => ("-".into(), "-".into()),
                    };
                    let row = format!("g{n:04}\t{d0}\t{d1}\t{seat}\t{deck}\t{}\t{}\t{stop}\t{seed}", g.turns, g.actions);
                    let mut rows = rows.lock().unwrap();
                    rows[n] = Some((row, fault));
                    let done = rows.iter().flatten().count();
                    if done % 20 == 0 || done == rows.len() {
                        eprintln!("{done} / {} games, {:.0} s", rows.len(), started.elapsed().as_secs_f64());
                    }
                }
            };
            // The ladder workers' stack: resolution recurses.
            std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn_scoped(s, work).expect("spawn a corpus worker");
        }
    });
    let mut text = String::from("game\tdeck0\tdeck1\twinner_seat\twinner_deck\tturns\tactions\tstop\tseed\n");
    let mut faults = 0;
    for (row, fault) in rows.into_inner().unwrap().into_iter().flatten() {
        let _ = writeln!(text, "{row}");
        if let Some(e) = fault {
            faults += 1;
            eprintln!("{}: {e}", row.split('\t').next().unwrap_or_default());
        }
    }
    write(dir.join("games.tsv"), text)?;
    println!("corpus: {pools} decks, {} games, {faults} that do not replay, {:.0} s", schedule.len(), started.elapsed().as_secs_f64());
    Ok(faults == 0)
}

/// Replay `file` to its last line; with `winner`, also check who won.
fn replays_to(file: &std::path::Path, winner: Option<Option<usize>>) -> Result<(), String> {
    use crabomination::server::game_record;
    let rec = game_record::load(file)?;
    let end = game_record::replay(&rec, rec.lines.len(), |_, _, _| {})?;
    match winner {
        Some(w) if end.game_over.flatten() != w => Err(format!("won by {w:?}, replays to {:?}", end.game_over)),
        _ => Ok(()),
    }
}

/// `--replay DIR`: does every record in it still replay on this build? A
/// record is tied to the engine that made it, so a rules fix since then
/// stops the games it touches at the first line it changes.
fn replay_dir(dir: &std::path::Path) -> Result<bool, String> {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    files.sort();
    let next = AtomicUsize::new(0);
    let bad: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(files.len());
    std::thread::scope(|s| {
        for _ in 0..threads {
            let work = || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(f) = files.get(i) else { break };
                    if let Err(e) = replays_to(f, None) {
                        bad.lock().unwrap().push((i, e));
                    }
                }
            };
            std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn_scoped(s, work).expect("spawn a replay worker");
        }
    });
    let mut bad = bad.into_inner().unwrap();
    bad.sort();
    for (i, e) in &bad {
        let mut e = e.clone();
        if e.len() > 300 {
            e = e.chars().take(300).collect::<String>() + " ..";
        }
        println!("{}: {e}", files[*i].display());
    }
    println!("{} of {} records replay on this build", files.len() - bad.len(), files.len());
    Ok(!files.is_empty() && bad.is_empty())
}

fn parse_profile(name: &str) -> Option<Pilot> {
    // `<profile>+honest`: any profile with its hidden cards redealt from the
    // pool by the table net's belief (`server::honest`) instead of from the
    // opponent's real deck. Needs `CRAB_TABLE_NET` with the belief head.
    // `<profile>+cfix`: any profile with `EvalWeights::color_fixing` on.
    // `<profile>+tread`: `EvalWeights::trick_read` on; `<profile>+det<N>`:
    // N redeals averaged per combat sim.
    // `mcts-pod-N` (`-par4`: on four workers): `MctsConfig::for_pod`, the
    // client's Commander bot at Hard (x79c), against `fra-fixes`, which is
    // that bot without the search.
    if let Some(rest) = name.strip_prefix("mcts-pod-")
        && let (n, search_threads) = rest.strip_suffix("-par4").map_or((rest, 1), |n| (n, 4))
        && let Ok(iterations) = n.parse()
    {
        return Some(Pilot::Mcts(MctsConfig { search_threads, ..MctsConfig::for_pod(iterations) }));
    }
    if let Some(base) = name.strip_suffix("+tread") {
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(EvalWeights { trick_read: true, ..w }),
            Pilot::Policy(w) => Pilot::Policy(EvalWeights { trick_read: true, ..w }),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: EvalWeights { trick_read: true, ..c.weights }, ..c }),
            Pilot::Uniform => return None,
        });
    }
    if let Some((base, n)) = name.rsplit_once("+det")
        && let Ok(n) = n.parse::<u8>()
    {
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(EvalWeights { determinize: n, ..w }),
            Pilot::Policy(w) => Pilot::Policy(EvalWeights { determinize: n, ..w }),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: EvalWeights { determinize: n, ..c.weights }, ..c }),
            Pilot::Uniform => return None,
        });
    }
    // `<profile>+pf:<names>`: any profile with those play fixes on
    // (`pump,gift,...` or `all`); a menu profile has the `-pf` suffix.
    if let Some((base, names)) = name.rsplit_once("+pf:") {
        let mask = crabomination::server::bot::play_fixes::mask(names)?;
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(w.with_play_fixes(mask)),
            Pilot::Policy(w) => Pilot::Policy(w.with_play_fixes(mask)),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: c.weights.with_play_fixes(mask), ..c }),
            Pilot::Uniform => return None,
        });
    }
    // `<profile>+noidle`: a pod seat without the rules for what no score sees.
    if let Some(base) = name.strip_suffix("+noidle") {
        let off = |w: EvalWeights| EvalWeights { rating_fixes: w.rating_fixes | crabomination::server::bot::RF_NO_IDLE, ..w };
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(off(w)),
            Pilot::Policy(w) => Pilot::Policy(off(w)),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: off(c.weights), ..c }),
            Pilot::Uniform => return None,
        });
    }
    if let Some(base) = name.strip_suffix("+cfix") {
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(EvalWeights { color_fixing: true, ..w }),
            Pilot::Policy(w) => Pilot::Policy(EvalWeights { color_fixing: true, ..w }),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: EvalWeights { color_fixing: true, ..c.weights }, ..c }),
            Pilot::Uniform => return None,
        });
    }
    // `<profile>+dl<N>`: a search profile with an N ms wall-clock cap a
    // decision (`MctsConfig::deadline_ms`).
    if let Some((base, ms)) = name.rsplit_once("+dl")
        && let Ok(ms) = ms.parse::<u32>()
    {
        return match parse_profile(base)? {
            Pilot::Mcts(c) => Some(Pilot::Mcts(MctsConfig { deadline_ms: ms, ..c })),
            _ => None,
        };
    }
    // `<profile>+post`: `EvalWeights::deck_posterior` — hidden cards dealt
    // from a candidate deck weighted by what the seat has seen
    // (`server::posterior`); `+evid` adds the hand evidence. `--decks cube`
    // pins the cube bank (a cube game cannot be told from sealed).
    if let Some((base, evid)) =
        name.strip_suffix("+post").map(|b| (b, false)).or_else(|| name.strip_suffix("+evid").map(|b| (b, true)))
    {
        let f = |w: EvalWeights| if evid { w.evidence() } else { w.posterior() };
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(f(w)),
            Pilot::Policy(w) => Pilot::Policy(f(w)),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: f(c.weights), ..c }),
            Pilot::Uniform => return None,
        });
    }
    // `<profile>+pop`: `EvalWeights::popularity_redeal` — the honest
    // redeal (`server::honest`) by the deck bank's card counts, no table
    // net, known cards pinned: the posterior's fair baseline.
    if let Some(base) = name.strip_suffix("+pop") {
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(w.popularity()),
            Pilot::Policy(w) => Pilot::Policy(w.popularity()),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: c.weights.popularity(), ..c }),
            Pilot::Uniform => return None,
        });
    }
    // `<profile>+known`: `EvalWeights::known_cards` — the redeals keep the
    // hidden cards the seat has seen where they are (`server::known`).
    if let Some(base) = name.strip_suffix("+known") {
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(w.known()),
            Pilot::Policy(w) => Pilot::Policy(w.known()),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: c.weights.known(), ..c }),
            Pilot::Uniform => return None,
        });
    }
    if let Some(base) = name.strip_suffix("+honest") {
        return Some(match parse_profile(base)? {
            Pilot::Scored(w) => Pilot::Scored(w.honest()),
            Pilot::Policy(w) => Pilot::Policy(w.honest()),
            Pilot::Mcts(c) => Pilot::Mcts(MctsConfig { weights: c.weights.honest(), ..c }),
            Pilot::Uniform => return None,
        });
    }
    // Round 86's race term at a chosen weight, on top of `fra-fixes`:
    // `fixes+clock<N>` (material leaf, `clock_eval`), `net67-fixes+clock<N>`
    // and `mcts-net67-fixes+clock<N>` (net leaf, `clock_net` basis points).
    if let Some(n) = name.strip_prefix("fixes+clock").and_then(|n| n.parse().ok()) {
        return Some(Pilot::Scored(EvalWeights { clock_eval: n, ..EvalWeights::fra_fixes_on() }));
    }
    if let Some(n) = name.strip_prefix("net67-fixes+clock").and_then(|n| n.parse().ok()) {
        return Some(Pilot::Scored(EvalWeights { clock_net: n, ..EvalWeights::net_on_default().with_fra_fixes() }));
    }
    if let Some(n) = name.strip_prefix("mcts-net67-fixes+clock").and_then(|n| n.parse().ok()) {
        return Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { clock_net: n, ..EvalWeights::net_on_default().with_fra_fixes() },
            ..MctsConfig::default()
        }));
    }
    // The material race term under the client's search (net leaf): what
    // putting `clock_eval` in `with_fra_fixes` would do to the client.
    if let Some(n) = name.strip_prefix("mcts-net67-fixes+mat").and_then(|n| n.parse().ok()) {
        return Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { clock_eval: n, ..EvalWeights::net_on_default().with_fra_fixes() },
            ..MctsConfig::default()
        }));
    }
    // The 2026-10-29 spot-check candidates on the client pilot (and the
    // scored `fra-fixes` pilot): `+sinks` (`mcts_pass_sinks`), `+sinkarm`
    // (`mcts_sink_arm`), `+targeteval` (`target_eval`), `+both`.
    let spot = |w: EvalWeights, m: &str| match m {
        "sinks" => Some(EvalWeights { mcts_pass_sinks: true, ..w }),
        "targeteval" => Some(EvalWeights { target_eval: true, ..w }),
        "both" => Some(EvalWeights { mcts_pass_sinks: true, target_eval: true, ..w }),
        "sinkarm" => Some(EvalWeights { mcts_sink_arm: true, ..w }),
        _ => None,
    };
    if let Some(m) = name.strip_prefix("mcts-net67-fixes+")
        && let Some(weights) = spot(EvalWeights::net_on_default().with_fra_fixes(), m)
    {
        return Some(Pilot::Mcts(MctsConfig { iterations: 256, horizon_turns: 3, weights, ..MctsConfig::default() }));
    }
    // Phase 4/5: `mcts-net67-menu-<windows>[-suffix..]`, the search over
    // the complete move list on `CRAB_POLICY_NET`'s priors (`-pb`:
    // `CRAB_POLICY_NET_B`; `-vb`: the leaf from `CRAB_NET_B`). The suffixes
    // are `server::mcts::menu_profile`'s; the client's and the lobby's pilot
    // is `mcts-net67-menu-mc-df-anm10`.
    if name.starts_with("mcts-net67-menu-") {
        return crabomination::server::mcts::menu_profile(name).map(Pilot::Mcts);
    }
    if let Some(m) = name.strip_prefix("fra-fixes+")
        && let Some(w) = spot(EvalWeights::fra_fixes_on(), m)
    {
        return Some(Pilot::Scored(w));
    }
    match name {
        "baseline" => Some(Pilot::Scored(EvalWeights::baseline())),
        "landseq" => Some(Pilot::Scored(EvalWeights::land_sequencing())),
        "mull" => Some(Pilot::Scored(EvalWeights::mulligan_quality())),
        "gang" => Some(Pilot::Scored(EvalWeights::block_gang_search())),
        // Paired re-tests of ideas dropped on unpaired nulls, rebased onto
        // the current default so the ladder measures the idea alone.
        "landseq2" => Some(Pilot::Scored(EvalWeights::land_sequencing_default())),
        "mull2" => Some(Pilot::Scored(EvalWeights::mulligan_quality_default())),
        "race2" => Some(Pilot::Scored(EvalWeights::attack_race_default())),
        "look1" => Some(Pilot::Scored(EvalWeights::lookahead1_default())),
        "look2" => Some(Pilot::Scored(EvalWeights::lookahead2_default())),
        "smarttap" => Some(Pilot::Scored(EvalWeights::smart_tap_on())),
        // The stack 2-for-1: removal in response to the opponent's own
        // buff spell. Gate as A against `gang` (the same weights minus
        // the flag).
        "buff2for1" => Some(Pilot::Scored(EvalWeights::buff_2for1_on())),
        // Converge-aware land drops (from the first recorded human game:
        // the bot played its third Plains where the human diversified
        // for converge). Gate as A against `gang`.
        "convlands" => Some(Pilot::Scored(EvalWeights::converge_lands_on())),
        // Desperation chump blocks (from the first recorded human game:
        // the bot at 5 life took 4 to the face holding a blocker,
        // because the profitable-blocks-only menu never offered the
        // chump). Gate as A against `gang`.
        "chumpblocks" => Some(Pilot::Scored(EvalWeights::chump_blocks_on())),
        // Value-ordered combat damage (CR 510.1c): gang blocks resolved
        // in declaration order for the program's whole history — the
        // damage-order decision had no policy arm. Gate as A against
        // `gang`.
        "dmgorder" => Some(Pilot::Scored(EvalWeights::damage_order_on())),
        // The default with option asks and votes back on option 0 (adopted
        // 2026-09-26 on a pod A/B; votes are a Commander mechanic, so
        // re-measure with `--commander --a dflt --b optvote-off`).
        "optvote-off" => Some(Pilot::Scored(EvalWeights::option_eval_off())),
        // The default with the attack sim's crack-back back on the next
        // seat only (the pod horizon was adopted 2026-09-27 on a pod A/B):
        // `--commander --a dflt --b podhorizon-off`.
        "podhorizon-off" => Some(Pilot::Scored(EvalWeights::pod_horizon_off())),
        // Pod attacks at the table leader (most material), at any lead or
        // once it leads the next opponent by 25 %. Measured and left off
        // (longer pods; see `EvalWeights::leader_target`). A pod question:
        // `--commander --a leader0 --b dflt`.
        "leader0" => Some(Pilot::Scored(EvalWeights::leader_target_on(0))),
        "leader25" => Some(Pilot::Scored(EvalWeights::leader_target_on(25))),
        // The keyword term (flying, lifelink, first strike, ...) in pods
        // only, at a quarter / half / full strength. A pod question:
        // `--commander --a podkw50 --b dflt`.
        "podkw25" => Some(Pilot::Scored(EvalWeights::pod_keywords_on(25))),
        "podkw50" => Some(Pilot::Scored(EvalWeights::pod_keywords_on(50))),
        "podkw100" => Some(Pilot::Scored(EvalWeights::pod_keywords_on(100))),
        // Pod positions evaluated as a share of the table (a soft maximum
        // of the opponents' material, not their sum) at temperature 15 / 30
        // / 60 — round 80's arms, read against the pre-adoption default.
        "podshare15" => Some(Pilot::Scored(EvalWeights::pod_share_eval_on(15))),
        "podshare30" => Some(Pilot::Scored(EvalWeights::pod_share_eval_on(30))),
        "podshare60" => Some(Pilot::Scored(EvalWeights::pod_share_eval_on(60))),
        // The default with pod positions back on material less the table's
        // sum (`pod_share_eval` adopted at T = 60 in round 80):
        // `--commander --a dflt --b podshare-off`.
        "podshare-off" => Some(Pilot::Scored(EvalWeights::pod_share_eval_off())),
        // The attack chain (round 55): grow the declaration one creature
        // at a time from "nobody", each step priced by the attack sim,
        // and offer the finished set beside the holdback menu. Gate as A
        // against `gang`.
        "atk-chain" => Some(Pilot::Scored(EvalWeights::attack_chain_on())),
        // The adopted default itself (`EvalWeights::default()`) — moves with
        // every adoption, so a gate never uses it as its control — and the
        // frozen round-55 default, the base the round-56 gates read on.
        "dflt" => Some(Pilot::Scored(EvalWeights::default())),
        "dflt55" => Some(Pilot::Scored(EvalWeights::round55_default())),
        // The frozen round-56 default: the base the round-63 gates read on.
        "dflt56" => Some(Pilot::Scored(EvalWeights::round56_default())),
        // Round 63: sim-priced combat spells in the post-block window and
        // sim-priced defensive removal before blocks. Gate each as A
        // against `dflt56`.
        "trick-sim" => Some(Pilot::Scored(EvalWeights::trick_sim_on())),
        "removal-sim" => Some(Pilot::Scored(EvalWeights::removal_sim_on())),
        // The frozen round-63 default, and round 64's two heuristic-level
        // arm on it: sim-priced counterspells, gated as A against `dflt63`.
        // (The lean wide chain read here, `atk-lean`, replicated round 58's
        // `pairs-empty` and was folded into it at the rebase.)
        "dflt63" => Some(Pilot::Scored(EvalWeights::round63_default())),
        "counter-sim" => Some(Pilot::Scored(EvalWeights::counter_sim_on())),
        // Round 65: the greedy attack filter judged against eligible
        // blockers. Gate as A against `dflt` (.ladder/run_r65_attack_guard.sh);
        // `mcts-guard-256` is the lobby's search on the same flag.
        "atk-guard" => Some(Pilot::Scored(EvalWeights::attack_blocker_guard_on())),
        // `stun-hold`: hold an X creature until it enters without stun
        // counters (Slumbering Trudge); `mcts-stunhold-256` is the lobby's
        // search on the same flag.
        "stun-hold" => Some(Pilot::Scored(EvalWeights::stun_x_hold_on())),
        // `xout`: X by outcome (round 76b) — every X finalist re-sized by
        // the pick's own evaluator; `mcts-xout-256` is the lobby's search
        // on the same flag.
        "xout" => Some(Pilot::Scored(EvalWeights::x_by_outcome_on())),
        "xout-off" => Some(Pilot::Scored(EvalWeights::x_by_outcome_off())),
        // Round 77b arms: the scored pick's shortlist at four / five, the
        // magecraft spell-first stop off, and both.
        "top4" => Some(Pilot::Scored(EvalWeights::eval_top4())),
        "top5" => Some(Pilot::Scored(EvalWeights::eval_top5())),
        "mc-nocut" => Some(Pilot::Scored(EvalWeights::magecraft_no_cut())),
        "top4-nocut" => Some(Pilot::Scored(EvalWeights::eval_top4_no_cut())),
        "r77-off" => Some(Pilot::Scored(EvalWeights::round77_off())),
        // Round 78: the default's main-phase holds, one changed per arm.
        "hold-off" => Some(Pilot::Scored(EvalWeights::hold_sick_off())),
        "hold-next" => Some(Pilot::Scored(EvalWeights::hold_sick_next_on())),
        "x0-skip-off" => Some(Pilot::Scored(EvalWeights::skip_noop_x0_off())),
        // `gy-pick`: take our own graveyard's cards on an optional "choose
        // up to N" pick (Divergent Equation, Bind to Life).
        "gy-pick" => Some(Pilot::Scored(EvalWeights::own_graveyard_picks_on())),
        // The converge trio (2026-09-06 deck work): rarest-fresh-colour
        // auto-tap, new-colour ramp fetches, and trick modes held for
        // combat. `conv-fixes` is all three.
        "conv-rarest" => Some(Pilot::Scored(EvalWeights::converge_rarest_on())),
        "conv-fetch" => Some(Pilot::Scored(EvalWeights::converge_fetch_on())),
        "trick-modes" => Some(Pilot::Scored(EvalWeights::trick_modes_combat_only_on())),
        "conv-fixes" => Some(Pilot::Scored(EvalWeights::converge_fixes_on())),
        "trick-modes-off" => Some(Pilot::Scored(EvalWeights::trick_modes_off())),
        // Round 68: the attack sim's main-phase casts capped at 0 / 1 / 2;
        // `sim-cast1` is the default since the round adopted it, and
        // `sim-cast-off` is the uncapped control (`.ladder/run_r68_simcast.sh`).
        "sim-cast0" => Some(Pilot::Scored(EvalWeights::sim_main_cast_cap_at(0))),
        "sim-cast1" => Some(Pilot::Scored(EvalWeights::sim_main_cast_cap_at(1))),
        "sim-cast2" => Some(Pilot::Scored(EvalWeights::sim_main_cast_cap_at(2))),
        "sim-cast-off" => Some(Pilot::Scored(EvalWeights::sim_main_cast_off())),
        // Round 70: the attack chain skipped when the menu alone picked
        // greedy. Gate as A against `dflt` for no loss
        // (.ladder/run_r70_chainskip.sh).
        "chain-skipg" => Some(Pilot::Scored(EvalWeights::attack_chain_skip_greedy_on())),
        // Adopted on the default; `chain-skipg-off` is the round-68 default.
        "chain-skipg-off" => Some(Pilot::Scored(EvalWeights::attack_chain_skip_greedy_off())),
        // Round 71's three block-chain arms, each the default plus one flag.
        "bchain-skipg" => Some(Pilot::Scored(EvalWeights::block_chain_skip_greedy_on())),
        "bchain-empty" => Some(Pilot::Scored(EvalWeights::block_chain_empty_only_on())),
        "bchain-seed" => Some(Pilot::Scored(EvalWeights::block_chain_from_menu_on())),
        // 2026-09-06 targeting work: hostile player slots aimed at the
        // opponent (seat flag), the other player as a cast-time arm, both;
        // the own-graveyard pick plus the X=0 no-op prune; everything.
        "hostile-targets" => Some(Pilot::Scored(EvalWeights::hostile_player_targets_on())),
        "player-arms" => Some(Pilot::Scored(EvalWeights::player_target_arms_on())),
        "target-fixes" => Some(Pilot::Scored(EvalWeights::target_fixes_on())),
        "x0-skip" => Some(Pilot::Scored(EvalWeights::skip_noop_x0_on())),
        // 2026-10-23: any-target burn also offered at creatures.
        "burn-arms" => Some(Pilot::Scored(EvalWeights::burn_creature_arms_on())),
        "x0-hold" => Some(Pilot::Scored(EvalWeights::x0_death_hold_on())),
        "fra-fixes" => Some(Pilot::Scored(EvalWeights::fra_fixes_on())),
        // 2026-10-24 FRA audit: each remaining fix alone, for the ablation.
        "counter-shed" => Some(Pilot::Scored(EvalWeights { counter_shed_guard: true, ..EvalWeights::default() })),
        "polarity-guard" => Some(Pilot::Scored(EvalWeights { target_polarity_guard: true, ..EvalWeights::default() })),
        "debuff-anytime" => Some(Pilot::Scored(EvalWeights { debuff_removal_anytime: true, ..EvalWeights::default() })),
        "duel-sinks" => Some(Pilot::Scored(EvalWeights { duel_sinks: true, ..EvalWeights::default() })),
        "free-attacks" => Some(Pilot::Scored(EvalWeights { free_attacks: true, ..EvalWeights::fra_fixes_on() })),
        "trick-riders" => Some(Pilot::Scored(EvalWeights { free_attacks: true, trick_riders: true, ..EvalWeights::fra_fixes_on() })),
        "fra-fixes-noburn" => Some(Pilot::Scored(EvalWeights { burn_for_lethal: false, ..EvalWeights::fra_fixes_on() })),
        "trick-sim-fra" => Some(Pilot::Scored(EvalWeights { free_attacks: true, trick_sim: true, ..EvalWeights::fra_fixes_on() })),
        "lethal-walkers" => Some(Pilot::Scored(EvalWeights { lethal_over_walkers: true, ..EvalWeights::default() })),
        "attack-trades" => Some(Pilot::Scored(EvalWeights { attack_trades: true, ..EvalWeights::default() })),
        "fra-trades" => Some(Pilot::Scored(EvalWeights { attack_trades: true, ..EvalWeights::fra_fixes_on() })),
        "tap-timing" => Some(Pilot::Scored(EvalWeights { tap_timing: true, ..EvalWeights::default() })),
        "modal-counters" => Some(Pilot::Scored(EvalWeights { modal_counters: true, ..EvalWeights::default() })),
        "no-empty-attacks" => Some(Pilot::Scored(EvalWeights { no_empty_attacks: true, ..EvalWeights::default() })),
        // `fra-fixes` without the two 2026-10-24 evening flags: their control.
        "fra-fixes-pre" => Some(Pilot::Scored(EvalWeights {
            tap_timing: false,
            no_empty_attacks: false,
            ..EvalWeights::fra_fixes_on()
        })),
        // The client's pilot (`mcts-net67-256`) with the trade rule.
        "mcts-net67-trades" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { attack_trades: true, ..EvalWeights::net_on_default() },
            ..MctsConfig::default()
        })),
        "mcts-net67-lands" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { mcts_land_first: true, ..EvalWeights::net_on_default() },
            ..MctsConfig::default()
        })),
        // The client's pilot with the whole `fra-fixes` bundle: the gate for
        // turning it on in the client's FRA games (2026-10-25).
        "mcts-net67-fixes" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::net_on_default().with_fra_fixes(),
            ..MctsConfig::default()
        })),
        "mcts-net67-taps" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { tap_timing: true, no_empty_attacks: true, ..EvalWeights::net_on_default() },
            ..MctsConfig::default()
        })),
        "fra-fixes-nosinks" => Some(Pilot::Scored(EvalWeights { duel_sinks: false, ..EvalWeights::fra_fixes_on() })),
        "gy-fixes" => Some(Pilot::Scored(EvalWeights::graveyard_fixes_on())),
        "all-fixes" => Some(Pilot::Scored(EvalWeights::all_fixes_on())),
        "r67-off" => Some(Pilot::Scored(EvalWeights::round67_off())),
        // Round 72: the five mana-sink generators defer a sacrifice-cost
        // ability to `pick_sacrifice_value` instead of taking it unpriced.
        // ADOPTED, so `sac-sinks` is the default now; `r72-off` is the
        // control the gate re-runs against
        // (`.ladder/run_r72_sacsinks.sh`, with BASE=r72-off).
        "sac-sinks" => Some(Pilot::Scored(EvalWeights::sac_sinks_priced_on())),
        "r72-off" => Some(Pilot::Scored(EvalWeights::round72_off())),
        // Round 56: the wide attack chain (runs from an empty greedy,
        // pairs at the first step) and the block chain (pair-or-gang
        // moves, priced by the block sim). Gate each as A against `dflt55`.
        "atk-chain-wide" => Some(Pilot::Scored(EvalWeights::attack_chain_wide_on())),
        "blk-chain" => Some(Pilot::Scored(EvalWeights::block_chain_on())),
        // Round 58's throughput restrictions on the wide chain's pair move,
        // and its frozen default. Gate each as A against `dflt56` (above)
        // for *no loss* (.ladder/run_r58_pairs.sh).
        "dflt58" => Some(Pilot::Scored(EvalWeights::round58_default())),
        "pairs-empty" => Some(Pilot::Scored(EvalWeights::attack_pairs_empty_only_on())),
        "pairs-lazy" => Some(Pilot::Scored(EvalWeights::attack_pairs_lazy_on())),
        "pairs-both" => Some(Pilot::Scored(EvalWeights::attack_pairs_both_on())),
        // Round 59: the empty-greedy chain behind the blocker gate. Gate as
        // A against `dflt58` for *no loss* (.ladder/run_r59_emptygate.sh).
        "empty-gate" => Some(Pilot::Scored(EvalWeights::attack_empty_gate_on())),
        // Round 60: the open-board shortcut re-read on the round-58 default.
        // Gate as A against `dflt58` for *no loss* (.ladder/run_r60_open.sh).
        "dflt-open" => Some(Pilot::Scored(EvalWeights::attack_skip_open_default())),
        // Round 61: the holdback menu capped at three. Gate as A against
        // `dflt` for *no loss* (.ladder/run_r61_holdbacks.sh).
        "dflt-as3" => Some(Pilot::Scored(EvalWeights::attack_search_default3())),
        // The open-board shortcut: no opposing creature / planeswalker /
        // battle, so the attack search takes greedy without a sim. A
        // throughput device; gate as A against `gang` for *no loss*.
        "atk-open" => Some(Pilot::Scored(EvalWeights::attack_skip_open_on())),
        // Outcome-judged mid-resolution targets (round 53): the
        // suspending ChooseTarget path was a polarity guess that buffs
        // the opponent's best creature whenever a beneficial trigger's
        // legal set spans both sides. Gate as A against `gang`.
        "targeteval" => Some(Pilot::Scored(EvalWeights::target_eval_on())),
        // Walker chip attacks (a recorded loss: a walker ultimated after
        // ten unpressured turns). Gate as A against `atk-sim`.
        "walkerchip" => Some(Pilot::Scored(EvalWeights::walker_chip_on())),
        // Activated-ability candidates (the recorded games' unused
        // Sundering Archaic exile). Gate as A against `gang`.
        "abilarms" => Some(Pilot::Scored(EvalWeights::ability_arms_on())),
        // Round 46: impulse-draw activations (Ark of Hunger's mill-and-play).
        // A whole ability class the generators never enumerated; gate as A
        // against the `gang` control.
        "impulse" => Some(Pilot::Scored(EvalWeights::impulse_draw_on())),
        "mulllondon" => Some(Pilot::Scored(EvalWeights::mull_london_on())),
        "mayplay" => Some(Pilot::Scored(EvalWeights::may_play_on())),
        // Round 49: simulation-based mulligan. Mulligan is 25 % of all
        // decisions (bot_probe) and the only high-volume one still
        // answered by a predicate rather than by playing it out. The
        // predicate refinement (`mull`) is a well-powered null; this is a
        // different mechanism. Gate as A against `gang`.
        "mullsim" => Some(Pilot::Scored(EvalWeights::mull_sim_on())),
        // Round 50 control: the pre-fix planeswalker cash-out read.
        "walkerlegacy" => Some(Pilot::Scored(EvalWeights::legacy_cashout_on())),
        // Round 51 control: the pre-fix library-search ranking.
        "legacyfetch" => Some(Pilot::Scored(EvalWeights::legacy_fetch_on())),
        "det1" => Some(Pilot::Scored(EvalWeights::determinized())),
        "det3" => Some(Pilot::Scored(EvalWeights::determinized3())),
        "net" => Some(Pilot::Scored(EvalWeights::net_eval())),
        "net-det1" => Some(Pilot::Scored(EvalWeights::net_eval_det1())),
        // Round 68: the net's leaf on the current default, scored and searched.
        "net67" => Some(Pilot::Scored(EvalWeights::net_on_default())),
        // The one-model plan's G3: the scored pilot judging its candidates
        // by the table net's win chance (any seat count).
        "table" => Some(Pilot::Scored(EvalWeights {
            net_slot: crabomination::server::net_eval::SLOT_TABLE,
            ..EvalWeights::net_on_default()
        })),
        // The one-model plan's G1: the same search on the table net's leaf
        // (`CRAB_TABLE_NET`, any seat count; `CRAB_TABLE_POOL` pins the pool).
        "mcts-table-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { net_slot: crabomination::server::net_eval::SLOT_TABLE, ..EvalWeights::net_on_default() },
            ..MctsConfig::default()
        })),
        "mcts-net67-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::net_on_default(),
            ..MctsConfig::default()
        })),
        // Round 79: the search's depth curve on the NET leaf (the lobby's
        // and the client's search) — 512 vs the adopted 256.
        "mcts-net67-512" => Some(Pilot::Mcts(MctsConfig {
            iterations: 512,
            horizon_turns: 3,
            weights: EvalWeights::net_on_default(),
            ..MctsConfig::default()
        })),
        // Round 72: the live pickers rank by the net's policy head; the
        // control is `net67` on the same file (the win head, bit-identical
        // elsewhere). The name must contain `net` (the CRAB_NET load keys
        // on it) and `-pol` (the head assertion below keys on that).
        "net67-pol" => Some(Pilot::Scored(EvalWeights::net_on_default_policy_rank())),
        // Round 73: the same head on the SETTLED successor.
        "net67-pols" => Some(Pilot::Scored(EvalWeights::net_on_default_policy_settled())),
        // The saturation fallback (replay diagnostic, 2026-08-31): the
        // scored combat pickers silence a net reading outside [0.05,
        // 0.95] for that decision and rank on material instead. Gate as
        // A against `net-det1`.
        "net-guard" => Some(Pilot::Scored(EvalWeights::net_tail_guard_on())),
        // The attack chain under the net pilot. Gate as A against
        // `net-det1`.
        "net-chain" => Some(Pilot::Scored(EvalWeights::net_attack_chain_on())),
        // Round 56 under the net pilot. Gate each as A against `net-chain`.
        "net-chain-wide" => Some(Pilot::Scored(EvalWeights::net_attack_chain_wide_on())),
        "net-bchain" => Some(Pilot::Scored(EvalWeights::net_block_chain_on())),
        // The pre-2026-08-22 net shape: branched off `atk-sim`, so
        // without either adopted blocking layer. The control for the
        // rebase, and the shape every net gate from round 26 to 46 ran
        // in.
        "net-preblocks" => Some(Pilot::Scored(EvalWeights::net_eval_preblocks())),
        "net-det3" => Some(Pilot::Scored(EvalWeights::net_eval_det3())),
        "net-blend" => Some(Pilot::Scored(EvalWeights::net_eval_blend())),
        "net-blend300" => Some(Pilot::Scored(EvalWeights::net_eval_blend300())),
        "netb-ply" => Some(Pilot::Scored(EvalWeights::net_eval_blend_ply())),
        "net-q10" => Some(Pilot::Scored(EvalWeights::net_eval_q10())),
        "net-q20" => Some(Pilot::Scored(EvalWeights::net_eval_q20())),
        "netb-q10" => Some(Pilot::Scored(EvalWeights::net_blend_q10())),
        "netb-q20" => Some(Pilot::Scored(EvalWeights::net_blend_q20())),
        "v2" => Some(Pilot::Scored(EvalWeights::v2())),
        "pretap" => Some(Pilot::Scored(EvalWeights::legacy_mana())),
        "combat" => Some(Pilot::Scored(EvalWeights::combat_aware())),
        "holdsick" => Some(Pilot::Scored(EvalWeights::hold_sick())),
        "holdinst" => Some(Pilot::Scored(EvalWeights::hold_instants())),
        "holdsick+combat" => Some(Pilot::Scored(EvalWeights::hold_sick_combat())),
        "atk" => Some(Pilot::Scored(EvalWeights::attack_search())),
        "atk-cheap" => Some(Pilot::Scored(EvalWeights::attack_search_cheap())),
        "atk-hold" => Some(Pilot::Scored(EvalWeights::attack_search_hold())),
        "atk-sim" => Some(Pilot::Scored(EvalWeights::attack_search_sim())),
        "atk-race" => Some(Pilot::Scored(EvalWeights::attack_search_race())),
        "atk-life" => Some(Pilot::Scored(EvalWeights::attack_search_life())),
        "blk" => Some(Pilot::Scored(EvalWeights::block_search())),
        "dflt-life" => Some(Pilot::Scored(EvalWeights::hold_sick_combat_life())),
        "lookahead" => Some(Pilot::Scored(EvalWeights::lookahead1())),
        "planner" => Some(Pilot::Scored(EvalWeights::planner())),
        "v2+combat" => Some(Pilot::Scored(EvalWeights::v2_combat())),
        "scaled" => Some(Pilot::Scored(EvalWeights::scaled_control())),
        "keywords" => Some(Pilot::Scored(EvalWeights::keywords_only())),
        "kw25" => Some(Pilot::Scored(EvalWeights::keywords_quarter())),
        "base" => Some(Pilot::Scored(EvalWeights::creature_base_only())),
        "base+kw" => Some(Pilot::Scored(EvalWeights::base_and_keywords())),
        "life" => Some(Pilot::Scored(EvalWeights::life_only())),
        "power" => Some(Pilot::Scored(EvalWeights::power_emphasis_only())),
        "mcts" => Some(Pilot::Mcts(MctsConfig::default())),
        "mcts-heur" => Some(Pilot::Mcts(MctsConfig {
            heuristic_rollouts: true,
            ..MctsConfig::default()
        })),
        "mcts-deep" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            ..MctsConfig::default()
        })),
        // Net-evaluated MCTS: the champion's win probability is the UCB1
        // reward (native [0,1], no squash), rollouts redeal hidden zones
        // (determinize 1 in the weights). The historical "MCTS loses"
        // verdict was earned with the heuristic reward; these are its
        // rematch profiles.
        "mcts-net" => Some(Pilot::Mcts(MctsConfig {
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        "mcts-net-deep" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // The lobby's exact pilot (`lobby.rs::default_bot`): `mcts-net-deep`
        // on `client_pilot()` — det1 + the saturation fallback (r54) + the
        // attack chain (r55) + the block chain (r56). Round 62 reads it
        // against `dflt`, the heuristic it has to add something on top of.
        "mcts-client" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights::client_pilot(),
            ..MctsConfig::default()
        })),
        // The same search on the adopted default's weights with NO net: the
        // material eval is the rollout leaf. Round 62's control for
        // `mcts-client` — whatever the two differ by is the net's leaf.
        "mcts-dflt" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights::default(),
            ..MctsConfig::default()
        })),
        // Round 64: search depth on the material leaf.
        "mcts-dflt-128" => Some(Pilot::Mcts(MctsConfig {
            iterations: 128,
            horizon_turns: 3,
            weights: EvalWeights::default(),
            ..MctsConfig::default()
        })),
        // Round 83's gate: the FRA net retrained on `fra-fixes` actors, read
        // as a scored leaf (`net67-fixes` vs `fra-fixes`) and as the search
        // leaf (`mcts-net67-fixes` vs this material-leaf search).
        "net67-fixes" => Some(Pilot::Scored(EvalWeights::net_on_default().with_fra_fixes())),
        // 2026-10-25 FRA round two, each on top of `fra-fixes`.
        "fixes+pumps" => Some(Pilot::Scored(EvalWeights { duel_pumps: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+hand" => Some(Pilot::Scored(EvalWeights { hand_abilities: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+reserve" => Some(Pilot::Scored(EvalWeights { counter_reserve: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+read" => Some(Pilot::Scored(EvalWeights { counter_read: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+read-board" => Some(Pilot::Scored(EvalWeights { counter_read_board: true, ..EvalWeights::fra_fixes_on() })),
        // 2026-11-17 reactive-play census leads, each on top of `fra-fixes`.
        "fixes+bar" => Some(Pilot::Scored(EvalWeights { counter_bar_low: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+holdinst" => Some(Pilot::Scored(EvalWeights { hold_instants: true, combat_aware: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+bar+holdinst" => Some(Pilot::Scored(EvalWeights {
            counter_bar_low: true,
            hold_instants: true,
            combat_aware: true,
            ..EvalWeights::fra_fixes_on()
        })),
        "fixes+pressure" => Some(Pilot::Scored(EvalWeights { trade_pressure: true, ..EvalWeights::fra_fixes_on() })),
        // 2026-11-22 FRA card-rating bug batch, Phase 3 policy flags, each on
        // top of `fra-fixes`, and all three together.
        "fixes+wide" => Some(Pilot::Scored(EvalWeights { hand_abilities_wide: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+noop" => Some(Pilot::Scored(EvalWeights { skip_noop_casts: true, ..EvalWeights::fra_fixes_on() })),
        // 2026-11-26 "FRA ratings the bots distort": `fixes+rf:discard,aim`
        // (or `all`) on top of `fra-fixes`.
        p if p.starts_with("fixes+rf:") => crabomination::server::bot::rating_fix_mask(&p[9..])
            .map(|m| Pilot::Scored(EvalWeights { rating_fixes: m, ..EvalWeights::fra_fixes_on() })),
        "fixes+loy" => Some(Pilot::Scored(EvalWeights { loyalty_fixes: true, ..EvalWeights::fra_fixes_on() })),
        "fixes+p3" => Some(Pilot::Scored(EvalWeights {
            hand_abilities_wide: true,
            skip_noop_casts: true,
            loyalty_fixes: true,
            ..EvalWeights::fra_fixes_on()
        })),
        "mcts-net67-fixes-casts" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights { mcts_cast_ties: true, ..EvalWeights::net_on_default().with_fra_fixes() },
            ..MctsConfig::default()
        })),
        "mcts-fixes-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::fra_fixes_on(),
            ..MctsConfig::default()
        })),
        "mcts-dflt-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::default(),
            ..MctsConfig::default()
        })),
        // The pod search's leaf as a share of the table
        // (`EvalWeights::pod_share_leaf`), at least one lap of the table
        // deep (`MctsConfig::pod_lap_horizon`), and both — each against
        // `mcts-dflt-256` as a hero in a `dflt` field. Duels are untouched.
        "mcts-share-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::pod_share_leaf_on(30),
            ..MctsConfig::default()
        })),
        "mcts-lap-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            pod_lap_horizon: true,
            weights: EvalWeights::default(),
            ..MctsConfig::default()
        })),
        "mcts-sharelap-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            pod_lap_horizon: true,
            weights: EvalWeights::pod_share_leaf_on(30),
            ..MctsConfig::default()
        })),
        // The same on the client's four workers, for its time a move (x79).
        "mcts-sharelap-256-par4" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            pod_lap_horizon: true,
            weights: EvalWeights::pod_share_leaf_on(30),
            search_threads: 4,
            ..MctsConfig::default()
        })),
        // The client's search with its rollouts spread over workers
        // (`MctsConfig::search_threads`). Same 256-rollout budget, split —
        // so these are the *strength* control for the client's latency
        // change and must read as parity against `mcts-dflt-256`. Run them
        // with `--threads 1`: the ladder's own workers multiply with these.
        "mcts-dflt-256-par4" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::default(),
            search_threads: 4,
            ..MctsConfig::default()
        })),
        "mcts-dflt-256-par8" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::default(),
            search_threads: 8,
            ..MctsConfig::default()
        })),
        "mcts-guard-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::attack_blocker_guard_on(),
            ..MctsConfig::default()
        })),
        "mcts-stunhold-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::stun_x_hold_on(),
            ..MctsConfig::default()
        })),
        "mcts-xout-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::x_by_outcome_on(),
            ..MctsConfig::default()
        })),
        "mcts-r77off-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::round77_off(),
            ..MctsConfig::default()
        })),
        "mcts-xoutoff-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::x_by_outcome_off(),
            ..MctsConfig::default()
        })),
        "mcts-gypick-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::own_graveyard_picks_on(),
            ..MctsConfig::default()
        })),
        // The scaling curve above mcts-net-deep: iterations at fixed
        // horizon, and horizon at fixed iterations.
        "mcts-net-128" => Some(Pilot::Mcts(MctsConfig {
            iterations: 128,
            horizon_turns: 3,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        "mcts-net-256" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Round-43 candidate: r42's 256-iteration strength at a
        // client-viable average latency. Early stop ALONE — no
        // close-call extension — is the untested half of round 29's
        // adaptive arm (that arm bundled a 4x extension which spent
        // ~2x and returned exactly its spend). The stop only quits
        // once the leader's confidence bound clears every rival, so
        // strength should hold at 256 while forced moves stop paying
        // the full budget. Gates: parity vs mcts-net-256, margin vs
        // mcts-net-deep, serial cost per game.
        "mcts-net-256es" => Some(Pilot::Mcts(MctsConfig {
            iterations: 256,
            horizon_turns: 3,
            early_stop: true,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Reserve a root arm for prepared casts (two banked Ancestral
        // Recalls sat unfired through a recorded loss; the six-arm cap
        // can crowd the class out). Gate as A against mcts-net-deep.
        "mcts-net-prep" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights { prepare_arm: true, ..EvalWeights::net_eval_det1() },
            ..MctsConfig::default()
        })),
        "mcts-net-h4" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 4,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Round 44: the horizon in the *other* direction — the
        // value-equivalence question. The rollout sim is 88 % of search
        // wall (PERF.md forty-first pass), so if the net can stand in
        // for most of the rollout, iterations get several times cheaper
        // and the r42 iterations curve becomes affordable to climb.
        // h0 evaluates the root candidate's immediate successor: the
        // spell is often still on the stack and determinization cannot
        // reach an observable-info encoder, so this arm approximates
        // the 1-ply `net` pilot and is the sweep's sanity anchor, not
        // its hypothesis. h1 resolves the stack and one exchange first
        // — that is the cell the round exists to measure, alone (A)
        // and at rollout-cost-matched iterations (B, `-h1-192`).
        // Round 46: alternative targetings on the search menu. The
        // candidate generators bake in one auto-targeted assignment per
        // spell, so a mis-aimed cast is the only arm of its kind and the
        // search cannot prefer the right target at any valuation — the
        // structural shape that made chump blocks worth +0.9 in r43.
        // Gate as A against mcts-net-deep, same net both sides.
        // The round-46 control: the pre-adoption baseline, kept so the
        // gate that adopted target arms stays reproducible.
        // The search-side control for the blocking rebase.
        "mcts-net-preblocks" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights {
                determinize: 1,
                target_arms: true,
                ..EvalWeights::net_eval_preblocks()
            },
            ..MctsConfig::default()
        })),
        "mcts-net-noarms" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights::target_arms_off(),
            ..MctsConfig::default()
        })),
        "mcts-net-targetarms" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights::target_arms_on(),
            ..MctsConfig::default()
        })),
        // Round 51: the library-search decision as searched arms rather
        // than a fixed heuristic answer. Gate as A against mcts-net-deep,
        // which is `net_eval_det1` — the same weights with the flag off.
        "mcts-net-fetcharms" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: EvalWeights::fetch_arms_on(),
            ..MctsConfig::default()
        })),
        "mcts-net-h0" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 0,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        "mcts-net-h1" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 1,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        "mcts-net-h1-192" => Some(Pilot::Mcts(MctsConfig {
            iterations: 192,
            horizon_turns: 1,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Round 42: above the round-27 curve. That curve stopped at 256
        // and was still climbing (24→64→128→256 = 49.4→53.0→54.35→55.0 %
        // vs the champion, ~+1.4 then ~+0.7 per doubling), and round 29
        // found raw iterations to be the *only* MCTS lever that pays —
        // so where it flattens is the one number that decides how much
        // strength is left in the search.
        "mcts-net-512" => Some(Pilot::Mcts(MctsConfig {
            iterations: 512,
            horizon_turns: 3,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        "mcts-net-1024" => Some(Pilot::Mcts(MctsConfig {
            iterations: 1024,
            horizon_turns: 3,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Round 29: the search internals, one knob at a time against the
        // mcts-net-deep control (64/h3, c=1.0, no priors, fixed budget).
        // (a) The exploration constant was never tuned for rewards that
        // live in [0,1] win-probability space.
        "mcts-net-c05" | "mcts-net-c14" | "mcts-net-c20" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            exploration: match name {
                "mcts-net-c05" => 0.5,
                "mcts-net-c14" => 1.4,
                _ => 2.0,
            },
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // (b) Root priors from the candidate generator's scores (P-UCT).
        "mcts-net-prior" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            prior_weight: 1.5,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // (c) Adaptive budget: early-stop decided roots, extend close
        // calls to 4x. Mean cost is measured, not assumed — the games/s
        // line in the ladder output is part of this profile's result.
        "mcts-net-adapt" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            early_stop: true,
            extend_close: 4.0,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Round 37: the Gumbel root search at the control's exact budget
        // and shape — Sequential Halving over policy-head priors (or the
        // candidate scores, on a net without the head) instead of UCB1.
        // Gate against mcts-net-deep; both sides share the weights, so
        // the cell isolates the allocator + prior.
        "mcts-net-gumbel" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            gumbel: true,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        // Round 39: belief-weighted determinization — the mcts-net-deep
        // shape with rollout redeals drawn from the net's opponent-hand
        // belief head instead of uniformly. Gate against mcts-net-deep
        // with the same weights; on a net without the head the flag is
        // inert and the cell measures nothing (the startup line says
        // which is running).
        "mcts-net-bdeep" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            weights: {
                let mut w = EvalWeights::net_eval_det1();
                w.belief_determinize = true;
                w
            },
            ..MctsConfig::default()
        })),
        // The scored pilot under the same flag: sims and planner
        // dry-runs redeal from the belief instead of uniformly.
        "net-bdet1" => Some(Pilot::Scored({
            let mut w = EvalWeights::net_eval_det1();
            w.belief_determinize = true;
            w
        })),
        // Round 31: search the combat declarations too — the round-26/27
        // wins came from main-phase search alone, with attacks and blocks
        // still the heuristic's. Same budget as the control so the gate
        // measures coverage, not compute.
        "mcts-net-combat" => Some(Pilot::Mcts(MctsConfig {
            iterations: 64,
            horizon_turns: 3,
            search_combat: true,
            weights: EvalWeights::net_eval_det1(),
            ..MctsConfig::default()
        })),
        "uniform" => Some(Pilot::Uniform),
        // The policy pilot on the net in `CRAB_NET` (which must carry a
        // policy head): every decision by the head over the move list, no
        // heuristic and no search. `-fixes` pushes the fixes bundle's seat
        // flags. ("net" in the name is what loads `CRAB_NET`.)
        "policy-net" => Some(Pilot::Policy(EvalWeights::net_on_default())),
        "policy-net-fixes" => Some(Pilot::Policy(EvalWeights::net_on_default().with_fra_fixes())),
        _ => None,
    }
}

/// Profile names accepted by `--a` / `--b`, for the help text and errors.
const PROFILES: &str = "baseline, combat, holdsick, holdsick+combat, atk, atk-cheap, atk-hold, atk-sim, atk-open, atk-race, atk-life, dflt-life, blk, lookahead, holdinst, mcts, mcts-heur, mcts-deep, planner, v2+combat, pretap, scaled, keywords, kw25, base, base+kw, life, power, v2, uniform, landseq, mull, gang, landseq2, mull2, race2, look1, look2, smarttap, dmgorder, atk-chain, dflt, dflt55, dflt56, atk-chain-wide, blk-chain, dflt58, pairs-empty, pairs-lazy, pairs-both, empty-gate, dflt-open, dflt-as3, trick-sim, removal-sim, dflt63, counter-sim, atk-guard, stun-hold, xout, xout-off, top4, top5, mc-nocut, top4-nocut, r77-off, hold-off, hold-next, x0-skip-off, gy-pick, conv-rarest, conv-fetch, trick-modes, trick-modes-off, sim-cast0, sim-cast1, sim-cast2, sim-cast-off, chain-skipg, chain-skipg-off, bchain-skipg, bchain-empty, bchain-seed, conv-fixes, hostile-targets, player-arms, target-fixes, x0-skip, gy-fixes, all-fixes, r67-off, targeteval, det1, det3, net, net-det1, net67, mcts-net67-256, mcts-net67-512, mcts-table-256, table, mcts-net67-fixes, net67-fixes, mcts-fixes-256, fixes+pumps, fixes+hand, fixes+reserve, fixes+pressure, mcts-net67-fixes-casts, net67-pol, net67-pols, net-det3, net-blend, net-blend300, net-q10, net-q20, netb-q10, netb-q20, netb-ply, net-guard, net-chain, net-chain-wide, net-bchain, mcts-net, mcts-net-deep, mcts-client, mcts-dflt, mcts-dflt-128, mcts-dflt-256, mcts-dflt-256-par4, mcts-dflt-256-par8, mcts-guard-256, mcts-stunhold-256, mcts-xout-256, mcts-xoutoff-256, mcts-r77off-256, mcts-gypick-256, mcts-net-128, mcts-net-256, mcts-net-h4, mcts-net-c05, mcts-net-c14, mcts-net-c20, mcts-net-prior, mcts-net-adapt, mcts-net-combat, mcts-net-gumbel, mcts-net-bdeep, mcts-net-fetcharms, legacyfetch, net-bdet1, policy-net, policy-net-fixes (*net* need CRAB_NET=<weights.safetensors> or the committed nets/champion.safetensors)";

/// Peak resident set size in MiB, or `None` where the OS doesn't expose it
/// cheaply. Linux keeps the high-water mark in `/proc/self/status`, which
/// is what makes it worth reporting at all: sampling RSS at exit would
/// miss the spike that matters.
fn peak_rss_mib() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

/// The build profile this binary was compiled under, read off its own path.
///
/// The label here used to be `if cfg!(debug_assertions) { "DEBUG" } else {
/// "release" }` — and **that was a claim the value did not support**.
/// `release-fast`, `profiling-fast` and `overflow` all have
/// `debug_assertions` off and all printed "release build", while PERF.md's
/// own rule is that a `release-fast` number never compares to a `release`
/// one. A throughput reading filed under the wrong profile is exactly the
/// mistake this harness exists to prevent, and it is not hypothetical: the
/// forty-fifth pass quoted a `profiling-fast` games/s next to a `release`
/// baseline before catching it.
///
/// Cargo does not hand the profile name to the crate, but it does put the
/// binary in `target/<profile>/`, so `current_exe`'s parent directory is the
/// answer and needs no build script. It also names `overflow` for what it is,
/// which `cfg!(overflow_checks)` cannot — that cfg is still unstable.
fn build_profile() -> String {
    if cfg!(debug_assertions) {
        return "DEBUG (numbers meaningless)".to_string();
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent()?.file_name()?.to_str().map(str::to_string))
        .unwrap_or_else(|| "optimized (profile unknown)".to_string())
}

/// This binary's own size in bytes, printed beside the profile name.
///
/// [`build_profile`] catches a `release-fast` number filed as a `release`
/// one; it cannot catch the *other* build-side variable this branch found,
/// because LTO, PGO and `target-cpu` are `RUSTFLAGS` and leave no `cfg` and
/// no path difference. A PGO binary and a plain one both live in
/// `target/release-fast/` and both print `release-fast build`, while PERF's
/// rule is that a PGO reading only compares to another PGO reading — the same
/// class of mistake, one level up.
///
/// NEXT item 0 already names the diagnostic: **"the binary size is the
/// check"**, because a profile that was raised under a different profile
/// applies partially and silently, and the size is what moves. That check was
/// a thing someone had to remember to run; this prints it on every bench, so
/// two readings that differ by a build rather than by a commit say so on
/// their own line.
fn build_size_bytes() -> Option<u64> {
    std::fs::metadata(std::env::current_exe().ok()?).ok().map(|m| m.len())
}

/// Host speed probe: a fixed, deterministic mixed ALU + random-access
/// workload, timed on one thread.
///
/// Absolute games/sec is only comparable between runs on the *same class of
/// host*. Identical engine code read 12.39 games/s on one routine box and
/// 9.64 on another — a 22 % gap that looks exactly like a regression and
/// isn't. The committed baseline records this probe next to the throughput
/// numbers so a moved absolute has *something* to be checked against.
///
/// **It is not sufficient, and 2026-08-15 is the counter-example.** Two
/// containers reporting the same `host_cpu` and overlapping calib (47-57
/// against 53-66, i.e. this one reading slightly *slower*) differed by
/// **24 %** on `--bench`. This probe is single-threaded; `--bench` runs
/// three workers, so nothing here measures how the host schedules them.
/// Agreement is therefore weak evidence and disagreement is strong: a moved
/// calib means a moved host, an unmoved one means nothing. **Re-measure
/// both sides in one sitting, or use callgrind** — that is the only sound
/// attribution, not a scaling correction against this number.
fn host_calib_ms() -> f64 {
    // 4 MiB of u64 — past L2 on the boxes this runs on, so the loop pays
    // real memory latency the way the engine's pointer-chasing does, not
    // just ALU throughput.
    const N: usize = 1 << 19;
    let mut buf: Vec<u64> = (0..N as u64).collect();
    let t = std::time::Instant::now();
    let mut x: u64 = 0x2545_F491_4F6C_DD1D;
    let mut acc: u64 = 0;
    for _ in 0..20_000_000u32 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let i = (x as usize) & (N - 1);
        acc = acc.wrapping_add(buf[i]);
        buf[i] = acc;
    }
    std::hint::black_box((acc, buf));
    t.elapsed().as_secs_f64() * 1000.0
}

/// CPU model string from `/proc/cpuinfo`, for the same reason as
/// [`host_calib_ms`]. Coarse — cloud VMs often report a generic model — so
/// it's a hint, not the measurement.
fn host_cpu_model() -> String {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("model name"))
                .and_then(|l| l.split_once(':'))
                .map(|(_, v)| v.trim().to_string())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

/// The committed throughput configuration. `--bench` pins every knob that
/// moves the numbers so two runs on different days measure the same work:
/// the hand-built archetypes (cube/sealed fields are seed-dependent in
/// deck *content*, not just shuffles), a fixed seed, paired play, and a
/// mirror of one profile against itself.
///
/// `gang` was `EvalWeights::default()` when the baseline was frozen and
/// stays the bench profile so every committed reading is comparable; the
/// adopted default has since grown the combat chains (rounds 55-56) and
/// runs at ~1.8x its wall clock — PERF's candidates carry that ratio.
/// Benching `baseline` would measure a code path (no attack search, no
/// combat sims, no gang-block search) that no real run takes.
const BENCH_SEED: u64 = 20250808;
const BENCH_GAMES: usize = 80;
const BENCH_PROFILE: &str = "gang";

struct Args {
    a: Pilot,
    b: Pilot,
    a_name: String,
    b_name: String,
    games: usize,
    seed: u64,
    threads: usize,
    deck_set: String,
    paired: bool,
    bench: bool,
    /// `--vs PATH`: play this build's bot against the one in `PATH`.
    vs: Option<String>,
    /// `--peer`: this process is the far end of somebody's `--vs`.
    peer: bool,
    /// `--commander`: run N-seat Commander pods instead of the 2-player
    /// ladder. The format's smoke test.
    commander: bool,
    /// `--seats N`: pod size for `--commander` (CR 903 pods are 2..N).
    seats: usize,
    /// `--card-census`: with `--commander`, also report which cards of each
    /// target deck the run never played.
    card_census: bool,
    /// `--first I`: with `--commander`, start at game index `I` — with
    /// `--games 1`, replays exactly the game an undecided line names.
    first_game: u32,
    /// `--pod-decks I,J,..`: with `--commander`, seat exactly these target
    /// decks (1-based, as the tally numbers them) instead of the first
    /// `--seats` — the official precons at a real four-seat table.
    pod_decks: Option<Vec<usize>>,
    /// `--pod-random`: with `--commander`, each game seats `--seats` distinct
    /// target decks drawn from the whole list by `(seed, game index)`.
    pod_random: bool,
    /// `--b` was given. With `--commander` that makes the run a pod A/B —
    /// `--a` in one seat, `--b` in the rest — instead of an `--a` mirror.
    b_given: bool,
    /// `--stop-bar P` (2026-12-01): sequential early stopping against a win%
    /// bar. Jobs are played round-robin across archetypes, and after each
    /// complete round the pooled paired estimate over the longest finished
    /// prefix of the queue is tested: once it sits at least `--stop-z`
    /// standard errors from P (Haybittle-Peto; default 3.0), and at least
    /// `--stop-min-frac` of the queue (default 0.25) is in, no new chunk
    /// starts. The report covers that prefix only. The verdict being
    /// predicted is the full run's estimate against P, so a pass/fail gate
    /// at P gets its answer early. Pre-register P with the gate.
    stop_bar: Option<f64>,
    stop_z: f64,
    stop_min_frac: f64,
    /// `--stop-chunk N` (2026-12-20, PERF "(V14)"): pairs per chunk under
    /// `--stop-bar`. Default 10 (the plain chunk, so a pre-registered gate
    /// replays its games); 2 lets the rule look and stop at a finer grain
    /// and leaves less in flight when it fires. A different chunk size
    /// seeds different games.
    stop_chunk: usize,
    /// `--ledger FILE` (PERF "(V15)"): append one JSON line per finished
    /// pair (plus a header line per run), so a sequential rule can be
    /// replayed offline over real gates before it is adopted.
    ledger: Option<String>,
    /// `--corpus DIR`: write sealed decks and recorded games ([`run_corpus`]).
    corpus: Option<String>,
    /// `--both-seats`: each meeting of a corpus from both seats.
    both_seats: bool,
    pools: usize,
    rounds: usize,
}

fn parse_args() -> Result<Args, String> {
    let bench = std::env::args().any(|a| a == "--bench");
    let mut a_name = if bench { BENCH_PROFILE.to_string() } else { "baseline".to_string() };
    let mut b_name = if bench { BENCH_PROFILE.to_string() } else { "v2".to_string() };
    let games = if bench { BENCH_GAMES } else { 200usize };
    let mut seed = if bench { BENCH_SEED } else { 0u64 };
    let mut threads = 0usize;
    let mut deck_set = "fixed".to_string();
    let mut paired = true;
    let mut vs: Option<String> = None;
    let mut peer = false;
    let commander = std::env::args().any(|a| a == "--commander");
    let card_census = std::env::args().any(|a| a == "--card-census");
    let pod_random = std::env::args().any(|a| a == "--pod-random");
    let mut seats = 4usize;
    let mut first_game = 0u32;
    let mut pod_decks = None;
    let mut b_given = false;
    let mut stop_bar = None;
    let mut stop_z = 3.0f64;
    let mut stop_min_frac = 0.25f64;
    let mut stop_chunk = 10usize;
    let mut ledger = None;
    let (mut corpus, mut pools, mut rounds, mut both_seats) = (None, 200usize, 6usize, false);
    let mut games = if commander { 300 } else { games };
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let need = |i: usize| -> Result<String, String> {
            argv.get(i + 1)
                .cloned()
                .ok_or_else(|| format!("{} needs a value", argv[i]))
        };
        // Value-taking options advance by two, bare flags by one.
        let mut step = 2;
        match argv[i].as_str() {
            "--a" => a_name = need(i)?,
            "--b" => {
                b_name = need(i)?;
                b_given = true;
            }
            "--games" => games = need(i)?.parse().map_err(|_| "--games must be a number")?,
            "--seed" => seed = need(i)?.parse().map_err(|_| "--seed must be a number")?,
            "--threads" => threads = need(i)?.parse().map_err(|_| "--threads must be a number")?,
            "--decks" => deck_set = need(i)?,
            "--vs" => vs = Some(need(i)?),
            "--peer" => {
                peer = true;
                step = 1;
            }
            "--paired" => {
                paired = true;
                step = 1;
            }
            "--unpaired" => {
                paired = false;
                step = 1;
            }
            "--stop-bar" => {
                stop_bar = Some(need(i)?.parse().map_err(|_| "--stop-bar must be a win% like 49.8")?)
            }
            "--stop-z" => stop_z = need(i)?.parse().map_err(|_| "--stop-z must be a number")?,
            "--stop-min-frac" => {
                stop_min_frac = need(i)?.parse().map_err(|_| "--stop-min-frac must be a fraction")?
            }
            "--stop-chunk" => {
                stop_chunk = need(i)?.parse().map_err(|_| "--stop-chunk must be a number of pairs")?;
                if stop_chunk == 0 {
                    return Err("--stop-chunk must be at least 1".into());
                }
            }
            "--ledger" => ledger = Some(need(i)?),
            "--both-seats" => {
                both_seats = true;
                step = 1;
            }
            "--corpus" => {
                corpus = Some(need(i)?);
                // Its games replay from their seeds, searches included.
                crabomination::server::mcts::set_pin_search_per_game(true);
            }
            "--pools" => pools = need(i)?.parse().map_err(|_| "--pools must be a number")?,
            "--rounds" => rounds = need(i)?.parse().map_err(|_| "--rounds must be a number")?,
            "--bench" => step = 1,
            "--pin-search" => {
                // PERF "(V12)": search / net-leaf games replay from their seed.
                crabomination::server::mcts::set_pin_search_per_game(true);
                step = 1;
            }
            "--commander" => step = 1,
            "--card-census" => step = 1,
            "--pod-random" => step = 1,
            "--seats" => seats = need(i)?.parse().map_err(|_| "--seats must be a number")?,
            "--pod-decks" => {
                let list: Result<Vec<usize>, _> =
                    need(i)?.split(',').map(|x| x.trim().parse::<usize>()).collect();
                pod_decks = Some(list.map_err(|_| "--pod-decks wants I,J,.. (1-based)")?);
            }
            "--first" => {
                first_game = need(i)?.parse().map_err(|_| "--first must be a number")?
            }
            "-h" | "--help" => {
                println!(
                    "bot_ladder [--a PROFILE] [--b PROFILE] [--games N] [--seed N] [--threads N]\n\
                     \n\
                     PROFILE is one of: {PROFILES}\n\
                     --decks fixed (4 hand-built archetypes) | cube (8 random cube pairs)\n\
                     | sos (5 seeded college mirrors) | modern (the 2 lobby decklists) | sealed (12 sealed mirrors)\n\
                     | both (fixed+cube) | all (fixed+cube+sos)\n\
                     --games is per archetype, split evenly across seats.\n\
                     --stop-bar P stops early once the paired win% is --stop-z (3.0) SEs\n\
                     from P, after at least --stop-min-frac (0.25) of the games; it\n\
                     interleaves the archetypes and reports the finished prefix.\n\
                     It also stops once the remaining pairs can't carry the estimate\n\
                     across P. --stop-chunk N plays N pairs a chunk under it (default\n\
                     10, the plain chunk; 2 looks finer and wastes less in flight).\n\
                     --ledger FILE appends one JSON line per pair (offline replays).\n\
                     --corpus DIR writes --pools N (200) sealed decks and --rounds R (6)\n\
                     rounds of deck-vs-deck games as replayable records and text traces\n\
                     (--both-seats: each meeting twice, the seats swapped).\n\
                     --replay FILE lists a record (--at N, --dump OUT, --ask PROFILE,\n\
                     --playout GAMES: each move there played to the game's end);\n\
                     --replay DIR checks that every record in DIR replays on this build.\n\
                     --pin-search seeds each game's search stream from its seed, so\n\
                     search and net-leaf games replay (scored games always did).\n\
                     --paired (default) plays each shuffle twice with the seats swapped\n\
                     and reports the variance-reduced estimate; --unpaired is the old\n\
                     independent-shuffle behaviour, kept as the measurement control.\n\
                     --bench runs the committed throughput configuration ({BENCH_PROFILE}\n\
                     mirror, {BENCH_GAMES} games x fixed decks, seed {BENCH_SEED}) and reports\n\
                     games/sec, decisions/sec, turns/game, stalls and peak RSS. Compare\n\
                     against the baseline in PERF.md; release builds only.\n\
                     --vs PATH plays THIS build's bot (side A) against the bot in the\n\
                     bot_ladder at PATH (side B), one child process per thread, and\n\
                     reports the win rate. Both builds play the same seeded games; a\n\
                     state divergence aborts the run rather than being averaged in.\n\
                     Run it against a copy of itself first: the null is every pair\n\
                     split at 50.0%. --peer is the far end and is not run by hand.\n\
                     --card-census with --commander names each deck's unplayed cards\n\
                     --commander runs N-seat Commander pods over the target decks\n\
                     (--seats N, default 4; --games total, default 300; --seed fixes\n\
                     the run) and reports completed games, the undecided breakdown,\n\
                     turns/game and wins by deck. Zero panics is the pass condition.\n\
                     --first I with --commander starts at game index I (replay one\n\
                     undecided game with --first I --games 1).\n\
                     --pod-decks I,J,.. with --commander seats exactly those target\n\
                     decks (1-based, the tally's numbering) instead of the first N.\n\
                     --pod-random with --commander draws each game's --seats decks from\n\
                     every target deck by (seed, game index, deck count); replay one with\n\
                     the --pod-decks .. --first I --games 1 line it prints (also for any\n\
                     game slower than CRAB_POD_SLOW seconds, default 20).\n\
                     --commander with --b is a pod A/B: --a in one seat, --b in every\n\
                     other, each deal played once with --a in each seat; reports --a's\n\
                     share of wins against the 1/N a mirror gives."
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
        i += step;
    }
    let a = parse_profile(&a_name)
        .ok_or_else(|| format!("unknown profile {a_name}; expected one of: {PROFILES}"))?;
    let b = parse_profile(&b_name)
        .ok_or_else(|| format!("unknown profile {b_name}; expected one of: {PROFILES}"))?;
    let posterior = [&a_name, &b_name].iter().any(|n| n.ends_with("+post") || n.ends_with("+evid") || n.ends_with("+pop"));
    if posterior && deck_set == "cube" && !commander {
        crabomination::server::posterior::pin_universe(Some(crabomination::table_selfplay::Mode::Cube));
    }
    let honest = a_name.ends_with("+honest") || b_name.ends_with("+honest");
    if a_name.contains("table") || b_name.contains("table") || honest {
        let path = std::env::var("CRAB_TABLE_NET")
            .map_err(|_| "a `table` or `+honest` profile needs CRAB_TABLE_NET=<table net>".to_string())?;
        let vocab = crabomination::server::net_eval::vocab();
        use crabomination::table_selfplay::{Mode, mode_pool};
        let pool = match std::env::var("CRAB_TABLE_POOL").as_deref() {
            Ok("sos") => Some(mode_pool(Mode::SealedSos, vocab)),
            Ok("fra") => Some(mode_pool(Mode::SealedFra, vocab)),
            Ok("cube") => Some(mode_pool(Mode::Cube, vocab)),
            Ok("pod") => Some(mode_pool(Mode::Pod(4), vocab)),
            Ok(other) => return Err(format!("CRAB_TABLE_POOL={other}: expected sos, fra, cube or pod")),
            // `pool_for` cannot tell a cube duel from a sealed one, and the
            // honest redeal deals from the pool: pin it off `--decks`.
            Err(_) if deck_set == "cube" && !commander => Some(mode_pool(Mode::Cube, vocab)),
            Err(_) => None,
        };
        crabomination::server::net_eval::load_table(std::path::Path::new(&path), pool)?;
        eprintln!("loaded table net from {path}");
        if honest {
            if !crabomination::server::net_eval::table_has_belief() {
                return Err(format!("`+honest` needs a table net with the belief head; {path} has none"));
            }
            if crabomination::server::honest::popularity_control() {
                eprintln!("honest redeal: hidden cards dealt from the pool by CRAB_HONEST_POP's popularity (control), not {path}'s belief");
            } else {
                eprintln!("honest redeal: hidden cards dealt from the pool by {path}'s belief head");
            }
        }
    }
    if a_name.contains("net") || b_name.contains("net") {
        // The net profile silently equals atk-sim when the slot is empty,
        // which would make a forgotten CRAB_NET measure the wrong thing —
        // so weights are mandatory here. CRAB_NET wins when set; the
        // committed champion (`nets/champion.safetensors`, the round-20
        // net: pooled replacement gates 51.8 % vs gang / 54.4 % vs
        // atk-sim) is the fallback so `--a net` works out of the box.
        const CHAMPION: &str = "nets/champion.safetensors";
        let path = std::env::var("CRAB_NET").unwrap_or_else(|_| {
            if std::path::Path::new(CHAMPION).exists() {
                CHAMPION.to_string()
            } else {
                String::new()
            }
        });
        if path.is_empty() {
            return Err(format!(
                "profile `net` needs CRAB_NET=<weights.safetensors> (or the committed {CHAMPION})"
            ));
        }
        crabomination::server::net_eval::load_slot(
            crabomination::server::net_eval::SLOT_BEST,
            std::path::Path::new(&path),
        )?;
        eprintln!("loaded value net from {path}");
        // The menu windows' policy priors (phase 4): a policy-headed net in
        // the candidate slot. Required by a `-menu-` profile — without it
        // the priors are uniform and the cell measures something else.
        if let Ok(pp) = std::env::var("CRAB_POLICY_NET") {
            crabomination::server::net_eval::load_slot(
                crabomination::server::net_eval::SLOT_CANDIDATE,
                std::path::Path::new(&pp),
            )?;
            eprintln!("loaded policy net (menu priors) from {pp}");
        } else if a_name.contains("-menu-") || b_name.contains("-menu-") {
            return Err("a `-menu-` profile needs CRAB_POLICY_NET=<policy-headed weights>".into());
        }
        for (var, slot, tag) in [
            ("CRAB_POLICY_NET_B", crabomination::server::net_eval::SLOT_POLICY_B, "-pb"),
            ("CRAB_NET_B", crabomination::server::net_eval::SLOT_VALUE_B, "-vb"),
        ] {
            let wants = [&a_name, &b_name].iter().any(|n| n.split('-').any(|p| p == &tag[1..]));
            match std::env::var(var) {
                Ok(pp) => {
                    crabomination::server::net_eval::load_slot(slot, std::path::Path::new(&pp))?;
                    eprintln!("loaded {var} from {pp}");
                }
                Err(_) if wants => return Err(format!("a `{tag}` profile needs {var}=<weights>")),
                Err(_) => {}
            }
        }
        // A `-hy<N>` profile without a root-only cutter scores every move:
        // the cell would measure the baseline against itself.
        if [&a_name, &b_name].iter().any(|n| n.split('-').any(|p| p.starts_with("hy")))
            && !crabomination::server::net_eval::slot_root_only(crabomination::server::net_eval::SLOT_POLICY_B)
        {
            return Err("a `-hy<N>` profile needs CRAB_POLICY_NET_B=<root-only policy weights>".into());
        }
        // A `-pol` profile without the policy head would silently measure
        // `net67` — and the head swap is the whole cell — so it is an
        // error, not a fallback (unlike the gumbel prior below, where the
        // headless arm is a legitimate control).
        if (a_name.contains("-pol") || b_name.contains("-pol"))
            && !crabomination::server::net_eval::slot_has_policy(
                crabomination::server::net_eval::SLOT_BEST,
            )
        {
            return Err(format!(
                "a `-pol` profile ranks by the policy head, and {path} carries no head_policy.*"
            ));
        }
        // A gumbel profile runs learned priors only if the loaded net
        // carries the policy head; on a headless net it falls back to
        // heuristic-score priors — a legitimate control arm, but a
        // different experiment, so which one is running is said here
        // rather than discovered from a null result.
        if a_name.contains("gumbel") || b_name.contains("gumbel") {
            let learned = crabomination::server::net_eval::slot_has_policy(
                crabomination::server::net_eval::SLOT_BEST,
            );
            eprintln!(
                "gumbel priors: {}",
                if learned {
                    "policy head"
                } else {
                    "heuristic candidate scores (net carries no policy head)"
                }
            );
        }
        // A belief profile without the belief head silently degrades to
        // the uniform redeal, and the cell would gate a no-op.
        if a_name.contains("bdet") || a_name.contains("bdeep")
            || b_name.contains("bdet") || b_name.contains("bdeep")
        {
            let has = crabomination::server::net_eval::slot_has_opp(
                crabomination::server::net_eval::SLOT_BEST,
            );
            eprintln!(
                "belief redeal: {}",
                if has {
                    "opponent-hand head"
                } else {
                    "INERT — net carries no head_opp; this cell measures nothing"
                }
            );
        }
    }
    Ok(Args {
        a,
        b,
        a_name,
        b_name,
        games,
        seed,
        threads,
        deck_set,
        paired,
        bench,
        vs,
        peer,
        commander,
        seats,
        card_census,
        first_game,
        pod_decks,
        pod_random,
        b_given,
        stop_bar,
        stop_z,
        stop_min_frac,
        stop_chunk,
        ledger,
        corpus,
        both_seats,
        pools,
        rounds,
    })
}

/// `--commander`: the Commander pod smoke test. N-seat pods over
/// [`crabomination::pod::target_decks`] on fixed seeds, split across the
/// worker pool by game index so the split cannot change the result.
///
/// It reports what a format smoke test is for: how many games finished, how
/// the undecided ones ended, and how long they ran. A panic aborts the
/// process (optimized profiles abort), so "it printed a report" is itself
/// part of the pass condition.
fn run_commander_pods(args: &Args, threads: usize) -> i32 {
    use crabomination::pod::{PodTally, pod_field, run_pod_games, run_pod_games_censused};
    use crabomination::recommend::ActionCensus;

    /// The per-game budget, in **plays** — accepted actions that are not a
    /// priority pass — per seat. It used to be 50,000 *actions* (5,000 a seat
    /// above ten), and passes are what grow: every stack item and step waits
    /// on every live seat, so actions/game went 1,921 / 7,098 / 29,654 /
    /// 73,911 at 4 / 8 / 16 / 24 seats (seed 9306) while plays went 190 /
    /// 397 / 891 / 1,505. The cap rate climbed with seats (12.7 % at 29,
    /// 32 % at 34) on games that were ordinary ones cut short — 16 of 34
    /// seats alive at turn 489, ~90 % of the actions passes. A thousand plays
    /// a seat is 5x a four-seat game's and still measures a stall.
    const PLAYS_PER_SEAT: usize = 1_000;

    // The ceiling is the number of target decks: `pod_field` cycles the list
    // above it, so a tenth seat is a mirror rather than a new list.
    let all = crabomination::pod::target_decks();
    let picked = match &args.pod_decks {
        Some(ix) => {
            if ix.len() < 2 || ix.len() > MAX_SEATS || ix.iter().any(|&i| i == 0 || i > all.len()) {
                eprintln!("error: --pod-decks wants 2..={MAX_SEATS} indices in 1..={}", all.len());
                return 2;
            }
            Some(ix.iter().map(|&i| all[i - 1]).collect::<Vec<_>>())
        }
        None => None,
    };
    // CR 800.1 sets no ceiling; the engine's seat masks do (`MAX_SEATS`).
    let seats = picked.as_ref().map_or(args.seats.clamp(2, all.len().min(MAX_SEATS)), Vec::len);
    // The net observation encoder is fixed at two seats (`encode_state_inner`
    // reads the opponent as `1 - seat`), so `net_eval` declines a pod state
    // and a net profile there would silently play its material leaf — a
    // different pilot under the net's name. Refused; the search on the
    // material leaf is a pilot in its own right and runs.
    let net_slot = |p: &crabomination::recommend::Pilot| match p {
        crabomination::recommend::Pilot::Scored(w) | crabomination::recommend::Pilot::Policy(w) => w.net_slot,
        crabomination::recommend::Pilot::Mcts(cfg) => cfg.weights.net_slot,
        crabomination::recommend::Pilot::Uniform => 0,
    };
    let pilots_used: Vec<(&str, &crabomination::recommend::Pilot)> = if args.b_given {
        vec![(&args.a_name, &args.a), (&args.b_name, &args.b)]
    } else {
        vec![(&args.a_name, &args.a)]
    };
    // The table net reads any seat count (ML_NOTES "One model for every
    // mode", step 6): only the two-seat play nets are refused.
    let two_seat_net = |p: &crabomination::recommend::Pilot| {
        let s = net_slot(p);
        s != 0 && s != crabomination::server::net_eval::SLOT_TABLE
    };
    if seats > 2 && let Some((name, _)) = pilots_used.iter().find(|(_, p)| two_seat_net(p)) {
        eprintln!(
            "error: {name} reads the value net, and the observation encoder is two-seat only;\n\
             in a pod it would play the material leaf under the net's name. Use a\n\
             scored, uniform or material-leaf search profile, or --seats 2.",
        );
        return 2;
    }
    let field = picked.unwrap_or_else(|| pod_field(seats));
    let max_actions = seats.max(4) * PLAYS_PER_SEAT;
    if args.b_given {
        return run_pod_ab(args, &field, &all, max_actions, threads);
    }
    let games = args.games as u32;
    if args.pod_random {
        println!(
            "commander: {seats}-seat pods, {games} games on {threads} threads, seed {}, decks drawn per game from all {}",
            args.seed,
            all.len(),
        );
        install_pod_panic_label();
    } else {
        println!(
            "commander: {seats}-seat pods, {games} games on {threads} threads, seed {}, decks: {}",
            args.seed,
            field.iter().map(|d| d.name).collect::<Vec<_>>().join(" | "),
        );
    }
    let all = &all;
    let started = std::time::Instant::now();
    let chunk = games.div_ceil(threads.max(1) as u32).max(1);
    let mut tally = PodTally { wins: vec![0; seats], ..Default::default() };
    let mut census = ActionCensus::forced();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut first = args.first_game;
        let end = args.first_game.saturating_add(games);
        while first < end {
            let count = chunk.min(end - first);
            let field = field.clone();
            let (seed, pilot, want_census, random) = (args.seed, args.a, args.card_census, args.pod_random);
            // The same 32 MiB every other game worker in the tree already
            // takes, and for the same reason its siblings give: resolution
            // recurses through `Effect` trees whose debug-build frames run
            // the 2 MiB `scope.spawn` default out. The two-player worker
            // below says so in its own comment (as the since-retired
            // recommender's search workers and `deck_gauntlet` did) — the pod
            // worker was added after them and was the one site left on the default, so at every
            // seat count from 4 up the FIRST game aborted the process with
            // "has overflowed its stack" and the Commander smoke could only
            // ever be run on an optimized build.
            let spawn = std::thread::Builder::new()
                .name(format!("pod-{first}"))
                .stack_size(32 * 1024 * 1024);
            handles.push(
                spawn
                    .spawn_scoped(scope, move || {
                        let mut c = ActionCensus::forced();
                        let t = if random {
                            run_random_pods(all, seats, first, count, seed, max_actions, pilot)
                        } else if want_census {
                            run_pod_games_censused(
                                &field, first, count, seed, max_actions, pilot, Some(&mut c),
                            )
                        } else {
                            run_pod_games(&field, first, count, seed, max_actions, pilot)
                        };
                        (t, c)
                    })
                    .expect("spawn pod worker"),
            );
            first += count;
        }
        for h in handles {
            let (t, c) = h.join().expect("pod worker");
            tally.merge(&t);
            census.merge(&c);
        }
    });
    let elapsed = started.elapsed().as_secs_f64();
    let pct = |n: u32| 100.0 * f64::from(n) / f64::from(tally.games.max(1));
    println!(
        "  games {} in {elapsed:.1}s ({:.2}/s) — decided {} ({:.1} %), undecided {} ({:.1} %)",
        tally.games,
        f64::from(tally.games) / elapsed.max(1e-9),
        tally.games - tally.undecided(),
        pct(tally.games - tally.undecided()),
        tally.undecided(),
        pct(tally.undecided()),
    );
    println!(
        "  undecided_by  draw {} / action cap {} / board cap {} / no legal move {}",
        tally.draws, tally.action_capped, tally.board_capped, tally.no_legal_move,
    );
    println!(
        "  turns/game {:.2}   actions/game {:.1}   plays/game {:.1}   longest {} actions / {} turns",
        tally.mean_turns(),
        tally.total_actions as f64 / f64::from(tally.games.max(1)),
        tally.total_plays as f64 / f64::from(tally.games.max(1)),
        tally.longest.0,
        tally.longest.1,
    );
    for (i, turns, actions) in &tally.undecided_games {
        println!("  undecided game {i}: {turns} turns, {actions} actions (--first {i} --games 1)");
    }
    for (i, d) in field.iter().enumerate() {
        let name = if args.pod_random { "(drawn per game)" } else { d.name };
        println!("  seat {i}  {name:<28} wins {:>5} ({:.1} %)", tally.wins[i], pct(tally.wins[i]));
    }
    if args.card_census {
        report_card_census(&field, &census);
    }
    // A pod that never decides is a broken pod, not a slow one.
    i32::from(tally.games == 0)
}

/// `--pod-random`'s draw: `seats` distinct indices into `all`, a pure function
/// of `(seed, game, all)`. Appending a seat moves every draw, so the stable
/// replay is the printed `--pod-decks .. --first I --games 1`.
fn random_pod(all: usize, seats: usize, seed: u64, game: u32) -> Vec<usize> {
    let mut x = seed ^ u64::from(game).wrapping_mul(0xD1B5_4A32_D192_ED03);
    let mut next = || {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut picked = Vec::with_capacity(seats);
    while picked.len() < seats.min(all) {
        let i = (next() % all as u64) as usize;
        if !picked.contains(&i) {
            picked.push(i);
        }
    }
    picked
}

thread_local! {
    /// The game a `--pod-random` worker is playing, for the panic hook.
    static POD_GAME: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Names the game and its decks before a panic message: optimized profiles
/// abort, so the hook is the only place the replay line can be printed.
fn install_pod_panic_label() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        POD_GAME.with(|g| eprintln!("panic in {}", g.borrow()));
        prev(info);
    }));
}

/// `--pod-random`: games `first..first + count`, each its own drawn pod.
fn run_random_pods(
    all: &[crabomination::pod::PodDeck],
    seats: usize,
    first: u32,
    count: u32,
    seed: u64,
    max_actions: usize,
    pilot: crabomination::recommend::Pilot,
) -> crabomination::pod::PodTally {
    let mut tally = crabomination::pod::PodTally { wins: vec![0; seats], ..Default::default() };
    // A slow *decided* game is invisible to `undecided_by`: name any game past
    // `CRAB_POD_SLOW` seconds (default 20; wall clock, reporting only).
    let slow_secs: f64 = std::env::var("CRAB_POD_SLOW").ok().and_then(|v| v.parse().ok()).unwrap_or(20.0);
    for i in first..first.saturating_add(count) {
        let ix = random_pod(all.len(), seats, seed, i);
        let decks = ix.iter().map(|k| (k + 1).to_string()).collect::<Vec<_>>().join(",");
        POD_GAME.with(|g| *g.borrow_mut() = format!("game {i} (replay: --pod-decks {decks} --first {i} --games 1)"));
        let field: Vec<_> = ix.iter().map(|&k| all[k]).collect();
        let started = std::time::Instant::now();
        let t = crabomination::pod::run_pod_games(&field, i, 1, seed, max_actions, pilot);
        let secs = started.elapsed().as_secs_f64();
        if secs > slow_secs {
            println!("  slow game {i}: {secs:.1} s, {} actions: --pod-decks {decks} --first {i} --games 1", t.total_actions);
        }
        if t.undecided() > 0 {
            println!("  undecided game {i}: --pod-decks {decks} --first {i} --games 1");
        }
        tally.merge(&t);
    }
    tally
}

/// `--commander --b`: the pod A/B. `--a` (the hero) in one seat and `--b`
/// in every other; each deal is played once with the hero in each seat
/// (`pod::run_pod_hero_games`), so `--games` rounds up to whole deal groups.
/// The read is the hero's share of wins against `1 / seats`, with a
/// standard error over the groups — the independent unit. With
/// `--pod-random` each deal group draws its own decks from `all`, so the read
/// is about the format and not one table; `field` only gives the seat count.
fn run_pod_ab(
    args: &Args,
    field: &[crabomination::pod::PodDeck],
    all: &[crabomination::pod::PodDeck],
    max_actions: usize,
    threads: usize,
) -> i32 {
    use crabomination::pod::{HeroTally, run_pod_hero_games};
    let seats = field.len();
    let groups = (args.games as u32).div_ceil(seats as u32).max(1);
    let games = groups * seats as u32;
    println!(
        "commander A/B: {} in one seat vs {} in the other {}, {groups} deals x {seats} seats = {games} games \
         on {threads} threads, seed {}, decks: {}",
        args.a_name,
        args.b_name,
        seats - 1,
        args.seed,
        if args.pod_random {
            format!("drawn per deal from all {}", all.len())
        } else {
            field.iter().map(|d| d.name).collect::<Vec<_>>().join(" | ")
        },
    );
    let started = std::time::Instant::now();
    // Whole groups per worker, so no group waits on two workers' merge order
    // (the merge is order-independent either way).
    let per = groups.div_ceil(threads.max(1) as u32).max(1) * seats as u32;
    let mut total = HeroTally::default();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut first = args.first_game;
        let end = args.first_game.saturating_add(games);
        while first < end {
            let count = per.min(end - first);
            let (seed, hero, rest, random) = (args.seed, args.a, args.b, args.pod_random);
            let spawn = std::thread::Builder::new()
                .name(format!("pod-ab-{first}"))
                .stack_size(32 * 1024 * 1024);
            handles.push(
                spawn
                    .spawn_scoped(scope, move || {
                        if !random {
                            return run_pod_hero_games(field, first, count, seed, max_actions, hero, rest);
                        }
                        let n = seats as u32;
                        let mut out = HeroTally::default();
                        for deal in (first..first + count).step_by(seats) {
                            let drawn: Vec<_> = random_pod(all.len(), seats, seed, deal / n).iter().map(|&k| all[k]).collect();
                            out.merge(&run_pod_hero_games(&drawn, deal, n, seed, max_actions, hero, rest));
                        }
                        out
                    })
                    .expect("spawn pod A/B worker"),
            );
            first += count;
        }
        for h in handles {
            total.merge(&h.join().expect("pod A/B worker"));
        }
    });
    let elapsed = started.elapsed().as_secs_f64();
    let t = &total.tally;
    let (share, se) = total.share();
    let null = 1.0 / seats as f64;
    println!(
        "  games {} in {elapsed:.1}s ({:.2}/s) — decided {}, undecided {} (draw {} / action cap {} / board cap {} / no legal move {})",
        t.games,
        f64::from(t.games) / elapsed.max(1e-9),
        t.games - t.undecided(),
        t.undecided(),
        t.draws,
        t.action_capped,
        t.board_capped,
        t.no_legal_move,
    );
    println!(
        "  {} wins {} of {} games: share {:.1} % ± {:.1} (null {:.1} %) — {:.2}x its seat's due, 95 % [{:.2}x, {:.2}x]",
        args.a_name,
        total.hero_wins,
        t.games,
        100.0 * share,
        100.0 * se,
        100.0 * null,
        share / null,
        (share - 1.96 * se) / null,
        (share + 1.96 * se) / null,
    );
    println!("  turns/game {:.2}   actions/game {:.1}", t.mean_turns(), t.total_actions as f64 / f64::from(t.games.max(1)));
    // `CRAB_POD_GROUPS=1`: every deal group's hero wins, so two arms run on
    // the same field and seed can be paired group by group.
    if std::env::var_os("CRAB_POD_GROUPS").is_some() {
        for (g, (w, n)) in &total.groups {
            println!("  group {g} {w}/{n}");
        }
    }
    if let Some(t) = crabomination::server::mcts::timing::latency_report() {
        println!("{t}");
    }
    if let Some(t) = crabomination::server::mcts::timing::report() {
        println!("{t}");
    }
    i32::from(t.games == 0)
}

/// One archetype's result.
struct Row {
    name: &'static str,
    wins_a: u32,
    wins_b: u32,
    undecided: u32,
    /// Per-pair scores under `--paired`; empty when unpaired.
    pairs: Vec<i8>,
    /// A's luck per entry of `pairs` under `CRAB_AIVAT` (`server::aivat`).
    pair_luck: Vec<f64>,
}

/// `CRAB_AIVAT=1`'s estimate (`server::aivat`): each pair's A score
/// (`(signum + 1) / 2`, the pair's mean game result) minus half its summed
/// luck — the pair's mean luck-corrected result — beside the raw pair mean,
/// with the variance ratio the correction bought. The two means estimate
/// the same thing; a gap beyond their intervals is the uniform-top
/// assumption failing, and says to trust the raw one.
fn report_aivat(pairs: &[i8], luck: &[f64]) {
    const Z: f64 = 1.96;
    let n = pairs.len() as f64;
    let raw: Vec<f64> = pairs.iter().map(|&s| (f64::from(s) + 1.0) / 2.0).collect();
    let cor: Vec<f64> = raw.iter().zip(luck).map(|(r, l)| r - l / 2.0).collect();
    let stats = |v: &[f64]| {
        let m = v.iter().sum::<f64>() / n;
        let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
        (m, (var / n).sqrt(), var)
    };
    let (rm, rse, rv) = stats(&raw);
    let (cm, cse, cv) = stats(&cor);
    let diff: Vec<f64> = raw.iter().zip(&cor).map(|(r, c)| r - c).collect();
    let (dm, dse, _) = stats(&diff);
    println!(
        "aivat:  A win% {:>5.1}%  [{:.1}%, {:.1}%]  (±{:.2} pts) luck-corrected, raw pair mean {:.1}% (±{:.2}); \
         variance x{:.2} — these pairs carry the precision of {:.0}; mean luck correction {:+.2} pts (±{:.2})",
        100.0 * cm,
        100.0 * (cm - Z * cse),
        100.0 * (cm + Z * cse),
        100.0 * Z * cse,
        100.0 * rm,
        100.0 * Z * rse,
        cv / rv.max(1e-12),
        n * rv / cv.max(1e-12),
        100.0 * dm,
        100.0 * Z * dse,
    );
}

/// A content hash of a file for the `--ledger` header (FNV-1a over the
/// bytes; identity, not security), with its length. `None` if unreadable.
fn ledger_file_id(path: &std::path::Path) -> Option<(u64, u64)> {
    let bytes = std::fs::read(path).ok()?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for chunk in bytes.chunks(8) {
        let mut w = [0u8; 8];
        w[..chunk.len()].copy_from_slice(chunk);
        h = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some((bytes.len() as u64, h))
}

/// The `--ledger` run header: one JSON line naming what produced the pairs
/// that follow — the binary (path, size, hash), argv (which names the
/// pilots), and every
/// `CRAB_*` variable, with the size and hash of each that names a file (the
/// nets). Two gates are comparable only if these agree.
fn ledger_header(args: &Args) -> String {
    fn q(s: &str) -> String {
        format!("{s:?}")
    }
    let exe = std::env::current_exe().ok();
    let exe_id = exe.as_deref().and_then(ledger_file_id);
    let argv: Vec<String> = std::env::args().map(|a| q(&a)).collect();
    let mut env: Vec<(String, String)> =
        std::env::vars().filter(|(k, _)| k.starts_with("CRAB_")).collect();
    env.sort();
    let env_json: Vec<String> = env
        .iter()
        .map(|(k, v)| {
            let path = std::path::Path::new(v);
            match path.is_file().then(|| ledger_file_id(path)).flatten() {
                Some((len, h)) => format!("{}:{{\"value\":{},\"bytes\":{len},\"fnv\":\"{h:016x}\"}}", q(k), q(v)),
                None => format!("{}:{}", q(k), q(v)),
            }
        })
        .collect();
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!(
        "{{\"header\":1,\"unix\":{unix},\"exe\":{},\"exe_bytes\":{},\"exe_fnv\":\"{}\",\"argv\":[{}],\"seed\":{},\"games\":{},\"stop_bar\":{},\"stop_chunk\":{},\"env\":{{{}}}}}",
        q(&exe.map(|p| p.display().to_string()).unwrap_or_default()),
        exe_id.map_or(0, |x| x.0),
        exe_id.map_or(String::new(), |x| format!("{:016x}", x.1)),
        argv.join(","),
        args.seed,
        args.games,
        args.stop_bar.map_or("null".to_string(), |b| b.to_string()),
        args.stop_chunk,
        env_json.join(","),
    )
}

/// Build the chunked job queue for `field` and run it on `threads` workers,
/// returning the summed cost and per-archetype rows. Factored out of `main`
/// so `CRAB_THREAD_CHECK` can replay the identical workload at a second thread
/// count and assert the aggregate is unchanged — one job-loop, one measured
/// invariant (see filter 11: a rule spelled out twice drifts). `quiet`
/// suppresses the idle-worker note on the replay pass.
///
/// `peers` is empty in the ordinary ladder and holds one peer process per
/// worker under `--vs`: worker `w` sends its chunk to `peers[w]` as a
/// [`Msg::Job`] and then plays it in lockstep with that process. The queue
/// itself is not shared with the peers — they are told which chunk to play,
/// so both sides walk the same schedule without a second job loop.
fn run_jobs(
    field: &[Archetype],
    args: &Args,
    threads: usize,
    quiet: bool,
    peers: &mut [Option<CrossGame>],
) -> (SimCost, Vec<Row>) {
    // Split each archetype's games into chunks and hand them to a shared
    // job queue, so a slow archetype doesn't leave cores idle at the end.
    //
    // Under `--paired` a chunk is measured in *pairs*, each of which is two
    // games, so `--games` keeps meaning games per archetype and the two
    // modes cost the same. An odd `--games` loses the leftover game rather
    // than playing half a pair.
    const CHUNK: usize = 10;
    struct Job {
        arch: usize,
        /// Games when unpaired, pairs when paired.
        units: usize,
        seed: u64,
    }
    let per_arch = if args.paired { args.games / 2 } else { args.games };
    if args.paired && args.games % 2 == 1 && !quiet {
        eprintln!("note: --games is odd; playing {} pairs ({} games) per archetype", per_arch, per_arch * 2);
    }
    let mut jobs = Vec::new();
    // `CRAB_LADDER_ONLY=<i>`: play only the field's `i`-th archetype. The
    // field itself is untouched, so the archetype keeps its index and its
    // jobs keep their seeds — a game seen in a full run replays exactly.
    let only: Option<usize> = std::env::var("CRAB_LADDER_ONLY").ok().and_then(|v| v.parse().ok());
    for (ai, _) in field.iter().enumerate() {
        if only.is_some_and(|o| o != ai) {
            continue;
        }
        let mut done = 0;
        // `--stop-chunk` resizes chunks only under `--stop-bar`.
        let chunk = if args.stop_bar.is_some() && args.paired { args.stop_chunk } else { CHUNK };
        while done < per_arch {
            let n = chunk.min(per_arch - done);
            jobs.push(Job {
                arch: ai,
                units: n,
                // Distinct stream per chunk; deterministic given --seed.
                seed: args
                    .seed
                    .wrapping_add((ai as u64).wrapping_mul(0x1_0000_0000))
                    .wrapping_add(done as u64),
            });
            done += n;
        }
    }
    // `--stop-bar`: any prefix of the queue must be a balanced sample, so
    // the chunks go round-robin across archetypes. Seeds are per chunk, so
    // a run that is not stopped plays the same games either way; plain
    // runs keep the old order anyway (`--bench` stays byte-identical).
    if args.stop_bar.is_some() {
        assert!(args.paired, "--stop-bar reads the paired estimate; drop --unpaired");
        let mut by_arch: Vec<std::collections::VecDeque<Job>> = Vec::new();
        for job in jobs.drain(..) {
            if by_arch.last().is_none_or(|q: &std::collections::VecDeque<Job>| q[0].arch != job.arch) {
                by_arch.push(std::collections::VecDeque::new());
            }
            by_arch.last_mut().unwrap().push_back(job);
        }
        while by_arch.iter().any(|q| !q.is_empty()) {
            for q in &mut by_arch {
                if let Some(j) = q.pop_front() {
                    jobs.push(j);
                }
            }
        }
    }
    let n_arch = jobs.iter().map(|j| j.arch).collect::<std::collections::HashSet<_>>().len().max(1);
    // Per-job results under `--stop-bar` (the report reads the finished
    // prefix), and the flag that stops new chunks from starting.
    type JobOut = (u32, u32, u32, Vec<i8>, Vec<f64>, SimCost);
    let outs: Mutex<(Vec<Option<JobOut>>, usize)> = Mutex::new((jobs.iter().map(|_| None).collect(), 0));
    let stopped = std::sync::atomic::AtomicBool::new(false);
    let stop_note: Mutex<Option<String>> = Mutex::new(None);

    // A worker that finds an empty queue exits immediately, so `--threads N`
    // silently runs min(N, jobs) workers. That reads as "scaling flattens at
    // 4 threads" in a measurement, when what actually happened is that the
    // run only ever had 4 chunks of work. Say so.
    if jobs.len() < threads && !quiet {
        eprintln!(
            "note: only {} job chunk(s) for {threads} threads — {} worker(s) will idle. \
             Raise --games (chunks = decks x ceil(games/{}) ) before reading this as scaling.",
            jobs.len(),
            threads - jobs.len(),
            if args.paired { CHUNK * 2 } else { CHUNK },
        );
    }

    let ledger: Option<Mutex<std::fs::File>> = args.ledger.as_ref().map(|path| {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap_or_else(|e| panic!("--ledger {path}: {e}"));
        let header = ledger_header(args);
        use std::io::Write;
        writeln!(f, "{header}").unwrap_or_else(|e| panic!("--ledger {path}: {e}"));
        Mutex::new(f)
    });
    let ledger = ledger.as_ref();
    let next = AtomicUsize::new(0);
    let cost: Mutex<SimCost> = Mutex::new(SimCost::default());
    let rows: Mutex<Vec<Row>> = Mutex::new(
        field
            .iter()
            .map(|a| Row {
                name: a.name,
                wins_a: 0,
                wins_b: 0,
                undecided: 0,
                pairs: Vec::new(),
                pair_luck: Vec::new(),
            })
            .collect(),
    );

    // One worker faulting voids every other worker's games too, so they
    // stop at the next chunk boundary rather than finishing a run whose
    // aggregate no longer means anything.
    let aborted = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        let mut slots = peers.iter_mut();
        for _ in 0..threads {
            let mut peer: Option<&mut CrossGame> = slots.next().and_then(|p| p.as_mut());
            // Only `peer` is owned per worker; the rest is shared, so the
            // `move` closure has to capture references to it.
            let (jobs, next, cost, rows, aborted) = (&jobs, &next, &cost, &rows, &aborted);
            let (outs, stopped, stop_note) = (&outs, &stopped, &stop_note);
            let n_jobs_pairs: usize = jobs.iter().map(|j| j.units).sum();
            // A worker plays whole games, and resolution recurses through
            // `Effect` trees with debug-build frames big enough that the
            // 2 MB spawn default runs out on deep boards — this crashed a
            // 16 000-game run outright. `recommend.rs`'s game workers do
            // the same for the same reason.
            let builder = std::thread::Builder::new().stack_size(32 * 1024 * 1024);
            builder
                .spawn_scoped(s, move || {
                    loop {
                        if aborted.load(Ordering::Relaxed) || stopped.load(Ordering::Relaxed) {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        // Tell this worker's peer which chunk to play before
                        // either side starts it; from here the two processes
                        // walk the same schedule off the same seed.
                        if let Some(cx) = peer.as_deref_mut() {
                            let m = Msg::Job {
                                arch: job.arch,
                                units: job.units,
                                seed: job.seed,
                            };
                            if let Err(e) = cx.link_mut().send(&m) {
                                cx.fault.get_or_insert(e);
                                aborted.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                        let cx: Option<&mut CrossGame> = peer.as_deref_mut();
                        let d = &field[job.arch].deck;
                        // `CRAB_MAX_ACTIONS=N` lowers the per-game action cap
                        // (default 50,000), so a game that loops under the
                        // search ends in minutes instead of hours — with
                        // `CRAB_DUMP_TRACES` that is its trace.
                        let max_actions: usize =
                            std::env::var("CRAB_MAX_ACTIONS").ok().and_then(|v| v.parse().ok()).unwrap_or(50_000);
                        let (wins_a, wins_b, undecided, pairs, pair_luck, job_cost) = if args.paired {
                            let t = simulate_match_pairs_cross(
                                d,
                                d,
                                job.units,
                                [args.a, args.b],
                                max_actions,
                                job.seed,
                                cx,
                                true,
                            );
                            // `CRAB_PAIR_SWEEPS=1`: name every pair that did
                            // *not* split. In a self-mirror the two games of a
                            // pair are one game with the seats relabelled, so a
                            // sweep is a determinism failure, and the aggregate
                            // row only says one happened — not which. `pairs`
                            // holds `score.signum()`, so any non-zero entry is
                            // a sweep. The pair seed printed here is the one
                            // `simulate_match_pairs_piloted` derives, so it
                            // replays the exact game.
                            if std::env::var_os("CRAB_PAIR_SWEEPS").is_some() {
                                for (k, sc) in t.pairs.iter().enumerate() {
                                    if *sc != 0 {
                                        eprintln!(
                                            "sweep: arch {:?} job_seed {} pair {} \
                                             pair_seed {} score {}",
                                            field[job.arch].name,
                                            job.seed,
                                            k,
                                            job.seed.wrapping_add(
                                                (k as u64)
                                                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                                            ),
                                            sc,
                                        );
                                    }
                                }
                            }
                            (t.wins_a, t.wins_b, t.undecided, t.pairs, t.pair_luck, t.cost)
                        } else {
                            let t = simulate_match_games_cross(
                                d,
                                d,
                                job.units,
                                [args.a, args.b],
                                max_actions,
                                Some(job.seed),
                                cx,
                                true,
                            );
                            (t.wins_a, t.wins_b, t.undecided, Vec::new(), Vec::new(), t.cost)
                        };
                        // A faulted chunk is not a partial result: its tally
                        // stops mid-game, so it is dropped whole.
                        if peer.as_deref().is_some_and(|c| c.fault.is_some()) {
                            aborted.store(true, Ordering::Relaxed);
                            break;
                        }
                        if let Some(f) = ledger {
                            use std::io::Write;
                            let mut f = f.lock().unwrap();
                            for (k, sc) in pairs.iter().enumerate() {
                                // One line per pair: enough to replay any
                                // stopping rule in queue order (`job`).
                                let _ = writeln!(
                                    f,
                                    "{{\"job\":{i},\"arch\":{},\"arch_name\":{:?},\"job_seed\":{},\"pair\":{k},\"score\":{sc}}}",
                                    job.arch, field[job.arch].name, job.seed,
                                );
                            }
                        }
                        if let Some(bar) = args.stop_bar {
                            let mut o = outs.lock().unwrap();
                            let (results, prefix) = &mut *o;
                            results[i] = Some((wins_a, wins_b, undecided, pairs, pair_luck, job_cost));
                            let before = *prefix;
                            while *prefix < results.len() && results[*prefix].is_some() {
                                *prefix += 1;
                            }
                            // Look only when the prefix crosses a round
                            // boundary: a handful of looks, not one a chunk.
                            let looked = *prefix / n_arch > before / n_arch && *prefix < results.len();
                            if looked
                                && !stopped.load(Ordering::Relaxed)
                                && (*prefix as f64) >= args.stop_min_frac * results.len() as f64
                            {
                                let all: Vec<i8> =
                                    results[..*prefix].iter().flat_map(|r| r.as_ref().unwrap().3.iter().copied()).collect();
                                // Curtailment: even if every pair not yet in
                                // the prefix swept one way, the full run's
                                // estimate stays on this side of P. No
                                // statistical risk: the verdict is settled.
                                let left = n_jobs_pairs.saturating_sub(all.len()) as f64;
                                let (sum, total) = (all.iter().map(|&x| x as f64).sum::<f64>(), n_jobs_pairs as f64);
                                let lo = 100.0 * ((sum - left) / total + 1.0) / 2.0;
                                let hi = 100.0 * ((sum + left) / total + 1.0) / 2.0;
                                if (lo > bar || hi < bar) && !stopped.load(Ordering::Relaxed) {
                                    stopped.store(true, Ordering::Relaxed);
                                    *stop_note.lock().unwrap() = Some(format!(
                                        "early stop (curtailed): the full run's estimate is settled in [{lo:.1}, {hi:.1}] vs bar {bar} after {} of {} chunks ({} pairs)",
                                        *prefix,
                                        results.len(),
                                        all.len(),
                                    ));
                                } else if let Some(st) = paired_stat(&all)
                                    && st.se > 0.0
                                {
                                    let z = (100.0 * st.p - bar) / (100.0 * st.se);
                                    if z.abs() >= args.stop_z {
                                        stopped.store(true, Ordering::Relaxed);
                                        *stop_note.lock().unwrap() = Some(format!(
                                            "early stop: {:.1}% after {} of {} chunks ({} pairs), z {:+.2} vs bar {bar} (|z| >= {})",
                                            100.0 * st.p,
                                            *prefix,
                                            results.len(),
                                            all.len(),
                                            z,
                                            args.stop_z
                                        ));
                                    }
                                }
                            }
                            continue;
                        }
                        *cost.lock().unwrap() += job_cost;
                        let mut rows = rows.lock().unwrap();
                        let row = &mut rows[job.arch];
                        row.wins_a += wins_a;
                        row.wins_b += wins_b;
                        row.undecided += undecided;
                        row.pairs.extend(pairs);
                        row.pair_luck.extend(pair_luck);
                    }
                    // Let the peer exit on a message rather than on EOF, so
                    // a clean end is distinguishable from a crash.
                    if let Some(cx) = peer
                        && cx.fault.is_none()
                    {
                        let _ = cx.link_mut().send(&Msg::Done);
                    }
                })
                .expect("spawn ladder worker");
        }
    });

    let mut cost = cost.into_inner().unwrap();
    let mut rows = rows.into_inner().unwrap();
    if args.stop_bar.is_some() {
        // The report is the finished prefix: chunks past the first gap are
        // dropped, since fast games finish first and would bias it.
        let (results, prefix) = outs.into_inner().unwrap();
        let dropped = results[prefix..].iter().filter(|r| r.is_some()).count();
        for (job, r) in jobs.iter().zip(results).take(prefix) {
            let (wins_a, wins_b, undecided, pairs, pair_luck, job_cost) = r.expect("prefix chunk");
            cost += job_cost;
            let row = &mut rows[job.arch];
            row.wins_a += wins_a;
            row.wins_b += wins_b;
            row.undecided += undecided;
            row.pairs.extend(pairs);
            row.pair_luck.extend(pair_luck);
        }
        if !quiet {
            let note = stop_note.into_inner().unwrap().unwrap_or_else(|| {
                format!("early stop: not triggered ({prefix} of {} chunks)", jobs.len())
            });
            println!("{note}; {dropped} finished chunk(s) past the prefix dropped");
            eprintln!("{note}");
        }
    }
    (cost, rows)
}

/// FNV-1a over the field both builds must agree on before a single game is
/// worth playing: every archetype's name and the printed name of every card
/// in its deck, in order.
///
/// The peer is handed this build's argv, so it constructs its own field from
/// the same `--decks`/`--seed` rather than being sent one — which is only
/// sound while the two builds' deck lists and card definitions still line
/// up. A catalog rename, an archetype edit or a change to the cube/sealed
/// sampler moves this number, and the handshake refuses rather than
/// reporting a win rate over two different fields.
fn field_digest(field: &[Archetype]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for a in field {
        mix(a.name.as_bytes());
        mix(b"|");
        for &f in &a.deck {
            mix(crabomination::cube::card_arc(f).name.as_bytes());
            mix(b",");
        }
        mix(b";");
    }
    h
}

/// Start one peer process per worker and shake hands with each.
///
/// The child gets this process's argv with `--vs PATH` removed and `--peer`
/// appended, so it parses the same `--decks`, `--seed`, `--games`,
/// `--paired` and profiles and builds the same field from them. Nothing
/// about the schedule is sent; only the chunk assignments are.
fn spawn_peers(
    path: &str,
    threads: usize,
    field: &[Archetype],
) -> Result<(Vec<Option<CrossGame>>, Vec<std::process::Child>), String> {
    let mut argv: Vec<String> = Vec::new();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == "--vs" {
            i += 2;
            continue;
        }
        argv.push(raw[i].clone());
        i += 1;
    }
    argv.push("--peer".to_string());
    let mine = field_digest(field);
    let (mut peers, mut children) = (Vec::new(), Vec::new());
    for w in 0..threads {
        let mut child = std::process::Command::new(path)
            .args(&argv)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn peer {w}: {e}"))?;
        let w_in = child.stdin.take().ok_or("peer stdin")?;
        let r_out = child.stdout.take().ok_or("peer stdout")?;
        let mut cx = CrossGame::new(CrossLink::new(Box::new(r_out), Box::new(w_in)));
        cx.link_mut()
            .send(&Msg::Hello { proto: crabomination::crossplay::PROTO, field: mine })
            .map_err(|e| format!("peer {w}: {e}"))?;
        match cx.link_mut().recv() {
            Ok(Msg::HelloOk { proto, field: theirs, build }) => {
                if proto != crabomination::crossplay::PROTO {
                    return Err(format!("peer speaks protocol {proto}, this build {}",
                        crabomination::crossplay::PROTO));
                }
                if theirs != mine {
                    return Err(format!(
                        "peer builds a different field ({theirs:#018x} vs {mine:#018x}) — \
                         the two builds' decks or card names differ, so there is no \
                         common workload to compare them on"
                    ));
                }
                if w == 0 {
                    println!("peer: {path} ({build} build)");
                }
            }
            Ok(other) => return Err(format!("peer {w}: expected HelloOk, got {other:?}")),
            Err(e) => return Err(format!("peer {w}: {e}")),
        }
        peers.push(Some(cx));
        children.push(child);
    }
    Ok((peers, children))
}

/// `--peer`: be the far end of somebody's `--vs`. Reads jobs off stdin and
/// plays each in lockstep with the parent, piloting side B.
///
/// Deliberately a mirror of the worker loop in [`run_jobs`] rather than a
/// second scheduler: the parent names the chunk, so this side never decides
/// what to play, only how to play it.
fn run_peer(field: &[Archetype], args: &Args) -> i32 {
    let mut cx = CrossGame::new(CrossLink::stdio());
    let mine = field_digest(field);
    match cx.link_mut().recv() {
        Ok(Msg::Hello { proto, field: theirs }) => {
            if proto != crabomination::crossplay::PROTO {
                eprintln!("peer: protocol {proto} vs {}", crabomination::crossplay::PROTO);
                return 3;
            }
            if theirs != mine {
                eprintln!("peer: field digest {mine:#018x} vs parent's {theirs:#018x}");
                return 3;
            }
        }
        Ok(other) => {
            eprintln!("peer: expected Hello, got {other:?}");
            return 3;
        }
        Err(e) => {
            eprintln!("peer: {e}");
            return 3;
        }
    }
    let ok = Msg::HelloOk { proto: crabomination::crossplay::PROTO, field: mine, build: build_profile().to_string() };
    if let Err(e) = cx.link_mut().send(&ok) {
        eprintln!("peer: {e}");
        return 3;
    }
    loop {
        let job = match cx.link_mut().recv() {
            Ok(Msg::Job { arch, units, seed }) => (arch, units, seed),
            Ok(Msg::Done) => return 0,
            Ok(other) => {
                eprintln!("peer: expected Job, got {other:?}");
                return 3;
            }
            Err(e) => {
                eprintln!("peer: {e}");
                return 3;
            }
        };
        let (arch, units, seed) = job;
        let Some(a) = field.get(arch) else {
            eprintln!("peer: parent named archetype {arch} of {}", field.len());
            return 3;
        };
        let d = &a.deck;
        if args.paired {
            simulate_match_pairs_cross(
                d, d, units, [args.a, args.b], 50_000, seed, Some(&mut cx), false,
            );
        } else {
            simulate_match_games_cross(
                d, d, units, [args.a, args.b], 50_000, Some(seed), Some(&mut cx), false,
            );
        }
        if let Some(f) = &cx.fault {
            eprintln!("peer: {f}");
            return 3;
        }
    }
}

/// Whether two runs of the same workload produced the same outcome, ignoring
/// order. Worker scheduling permutes which chunk finishes first (so a row's
/// pairs arrive in a different order, and even two runs at the same thread
/// count differ that way), so the pair lists are sorted before comparison;
/// the `SimCost` fields and per-archetype win tallies are already sums and
/// order-free.
fn outcomes_match(a: (&SimCost, &[Row]), b: (&SimCost, &[Row])) -> bool {
    let (ca, ra) = a;
    let (cb, rb) = b;
    let cost_eq = (ca.games, ca.decisions, ca.turns, ca.action_capped, ca.board_capped,
                   ca.no_legal_move, ca.draws)
        == (cb.games, cb.decisions, cb.turns, cb.action_capped, cb.board_capped,
            cb.no_legal_move, cb.draws);
    if !cost_eq || ra.len() != rb.len() {
        return false;
    }
    ra.iter().zip(rb).all(|(x, y)| {
        if (x.wins_a, x.wins_b, x.undecided) != (y.wins_a, y.wins_b, y.undecided) {
            return false;
        }
        let (mut px, mut py) = (x.pairs.clone(), y.pairs.clone());
        px.sort_unstable();
        py.sort_unstable();
        px == py
    })
}

/// `--bench-net [GAMES]`: the value net's forward pass on real positions.
///
/// Plays `GAMES` (default 40) heuristic sealed self-play games the way a
/// training actor does, encodes every snapshot from both seats, then times
/// the champion's (`CRAB_NET` or `nets/champion.safetensors`) forward pass
/// over that fixed set on one thread — best of seven passes, so another
/// process's load shows up as a slow pass rather than a slow reading. The
/// output sum is printed to full precision: a kernel change that moves it
/// by more than float noise changed what the net computes, and
/// `CRAB_BENCH_DUMP=path` writes every output for a per-position diff.
fn bench_net(games: usize) {
    use crabomination::selfplay::{
        heuristic_sealed_build, play_recorded_game, sealed_game_template, sealed_pool,
    };
    let path = std::env::var("CRAB_NET").unwrap_or_else(|_| "nets/champion.safetensors".into());
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let vocab = crabomination::server::net_eval::vocab();
    let mut net = crabomination_nn::PlayNet::load(&bytes).unwrap_or_else(|e| panic!("{path}: {e:?}"));
    net.pad_vocab(vocab.size()).unwrap_or_else(|e| panic!("{path}: {e:?}"));

    let mut states = Vec::new();
    for g in 0..games as u64 {
        let seed = 0xB3_4C_4E_E7 ^ g.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let deck_a = heuristic_sealed_build(&sealed_pool(seed ^ 1), seed ^ 3);
        let deck_b = heuristic_sealed_build(&sealed_pool(seed ^ 2), seed ^ 4);
        let template = sealed_game_template(&deck_a, &deck_b);
        let rec = play_recorded_game(&template, [EvalWeights::default(); 2], seed, 4000, vocab);
        states.extend(rec.rows.into_iter().map(|r| r.state));
    }
    let objs: Vec<usize> = states.iter().map(|s| s.objects().len()).collect();
    let mean = objs.iter().sum::<usize>() as f64 / objs.len().max(1) as f64;
    let mut sorted = objs.clone();
    sorted.sort_unstable();
    let pct = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];

    // `CRAB_BENCH_DUMP=path`: every position's output, little-endian f32
    // — to compare two builds of the forward pass position by position.
    if let Ok(dump) = std::env::var("CRAB_BENCH_DUMP") {
        let bytes: Vec<u8> = states.iter().flat_map(|st| net.forward(st).to_le_bytes()).collect();
        std::fs::write(&dump, bytes).unwrap_or_else(|e| panic!("{dump}: {e}"));
    }

    // Alone, and eight at a time as the search reads its leaves.
    let mut best = [f64::INFINITY; 2];
    let mut sum = [0.0f64; 2];
    let refs: Vec<_> = states.iter().collect();
    for _ in 0..7 {
        let t0 = std::time::Instant::now();
        sum[0] = states.iter().map(|st| f64::from(net.forward(std::hint::black_box(st)))).sum();
        best[0] = best[0].min(t0.elapsed().as_secs_f64());
        let t0 = std::time::Instant::now();
        sum[1] = refs.chunks(8).flat_map(|c| net.forward_batch(std::hint::black_box(c))).map(f64::from).sum();
        best[1] = best[1].min(t0.elapsed().as_secs_f64());
    }
    assert_eq!(sum[0].to_bits(), sum[1].to_bits(), "a batch reads like lone forwards");
    println!(
        "bench-net: {path}, {} positions from {games} games; objects/position mean {mean:.1}, \
         p50 {}, p90 {}, max {}",
        states.len(),
        pct(0.5),
        pct(0.9),
        sorted.last().copied().unwrap_or(0),
    );
    println!(
        "  forward: {:.2} µs/position, {:.2} in eights (best of 7 passes, 1 thread); output sum {:.9}",
        best[0] * 1e6 / states.len().max(1) as f64,
        best[1] * 1e6 / states.len().max(1) as f64,
        sum[0],
    );
}

/// Which redeal a `+honest` run actually played (`server::honest::stats`):
/// silent when no profile asked for it.
fn report_honest() {
    let (redeals, fallbacks, off_pool) = crabomination::server::honest::stats();
    if redeals + fallbacks > 0 {
        eprintln!("honest redeal: {redeals} redeals, {fallbacks} fell back to the true deck, {off_pool} public cards off the pool");
    }
    let (redeals, fallbacks, pads, off) = crabomination::server::posterior::stats();
    if redeals + fallbacks > 0 {
        eprintln!(
            "posterior redeal: {redeals} opponents dealt, {fallbacks} fell back to the true deck, {pads} padded, {off} seen cards off the universe"
        );
    }
}

/// `--replay FILE`: a game record (`server::game_record`; the client keeps
/// one per game under `<config dir>/crabomination/games`) replayed and
/// listed line by line. `--at N` stops before line N and prints the board
/// instead; there `--dump OUT.json` writes the full state (a test fixture)
/// and `--ask PROFILE` asks a ladder profile what it would play for the
/// seat that acted at line N (`--seat S` when line N isn't an action;
/// `--seed N` pins its dice, so two builds can be timed on one search).
/// Nets as for a ladder run: `CRAB_NET` (default the champion) for a `net`
/// profile, `CRAB_POLICY_NET` for a `-menu-` one.
///
/// `--playout GAMES` plays every distinct move there, the pass included, and
/// no move at all (`(play on)`: the pilots just continue), to the end of the
/// game that many times (`action_gap::playout`), with the
/// scored `--pilot` (default `fra-fixes+pf:all`) on both seats and the same
/// shuffles for every move; `--only TEXT` keeps the moves whose line has it.
fn replay_record(argv: &[String], i: usize) -> Result<(), String> {
    use crabomination::server::game_record::{self, Line, Outcome};
    let path = argv.get(i + 1).ok_or("--replay needs a record file")?;
    let flag = |f: &str| argv.iter().position(|a| a == f).and_then(|j| argv.get(j + 1));
    let rec = game_record::load(std::path::Path::new(path))?;
    let at = flag("--at").map(|n| n.parse::<usize>().map_err(|e| format!("--at: {e}"))).transpose()?;
    let upto = at.unwrap_or(rec.lines.len()).min(rec.lines.len());
    println!("{path}: {} lines; players {:?}, human seats {:?}", rec.lines.len(), rec.players, rec.human_seats);
    let list = at.is_none();
    let state = game_record::replay(&rec, upto, |k, st, line| {
        if !list {
            return;
        }
        match line {
            Line::Action { seat, action, outcome, .. } => {
                let o = if *outcome == Outcome::Accepted { String::new() } else { format!("  [{outcome:?}]") };
                println!("{k:5}  T{} {:?}  seat {seat}: {}{o}", st.turn_number, st.step, game_record::describe(st, action));
            }
            Line::Search { seat, pick, arms } => {
                let value = |i: usize| arms[i].2.map_or("-".into(), |q| format!("{q:.3}"));
                let next = (0..arms.len())
                    .filter(|i| i != pick)
                    .max_by(|&a, &b| arms[a].2.unwrap_or(-1.0).total_cmp(&arms[b].2.unwrap_or(-1.0)))
                    .map_or(String::new(), |i| format!("; next {} {}", game_record::describe(st, &arms[i].0), value(i)));
                println!(
                    "{k:5}  -- seat {seat} searched {}: {} {}{next}",
                    arms.len(),
                    game_record::describe(st, &arms[*pick].0),
                    value(*pick)
                );
            }
            Line::Concede { seat, .. } => println!("{k:5}  seat {seat} conceded"),
            Line::Rewind { to, .. } => println!("{k:5}  -- taken back to before line {to}"),
            Line::Checkpoint { why, .. } => println!("{k:5}  -- checkpoint ({why})"),
            Line::Restored {} => println!("{k:5}  -- the server restarted"),
            Line::Seat { seat, flags } => {
                println!("{k:5}  -- seat {seat} is {} now", if flags.manual_mana { "its player's" } else { "a bot's" });
            }
            Line::Sits { seat, name, .. } => println!("{k:5}  -- {name} takes seat {seat}"),
            Line::Clocks { .. } => {}
            Line::Turn(p) => println!(
                "{k:5}  == turn {}, seat {} active; life {:?}, hands {:?}, libraries {:?}",
                p.turn, p.active, p.life, p.hand, p.library
            ),
        }
    })
    .map_err(|e| format!("replay failed: {e}"))?;
    if list {
        println!("replayed all {} lines; game over: {}", rec.lines.len(), state.is_game_over());
        return Ok(());
    }
    println!("before line {upto}: turn {} {:?}, seat {} active", state.turn_number, state.step, state.active_player_idx);
    for (seat, p) in state.players.iter().enumerate() {
        let hand: Vec<&str> = p.hand.iter().map(|c| c.definition.name).collect();
        println!("  seat {seat} {}: life {}, library {}, graveyard {}, hand {hand:?}", p.name, p.life, p.library.len(), p.graveyard.len());
        let board: Vec<String> = state
            .battlefield
            .iter()
            .filter(|c| c.controller == seat)
            .map(|c| {
                let pt = if c.definition.is_creature() { format!(" {}/{}", c.power(), c.toughness()) } else { String::new() };
                format!("{}{pt}{}", c.definition.name, if c.tapped { " (T)" } else { "" })
            })
            .collect();
        println!("    battlefield: {}", board.join(", "));
    }
    for item in state.stack.iter() {
        let mut t = format!("{item:?}");
        t.truncate(200);
        println!("  stack: {t}");
    }
    if let Some(d) = &state.pending_decision {
        let mut t = format!("{d:?}");
        t.truncate(300);
        println!("  pending: {t}");
    }
    let next = rec.lines.get(upto);
    if let Some(Line::Action { seat, action, outcome, .. }) = next {
        println!("line {upto}: seat {seat} played {} [{outcome:?}]", game_record::describe(&state, action));
    }
    if let Some(out) = flag("--dump") {
        let json = serde_json::to_string(&state).map_err(|e| e.to_string())?;
        std::fs::write(out, json).map_err(|e| format!("{out}: {e}"))?;
        println!("state written to {out}");
    }
    let asked = |what: &str| match (flag("--seat"), next) {
        (Some(s), _) => s.parse().map_err(|e| format!("--seat: {e}")),
        (None, Some(Line::Action { seat, .. })) => Ok(*seat),
        _ => Err(format!("{what}: line --at is not an action; name the seat with --seat")),
    };
    if let Some(games) = flag("--playout") {
        let games: u64 = games.parse().map_err(|e| format!("--playout: {e}"))?;
        let seat = asked("--playout")?;
        let profile = flag("--pilot").map_or("fra-fixes+pf:all", |p| p);
        let Some(Pilot::Scored(w)) = parse_profile(profile) else { return Err(format!("--pilot: {profile} is not a scored profile")) };
        let menu = crabomination::server::decision_menu::menu(&state, seat, &w).ok_or("--playout: nothing to decide there")?;
        let build = || Pilot::Scored(w).build();
        println!("playout: {games} games a move, {profile} on both seats, seat {seat}'s wins");
        for a in std::iter::once(None).chain(menu.moves.iter().map(Some)) {
            let name = a.map_or("(play on)".into(), |a| game_record::describe(&state, a));
            let control = matches!(a, None | Some(crabomination::game::GameAction::PassPriority));
            if !control && flag("--only").is_some_and(|t| !name.contains(t.as_str())) {
                continue;
            }
            let won: Option<f64> =
                (0..games).map(|k| crabomination::server::action_gap::playout(&state, seat, a, &build, 0x9147 + k, 60)).sum();
            match won {
                Some(won) => println!("  {:.4}  {name}", won / games as f64),
                None => println!("  refused  {name}"),
            }
        }
    }
    if let Some(profile) = flag("--ask") {
        let seat = asked("--ask")?;
        let pilot = parse_profile(profile).ok_or_else(|| format!("unknown profile {profile}"))?;
        if profile.contains("net") {
            use crabomination::server::net_eval::{SLOT_BEST, SLOT_CANDIDATE, load_slot};
            let net = std::env::var("CRAB_NET").unwrap_or_else(|_| "nets/champion.safetensors".into());
            load_slot(SLOT_BEST, std::path::Path::new(&net))?;
            if let Ok(pp) = std::env::var("CRAB_POLICY_NET") {
                load_slot(SLOT_CANDIDATE, std::path::Path::new(&pp))?;
            } else if profile.contains("-menu-") {
                return Err("a `-menu-` profile needs CRAB_POLICY_NET".into());
            }
        }
        let mut bot = pilot.build();
        let seed = flag("--seed").map(|n| n.parse().map_err(|e| format!("--seed: {e}"))).transpose()?;
        let _pin = seed.map(crabomination::server::mcts::PinnedStreams::install);
        let t0 = std::time::Instant::now();
        match bot.next_action(&state, seat) {
            Some(a) => println!(
                "{profile} for seat {seat}: {}  ({:.2} s)",
                game_record::describe(&state, &a),
                t0.elapsed().as_secs_f64()
            ),
            None => println!("{profile} for seat {seat}: nothing to do"),
        }
    }
    Ok(())
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    // `--probe "Card;Card"|@FILE|seated [--seeds 3] [--threads 3]`: which of a permanent's abilities a bot ever uses.
    if let Some(what) = argv.iter().position(|a| a == "--probe").and_then(|i| argv.get(i + 1)) {
        let number = |flag: &str, or: u64| {
            argv.iter().position(|a| a == flag).and_then(|i| argv.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(or)
        };
        let names: Vec<String> = match what.strip_prefix('@') {
            Some(path) => std::fs::read_to_string(path).expect("the file of names").lines().map(String::from).collect(),
            None if what == "seated" => {
                let decks = crabomination::pod::target_decks();
                crabomination::pod::probe::with_abilities(decks.iter().flat_map(|d| d.commanders.iter().chain(d.main)))
            }
            None => what.split(';').map(String::from).collect(),
        };
        return crabomination::pod::probe::report(&names, number("--seeds", 3), number("--threads", 3) as usize);
    }
    // `--belief-census <sos|fra|cube|pod4|...> [games] [samples]`: how close
    // each redeal's worlds come to the opponent's true hidden cards
    // (`server::posterior::census`), on games between scored bots.
    // `--census-decks rated|client` deals the sealed games' decks by another
    // builder than the bank's; `--census-decks held-out` seats pods of
    // precons the universe leaves out (`posterior::CensusDecks`).
    if let Some(i) = argv.iter().position(|a| a == "--belief-census") {
        use crabomination::table_selfplay::Mode;
        let mode = match argv.get(i + 1).map(String::as_str) {
            Some("sos") => Mode::SealedSos,
            Some("fra") => Mode::SealedFra,
            Some("cube") => Mode::Cube,
            Some(m) if m.starts_with("pod") => Mode::Pod(m[3..].parse().unwrap_or(4)),
            other => {
                eprintln!("error: --belief-census needs sos, fra, cube or pod<N>, got {other:?}");
                std::process::exit(2);
            }
        };
        let games = argv.get(i + 2).and_then(|g| g.parse().ok()).unwrap_or(20);
        let samples = argv.get(i + 3).and_then(|g| g.parse().ok()).unwrap_or(16);
        let seed = argv.iter().position(|a| a == "--seed").and_then(|j| argv.get(j + 1)).and_then(|s| s.parse().ok()).unwrap_or(43);
        use crabomination::server::posterior::CensusDecks;
        let decks = match argv.iter().position(|a| a == "--census-decks").map(|j| argv.get(j + 1)) {
            None => CensusDecks::Native,
            Some(d) => d.and_then(|d| CensusDecks::parse(d)).unwrap_or_else(|| {
                eprintln!("error: --census-decks needs native, rated, client or held-out, got {d:?}");
                std::process::exit(2);
            }),
        };
        // Games run on a 32 MB stack, as the ladder's workers do (debug
        // frames are large).
        let report = std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(move || crabomination::server::posterior::census(mode, games, seed, samples, decks))
            .expect("spawn the census")
            .join()
            .expect("the census panicked");
        print!("{report}");
        return;
    }
    if let Some(i) = argv.iter().position(|a| a == "--replay") {
        crabomination::game::set_prompt_text(false);
        let dir = argv.get(i + 1).map(std::path::Path::new).filter(|p| p.is_dir());
        let done = match dir {
            Some(dir) => replay_dir(dir),
            None => replay_record(&argv, i).map(|()| true),
        };
        match done {
            Ok(true) => return,
            Ok(false) => std::process::exit(1),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(2);
            }
        }
    }
    if let Some(i) = argv.iter().position(|a| a == "--bench-net") {
        let games = argv.get(i + 1).and_then(|g| g.parse().ok()).unwrap_or(40);
        bench_net(games);
        return;
    }
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}\ntry --help");
            std::process::exit(2);
        }
    };
    // No seat here renders a prompt; see `game::set_prompt_text`.
    crabomination::game::set_prompt_text(false);

    // Encoder ablation, mirroring selfplay_train's --ablate. A net
    // trained with a block ablated has *never-trained* (random-init)
    // weight columns for those features — gating it under the full
    // encoder feeds live features into random weights, which measures
    // garbage, not the ablation. The gate must encode exactly as the
    // training run did.
    // An empty or whitespace-only value means "no ablation", not "one
    // block whose name is the empty string". Scripts that gate a mix of
    // ablated and full nets set this to "" for the full ones, and
    // exiting on that would fail exactly half a paired sweep.
    if let Ok(spec) = std::env::var("CRAB_ABLATE") {
        let off: Vec<&str> =
            spec.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if let Err(e) = crabomination::server::encode::set_encode_ablation_off(&off) {
            eprintln!("CRAB_ABLATE: {e}");
            std::process::exit(2);
        }
        if !off.is_empty() {
            eprintln!("encoder ablation via CRAB_ABLATE: {} switched off", off.join(", "));
        }
    }

    // `--commander` is its own run: it plays pods, not archetype pairs, so
    // it exits before the two-player field is built.
    if args.commander {
        let threads = if args.threads > 0 {
            args.threads
        } else {
            std::thread::available_parallelism()
                .map(|n| n.get().saturating_sub(1).max(1))
                .unwrap_or(1)
        };
        let code = run_commander_pods(&args, threads);
        report_honest();
        std::process::exit(code);
    }

    if let Some(dir) = &args.corpus {
        let threads = if args.threads > 0 {
            args.threads
        } else {
            std::thread::available_parallelism().map(|n| n.get().saturating_sub(1).max(1)).unwrap_or(1)
        };
        match run_corpus(&args, std::path::Path::new(dir), threads) {
            Ok(replayed) => std::process::exit(i32::from(!replayed)),
            Err(e) => {
                eprintln!("error: --corpus {dir}: {e}");
                std::process::exit(2);
            }
        }
    }

    const CUBE_PAIRS: usize = 8;
    let field: Vec<Archetype> = match args.deck_set.as_str() {
        "fixed" => archetypes(),
        "cube" => cube_archetypes(args.seed, CUBE_PAIRS),
        "sos" => sos_archetypes(args.seed),
        "modern" => modern_archetypes(),
        "both" => {
            let mut f = archetypes();
            f.extend(cube_archetypes(args.seed, CUBE_PAIRS));
            f
        }
        "all" => {
            let mut f = archetypes();
            f.extend(cube_archetypes(args.seed, CUBE_PAIRS));
            f.extend(sos_archetypes(args.seed));
            f
        }
        // `CRAB_SEALED_DECKS=N` widens the field (default 12): a card a flag
        // is about can be absent from twelve seeded decks.
        "sealed" => sealed_archetypes(
            args.seed,
            std::env::var("CRAB_SEALED_DECKS").ok().and_then(|v| v.parse().ok()).unwrap_or(12),
        ),
        other => {
            eprintln!("unknown --decks {other}; expected fixed, cube, sos, modern, sealed, both or all");
            std::process::exit(2);
        }
    };
    // `CRAB_DUMP_FIELD=1`: print the field's card counts (`count<TAB>name`,
    // the `CRAB_HONEST_POP` format) and exit without playing.
    if std::env::var_os("CRAB_DUMP_FIELD").is_some() {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for a in &field {
            for f in &a.deck {
                *counts.entry(f().name.to_string()).or_insert(0) += 1;
            }
        }
        for (name, n) in counts {
            println!("{n}\t{name}");
        }
        std::process::exit(0);
    }
    if args.peer {
        let code = run_peer(&field, &args);
        report_honest();
        std::process::exit(code);
    }
    let threads = if args.threads > 0 {
        args.threads
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(1).max(1))
            .unwrap_or(1)
    };

    // `--vs`: one peer process per worker, each handed this build's argv so
    // it constructs the identical field, queue-free. Spawned before the
    // banner so a handshake failure costs nothing.
    let mut peers: Vec<Option<CrossGame>> = Vec::new();
    let mut children: Vec<std::process::Child> = Vec::new();
    if let Some(path) = &args.vs {
        match spawn_peers(path, threads, &field) {
            Ok((p, c)) => {
                peers = p;
                children = c;
            }
            Err(e) => {
                eprintln!("error: --vs {path}: {e}");
                std::process::exit(3);
            }
        }
    }

    println!(
        "ladder: {} (A{}) vs {} (B{}) — {} games x {} {} decks on {threads} threads, seed {}{}",
        args.a_name,
        if args.vs.is_some() { ", this build" } else { "" },
        args.b_name,
        if args.vs.is_some() { ", peer build" } else { "" },
        args.games,
        field.len(),
        args.deck_set,
        args.seed,
        if args.paired { " (paired)" } else { " (unpaired)" },
    );

    // The chunked job queue and its worker pool live in `run_jobs` so the
    // opt-in thread-determinism guard below can replay the identical workload
    // without a second, drifting copy of the loop.
    let started = std::time::Instant::now();
    let (cost, rows) = run_jobs(&field, &args, threads, false, &mut peers);
    // A fault is not a result: the two builds stopped agreeing about what an
    // action does, so every game after it — on any worker — is void.
    if let Some(f) = peers.iter().flatten().find_map(|c| c.fault.as_ref()) {
        eprintln!("\ncross-ladder fault: {f}");
        eprintln!(
            "The two builds' ENGINES disagree, not just their bots. \
             `--vs` gates a change to how the bot chooses; a change to how an \
             action resolves shows up here and has to be gated on traces and \
             the suite instead."
        );
        drop(peers);
        for c in &mut children {
            let _ = c.kill();
            let _ = c.wait();
        }
        std::process::exit(3);
    }
    const Z: f64 = 1.96;
    println!();
    println!(
        "{:<18} {:>6} {:>6} {:>6}  {:>8}  95% CI",
        "archetype", "A", "B", "n/d", "A win%"
    );
    println!("{}", "-".repeat(64));
    let (mut ta, mut tb, mut tu) = (0u32, 0u32, 0u32);
    for r in &rows {
        let decided = r.wins_a + r.wins_b;
        let (lo, hi) = wilson(r.wins_a, decided, Z);
        let pct = if decided == 0 {
            0.5
        } else {
            r.wins_a as f64 / decided as f64
        };
        println!(
            "{:<18} {:>6} {:>6} {:>6}  {:>7.1}%  [{:.1}%, {:.1}%]",
            r.name,
            r.wins_a,
            r.wins_b,
            r.undecided,
            100.0 * pct,
            100.0 * lo,
            100.0 * hi,
        );
        ta += r.wins_a;
        tb += r.wins_b;
        tu += r.undecided;
    }
    let decided = ta + tb;
    let (lo, hi) = wilson(ta, decided, Z);
    let pct = if decided == 0 {
        0.5
    } else {
        ta as f64 / decided as f64
    };
    println!("{}", "-".repeat(64));
    println!(
        "{:<18} {:>6} {:>6} {:>6}  {:>7.1}%  [{:.1}%, {:.1}%]",
        "TOTAL",
        ta,
        tb,
        tu,
        100.0 * pct,
        100.0 * lo,
        100.0 * hi,
    );
    println!();
    let wall = started.elapsed().as_secs_f64();
    println!("{decided} decided, {tu} undecided, in {wall:.1}s");
    if decided > 0 {
        println!(
            "the player who goes first won {} of them, {:.1}%",
            cost.first_wins,
            100.0 * cost.first_wins as f64 / f64::from(decided),
        );
    }
    // Say *why* whenever there is a why to say. The tally is kept on every
    // run — `SimCost::record` splits the three the moment a game ends — but
    // until now only `--bench` printed it, so a robustness sweep on
    // `--decks` reported a bare undecided count and the next question ("is
    // that a draw or a stuck game?") cost a rebuild to answer. A draw is a
    // rules outcome and needs no fix; a capped game was doing work; a stuck
    // one had no bot able to move at all.
    if tu > 0 {
        println!(
            "  undecided_by   cap {} / board {} / stuck {} / draw {}",
            cost.action_capped, cost.board_capped, cost.no_legal_move, cost.draws,
        );
    }

    if args.bench {
        // Wall-clock throughput of the simulator itself. Reported as
        // per-thread rates as well as aggregate: a change that only moves
        // the aggregate is a scaling change (contention, allocator), one
        // that moves the per-thread rate is a change to the game loop.
        let g = cost.games as f64;
        let stall_pct = 100.0 * cost.games.saturating_sub(decided as u64) as f64 / g.max(1.0);
        println!();
        println!("bench: {BENCH_PROFILE} mirror, {} decks, seed {}, {threads} threads, {} build",
            field.len(),
            args.seed,
            build_profile(),
        );
        println!("  games          {}", cost.games);
        println!("  wall_s         {wall:.2}");
        println!("  games_per_s    {:.2}", g / wall.max(1e-9));
        println!("  games_per_s_th {:.3}", g / wall.max(1e-9) / threads as f64);
        println!("  decisions      {}", cost.decisions);
        println!("  decisions_per_s {:.0}", cost.decisions as f64 / wall.max(1e-9));
        println!("  turns_per_game {:.2}", cost.turns as f64 / g.max(1.0));
        println!("  decisions_per_game {:.1}", cost.decisions as f64 / g.max(1.0));
        // Split by *why*: an action-capped game was still making moves and
        // ran out of budget, a BOARD-capped one doubled past the permanent
        // bound, a stuck one had no bot able to move at all, and a draw is a
        // rules outcome, not a stall. They want different fixes, so a moving
        // stall rate names its own top cause — and the board one wants no fix
        // at all, which is why it is not summed with the action cap.
        println!("  stalls         {tu} ({stall_pct:.2}%)");
        println!(
            "  stalls_by      cap {} / board {} / stuck {} / draw {}",
            cost.action_capped, cost.board_capped, cost.no_legal_move, cost.draws,
        );
        match peak_rss_mib() {
            Some(m) => println!("  peak_rss_mib   {m:.1}"),
            None => println!("  peak_rss_mib   n/a"),
        }
        // Build fingerprint — see `build_size_bytes`. Beside the host block
        // for the same reason: neither is a throughput number, and both are
        // what a moved absolute has to be checked against first.
        match build_size_bytes() {
            Some(b) => println!("  bin_bytes      {b}"),
            None => println!("  bin_bytes      n/a"),
        }
        // Host fingerprint — see `host_calib_ms`. Printed last so it never
        // sits between two numbers that get diffed.
        println!("  host_cpu       {}", host_cpu_model());
        println!("  host_calib_ms  {:.0}", host_calib_ms());
        // A self-mirror on a shared seed plays each pair twice with only
        // the seat labels swapped, so every pair MUST split. A sweep means
        // the two runs of one game diverged — a determinism bug, and one
        // this harness gets to catch for free on every bench run.
        if args.paired && args.a_name == args.b_name {
            let sweeps = rows
                .iter()
                .flat_map(|r| r.pairs.iter())
                .filter(|&&s| s != 0)
                .count();
            if sweeps == 0 {
                println!("  determinism    ok (all pairs split)");
            } else {
                println!("  determinism    FAIL — {sweeps} of the mirrored pairs did not split");
                std::process::exit(1);
            }
        }
    }

    // The paired estimate, when we played pairs. Same estimand as the
    // unpaired win rate above — printed next to it, not instead of it, so
    // a run that disagrees with the control is visible rather than hidden
    // behind the tighter number.
    let all_pairs: Vec<i8> = rows.iter().flat_map(|r| r.pairs.iter().copied()).collect();
    let paired = if args.paired { paired_stat(&all_pairs) } else { None };
    if let Some(p) = &paired {
        let sweeps_a = all_pairs.iter().filter(|&&s| s > 0).count();
        let sweeps_b = all_pairs.iter().filter(|&&s| s < 0).count();
        let splits = p.n - sweeps_a - sweeps_b;
        println!();
        println!(
            "paired: {} pairs — {sweeps_a} A-sweeps, {sweeps_b} B-sweeps, {splits} splits",
            p.n,
        );
        println!(
            "        A win% {:>5.1}%  [{:.1}%, {:.1}%]  (±{:.2} pts)",
            100.0 * p.p,
            100.0 * (p.p - Z * p.se),
            100.0 * (p.p + Z * p.se),
            100.0 * Z * p.se,
        );
        // What the pairing actually bought, measured rather than assumed:
        // Var(S) = 2p(1−p)(1+ρ), so the same precision from independent
        // games would have taken 1/(1+ρ) times as many.
        let factor = 1.0 + p.rho;
        if factor > 0.0 {
            println!(
                "        within-pair rho {:+.3} — variance x{:.2} vs independent games, \
                 i.e. these {} games carry the precision of {:.0}",
                p.rho,
                factor,
                2 * p.n,
                (2 * p.n) as f64 / factor,
            );
        } else {
            println!("        within-pair rho {:+.3}", p.rho);
        }
        let luck: Vec<f64> = rows.iter().flat_map(|r| r.pair_luck.iter().copied()).collect();
        if luck.len() == all_pairs.len() && !luck.is_empty() {
            report_aivat(&all_pairs, &luck);
        }
    }

    report_honest();

    // State the conclusion the interval actually supports, rather than
    // leaving a bare number to be read as whatever the reader hoped for.
    //
    // A bare "the interval clears 50%" is too eager: a result that barely
    // clears on one seed routinely lands astride 50% on the next, because
    // an interval that just excludes the null is by construction the kind
    // that fails to replicate about as often as not. So an edge under
    // MARGINAL is called out as needing more games rather than reported as
    // a finding — the failure mode this harness exists to prevent is
    // shipping a weight change on one lucky run.
    //
    // The verdict reads the *paired* interval when there is one: it
    // estimates the same quantity with less noise, so deferring to the
    // wider unpaired interval would throw away the precision the pairing
    // was played to get.
    const MARGINAL: f64 = 0.01;
    let (pct, lo, hi) = match &paired {
        Some(p) => (p.p, p.p - Z * p.se, p.p + Z * p.se),
        None => (pct, lo, hi),
    };
    let edge = (pct - 0.5).abs();
    let (leader, leader_name) = if pct > 0.5 {
        ("A", &args.a_name)
    } else {
        ("B", &args.b_name)
    };
    let verdict = if (lo > 0.5 || hi < 0.5) && edge < MARGINAL {
        format!(
            "marginal — {leader} ({leader_name}) leads by {:.1} points, but an edge this \
             small needs several times {decided} games before it can be trusted; \
             re-run with a different --seed to see whether it holds",
            100.0 * edge,
        )
    } else if lo > 0.5 {
        format!("A ({}) is stronger — the interval clears 50%", args.a_name)
    } else if hi < 0.5 {
        format!(
            "B ({}) is stronger — the interval is entirely below 50%",
            args.b_name
        )
    } else {
        format!(
            "inconclusive at {} games/archetype — the interval straddles 50%",
            args.games
        )
    };
    println!("verdict: {verdict}");
    if let Some(t) = crabomination::server::mcts::timing::latency_report() {
        println!("{t}");
    }
    if let Some(t) = crabomination::server::mcts::timing::report() {
        println!("{t}");
    }

    // Thread-scheduling determinism guard (opt-in via `CRAB_THREAD_CHECK`;
    // deliberately off the throughput path so it never perturbs a bench
    // reading — it doubles the run). A fixed `--seed` fully determines every
    // job, and the aggregate is a commutative sum over jobs, so the tallies
    // must not depend on how many workers pull them. Replay the identical
    // workload at a contrasting thread count and assert the order-independent
    // fingerprint matches. This is the cheap in-process form of the wide
    // seed x thread sweep: any per-process RNG or global mutable state
    // leaking across threads (the filter-21 class — `restart_game` drawing
    // from OS entropy) diverges the two counts here.
    // PERF (-54)/(-55): what the simulation's own pickers proposed and the
    // engine threw out. Off unless `CRAB_SIM_REJECTS` is set.
    if crabomination::server::bot::sim_rejects::level() > 0 {
        let s = crabomination::server::bot::sim_rejects::snapshot();
        let (calls, errs): (u64, u64) =
            s.iter().fold((0, 0), |(a, b), (c, e)| (a + c, b + e));
        println!(
            "  sim_rejects {errs}/{calls} ({:.2} %) — attack {}/{}, block {}/{}, other {}/{}",
            if calls == 0 { 0.0 } else { 100.0 * errs as f64 / calls as f64 },
            s[0].1, s[0].0, s[1].1, s[1].0, s[2].1, s[2].0,
        );
    }
    // What the attack search (PERF (-21), ~60 % of `cube`) decides. Off
    // unless `CRAB_ATTACK_CENSUS` is set.
    if crabomination::server::bot::attack_census::on() {
        let [calls, cands, greedy, none, hold, tied, empty, empty_greedy, chain_new, chain_won, chain_sims, chain_reuse, chain_empty, e_new, e_won, gate, gate_won, h1, h2, h3, h4, h5, h6, o1, o2, o3, o4, o5, o6, cw_g, cw_n, cw_h, mw_g, mw_n, mw_h, served] =
            crabomination::server::bot::attack_census::snapshot();
        let pct = |n: u64, d: u64| if d == 0 { 0.0 } else { 100.0 * n as f64 / d as f64 };
        println!(
            "  attack_census {calls} searched, {cands} candidates ({:.2}/search); won: greedy \
             {greedy} ({:.1} %), none {none} ({:.1} %), holdback {hold} ({:.1} %); {tied} \
             tied the winner; defender creatureless {empty} ({:.1} %), greedy won there \
             {empty_greedy}; chain proposed a new set {chain_new} ({:.1} %), won {chain_won} \
             ({:.1} %); chain sims {chain_sims} ({:.2}/search), start reused {chain_reuse}, \
             from empty greedy {chain_empty} (proposed {e_new}, won {e_won}; blocker gate covers \
             {gate}, chain won there {gate_won}); holdbacks by menu index won/offered \
             {h1}/{o1} {h2}/{o2} {h3}/{o3} {h4}/{o4} {h5}/{o5} {h6}+/{o6}+; chain won when the menu \
             alone picked greedy/nobody/holdback {cw_g}/{cw_n}/{cw_h} of {mw_g}/{mw_n}/{mw_h} chained searches; \
             chain candidates served from the menu {served}",
            if calls == 0 { 0.0 } else { cands as f64 / calls as f64 },
            pct(greedy, calls),
            pct(none, calls),
            pct(hold, calls),
            pct(empty, calls),
            pct(chain_new, calls),
            pct(chain_won, calls),
            if calls == 0 { 0.0 } else { chain_sims as f64 / calls as f64 },
        );
        let [ta, tp, ts, tw, ra, rp, rs, rw, sa, sp, aa, ap, twin, tinst, tmana, rwin, rinst, rmana, cs, cw] =
            crabomination::server::bot::response_census::snapshot();
        println!(
            "  response_census trick asks {ta} acts {tp} ({:.1} %) sims {ts} beat-rule {tw}; removal \
             asks {ra} acts {rp} ({:.1} %) sims {rs} beat-hold {rw}; stack asks {sa} acts {sp}; \
             ability asks {aa} acts {ap}; windows: trick {twin} (instant in hand {tinst} = {:.1} %, \
             untapped mana {tmana} = {:.1} %), removal {rwin} (instant {rinst} = {:.1} %, mana \
             {rmana} = {:.1} %); counter-sim sims {cs} beat-hold {cw}",
            pct(tp, ta),
            pct(rp, ra),
            pct(tinst, twin),
            pct(tmana, twin),
            pct(rinst, rwin),
            pct(rmana, rwin),
        );
        let [bcalls, bcands, bsims, bnew, bwon, breuse, bran, mg, mn, mo, wg, wn, wo, sg, sn, so, bserved] =
            crabomination::server::bot::block_census::snapshot();
        println!(
            "  block_census {bcalls} searched, {bcands} candidates ({:.2}/search); chain sims \
             {bsims} ({:.2}/search), proposed a new plan {bnew} ({:.1} %), won {bwon} ({:.1} %), \
             chain ran {bran} ({:.1} %), start reused {breuse} ({:.1} % of runs); chain won when \
             the menu alone picked greedy/nobody/other {wg}/{wn}/{wo} of {mg}/{mn}/{mo} chained \
             searches, sims there {sg}/{sn}/{so}; chain candidates served from the menu {bserved}",
            if bcalls == 0 { 0.0 } else { bcands as f64 / bcalls as f64 },
            if bcalls == 0 { 0.0 } else { bsims as f64 / bcalls as f64 },
            pct(bnew, bcalls),
            pct(bwon, bcalls),
            pct(bran, bcalls),
            pct(breuse, bran),
        );
    }
    // PERF candidate (Q): how much of a cast is paid before the cast can
    // still be rejected. Off unless `CRAB_CAST_CENSUS` is set.
    if crabomination::game::actions::cast_census::on() {
        let [calls, took, back, early] = crabomination::game::actions::cast_census::snapshot();
        let pct = |n: u64, d: u64| if d == 0 { 0.0 } else { 100.0 * n as f64 / d as f64 };
        println!(
            "  cast_census {calls} calls into cast_spell_with_convoke, {took} reached the \
             take-from-hand ({:.1} %), {back} put the card back ({:.1} % of the takes) — each \
             of those had already unshared PlayerData, the hand Vec and the card; {early} \
             rejected before the take ({:.1} % of calls), which is what a hoisted gate moves",
            pct(took, calls),
            pct(back, took),
            pct(early, calls),
        );
        let by_line = crabomination::game::actions::cast_census::by_line();
        // Over `back + early`: a hoisted branch keeps its row in this table
        // and moves from one counter to the other, so the denominator is
        // every rejection the body makes, not just the ones that pay.
        let rejections = back + early;
        let top: Vec<String> = by_line
            .iter()
            .take(12)
            .map(|(l, n)| format!("actions.rs:{l} {n} ({:.1} %)", pct(*n, rejections)))
            .collect();
        println!("  cast_census rejections by line: {}", top.join(", "));
    }
    if let Some(r) = crabomination::server::mcts::search_census::report() {
        println!("{r}");
    }
    if let Some(r) = crabomination::server::mcts::rollout_attack_census::report() {
        print!("{r}");
    }
    if let Some(r) = crabomination::server::net_eval::ensemble_census::report() {
        println!("{r}");
    }
    // Round 76: the modal / X holes as the scored main-phase pick sees them.
    // Off unless `CRAB_MENU_CENSUS` is set; `=2` adds the per-card tables.
    if crabomination::server::bot::menu_census::on() {
        use crabomination::server::bot::menu_census;
        let [picks, multi, modal_pick, modal_won, modal_alt, modal_sib, modal_pool, modal_cut, x_pick, x_won, x_better, x_margin, x_sims, x_loser, x_half, x_norw, mode_dec, mode_alt, x_sum, x_fin, unseen, unseen_better, unseen_margin, unseen_any, sl_picks, sl_pool, sl_priced, sl_beats, sl_margin, sl_r4, sl_r5, sl_r6, sl_lone, sl_noncast, sl_rejected, sl_tied, hold_fired, hold_next, trick_held, x0_skipped] =
            menu_census::snapshot();
        let pct = |n: u64, d: u64| if d == 0 { 0.0 } else { 100.0 * n as f64 / d as f64 };
        let per = |n: u64, d: u64| if d == 0 { 0.0 } else { n as f64 / d as f64 };
        println!(
            "  menu_census {picks} picks ({multi} with >= 2 finalists, {:.2}/game); modal: offered \
             {modal_pool} mode-candidates, {modal_cut} cut by the shortlist ({:.1} %), a modal \
             finalist on {modal_pick} picks ({:.1} %), won {modal_won} ({:.2}/game), \
             non-default mode {modal_alt} ({:.1} % of modal wins), sibling mode also a finalist \
             {modal_sib} ({:.1} %), an unseen mode on {unseen_any} wins ({unseen} modes), an unseen \
             mode scored higher on {unseen_better} ({:.1} % of modal wins; margin {:.0} units mean); \
             resolution-time mode decisions {mode_dec}, non-default {mode_alt} ({:.1} %); X: a \
             finalist on {x_pick} picks ({:.1} %, {x_fin} finalists), won {x_won} ({:.2}/game, mean \
             X {:.2}), a smaller X scored higher on {x_better} ({:.1} % of X wins; margin {:.0} \
             units mean; <= X/2 on {x_half}), a losing X finalist's smaller X beat the winner on \
             {x_loser}; {x_sims} alt sims, {x_norw} unrewritable shapes",
            per(picks, decided as u64),
            pct(modal_cut, modal_pool),
            pct(modal_pick, picks),
            per(modal_won, decided as u64),
            pct(modal_alt, modal_won),
            pct(modal_sib, modal_won),
            pct(unseen_better, modal_won),
            per(unseen_margin, unseen_better),
            pct(mode_alt, mode_dec),
            pct(x_pick, picks),
            per(x_won, decided as u64),
            per(x_sum, x_won),
            pct(x_better, x_won),
            per(x_margin, x_better),
        );
        println!(
            "  shortlist_census {sl_picks} picks ran past the shortlist ({:.1} % of picks, {:.2}/game; \
             pool {:.2} candidates mean), {sl_priced} cut candidates priced ({sl_rejected} rejected), a \
             cut candidate scored above the winner on {sl_beats} ({:.1} % of those picks, {:.2}/game; \
             margin {:.0} units mean); best cut at rank 4 / 5 / 6+ {sl_r4} / {sl_r5} / {sl_r6}; the \
             winner was a lone finalist on {sl_lone}, the better line a land or ability on {sl_noncast}; \
             first cut tied the third finalist's static score on {sl_tied} ({:.1} %)",
            pct(sl_picks, picks),
            per(sl_picks, decided as u64),
            per(sl_pool, sl_picks),
            pct(sl_beats, sl_picks),
            per(sl_beats, decided as u64),
            per(sl_margin, sl_beats),
            pct(sl_tied, sl_picks),
        );
        println!(
            "  holds_census the summon-sick hold passed the tick {hold_fired} times ({:.2}/game), \
             a runner-up above the baseline that improves this turn was on the menu on {hold_next} \
             ({:.1} %); the combat-only trick hold suppressed {trick_held} main-phase candidates \
             ({:.2}/game); the X=0 no-op skip suppressed {x0_skipped} ({:.2}/game)",
            per(hold_fired, decided as u64),
            pct(hold_next, hold_fired),
            per(trick_held, decided as u64),
            per(x0_skipped, decided as u64),
        );
        if menu_census::level() >= 2 {
            let mut cs: Vec<(&str, [u64; 2])> =
                menu_census::CUT_BY_CARD.lock().unwrap().iter().map(|(k, v)| (*k, *v)).collect();
            cs.sort_by_key(|(_, v)| std::cmp::Reverse(v[0]));
            for (name, [beats, margin]) in cs.into_iter().take(15) {
                println!("    cut_card {name}: beat the winner {beats} times (margin {:.0} units mean)", per(margin, beats));
            }
            let mut xs: Vec<(&str, [u64; 5])> =
                menu_census::X_BY_CARD.lock().unwrap().iter().map(|(k, v)| (*k, *v)).collect();
            xs.sort_by_key(|(_, v)| std::cmp::Reverse(v[0]));
            for (name, [wins, better, margin, x_sum, alt_sum]) in xs {
                println!(
                    "    x_card {name}: {wins} wins, mean X {:.2}; smaller X higher on {better} \
                     ({:.1} %; mean better X {:.2}, margin {:.0} units mean)",
                    per(x_sum, wins),
                    pct(better, wins),
                    per(alt_sum, better),
                    per(margin, better),
                );
            }
            let mut ms: Vec<(&str, [u64; 5])> =
                menu_census::MODAL_BY_CARD.lock().unwrap().iter().map(|(k, v)| (*k, *v)).collect();
            ms.sort_by_key(|(_, v)| std::cmp::Reverse(v[0]));
            for (name, [wins, nondefault, priced, better, margin]) in ms {
                println!(
                    "    modal_card {name}: {wins} wins, non-default {nondefault} ({:.1} %); unseen \
                     modes priced {priced}, higher on {better} ({:.1} % of wins, margin {:.0} units mean)",
                    pct(nondefault, wins),
                    pct(better, wins),
                    per(margin, better),
                );
            }
        }
    }
    // PERF (-88): how many state-based-action sweeps re-sweep a state the
    // previous sweep on the thread already saw. Off unless `CRAB_SBA_CENSUS`
    // is set.
    if crabomination::game::stack::sba_census::on() {
        let (sweeps, repeats, no_reach) = crabomination::game::stack::sba_census::snapshot();
        println!(
            "  sba_census {repeats}/{sweeps} repeats ({:.2} %), {no_reach} after no \
             &mut reach",
            if sweeps == 0 { 0.0 } else { 100.0 * repeats as f64 / sweeps as f64 },
        );
    }
    // PERF (-306): the packed board fold's hit rate, keyed on the zone's own
    // write counter. Needs `--features trig-census`; zero without it.
    #[cfg(feature = "trig-census")]
    {
        let (asks, hits) = crabomination::game::stack::sba_census::fold_snapshot();
        if asks > 0 {
            println!(
                "  sba_fold   {hits}/{asks} hits ({:.2} %)",
                100.0 * hits as f64 / asks as f64,
            );
        }
    }
    // Which call site the target enumerator's 3.6 % of `sealed` comes from —
    // see `game::effects::targeting::call_site_census`. Needs
    // `--features trig-census` and `CRAB_TARGET_SITE_CENSUS=1`.
    #[cfg(feature = "trig-census")]
    if crabomination::game::effects::call_site_census::on() {
        let sites = crabomination::game::effects::call_site_census::snapshot();
        let total: u64 = sites.iter().map(|(_, _, n)| *n).sum();
        println!("  target_sites {total} enumerations over {} sites", sites.len());
        for (file, line, n) in sites.iter().take(10) {
            println!(
                "    {n:>8}  ({:.1} %)  {}:{line}",
                if total == 0 { 0.0 } else { 100.0 * *n as f64 / total as f64 },
                file,
            );
        }
    }
    // What `available_mana`'s whole-board walk touches — see
    // `server::bot::mana_census`. Needs `--features trig-census` and
    // `CRAB_MANA_CENSUS=1`.
    #[cfg(feature = "trig-census")]
    if crabomination::server::bot::mana_census::on() {
        let n = crabomination::server::bot::mana_census::snapshot();
        let per = |i: usize| if n[0] == 0 { 0.0 } else { n[i] as f64 / n[0] as f64 };
        println!(
            "  mana_census {} calls, {:.1} walked/call, {:.2} controlled, {:.2} reach \
             granted_abilities_of, {:.2} carry a mana ability by DEFINITION, \
             {:.1} % with relax unreachable",
            n[0],
            per(1),
            per(2),
            per(3),
            per(4),
            if n[0] == 0 { 0.0 } else { 100.0 * n[5] as f64 / n[0] as f64 },
        );
    }
    // What a write-counter gate in front of `fire_combat_damage_triggers`'
    // opening fold would buy — see `game::combat::combat_census`. Needs
    // `--features trig-census` and `CRAB_COMBAT_CENSUS=1`.
    #[cfg(feature = "trig-census")]
    if crabomination::game::combat::combat_census::on() {
        let n = crabomination::game::combat::combat_census::snapshot();
        let pct = |i: usize| if n[0] == 0 { 0.0 } else { 100.0 * n[i] as f64 / n[0] as f64 };
        println!(
            "  combat_census {} calls, {:.1} walked/call, {:.1} % boards with NO attachment, \
             {:.1} % with none and no pairing, {:.1} % found any_attached, {:.1} % soulbond_pair, \
             {:.1} % a writes()-keyed fold would HIT, {:.1} % SKIPPED by the fold",
            n[0],
            if n[0] == 0 { 0.0 } else { n[1] as f64 / n[0] as f64 },
            pct(2),
            pct(3),
            pct(4),
            pct(5),
            pct(6),
            pct(7),
        );
    }
    // The gather memo's price, ahead of anyone building it — see
    // `game::gather_census`. Needs `--features trig-census` and
    // `CRAB_GATHER_CENSUS=1`.
    #[cfg(feature = "trig-census")]
    if crabomination::game::gather_census::on() {
        let (gathers, repeats, no_reach, st_bf, st_any, st_wrong, effects) =
            crabomination::game::gather_census::snapshot();
        let pct = |n: u64| if gathers == 0 { 0.0 } else { 100.0 * n as f64 / gathers as f64 };
        println!(
            "  gather_census {repeats}/{gathers} repeats ({:.2} %), {no_reach} after no \
             &mut reach ({:.2} %)",
            pct(repeats),
            pct(no_reach),
        );
        // The per-state key, which is the one a clone-carried memo would use.
        println!(
            "  gather_state  {st_bf} board unmoved ({:.2} %), {st_any} board+seats unmoved \
             ({:.2} %), {st_wrong} of those changed answer, {:.1} effects/gather",
            pct(st_bf),
            pct(st_any),
            if gathers == 0 { 0.0 } else { effects as f64 / gathers as f64 },
        );
    }
    // PERF (-138): how many affordance probes ever write the resolution-scratch
    // half of `GameState` — the population a `CowBox<ResolutionScratch>` would
    // serve. Off unless `CRAB_SCRATCH_CENSUS` is set.
    if crabomination::game::affordances::scratch_census::on() {
        let (probes, same_all, same_coll) =
            crabomination::game::affordances::scratch_census::snapshot();
        let pct = |n: u64| if probes == 0 { 0.0 } else { 100.0 * n as f64 / probes as f64 };
        println!(
            "  scratch_census {same_all}/{probes} probes never wrote the group \
             ({:.2} %), {same_coll} never wrote its collections ({:.2} %)",
            pct(same_all),
            pct(same_coll),
        );
    }
    // PERF (-115): what the trigger dispatcher's member list is worth — hit
    // rate, and the board it skips against the members it keeps. Off unless
    // `CRAB_TRIG_CENSUS` is set.
    #[cfg(feature = "trig-census")]
    if crabomination::zone::trig_census::on() {
        let [asks, hits, board, members, granted, grant_board, visits] =
            crabomination::zone::trig_census::snapshot();
        let base = board + grant_board;
        println!(
            "  trig_census {hits}/{asks} hits ({:.2} %), {granted} grant-live \
             (board/dispatch {:.2}); board/ask {:.2}, members/hit {:.2}; \
             visits {visits}/{base} ({:.2} % of the walk left)",
            if asks == 0 { 0.0 } else { 100.0 * hits as f64 / asks as f64 },
            if granted == 0 { 0.0 } else { grant_board as f64 / granted as f64 },
            if asks == 0 { 0.0 } else { board as f64 / asks as f64 },
            if hits == 0 { 0.0 } else { members as f64 / hits as f64 },
            if base == 0 { 0.0 } else { 100.0 * visits as f64 / base as f64 },
        );
        // PERF (-120): which gate made each grant-live dispatch, and what the
        // event-kind filter the other three lack would have left.
        let [reason, reason_visits, filtered, filtered_visits] =
            crabomination::zone::trig_census::reason_snapshot();
        let names = crabomination::zone::trig_census::REASON_NAMES;
        for i in 0..16 {
            if reason[i] == 0 && filtered[i] == 0 {
                continue;
            }
            println!(
                "  trig_reason {:<18} {:>8} dispatches / {:>9} visits   filtered {:>8} / {:>9}",
                names[i], reason[i], reason_visits[i], filtered[i], filtered_visits[i],
            );
        }
        // PERF (-122): the activated-grant walk against the board-wide mask
        // that would replace it.
        let [scans, grant_scans, mask_evals, walk_evals] =
            crabomination::zone::grant_census::snapshot();
        println!(
            "  grant_census {grant_scans}/{scans} scans carry an EachPermanent grant; \
             mask would evaluate {mask_evals}, the walk evaluates {walk_evals} \
             ({:.2}x)",
            if walk_evals == 0 { 0.0 } else { mask_evals as f64 / walk_evals as f64 },
        );
        // PERF (-126): the requirement walker's recursion, by child shape.
        let [rcalls, comb, children, leaf_children, nested_children] =
            crabomination::zone::req_census::snapshot();
        println!(
            "  req_census {rcalls} calls, {comb} combinator arms making {children} \
             recursive calls: {leaf_children} to a leaf, {nested_children} to another \
             combinator ({:.1} % nested)",
            if children == 0 { 0.0 } else { 100.0 * nested_children as f64 / children as f64 },
        );
        // PERF (-129): which factor of (pairs x batch) the dispatcher's
        // innermost loop multiplies, and the share of it a pair no event in
        // the batch can match contributes.
        let [disp, batch, kinds, pairs, dead_pairs, calls, dead_calls] =
            crabomination::zone::ems_census::snapshot();
        println!(
            "  ems_census {disp} dispatches x {:.2} events x {:.2} pairs = {calls} calls; \
             dead {dead_pairs}/{pairs} pairs ({:.2} %) / {dead_calls} calls ({:.2} %); \
             distinct kinds/dispatch {:.2}",
            if disp == 0 { 0.0 } else { batch as f64 / disp as f64 },
            if disp == 0 { 0.0 } else { pairs as f64 / disp as f64 },
            if pairs == 0 { 0.0 } else { 100.0 * dead_pairs as f64 / pairs as f64 },
            if calls == 0 { 0.0 } else { 100.0 * dead_calls as f64 / calls as f64 },
            if disp == 0 { 0.0 } else { kinds as f64 / disp as f64 },
        );
    }
    // PERF (-51)(b): what the simulator's payments cost when they fail, split
    // by *why*. Off unless `CRAB_PAY_FAILS` is set.
    if crabomination::game::pay_census::level() > 0 {
        let (attempts, fails) = crabomination::game::pay_census::snapshot();
        let total: u64 = fails.iter().sum();
        let by: Vec<String> = crabomination::game::pay_census::CLASSES
            .iter()
            .zip(fails.iter())
            .filter(|(_, n)| **n > 0)
            .map(|(c, n)| format!("{c} {n}"))
            .collect();
        let t = crabomination::game::pay_census::tap_snapshot();
        println!(
            "  pay_taps {} auto-tap calls — {} returned early ({:.1} %), {} source tables built, {} sources tapped",
            t[0],
            t[1],
            if t[0] == 0 { 0.0 } else { 100.0 * t[1] as f64 / t[0] as f64 },
            t[2],
            t[3],
        );
        let ex = crabomination::game::pay_census::expensive_snapshot();
        println!(
            "  pay_fails_costly {} of {total} failures had built a source table ({:.1} %), {} tables",
            ex[0],
            if total == 0 { 0.0 } else { 100.0 * ex[0] as f64 / total as f64 },
            ex[1],
        );
        let (probe, committed) = crabomination::game::pay_census::origin_snapshot();
        let b = crabomination::game::pay_census::budget_snapshot();
        println!(
            "  pay_budget {} calls — widened {} ({:.1} %): relax {}, opaque {}, land-type {}",
            b[0],
            b[1] + b[2] + b[3],
            if b[0] == 0 { 0.0 } else { 100.0 * (b[1] + b[2] + b[3]) as f64 / b[0] as f64 },
            b[1], b[2], b[3],
        );
        println!(
            "  pay_fails {total}/{attempts} ({:.2} %) — {} | probe {probe}, committed {committed}",
            if attempts == 0 { 0.0 } else { 100.0 * total as f64 / attempts as f64 },
            if by.is_empty() { "none".to_string() } else { by.join(", ") },
        );
    }
    // The peers were spawned one per worker, so a replay at a different
    // thread count has no peer for the extra worker and would hang. The
    // guard is about this process's own scheduling anyway.
    if std::env::var_os("CRAB_THREAD_CHECK").is_some() && args.vs.is_none() {
        let alt = if threads <= 1 { 2 } else { 1 };
        let (alt_cost, alt_rows) = run_jobs(&field, &args, alt, true, &mut []);
        if outcomes_match((&cost, &rows), (&alt_cost, &alt_rows)) {
            println!("  thread_determinism ok ({threads} vs {alt} threads identical)");
        } else {
            println!(
                "  thread_determinism FAIL — {threads}-thread and {alt}-thread runs diverge \
                 (seed {}, {} decks)",
                args.seed,
                field.len(),
            );
            std::process::exit(1);
        }
    }

    // Peers exit on the `Done` their worker sent; reap them so a non-zero
    // status (a fault this side did not see first) is not lost.
    drop(peers);
    for (w, c) in children.iter_mut().enumerate() {
        match c.wait() {
            Ok(st) if st.success() => {}
            Ok(st) => eprintln!("note: peer {w} exited {st}"),
            Err(e) => eprintln!("note: peer {w}: {e}"),
        }
    }
}

// The paired-statistics tests that used to live here moved to
// `crabomination::recommend` with `paired_stat` and `wilson` themselves, when
// a second binary (`deck_duel`, since retired) needed the same estimator.

/// Which cards of each seated deck the run never played.
///
/// The pod smoke test answers "did the format survive"; this answers "did the
/// deck". A card the bot never casts, plays or activates across thousands of
/// games is not covered by that run whatever its outcome column says — its
/// cost may be unpayable, its action may never be offered, or the deck may
/// simply never reach it. The census keys off *accepted* actions, so a card
/// listed here was never successfully acted on by any seat.
///
/// Lands and spells are separated because they fail differently: an unplayed
/// land is almost always a real gap (the bot plays a land a turn), an unplayed
/// expensive spell is often just curve.
fn report_card_census(
    field: &[crabomination::pod::PodDeck],
    census: &crabomination::recommend::ActionCensus,
) {
    let counts = census.card_counts();
    println!("  card census: {} distinct cards played", counts.len());
    // What a run spent its actions on: a capped game replayed with
    // `--first N --games 1 --card-census` names its loop here.
    for (line, n) in census.top_actions(5).into_iter().chain(census.top_actions(40).into_iter().filter(|(l, _)| !l.ends_with("PassPriority")).take(3)) {
        println!("    top action {n:>7}  {line}");
    }
    // `CRAB_CENSUS_ACTION=CastMutate` — every action line naming it, for a
    // check that a new bot path is actually taken.
    if let Ok(want) = std::env::var("CRAB_CENSUS_ACTION") {
        for (line, n) in census.top_actions(usize::MAX).into_iter().filter(|(l, _)| l.contains(want.as_str())) {
            println!("    action     {n:>7}  {line}");
        }
    }
    for d in field {
        let mut never: Vec<(&str, bool)> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for f in d.commanders.iter().chain(d.main.iter()) {
            let def = f();
            if !seen.insert(def.name) {
                continue;
            }
            if !counts.contains_key(def.name) {
                never.push((def.name, def.card_types.contains(&crabomination::card::CardType::Land)));
            }
        }
        let lands = never.iter().filter(|(_, l)| *l).count();
        println!(
            "  {:<28} unplayed {:>3} ({} land / {} spell)",
            d.name,
            never.len(),
            lands,
            never.len() - lands,
        );
        for (name, is_land) in &never {
            println!("      {} {name}", if *is_land { "land " } else { "spell" });
        }
        // A played card's printed abilities no seat ever activated — a
        // dead ability is a card the census above calls covered. Mana
        // abilities are paid through auto-tap, not taken as actions.
        let abilities = census.ability_counts();
        let mut seen = std::collections::BTreeSet::new();
        for f in d.commanders.iter().chain(d.main.iter()) {
            let def = f();
            if !seen.insert(def.name) || !counts.contains_key(def.name) {
                continue;
            }
            let dead = |loyalty: bool, i: usize| !abilities.contains_key(&(def.name.to_string(), loyalty, i));
            for (i, ab) in def.activated_abilities.iter().enumerate() {
                if !crabomination::game::actions::is_mana_ability_public(&ab.effect) && dead(false, i) {
                    let label = crabomination::server::view::ability_effect_label(&ab.effect);
                    println!("      never activated: {} #{i} [{label}]", def.name);
                }
            }
            for (i, ab) in def.loyalty_abilities.iter().enumerate() {
                if dead(true, i) {
                    let label = crabomination::server::view::ability_effect_label(&ab.effect);
                    println!("      never activated: {} loyalty #{i} [{label}]", def.name);
                }
            }
            // A played card none of whose printed triggers ever reached the
            // stack: a kind/scope pair no dispatcher reads is a dead ability.
            if !def.triggered_abilities.is_empty() && !census.trigger_counts().contains_key(def.name) {
                let events: Vec<String> =
                    def.triggered_abilities.iter().map(|t| format!("{:?}/{:?}", t.event.kind, t.event.scope)).collect();
                println!("      never triggered: {} [{}]", def.name, events.join(", "));
            } else if def.triggered_abilities.len() > 1 {
                // One live trigger hides a dead sibling from the line above.
                let idx = census.trigger_index_counts();
                for (i, t) in def.triggered_abilities.iter().enumerate() {
                    // "Enters or attacks" twins share an effect, and the tally
                    // credits the first: the second is unreadable, not dead.
                    let twin = def.triggered_abilities[..i].iter().any(|u| u.effect == t.effect);
                    if !twin && !idx.contains_key(&(def.name.to_string(), i)) {
                        println!("      trigger never fired: {} #{i} [{:?}/{:?}]", def.name, t.event.kind, t.event.scope);
                    }
                }
            }
        }
    }
}
