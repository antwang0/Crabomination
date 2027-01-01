//! The games the deck odds model (`crabomination::deck_odds`) is fitted to:
//! the default bot plays every seat, and a line says which deck won.
//!
//! ```text
//! deck_odds_games --kind pod|duel --games 20000 --seed 1 --out DIR
//! ```
//!
//! (`--upgraded 60`: that many percent of the decks after some upgrades, below)
//! writes `DIR/cards.tsv` (name, land or not, descriptor tokens) and appends to
//! `DIR/<kind>-<seed>.tsv`: what was played, the winning seat, and per seat the
//! deck: its commanders, the other cards (`row*copies`) and its
//! [`deck_odds::dense`] numbers. `scripts/deck_odds_fit.py` reads both. Memory
//! grows with the games, about 2 MB for one of four: play them 1,500 at a time.
//!
//! The decks: stock Commander decks, as they are and with some of the cards and
//! lands changed (what somebody brings is seldom a tuned list); for duels cube
//! and college decks as they are dealt, Sealed and drafted ones, and sixty
//! cards of one to three colors with up to four of each.
//!
//! ```text
//! deck_odds_games --kind pod|duel --upgrades 8 --games 4000 --seed 1
//! ```
//!
//! plays such decks against the same after that many
//! [`crabomination::deck_upgrade`]s, and writes nothing: it says how many games
//! the upgraded ones won, and how many the model gave them.
//!
//! ```text
//! deck_odds_games --around 3 --games 400 --seed 1
//! deck_odds_games --around 3 --show "Krenko, Mob Boss"
//! ```
//!
//! does as much for the decks of [`crabomination::deck_around`] at that bracket:
//! each is around a commander of a stock deck, and meets three stock decks in
//! the same pods that the stock one does. `--show` prints one instead, and
//! `--claims` only says what the model gives them, which takes no games.

use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use crabomination::card::CardType;
use crabomination::cube::{CardFactory, card_def, cube_deck, random_color_pair};
use crabomination::deck_around::{self, Game, Wish};
use crabomination::deck_odds;
use crabomination::deck_upgrade::best_upgrade;
use crabomination::draft::{DraftPod, DraftPool, PickAction, basic_land_factory, bot_pick};
use crabomination::format::{CardPool, CommanderKind};
use crabomination::fra_mode::SealedSet;
use crabomination::fxhash::HashMap;
use crabomination::mana::{Color, ColorSet};
use crabomination::pod::{SeatDeck, build_pod_template_from, play_one_pod_game, target_decks};
use crabomination::recommend::{Pilot, simulate_match_games_piloted};
use crabomination::selfplay::{draft_deck_build, heuristic_sealed_build_v3, rated_sealed_build, sealed_pool_of};
use crabomination::sos_mode::{random_college, sos_deck};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};

#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

struct Deck {
    commanders: Vec<CardFactory>,
    main: Vec<CardFactory>,
}

/// Every card, and what may go into a deck of these colors.
struct Cards {
    row: HashMap<&'static str, usize>,
    all: Vec<CardFactory>,
    /// Spells and lands a deck may have, with their color identity; `staple`:
    /// some stock decks run it.
    spells: Vec<(CardFactory, u8, bool)>,
    lands: Vec<(CardFactory, u8)>,
}

fn mask(colors: ColorSet) -> u8 {
    colors.iter().fold(0, |m, c| m | 1 << c as u8)
}

impl Cards {
    fn new() -> Self {
        let mut row = HashMap::default();
        let mut all = Vec::new();
        for f in crabomination::catalog::all_known_factories() {
            row.entry(card_def(f).name).or_insert_with(|| {
                all.push(f);
                all.len() - 1
            });
        }
        let mut used: HashMap<&str, u32> = HashMap::default();
        for d in target_decks() {
            for f in d.commanders.iter().chain(d.main) {
                *used.entry(card_def(*f).name).or_default() += 1;
            }
        }
        let (mut spells, mut lands) = (Vec::new(), Vec::new());
        for &f in &all {
            let def = card_def(f);
            let playable = def.card_types.iter().all(|t| {
                matches!(
                    t,
                    CardType::Creature
                        | CardType::Instant
                        | CardType::Sorcery
                        | CardType::Artifact
                        | CardType::Enchantment
                        | CardType::Planeswalker
                        | CardType::Land
                )
            });
            let Some(&times) = used.get(def.name) else { continue };
            if !playable || def.is_basic() {
                continue;
            }
            let id = mask(crabomination::color_identity::color_identity(def));
            if def.is_land() { lands.push((f, id)) } else { spells.push((f, id, times >= 20)) }
        }
        Self { row, all, spells, lands }
    }

    fn spell(&self, colors: u8, rng: &mut StdRng) -> CardFactory {
        let staple = rng.random_range(0..10) < 6;
        loop {
            let (f, id, used) = self.spells[rng.random_range(0..self.spells.len())];
            let mv = card_def(f).cost.cmc();
            let odds = [100, 100, 100, 90, 70, 45, 30, 15][mv.min(7) as usize];
            if id & !colors == 0 && used >= staple && rng.random_range(0..100) < odds {
                return f;
            }
        }
    }

    fn text(&self, deck: &Deck) -> String {
        let row = |f: &CardFactory| self.row[card_def(*f).name];
        let list = |cards: &[CardFactory]| {
            let mut n: std::collections::BTreeMap<usize, u32> = Default::default();
            for f in cards {
                *n.entry(row(f)).or_default() += 1;
            }
            n.iter().map(|(r, n)| if *n == 1 { r.to_string() } else { format!("{r}*{n}") }).collect::<Vec<_>>().join(",")
        };
        let defs = |cards: &[CardFactory]| cards.iter().map(|f| card_def(*f)).collect::<Vec<_>>();
        let dense = deck_odds::dense(&defs(&deck.commanders), &defs(&deck.main));
        let dense: Vec<String> = dense.iter().map(|v| format!("{v:.4}")).collect();
        format!("{}|{}|{}", list(&deck.commanders), list(&deck.main), dense.join(","))
    }
}

fn basics(colors: u8, n: usize, rng: &mut StdRng) -> Vec<CardFactory> {
    let mut of: Vec<Color> = Color::ALL.into_iter().filter(|c| colors >> *c as u8 & 1 == 1).collect();
    of.shuffle(rng);
    (0..n)
        .map(|i| if of.is_empty() { crabomination::catalog::wastes as CardFactory } else { basic_land_factory(of[i % of.len()]) })
        .collect()
}

/// A stock deck, or one with some of it changed.
fn commander_deck(cards: &Cards, stock: &[crabomination::pod::PodDeck], rng: &mut StdRng) -> Deck {
    let d = stock[rng.random_range(0..stock.len())];
    let mut deck = Deck { commanders: d.commanders.to_vec(), main: d.main.to_vec() };
    if rng.random_range(0..100) < 55 {
        return deck;
    }
    let colors = deck.commanders.iter().fold(0, |m, f| m | mask(crabomination::color_identity::color_identity(card_def(*f))));
    let mut names: std::collections::HashSet<&str> = deck.main.iter().map(|f| card_def(*f).name).collect();
    let mut at: Vec<usize> = (0..deck.main.len()).collect();
    at.shuffle(rng);
    let mut swaps = rng.random_range(4..60usize);
    // Fewer lands or more of them, now and then far too few or many: next to
    // none, or next to nothing else.
    let mut lands: i32 = match rng.random_range(0..100) {
        0..45 => 0,
        45..90 => rng.random_range(-14..=12),
        _ => rng.random_range(-38..=62),
    };
    for i in at {
        let land = card_def(deck.main[i]).is_land();
        if land && lands < 0 || !land && lands <= 0 && swaps > 0 {
            let f = cards.spell(colors, rng);
            if names.insert(card_def(f).name) {
                deck.main[i] = f;
                if land { lands += 1 } else { swaps -= 1 }
            }
        } else if !land && lands > 0 {
            deck.main[i] = basics(colors, 1, rng)[0];
            lands -= 1;
        }
    }
    deck
}

/// Sixty cards of one to three colors.
fn constructed(cards: &Cards, rng: &mut StdRng) -> Deck {
    let mut five = Color::ALL;
    five.shuffle(rng);
    let n = [1, 1, 1, 2, 2, 2, 2, 2, 3, 3][rng.random_range(0..10)];
    let colors = five[..n].iter().fold(0u8, |m, c| m | 1 << *c as u8);
    let lands = match rng.random_range(0..100) {
        0..80 => rng.random_range(19..=27),
        80..93 => rng.random_range(12..34),
        _ => rng.random_range(0..=60),
    };
    let mut main: Vec<CardFactory> = Vec::new();
    while main.len() < 60 - lands {
        let f = cards.spell(colors, rng);
        if main.iter().any(|g| card_def(*g).name == card_def(f).name) {
            continue;
        }
        let copies = [4, 4, 4, 4, 4, 4, 3, 3, 2, 1][rng.random_range(0..10)];
        main.extend(std::iter::repeat_n(f, copies.min(60 - lands - main.len())));
    }
    let mut special = if n == 1 { 0 } else { rng.random_range(0..=16usize) };
    for _ in 0..4000 {
        let (f, id) = cards.lands[rng.random_range(0..cards.lands.len())];
        if special == 0 || main.len() >= 60 {
            break;
        }
        if id & !colors == 0 && (id & colors).count_ones() >= 2 && !main.iter().any(|g| card_def(*g).name == card_def(f).name) {
            let copies = special.min(4).min(60 - main.len());
            main.extend(std::iter::repeat_n(f, copies));
            special -= copies;
        }
    }
    main.extend(basics(colors, 60 - main.len(), rng));
    Deck { commanders: vec![], main }
}

/// Every deck of a draft that bots make.
fn drafted(pool: DraftPool, rng: &mut StdRng) -> Vec<Deck> {
    let mut pod = DraftPod::new(pool);
    loop {
        let Some(i) = bot_pick(pod.pack(0), &pod.picks[0]) else { break };
        if !pod.advance(0, PickAction::Take(i)) {
            break;
        }
    }
    pod.picks.iter().map(|picks| Deck { commanders: vec![], main: draft_deck_build(picks, rng.random()).deck() }).collect()
}

/// The two decks of a duel, and where they are from.
fn duel(cards: &Cards, rng: &mut StdRng, drafts: &mut Vec<(&'static str, Deck, Deck)>) -> (&'static str, Deck, Deck) {
    let of = |main| Deck { commanders: vec![], main };
    let sealed = |set, rng: &mut StdRng| {
        let pool = sealed_pool_of(set, rng.random(), 6);
        let seed = rng.random();
        of(if rng.random_range(0..2) == 0 { heuristic_sealed_build_v3(&pool, seed) } else { rated_sealed_build(&pool, 8, seed) })
    };
    match rng.random_range(0..100) {
        0..45 => ("modern", constructed(cards, rng), constructed(cards, rng)),
        45..65 => ("cube", of(cube_deck(random_color_pair(rng), rng)), of(cube_deck(random_color_pair(rng), rng))),
        65..70 => ("college", of(sos_deck(random_college(rng), rng)), of(sos_deck(random_college(rng), rng))),
        70..80 => ("sealed-sos", sealed(SealedSet::Sos, rng), sealed(SealedSet::Sos, rng)),
        80..90 => ("sealed-fra", sealed(SealedSet::Fra, rng), sealed(SealedSet::Fra, rng)),
        _ => {
            if drafts.is_empty() {
                let (kind, pool) = if rng.random_range(0..3) == 0 { ("draft-sos", DraftPool::Sos) } else { ("draft-cube", DraftPool::Cube) };
                let mut decks = drafted(pool, rng);
                while let (Some(a), Some(b)) = (decks.pop(), decks.pop()) {
                    drafts.push((kind, a, b));
                }
            }
            drafts.pop().expect("a draft has eight decks")
        }
    }
}

/// `deck` after so many upgrades, or as many as there are.
fn upgraded(cards: &Cards, deck: &Deck, times: u32) -> Deck {
    let leads = if deck.commanders.is_empty() { &deck.main } else { &deck.commanders };
    let spells = leads.iter().filter(|make| !card_def(**make).is_land());
    let colors = spells.fold(0, |all, make| all | mask(crabomination::color_identity::color_identity(card_def(*make))));
    let offered: Vec<CardFactory> = cards.spells.iter().filter(|(_, id, _)| id & !colors == 0).map(|(make, ..)| *make).collect();
    let mut deck = Deck { commanders: deck.commanders.clone(), main: deck.main.clone() };
    let most = if deck.commanders.is_empty() { 4 } else { 1 };
    for _ in 0..times {
        let has = |make: CardFactory| {
            let named = |other: &&CardFactory| card_def(**other).name == card_def(make).name;
            deck.commanders.iter().chain(&deck.main).filter(named).count()
        };
        let room = |make| most - has(make).min(most);
        let Some(up) = best_upgrade(&deck.commanders, &deck.main, &offered, room, |_| true) else { break };
        let mut left = up.copies;
        for make in &mut deck.main {
            if left > 0 && card_def(*make).name == card_def(up.out).name {
                (*make, left) = (up.into, left - 1);
            }
        }
    }
    deck
}

/// Whether `ours`, in one of the seats, won against `others`.
fn pod_won(ours: &Deck, others: &[Deck], seat: usize, seed: u64) -> Option<bool> {
    let mut decks: Vec<&Deck> = others.iter().collect();
    decks.insert(seat, ours);
    let seated: Vec<SeatDeck<'_>> = decks.iter().map(|d| SeatDeck { commanders: &d.commanders, main: &d.main }).collect();
    let game = play_one_pod_game(&build_pod_template_from(&seated), &vec![Pilot::default(); decks.len()], 4000, seed);
    game.winner.map(|winner| winner == seat)
}

/// The deck around `make` at `bracket`.
fn around(make: CardFactory, bracket: u8, luck: u64) -> Result<Deck, String> {
    let game = Game::Command(CommanderKind::Commander, bracket);
    let made = deck_around::build(Wish { around: make, game, beyond: true, luck })?;
    Ok(Deck { commanders: made.commanders, main: made.main })
}

/// Print the deck around a card: for `pool` if there is one, else a commander's.
fn show(name: &str, bracket: u8, pool: Option<String>, luck: u64) {
    let make = crabomination::catalog::factory_by_name(name).expect("--show the name of a card");
    let game = match pool {
        Some(pool) => Game::Sixty(CardPool::named(&pool).expect("--pool Modern")),
        None => Game::Command(CommanderKind::Commander, bracket),
    };
    let made = match deck_around::build(Wish { around: make, game, beyond: true, luck }) {
        Ok(made) => made,
        Err(why) => return println!("{why}"),
    };
    println!("{name}, led by {:?}: {:?}", made.commanders.iter().map(|f| card_def(*f).name).collect::<Vec<_>>(), deck_around::made_of(&made));
    let mut counts: Vec<(u32, &str, usize)> = Vec::new();
    for def in made.main.iter().map(|f| card_def(*f)) {
        let mana = if def.is_land() { 99 } else { def.cost.cmc() };
        match counts.iter_mut().find(|(_, name, _)| *name == def.name) {
            Some((.., n)) => *n += 1,
            None => counts.push((mana, def.name, 1)),
        }
    }
    counts.sort_unstable();
    println!("{}", counts.iter().map(|(_, name, n)| if *n == 1 { name.to_string() } else { format!("{n} {name}") }).collect::<Vec<_>>().join(", "));
}

fn pod_deck_score(deck: &Deck) -> f32 {
    let defs = |cards: &[CardFactory]| cards.iter().map(|f| card_def(*f)).collect::<Vec<_>>();
    deck_odds::pod_score(defs(&deck.commanders), defs(&deck.main))
}

/// The decks that are built around the stock decks' commanders, in their seats: how often
/// each of the two wins, unless only the model's `claims` are wanted.
fn try_around(cards: &Cards, stock: &[crabomination::pod::PodDeck], bracket: u8, (games, claims): (u32, bool), seed: u64, threads: u32) {
    let next = AtomicU32::new(0);
    // Games, those won by the stock deck and the one built, and the wins each was given.
    let sum = Mutex::new([0f64; 5]);
    let play = || {
        loop {
            let game = next.fetch_add(1, Ordering::Relaxed);
            if game >= games {
                break;
            }
            let own = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(game).wrapping_mul(0xD1B5_4A32_D192_ED03);
            let mut rng = StdRng::seed_from_u64(own);
            let d = stock[rng.random_range(0..stock.len())];
            let was = Deck { commanders: d.commanders.to_vec(), main: d.main.to_vec() };
            let Ok(ours) = around(d.commanders[0], bracket, 0) else { continue };
            let others: Vec<Deck> = (0..3).map(|_| commander_deck(cards, stock, &mut rng)).collect();
            let (seat, played) = (rng.random_range(0..4usize), rng.random());
            let table: Vec<f32> = others.iter().map(pod_deck_score).collect();
            let given = |deck: &Deck| f64::from(deck_odds::odds(&[&[pod_deck_score(deck)], &table[..]].concat())[0]);
            let won = |deck: &Deck| if claims { Some(false) } else { pod_won(deck, &others, seat, played) };
            if let Some((stock, built)) = won(&was).zip(won(&ours)) {
                let row = [1.0, f64::from(stock), f64::from(built), given(&was), given(&ours)];
                let mut sum = sum.lock().expect("no worker panics");
                sum.iter_mut().zip(row).for_each(|(all, this)| *all += this);
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(scope, play).expect("a thread");
        }
    });
    let [n, rest @ ..] = sum.into_inner().expect("no worker panics");
    let [was, is, given_was, given_is] = rest.map(|wins| 100.0 * wins / n.max(1.0));
    if !claims {
        println!("bracket {bracket}: {n} games, the stock deck won {was:.1} % and the one built {is:.1} %");
    }
    println!("bracket {bracket}: in {n} pods the model gave them {given_was:.1} % and {given_is:.1} %");
}

/// Decks against themselves after `times` upgrades. In a pod both meet the same
/// others, a game each; in a duel they meet each other.
fn try_upgrades(cards: &Cards, stock: &[crabomination::pod::PodDeck], pods: bool, times: u32, games: u32, seed: u64, threads: u32) {
    let next = AtomicU32::new(0);
    // Games, those won as it was and upgraded, and the wins each was given.
    let sum = Mutex::new([0f64; 5]);
    let play = || {
        loop {
            let game = next.fetch_add(1, Ordering::Relaxed);
            if game >= games {
                break;
            }
            let own = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(game).wrapping_mul(0xD1B5_4A32_D192_ED03);
            let mut rng = StdRng::seed_from_u64(own);
            let deck = if pods { commander_deck(cards, stock, &mut rng) } else { constructed(cards, &mut rng) };
            let better = upgraded(cards, &deck, times);
            if game < 3 {
                let names = |deck: &Deck| deck.main.iter().map(|f| card_def(*f).name).collect::<Vec<_>>();
                let (was, is) = (names(&deck), names(&better));
                let lead: Vec<_> = deck.commanders.iter().map(|f| card_def(*f).name).collect();
                let swaps: Vec<_> = was.iter().zip(&is).filter(|(a, b)| a != b).collect();
                println!("{lead:?} {was:?}\n  {swaps:?}");
            }
            let score = |deck: &Deck| match pods {
                true => pod_deck_score(deck),
                false => deck_odds::duel_score(deck.main.iter().map(|f| card_def(*f))),
            };
            let (seat, played) = (rng.random_range(0..if pods { 4 } else { 2usize }), rng.random());
            let row = if pods {
                let others: Vec<Deck> = (0..3).map(|_| commander_deck(cards, stock, &mut rng)).collect();
                let table: Vec<f32> = others.iter().map(score).collect();
                let given = |deck: &Deck| f64::from(deck_odds::odds(&[&[score(deck)], &table[..]].concat())[0]);
                let (was, is) = (pod_won(&deck, &others, seat, played), pod_won(&better, &others, seat, played));
                was.zip(is).map(|(was, is)| [f64::from(was), f64::from(is), given(&deck), given(&better)])
            } else {
                let (a, b) = if seat == 0 { (&deck, &better) } else { (&better, &deck) };
                let tally = simulate_match_games_piloted(&a.main, &b.main, 1, [Pilot::default(); 2], 5000, Some(played));
                let given = deck_odds::odds(&[score(&deck), score(&better)]);
                let won = if seat == 0 { tally.wins_b } else { tally.wins_a };
                (tally.wins_a + tally.wins_b == 1)
                    .then(|| [f64::from(1 - won), f64::from(won), f64::from(given[0]), f64::from(given[1])])
            };
            let mut sum = sum.lock().expect("no worker panics");
            for (all, this) in sum.iter_mut().zip([1.0].into_iter().chain(row.into_iter().flatten())) {
                *all += if row.is_some() { this } else { 0.0 };
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(scope, play).expect("a thread");
        }
    });
    let [n, rest @ ..] = sum.into_inner().expect("no worker panics");
    let [was, is, given_was, given_is] = rest.map(|wins| 100.0 * wins / n);
    println!("{n} games, {times} upgrades: won {was:.1} % and {is:.1} % upgraded; the model gave {given_was:.1} % and {given_is:.1} %");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let number = |name: &str, or: u32| arg(name).map_or(or, |v| v.parse().unwrap_or_else(|_| panic!("{name} wants a number")));
    if let Some(name) = arg("--show") {
        return show(&name, number("--around", 3) as u8, arg("--pool"), u64::from(number("--luck", 0)));
    }
    let (games, seed) = (number("--games", 1000), u64::from(number("--seed", 1)));
    let threads = number("--threads", std::thread::available_parallelism().map_or(1, |n| n.get() as u32));
    if arg("--around").is_some() {
        let games = (games, args.iter().any(|a| a == "--claims"));
        return try_around(&Cards::new(), &target_decks(), number("--around", 3) as u8, games, seed, threads);
    }
    let kind = arg("--kind").expect("--kind pod|duel");
    let pods = match kind.as_str() {
        "pod" => true,
        "duel" => false,
        _ => panic!("--kind pod|duel"),
    };
    let cards = Cards::new();
    if let Some(times) = arg("--upgrades") {
        let times = times.parse().expect("--upgrades wants a number");
        return try_upgrades(&cards, &target_decks(), pods, times, games, seed, threads);
    }
    let dir = std::path::PathBuf::from(arg("--out").expect("--out DIR"));
    std::fs::create_dir_all(&dir).expect("--out");
    let rows: String = cards
        .all
        .iter()
        .map(|f| {
            let def = card_def(*f);
            let tokens: Vec<String> =
                crabomination::server::card_tokens::definition_tokens(def).iter().map(u16::to_string).collect();
            format!("{}\t{}\t{}\n", def.name, u8::from(def.is_land()), tokens.join(","))
        })
        .collect();
    std::fs::write(dir.join("cards.tsv"), rows).expect("cards.tsv");
    let out = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("{kind}-{seed}.tsv")));
    let out = Mutex::new(out.expect("the games' file"));
    let stock = target_decks();
    println!("{} cards, {} stock decks, {games} games on {threads} threads", cards.all.len(), stock.len());
    // Decks that were changed until the model liked them are the ones it is the
    // most wrong about, unless it has seen how those do.
    let share = number("--upgraded", 0);
    let some_upgraded = |deck: Deck, rng: &mut StdRng| match share > rng.random_range(0..100) {
        true => upgraded(&cards, &deck, rng.random_range(1..=if pods { 16 } else { 6 })),
        false => deck,
    };
    let (next, undecided) = (AtomicU32::new(0), AtomicU32::new(0));
    let began = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let work = || {
                let mut drafts = Vec::new();
                loop {
                    let game = next.fetch_add(1, Ordering::Relaxed);
                    if game >= games {
                        break;
                    }
                    let own = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(game).wrapping_mul(0xD1B5_4A32_D192_ED03);
                    let mut rng = StdRng::seed_from_u64(own);
                    let (from, winner, decks) = if pods {
                        let seats = [2, 2, 3, 3, 4, 4, 4, 4, 4, 4][rng.random_range(0..10)];
                        let decks: Vec<Deck> = (0..seats)
                            .map(|_| {
                                let deck = commander_deck(&cards, &stock, &mut rng);
                                some_upgraded(deck, &mut rng)
                            })
                            .collect();
                        let seated: Vec<SeatDeck<'_>> =
                            decks.iter().map(|d| SeatDeck { commanders: &d.commanders, main: &d.main }).collect();
                        let game = play_one_pod_game(
                            &build_pod_template_from(&seated),
                            &vec![Pilot::default(); seats],
                            4000,
                            rng.random(),
                        );
                        ("pod", game.winner, decks)
                    } else {
                        let (from, a, b) = duel(&cards, &mut rng, &mut drafts);
                        let [a, b] = [a, b].map(|deck| if from == "modern" { some_upgraded(deck, &mut rng) } else { deck });
                        let tally =
                            simulate_match_games_piloted(&a.main, &b.main, 1, [Pilot::default(); 2], 5000, Some(rng.random()));
                        let winner = match (tally.wins_a, tally.wins_b) {
                            (1, 0) => Some(0),
                            (0, 1) => Some(1),
                            _ => None,
                        };
                        (from, winner, vec![a, b])
                    };
                    let Some(winner) = winner else {
                        undecided.fetch_add(1, Ordering::Relaxed);
                        continue;
                    };
                    let decks: Vec<String> = decks.iter().map(|d| cards.text(d)).collect();
                    let line = format!("{from}\t{winner}\t{}\n", decks.join("\t"));
                    out.lock().expect("no worker panics").write_all(line.as_bytes()).expect("the games' file");
                    if game.is_multiple_of(500) {
                        println!("{game} games in {:.0} s", began.elapsed().as_secs_f32());
                    }
                }
            };
            std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(scope, work).expect("a thread");
        }
    });
    println!("{games} games in {:.0} s, {} undecided", began.elapsed().as_secs_f32(), undecided.into_inner());
}
