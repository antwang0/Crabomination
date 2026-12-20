//! The deck posterior: each opponent's hidden cards dealt from a
//! distribution over *decks*, conditioned on what the seat has seen.
//!
//! Steps 2–4 of the hidden-distribution model (ML_NOTES "The hidden
//! distribution model"). The other redeals deal one card at a time: from the
//! opponent's true unseen cards (`determinize_hidden`, which knows the list)
//! or from a per-card distribution over the pool (`server::honest`, whose
//! worlds have no deck-level coherence: colours, curve and land count are
//! whatever the independent draws make them). This one keeps a set of
//! candidate decks (a [`Universe`]) and, per opponent:
//!
//! 1. **observes** what the seat has seen of that opponent's cards
//!    ([`observe`]): their public cards (battlefield, graveyard, face-up
//!    exile, stack, command zone) and the hidden ones the seat knows
//!    (`CardInstance::known_to`, step 1);
//! 2. **weights** every candidate deck by the chance it shows those cards
//!    (`log_likelihood`): a mixture of "this exact list" and a same-colour
//!    background, so a deck that never runs a seen card is not ruled out,
//!    only down-weighted by how far off-colour the card is. In Commander the
//!    commander names the deck: candidates are the precons with that
//!    commander, and the mixture weight is near zero (step 2, near-exact);
//!    in sealed and cube the candidates are a bank of decks built the way
//!    the format builds them, and the background carries real weight
//!    (step 3);
//! 3. **samples** a deck, **conforms** it to the observations (the seen
//!    copies come out; a seen card the deck lacks displaces one of the
//!    deck's cards of the same kind, land or spell), and deals the rest into
//!    the opponent's unknown hand and library slots;
//! 4. with evidence on (step 4), assigns the hand slots by what the table saw
//!    the opponent hold (`CardInstance::hand_evidence`): a card held through
//!    a turn with no land drop is probably not a land; a sorcery-speed spell
//!    held through a turn ending with mana open that would have paid for it
//!    is probably not there either.
//!
//! The deal is a function of the information set, the salt and the
//! universe: observations are public or known to the seat, the zones'
//! sizes and the hidden cards' ids are public, and the seat's own library
//! is canonicalised by id before its shuffle. The caller pins the cards the
//! seat knows out of the zones first (`server::known`); [`redeal`] fills
//! only the slots that are left.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, RwLock};

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};

use crate::card::{CardDefinition, CardId, CardInstance, HELD_MANA_MASK, HELD_NO_LAND};
use crate::fxhash::HashMap;
use crate::game::GameState;
use crate::game::types::StackItem;
use crate::table_selfplay::Mode;

pub mod fra;
pub mod value;

type CardFactory = fn() -> CardDefinition;

static REDEALS: AtomicU64 = AtomicU64::new(0);
static FALLBACKS: AtomicU64 = AtomicU64::new(0);
static PADS: AtomicU64 = AtomicU64::new(0);
static OFF_UNIVERSE: AtomicU64 = AtomicU64::new(0);

/// `(redeals, fallbacks, pads, off_universe)`: opponents dealt from a
/// sampled deck; opponents left to the caller's redeal (no candidate);
/// deals that ran short of the conformed deck and padded from it; seen cards
/// the universe has never heard of (a nonzero count says the universe is
/// the wrong one for the game).
pub fn stats() -> (u64, u64, u64, u64) {
    (REDEALS.load(Relaxed), FALLBACKS.load(Relaxed), PADS.load(Relaxed), OFF_UNIVERSE.load(Relaxed))
}

/// One candidate deck: `(name, copies)` sorted by name index.
struct Deck {
    cards: Vec<(u32, u16)>,
    size: u16,
    /// The colours its spells (or, for Commander, its commanders) span.
    colors: u8,
}

impl Deck {
    fn copies(&self, name: u32) -> u16 {
        self.cards.binary_search_by_key(&name, |&(n, _)| n).map_or(0, |i| self.cards[i].1)
    }
}

/// A set of candidate decks over one name index.
pub struct Universe {
    label: &'static str,
    names: Vec<&'static str>,
    factories: Vec<CardFactory>,
    /// Built on first deal: most names are never dealt in a given process.
    defs: Vec<OnceLock<Arc<CardDefinition>>>,
    index: HashMap<&'static str, u32>,
    land: Vec<bool>,
    /// Per name, the mana value at which holding it with that many lands
    /// open counts against it ([`evidence_weight`]): `u8::MAX` for a land
    /// or an instant-speed card, which the evidence never weighs. A table so
    /// a deal reads no definition (an `Arc` clone per hidden card per hand
    /// slot, before).
    held_cmc: Vec<u8>,
    colors: Vec<u8>,
    decks: Vec<Deck>,
    /// Commander: the decks led by each (sorted) commander set.
    by_commander: HashMap<Vec<u32>, Vec<u32>>,
    /// Names whose colour identity fits inside each colour mask.
    in_colors: [u32; 32],
    /// The background's share of each observation's chance (see the module
    /// docs): near zero where the deck is named outright (Commander).
    lambda: f64,
    /// Every name above as a deal pool, for the popularity sampler: the
    /// format's pool plus whatever the decks run beyond it (FRA's packs hold
    /// no basic land, so `mode_pool(SealedFra)` cannot deal one).
    pool: OnceLock<crate::table_selfplay::PoolIx>,
    /// Copies of each name across every candidate deck (the popularity
    /// sampler's weights), built on first use.
    popularity: OnceLock<HashMap<String, f32>>,
}

/// Off-colour background mass relative to on-colour.
const GAMMA: f64 = 0.05;

impl Universe {
    /// Build a universe from `(commanders, every card)` lists, with `pool`'s
    /// names indexed too: a seen card no candidate list runs is still a
    /// name the likelihood's background and the conform step can place.
    fn build(
        label: &'static str,
        lambda: f64,
        pool: impl IntoIterator<Item = CardFactory>,
        lists: impl IntoIterator<Item = (Vec<CardFactory>, Vec<CardFactory>)>,
    ) -> Self {
        let mut u = Universe {
            label,
            names: Vec::new(),
            factories: Vec::new(),
            defs: Vec::new(),
            index: HashMap::default(),
            land: Vec::new(),
            held_cmc: Vec::new(),
            colors: Vec::new(),
            decks: Vec::new(),
            by_commander: HashMap::default(),
            in_colors: [0; 32],
            lambda,
            pool: OnceLock::new(),
            popularity: OnceLock::new(),
        };
        let mut by_ptr: HashMap<usize, u32> = HashMap::default();
        let mut ix = |u: &mut Universe, f: CardFactory| -> u32 {
            if let Some(&i) = by_ptr.get(&(f as usize)) {
                return i;
            }
            let def = f();
            let i = match u.index.get(def.name) {
                Some(&i) => i,
                None => {
                    let i = u.names.len() as u32;
                    u.names.push(def.name);
                    u.factories.push(f);
                    u.defs.push(OnceLock::new());
                    u.index.insert(def.name, i);
                    u.land.push(def.is_land());
                    u.held_cmc.push(if def.is_land() || def.is_instant_speed() {
                        u8::MAX
                    } else {
                        def.cost.cmc().min(254) as u8
                    });
                    u.colors.push(crate::color_identity::color_identity(&def).0 & 0x1F);
                    i
                }
            };
            by_ptr.insert(f as usize, i);
            i
        };
        for f in pool {
            ix(&mut u, f);
        }
        for (commanders, cards) in lists {
            let mut counts: HashMap<u32, u16> = HashMap::default();
            for &f in &cards {
                *counts.entry(ix(&mut u, f)).or_insert(0) += 1;
            }
            let mut key: Vec<u32> = commanders.iter().map(|&f| ix(&mut u, f)).collect();
            key.sort_unstable();
            let mut list: Vec<(u32, u16)> = counts.into_iter().collect();
            list.sort_unstable();
            let colors = if key.is_empty() {
                let spells = list.iter().filter(|&&(n, _)| !u.land[n as usize]).fold(0u8, |m, &(n, _)| m | u.colors[n as usize]);
                if spells == 0 { list.iter().fold(0u8, |m, &(n, _)| m | u.colors[n as usize]) } else { spells }
            } else {
                key.iter().fold(0u8, |m, &n| m | u.colors[n as usize])
            };
            let size = list.iter().map(|&(_, c)| c).sum();
            let d = u.decks.len() as u32;
            u.decks.push(Deck { cards: list, size, colors });
            if !key.is_empty() {
                u.by_commander.entry(key).or_default().push(d);
            }
        }
        for mask in 0..32u8 {
            u.in_colors[mask as usize] = u.colors.iter().filter(|&&c| c & !mask == 0).count() as u32;
        }
        u
    }

    pub fn label(&self) -> &'static str {
        self.label
    }

    pub fn deck_count(&self) -> usize {
        self.decks.len()
    }

    /// Copies of each name summed over the candidate decks: the
    /// `CRAB_HONEST_POP` weights (ML_NOTES 2026-11-19 used the card counts of
    /// 100 ladder fields), read off this universe's bank instead.
    fn popularity(&self) -> &HashMap<String, f32> {
        self.popularity.get_or_init(|| {
            let mut out: HashMap<String, f32> = HashMap::default();
            for d in &self.decks {
                for &(n, c) in &d.cards {
                    *out.entry(self.names[n as usize].to_string()).or_insert(0.0) += c as f32;
                }
            }
            out
        })
    }

    fn def(&self, i: u32) -> Arc<CardDefinition> {
        self.defs[i as usize].get_or_init(|| Arc::new((self.factories[i as usize])())).clone()
    }

    /// One seen copy's chance under deck `d`: the list's share, mixed with
    /// a background over names inside the deck's colours (off-colour names
    /// at [`GAMMA`] the weight).
    fn obs_prob(&self, d: &Deck, name: u32) -> f64 {
        let m = d.copies(name) as f64;
        let on = self.colors[name as usize] & !d.colors == 0;
        let bg = if on {
            1.0 / self.in_colors[d.colors as usize].max(1) as f64
        } else {
            GAMMA / self.names.len().max(1) as f64
        };
        (1.0 - self.lambda) * m / d.size.max(1) as f64 + self.lambda * bg
    }

    fn log_likelihood(&self, d: &Deck, obs: &Obs) -> f64 {
        obs.counts.iter().map(|&(n, k)| k as f64 * self.obs_prob(d, n).max(1e-300).ln()).sum()
    }
}

/// Decks per sealed / cube bank. `CRAB_POSTERIOR_BANK` overrides.
fn bank_size() -> usize {
    std::env::var("CRAB_POSTERIOR_BANK").ok().and_then(|s| s.parse().ok()).unwrap_or(300)
}

/// The sealed / cube background weight (see [`Universe::obs_prob`]).
/// `CRAB_POSTERIOR_LAMBDA` overrides, for the census's sweeps.
fn bank_lambda() -> f64 {
    std::env::var("CRAB_POSTERIOR_LAMBDA").ok().and_then(|s| s.parse().ok()).unwrap_or(0.25)
}

/// The sealed bank's builders, taken in turn by bank index:
/// `CRAB_POSTERIOR_BUILDERS=heuristic,rated,client`. A bank of one builder
/// recognises that builder's decks and loses about a quarter of its
/// hand_hit gain on another's (the census's `--census-decks rated|client`).
/// The default `heuristic,rated` gains on decks from a builder outside the
/// bank (`client`: SOS .135 -> .154, FRA .131 -> .141) and costs a little on
/// the heuristic's own (.182 -> .171, .170 -> .168; ML_NOTES 2026-12-10).
/// `client` is the learned builder at best of 16: minutes to build a bank.
fn bank_builders() -> Vec<String> {
    let v = std::env::var("CRAB_POSTERIOR_BUILDERS").unwrap_or_else(|_| "heuristic,rated".into());
    let out: Vec<String> = v.split(',').map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect();
    for b in &out {
        assert!(matches!(b.as_str(), "heuristic" | "rated" | "client"), "CRAB_POSTERIOR_BUILDERS: unknown builder {b}");
    }
    assert!(!out.is_empty(), "CRAB_POSTERIOR_BUILDERS names no builder");
    out
}

/// Seeds no game template uses (`mode_template` seeds are small).
const BANK_SEED: u64 = 0xBA4C_D3C4_0000_0000;

/// The universe for `mode`, built once per process: the precons for a pod,
/// a bank of decks built the format's way for sealed and cube.
pub fn universe(mode: Mode) -> &'static Universe {
    static POD: OnceLock<Universe> = OnceLock::new();
    static SOS: OnceLock<Universe> = OnceLock::new();
    static FRA: OnceLock<Universe> = OnceLock::new();
    static CUBE: OnceLock<Universe> = OnceLock::new();
    match mode {
        Mode::Pod(_) => POD.get_or_init(|| {
            Universe::build(
                "pod",
                0.02,
                std::iter::empty(),
                crate::pod::target_decks().into_iter().map(|d| {
                    (d.commanders.to_vec(), d.commanders.iter().chain(d.main).copied().collect())
                }),
            )
        }),
        Mode::SealedSos | Mode::SealedFra => {
            let (cell, set, label) = if mode == Mode::SealedFra {
                (&FRA, crate::fra_mode::SealedSet::Fra, "fra")
            } else {
                (&SOS, crate::fra_mode::SealedSet::Sos, "sos")
            };
            cell.get_or_init(|| {
                let pool: Vec<CardFactory> = if mode == Mode::SealedFra {
                    let p = crate::fra_mode::FraPacks::get();
                    p.common.iter().chain(&p.uncommon).chain(&p.rare).chain(&p.mythic).copied().collect()
                } else {
                    crate::draft::sos_draft_pool_ref().to_vec()
                };
                let builders = bank_builders();
                Universe::build(
                    label,
                    bank_lambda(),
                    pool,
                    (0..bank_size() as u64).map(|i| {
                        let pool = crate::selfplay::sealed_pool_of(set, BANK_SEED ^ (2 * i + 1), crate::selfplay::SEALED_PACKS);
                        let seed = BANK_SEED ^ (2 * i + 2);
                        let deck = match builders[i as usize % builders.len()].as_str() {
                            "rated" if crate::card_ratings::rates_pool(&pool) => {
                                crate::selfplay::heuristic_sealed_build_rated(&pool, seed)
                            }
                            "client" => crate::selfplay::sealed_opponent_build(&pool, 16, seed, Default::default()),
                            _ => crate::selfplay::heuristic_sealed_build(&pool, seed),
                        };
                        (Vec::new(), deck)
                    }),
                )
            })
        }
        Mode::Cube => CUBE.get_or_init(|| {
            let mut rng = StdRng::seed_from_u64(BANK_SEED);
            let lists: Vec<_> = (0..bank_size())
                .map(|_| (Vec::new(), crate::cube::cube_deck(crate::cube::random_color_pair(&mut rng), &mut rng)))
                .collect();
            Universe::build("cube", bank_lambda(), crate::cube::all_cube_cards(), lists)
        }),
    }
}

/// The pod universe without the held-out precons
/// (`table_selfplay::is_held_out_deck`), every precon's names still indexed:
/// the census's stand-in for a Commander deck the posterior has never seen.
fn pod_universe_without_held_out() -> &'static Universe {
    static U: OnceLock<Universe> = OnceLock::new();
    U.get_or_init(|| {
        let all = crate::pod::target_decks();
        Universe::build(
            "pod without the held-out decks",
            0.02,
            all.iter().flat_map(|d| d.commanders.iter().chain(d.main).copied()).collect::<Vec<_>>(),
            all.iter().enumerate().filter(|&(i, _)| !crate::table_selfplay::is_held_out_deck(i)).map(|(_, d)| {
                (d.commanders.to_vec(), d.commanders.iter().chain(d.main).copied().collect())
            }),
        )
    })
}

static PINNED: RwLock<Option<Mode>> = RwLock::new(None);

/// Pin the universe every game in this process reads (the ladder's `--decks
/// cube`, which a game cannot be told apart from sealed by), or unpin.
pub fn pin_universe(mode: Option<Mode>) {
    *PINNED.write().unwrap() = mode;
}

/// The universe `g` is dealt from: the pinned one, else a game with a
/// commander is a pod, an FRA game FRA sealed, and otherwise SOS sealed or
/// cube when most of the nonland cards the players brought are in it.
/// `None` for anything else (a constructed game): the honest redeals then
/// stand down rather than deal another format's cards (2026-12-12 review:
/// every such game used to be dealt SOS sealed decks).
pub fn universe_for(g: &GameState) -> Option<&'static Universe> {
    if let Some(m) = *PINNED.read().unwrap() {
        return Some(universe(m));
    }
    let commander = g.players.iter().any(|p| !p.commanders.is_empty());
    if commander {
        Some(universe(Mode::Pod(4)))
    } else if crate::fra_mode::is_fra_game(g) {
        Some(universe(Mode::SealedFra))
    } else {
        [Mode::SealedSos, Mode::Cube].into_iter().map(universe).find(|u| mostly_in(g, u))
    }
}

/// Are most of the nonland cards the players brought (library, hand,
/// battlefield) in `u`? [`crate::fra_mode::is_fra_game`]'s test.
fn mostly_in(g: &GameState, u: &Universe) -> bool {
    let (mut inside, mut all) = (0usize, 0usize);
    let cards = g.players.iter().flat_map(|p| p.library.iter().chain(p.hand.iter())).chain(g.battlefield.iter());
    for c in cards.filter(|c| !c.definition.is_land()) {
        all += 1;
        inside += usize::from(u.index.contains_key(printed(c)));
    }
    all > 0 && inside * 2 > all
}

/// What a seat has seen of one opponent's cards.
#[derive(Clone, Debug, Default)]
pub(crate) struct Obs {
    /// `(name, copies)`, sorted.
    counts: Vec<(u32, u16)>,
    /// The opponent's commanders, sorted (empty outside Commander).
    commanders: Vec<u32>,
    fingerprint: u64,
}

/// [`observe`]'s answer: per player (the observing seat's own slot empty).
pub(crate) struct Observed {
    universe: &'static Universe,
    per: Vec<Option<Obs>>,
}

/// The name a card was printed with: a transformed or flipped permanent
/// shows its other face (CR 712, 710); the universe holds the front's.
fn printed(c: &CardInstance) -> &'static str {
    c.front_face.as_ref().or(c.unflipped_def.as_ref()).map_or(c.definition.name, |d| d.name)
}

/// Everything `seat` has seen of each opponent's cards: their public cards
/// and the hidden ones `seat` knows (the same set `known::pin` takes out).
/// Call it before pinning.
pub(crate) fn observe(g: &GameState, seat: usize) -> Option<Observed> {
    universe_for(g).map(|u| observe_in(g, seat, u))
}

/// [`observe`] against a universe the caller names (the census, the tests).
pub(crate) fn observe_in(g: &GameState, seat: usize, u: &'static Universe) -> Observed {
    let n = g.players.len();
    let mut per: Vec<Option<Vec<u32>>> = (0..n).map(|p| (p != seat).then(Vec::new)).collect();
    let see = |c: &CardInstance, per: &mut Vec<Option<Vec<u32>>>| {
        if c.is_token || c.face_down {
            return;
        }
        let Some(Some(list)) = per.get_mut(c.owner) else { return };
        match u.index.get(printed(c)) {
            Some(&i) => list.push(i),
            None => {
                OFF_UNIVERSE.fetch_add(1, Relaxed);
            }
        }
    };
    for c in g.battlefield.iter().chain(g.exile.iter()) {
        see(c, &mut per);
    }
    for it in g.stack.iter() {
        if let StackItem::Spell { card, .. } = it {
            see(card, &mut per);
        }
    }
    for p in 0..n {
        if p == seat {
            continue;
        }
        let pl = &g.players[p];
        for c in pl.graveyard.iter().chain(pl.command.iter()) {
            see(c, &mut per);
        }
        let top_shown = !pl.library.is_empty() && super::view::library_top_known_to(g, p, seat);
        for (i, c) in pl.library.iter().enumerate() {
            if super::known::knows(c, seat) || (i == 0 && top_shown) {
                see(c, &mut per);
            }
        }
        let all = g.hand_revealed_by_effect(seat, p);
        for c in pl.hand.iter() {
            if all || super::known::knows(c, seat) {
                see(c, &mut per);
            }
        }
    }
    let per = per
        .into_iter()
        .enumerate()
        .map(|(p, list)| {
            let mut list = list?;
            list.sort_unstable();
            let mut counts: Vec<(u32, u16)> = Vec::new();
            for n in list {
                match counts.last_mut() {
                    Some((m, k)) if *m == n => *k += 1,
                    _ => counts.push((n, 1)),
                }
            }
            let mut commanders: Vec<u32> = g.players[p]
                .commanders
                .iter()
                .filter_map(|&id| g.find_card_anywhere(id))
                .filter_map(|c| u.index.get(printed(c)).copied())
                .collect();
            commanders.sort_unstable();
            let fingerprint = counts
                .iter()
                .copied()
                .chain(commanders.iter().map(|&n| (n, 0u16)))
                .fold(0xCBF2_9CE4_8422_2325u64, |h, (n, k)| {
                    (h ^ ((n as u64) << 16 | k as u64)).wrapping_mul(0x100_0000_01B3)
                });
            Some(Obs { counts, commanders, fingerprint })
        })
        .collect();
    Observed { universe: u, per }
}

/// `EvalWeights::popularity_redeal`: `server::honest`'s deal by the card
/// counts of [`universe_for`]'s decks over the format's pool. Pins nothing
/// (the caller does). `false`, with `g` untouched, when no deal fits.
pub(crate) fn popularity_redeal(g: &mut GameState, seat: usize, salt: u64) -> bool {
    let Some(u) = universe_for(g) else { return false };
    popularity_redeal_in(g, seat, salt, u)
}

/// [`popularity_redeal`] by the counts of `u`'s decks.
fn popularity_redeal_in(g: &mut GameState, seat: usize, salt: u64, u: &'static Universe) -> bool {
    let pool = u.pool.get_or_init(|| crate::table_selfplay::PoolIx::new(u.factories.iter().copied(), super::net_eval::vocab()));
    super::honest::redeal_popularity(g, seat, salt, pool, u.popularity())
}

/// One opponent's posterior over decks, as cumulative weights.
struct Post {
    decks: Vec<u32>,
    cum: Vec<f64>,
}

impl Post {
    fn sample(&self, rng: &mut StdRng) -> Option<u32> {
        let total = *self.cum.last()?;
        // A NaN or non-positive mass has nothing to sample.
        if total.is_nan() || total <= 0.0 {
            return None;
        }
        let u = rng.random_range(0.0..total);
        let i = self.cum.partition_point(|&c| c <= u).min(self.cum.len() - 1);
        Some(self.decks[i])
    }

    /// The posterior's probability of each deck, for the census.
    #[cfg(test)]
    fn prob_of(&self, d: u32) -> f64 {
        let total = self.cum.last().copied().unwrap_or(0.0);
        self.decks.iter().position(|&x| x == d).map_or(0.0, |i| {
            (self.cum[i] - if i == 0 { 0.0 } else { self.cum[i - 1] }) / total
        })
    }
}

thread_local! {
    /// The last few posteriors by observation. A search redeals at the top
    /// of every rollout from the same root, so a decision weighs the
    /// candidates once per opponent per thread.
    static CACHE: RefCell<Vec<(u64, Rc<Post>)>> = const { RefCell::new(Vec::new()) };
}

const CACHE_LEN: usize = 16;

/// How a posterior deal reads the evidence — the census compares these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    /// Every candidate deck equally likely, a commander's included: what the
    /// format's decks look like, conditioned on nothing seen (conformed to
    /// the seen cards all the same). The census's no-inference baseline.
    Prior,
    /// Decks weighted by the seen cards (steps 2–3).
    Posterior,
    /// [`Posterior`](Self::Posterior), and hand slots assigned by what the
    /// opponent was seen to hold (step 4).
    Evidence,
}

fn posterior(u: &'static Universe, o: &Obs, w: Weighting) -> Rc<Post> {
    let key = o.fingerprint ^ (u as *const Universe as u64).rotate_left(29) ^ ((w == Weighting::Prior) as u64) << 63;
    if let Some(p) = CACHE.with(|c| c.borrow().iter().find(|(k, _)| *k == key).map(|(_, p)| p.clone())) {
        return p;
    }
    // The prior reads nothing, the commander included: in a pod the
    // commander alone names the deck, and that is step 2's whole gain.
    let candidates: Vec<u32> = match u.by_commander.get(&o.commanders) {
        Some(ds) if !o.commanders.is_empty() && w != Weighting::Prior => ds.clone(),
        _ => (0..u.decks.len() as u32).collect(),
    };
    let mut logs: Vec<f64> = if w == Weighting::Prior {
        vec![0.0; candidates.len()]
    } else {
        candidates.iter().map(|&d| u.log_likelihood(&u.decks[d as usize], o)).collect()
    };
    let mut max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if u.label == "fra" && w != Weighting::Prior {
        fra::temper(&mut logs, max);
        max = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    }
    let mut acc = 0.0;
    let cum = logs
        .iter()
        .map(|&l| {
            if max.is_finite() {
                acc += (l - max).exp();
            }
            acc
        })
        .collect();
    let p = Rc::new(Post { decks: candidates, cum });
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_LEN {
            c.remove(0);
        }
        c.push((key, p.clone()));
    });
    p
}

/// Deck `d` with the seen cards taken out: the hidden part of a deck that
/// shows `o`. A seen card the list lacks displaces one of the list's cards
/// of the same kind (land or spell), so the deck keeps its size and its
/// land count.
fn conform(u: &Universe, d: &Deck, o: &Obs, rng: &mut StdRng) -> Vec<u32> {
    let mut hidden: Vec<u32> = Vec::with_capacity(d.size as usize);
    let mut deficit: Vec<u32> = Vec::new();
    let mut j = 0;
    for &(n, m) in &d.cards {
        while j < o.counts.len() && o.counts[j].0 < n {
            deficit.extend(std::iter::repeat_n(o.counts[j].0, o.counts[j].1 as usize));
            j += 1;
        }
        let seen = if j < o.counts.len() && o.counts[j].0 == n {
            let k = o.counts[j].1;
            j += 1;
            if k > m {
                deficit.extend(std::iter::repeat_n(n, (k - m) as usize));
            }
            k.min(m)
        } else {
            0
        };
        hidden.extend(std::iter::repeat_n(n, (m - seen) as usize));
    }
    for &(n, k) in &o.counts[j..] {
        deficit.extend(std::iter::repeat_n(n, k as usize));
    }
    for n in deficit {
        if hidden.is_empty() {
            break;
        }
        let kind = u.land[n as usize];
        let same = hidden.iter().filter(|&&h| u.land[h as usize] == kind).count();
        let pick = if same > 0 {
            let k = rng.random_range(0..same);
            hidden.iter().enumerate().filter(|&(_, &h)| u.land[h as usize] == kind).nth(k).map(|(i, _)| i).unwrap_or(0)
        } else {
            rng.random_range(0..hidden.len())
        };
        hidden.swap_remove(pick);
    }
    hidden.sort_unstable();
    hidden
}

/// How much likelier an attack into a killing blocker is when the attacker
/// holds an affordable trick than when it does not: the `trick_read` census
/// (ML_NOTES 2026-11-23) found a trick behind 15.4 % of such attacks against
/// 5.3 % for the uniform redeal, odds 0.182 / 0.056.
const TRICK_LR: f64 = 3.25;
/// Redeals before the rejection gives up and keeps the last.
const TRICK_TRIES: usize = 8;

/// Step 4: how likely card `name` is to sit in a hand slot whose card the
/// table saw held with `evidence` ([`CardInstance::hand_evidence`]).
fn evidence_weight(u: &Universe, name: u32, evidence: u8) -> f64 {
    // Tuned on the census (`--belief-census`, 20 games each of SOS / FRA /
    // cube at seed 1000, 2026-12-09; ML_NOTES "The hidden distribution
    // model"), by the hand log-loss; reported on seed 43.
    /// A land held through a turn with no land drop. The census measured an
    /// odds ratio of 0.001-0.007 on the true hands (bots play their land);
    /// 0.01 and 0.08 tie on the census, 0.01 kept with a floor's caution
    /// for an opponent who sandbags a land.
    const HELD_LAND: f64 = 0.01;
    /// A sorcery-speed spell held through a turn that ended with enough open
    /// lands to pay its mana value (colours unchecked). The log-loss falls
    /// from 0.65 to 0.15 and is flat from 0.15 to 0.03; 0.1 sits inside the
    /// flat stretch, short of its bot-specific end (a human holds more).
    const HELD_CASTABLE: f64 = 0.1;
    // `CRAB_EVID_LAND` / `CRAB_EVID_CAST` override both, for the census's
    // sweeps.
    static FACTORS: OnceLock<(f64, f64)> = OnceLock::new();
    let &(held_land, held_castable) = FACTORS.get_or_init(|| {
        let env = |k: &str, d: f64| std::env::var(k).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
        (env("CRAB_EVID_LAND", HELD_LAND), env("CRAB_EVID_CAST", HELD_CASTABLE))
    });
    if evidence == 0 {
        return 1.0;
    }
    if u.land[name as usize] {
        return if evidence & HELD_NO_LAND != 0 { held_land } else { 1.0 };
    }
    // `castable_at` over the precomputed table: open mana, a sorcery-speed
    // card, mana value within it.
    let open = (evidence & HELD_MANA_MASK) as u32;
    if open > 0 && (u.held_cmc[name as usize] as u32) <= open { held_castable } else { 1.0 }
}

/// Redeal `g`'s hidden zones for `seat` from the deck posterior: `seat`'s
/// own library shuffled, each observed opponent's unknown hand and library
/// slots dealt from a sampled, conformed deck. Opponents with no candidate
/// deck are left as they are and counted (`stats`); the caller's own redeal
/// should cover them, so the answer is the opponents it dealt.
///
/// Expects the cards `seat` knows already pinned out of the zones
/// (`server::known::pin`), and `obs` read before the pinning.
pub(crate) fn redeal(g: &mut GameState, seat: usize, salt: u64, obs: &Observed, w: Weighting) -> Vec<usize> {
    let u = obs.universe;
    // Step 4's hand-level evidence: an attack into a blocker that kills
    // the attacker for free is evidence of a trick in hand.
    let suspects = if w == Weighting::Evidence { super::bot::trick_suspects(g, seat) } else { Vec::new() };
    let mut rng = StdRng::seed_from_u64(
        salt ^ 0x504F_5354_4552_0000 ^ ((g.turn_number as u64) << 32) ^ ((seat as u64) << 16) ^ g.step as u64,
    );
    if let Some(own) = g.players.get_mut(seat) {
        own.library.sort_unstable_by_key(|c| c.id.0);
        own.library.shuffle(&mut rng);
    }
    let mut dealt = Vec::new();
    for p in 0..g.players.len() {
        let Some(Some(o)) = obs.per.get(p) else { continue };
        let post = posterior(u, o, w);
        let Some(d) = post.sample(&mut rng) else {
            FALLBACKS.fetch_add(1, Relaxed);
            continue;
        };
        let deck = &u.decks[d as usize];
        deal_one(g, p, u, deck, conform(u, deck, o, &mut rng), w == Weighting::Evidence, &mut rng);
        if suspects.contains(&p) {
            // Rejection against the likelihood ratio: a deal without an
            // affordable trick is kept 1 time in `TRICK_LR`, so the kept
            // deals carry the attack's evidence at its measured weight.
            let tw = super::bot::EvalWeights::default();
            for _ in 0..TRICK_TRIES {
                if super::bot::holds_affordable_trick(g, p, &tw) || rng.random_range(0.0..TRICK_LR) < 1.0 {
                    break;
                }
                let d = post.sample(&mut rng).unwrap_or(d);
                let deck = &u.decks[d as usize];
                deal_one(g, p, u, deck, conform(u, deck, o, &mut rng), true, &mut rng);
            }
        }
        REDEALS.fetch_add(1, Relaxed);
        dealt.push(p);
    }
    dealt
}

/// Deal `hidden` (sorted names) into `p`'s hand and library slots, keeping
/// each slot's id — and a hand card's evidence, which belongs to the slot.
fn deal_one(g: &mut GameState, p: usize, u: &Universe, deck: &Deck, mut hidden: Vec<u32>, evidence: bool, rng: &mut StdRng) {
    let mut hand_slots: Vec<(CardId, u8)> = g.players[p].hand.iter().map(|c| (c.id, c.hand_evidence)).collect();
    hand_slots.sort_unstable_by_key(|s| s.0.0);
    let mut lib_ids: Vec<CardId> = g.players[p].library.iter().map(|c| c.id).collect();
    lib_ids.sort_unstable_by_key(|id| id.0);
    let need = hand_slots.len() + lib_ids.len();
    hidden.shuffle(rng);
    if hidden.len() > need {
        hidden.truncate(need);
    } else if hidden.len() < need {
        PADS.fetch_add(1, Relaxed);
        let total = deck.size.max(1) as usize;
        while hidden.len() < need {
            let mut k = rng.random_range(0..total);
            let pick = deck.cards.iter().find(|&&(_, c)| {
                let hit = k < c as usize;
                k = k.saturating_sub(c as usize);
                hit
            });
            hidden.push(pick.map_or(0, |&(n, _)| n));
        }
    }
    // Hand slots in id order, each drawn from what is left — uniformly, or
    // by how well the card fits the slot's evidence (step 4).
    let mut hand_names: Vec<u32> = Vec::with_capacity(hand_slots.len());
    let mut weights: Vec<f64> = Vec::new();
    let learned = evidence && u.label == "fra" && fra::enabled();
    let lands = if learned { fra::land_count(g, p) } else { 0 };
    for &(_, ev) in &hand_slots {
        let i = if learned || (evidence && ev != 0) {
            weights.clear();
            weights.extend(hidden.iter().map(|&n| {
                if learned {
                    fra::weight(&u.def(n), ev, lands, g.turn_number)
                } else {
                    evidence_weight(u, n, ev)
                }
            }));
            let total: f64 = weights.iter().sum();
            let mut x = rng.random_range(0.0..total.max(f64::MIN_POSITIVE));
            weights.iter().position(|&wt| {
                let hit = x < wt;
                x -= wt;
                hit
            }).unwrap_or(hidden.len() - 1)
        } else {
            rng.random_range(0..hidden.len())
        };
        hand_names.push(hidden.swap_remove(i));
    }
    lib_ids.shuffle(rng);
    drop(g.players[p].hand.drain(..));
    drop(g.players[p].library.drain(..));
    for (&(id, ev), &n) in hand_slots.iter().zip(&hand_names) {
        let mut card = CardInstance::new(id, u.def(n), p);
        card.hand_evidence = ev;
        (*g.players[p].hand).push(card);
    }
    for (&id, &n) in lib_ids.iter().zip(&hidden) {
        let mut card = CardInstance::new(id, u.def(n), p);
        // Already in the library, not put there (CR 400.7): a redeal is no
        // game action, so no arrival may trigger off it.
        card.in_library = true;
        (*g.players[p].library).push(card);
    }
}

// ---------------------------------------------------------------------------
// The belief census: how close each sampler's worlds come to the truth.

/// A redeal the census scores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampler {
    /// `determinize_hidden`: the opponent's true unseen cards, reshuffled —
    /// knows the decklist, so not a belief at all: the ceiling to compare
    /// to, and what every adopted profile plays.
    TrueDeck,
    /// [`TrueDeck`](Self::TrueDeck) with the known cards pinned (step 1).
    TrueDeckKnown,
    /// A deck drawn from the universe ignoring what was seen.
    Prior,
    /// The deck posterior (steps 2–3), known cards pinned.
    Posterior,
    /// The deck posterior with the hand evidence (step 4).
    Evidence,
    /// `server::honest`'s redeal under its popularity control: every hidden
    /// card drawn from the format's pool by how often the universe's decks
    /// run it, deck rules applied, known cards pinned. The existing
    /// leak-free redeal, and the one that matched the table net's belief in
    /// play (ML_NOTES 2026-11-19): the fair baseline.
    Popularity,
}

impl Sampler {
    pub const ALL: [Sampler; 6] = [
        Sampler::TrueDeck,
        Sampler::TrueDeckKnown,
        Sampler::Popularity,
        Sampler::Prior,
        Sampler::Posterior,
        Sampler::Evidence,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Sampler::TrueDeck => "true-deck",
            Sampler::TrueDeckKnown => "true-deck+known",
            Sampler::Prior => "prior",
            Sampler::Posterior => "posterior",
            Sampler::Evidence => "posterior+evidence",
            Sampler::Popularity => "honest-popularity",
        }
    }

    /// Apply this sampler to `g` for `seat`, the posterior ones over `u`.
    pub fn redeal(self, g: &mut GameState, seat: usize, salt: u64, u: &'static Universe) {
        let w = super::bot::EvalWeights { determinize: 1, ..super::bot::EvalWeights::default() };
        match self {
            Sampler::TrueDeck => super::bot::redeal_hidden(g, seat, salt, &w),
            Sampler::TrueDeckKnown => super::bot::redeal_hidden(g, seat, salt, &w.known()),
            Sampler::Popularity => {
                let pinned = super::known::pin(g, seat);
                if !popularity_redeal_in(g, seat, salt, u) {
                    super::bot::determinize_hidden(g, seat, salt);
                }
                super::known::unpin(g, seat, pinned);
            }
            Sampler::Prior | Sampler::Posterior | Sampler::Evidence => {
                let weighting = match self {
                    Sampler::Prior => Weighting::Prior,
                    Sampler::Posterior => Weighting::Posterior,
                    _ => Weighting::Evidence,
                };
                let obs = observe_in(g, seat, u);
                let pinned = super::known::pin(g, seat);
                let dealt = redeal(g, seat, salt, &obs, weighting);
                super::bot::determinize_hidden_except(g, seat, salt, &dealt);
                super::known::unpin(g, seat, pinned);
            }
        }
    }
}

/// One sampler's scores over a census.
#[derive(Clone, Debug, Default)]
pub struct Score {
    /// Mean share of the true hand (by name, as a multiset) in a sampled hand.
    pub hand_hit: f64,
    /// Mean share of the true hidden cards (hand + library) in the sampled
    /// hidden cards — how well the sampler names the deck.
    pub deck_hit: f64,
    /// Mean log-loss per true hand card: `-ln` of the share of samples whose
    /// hand holds that name (add-half smoothed).
    pub hand_logloss: f64,
    /// Positions scored (seat × opponent × snapshot).
    pub positions: u64,
}

/// Step 4's calibration, read off the true hands: how much rarer a land
/// (or a castable sorcery-speed spell) is in a slot the evidence flags than
/// among that opponent's hidden cards at large. The odds ratio is the
/// likelihood factor the evidence weighting should use.
#[derive(Clone, Debug, Default)]
pub struct Calibration {
    /// Slots flagged [`HELD_NO_LAND`]: count, lands among them, and the sum
    /// of the base land share of the same opponent's hidden cards.
    pub no_land: (u64, u64, f64),
    /// Slots with a held-mana level: count, castable-at-that-level among
    /// them, and the base share of castable-at-that-level hidden cards.
    pub held: (u64, u64, f64),
}

impl Calibration {
    fn odds_ratio((n, hit, base): (u64, u64, f64)) -> f64 {
        if n == 0 {
            return f64::NAN;
        }
        let p = (hit as f64 + 0.5) / (n as f64 + 1.0);
        let b = (base / n as f64).clamp(1e-6, 1.0 - 1e-6);
        (p / (1.0 - p)) / (b / (1.0 - b))
    }

    /// `(land odds ratio, castable odds ratio)`.
    pub fn ratios(&self) -> (f64, f64) {
        (Self::odds_ratio(self.no_land), Self::odds_ratio(self.held))
    }
}

fn castable_at(def: &CardDefinition, open: u32) -> bool {
    open > 0 && !def.is_land() && !def.is_instant_speed() && def.cost.cmc() <= open
}

/// Add `g`'s true hands to `cal`.
pub fn calibrate_position(g: &GameState, cal: &mut Calibration) {
    for p in 0..g.players.len() {
        let pl = &g.players[p];
        let hidden: Vec<&CardInstance> = pl.hand.iter().chain(pl.library.iter()).collect();
        if hidden.is_empty() {
            continue;
        }
        let land_share = hidden.iter().filter(|c| c.definition.is_land()).count() as f64 / hidden.len() as f64;
        for c in pl.hand.iter() {
            if c.hand_evidence & HELD_NO_LAND != 0 {
                cal.no_land.0 += 1;
                cal.no_land.1 += c.definition.is_land() as u64;
                cal.no_land.2 += land_share;
            }
            let open = (c.hand_evidence & HELD_MANA_MASK) as u32;
            if open > 0 {
                let base = hidden.iter().filter(|h| castable_at(&h.definition, open)).count() as f64 / hidden.len() as f64;
                cal.held.0 += 1;
                cal.held.1 += castable_at(&c.definition, open) as u64;
                cal.held.2 += base;
            }
        }
    }
}

fn multiset_overlap(a: &mut [&'static str], b: &mut [&'static str]) -> usize {
    a.sort_unstable();
    b.sort_unstable();
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(b[j]) {
            std::cmp::Ordering::Equal => {
                n += 1;
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    n
}

/// Score each sampler on one position: for every seat, every living
/// opponent with a hand, `samples` redeals.
pub fn score_position(
    g: &GameState,
    u: &'static Universe,
    samplers: &[Sampler],
    samples: usize,
    salt: u64,
    scores: &mut [Score],
) {
    for seat in 0..g.players.len() {
        if !g.players[seat].is_alive() {
            continue;
        }
        for p in 0..g.players.len() {
            if p == seat || !g.players[p].is_alive() || g.players[p].hand.is_empty() {
                continue;
            }
            let true_hand: Vec<&'static str> = g.players[p].hand.iter().map(|c| c.definition.name).collect();
            let true_hidden: Vec<&'static str> =
                g.players[p].hand.iter().chain(g.players[p].library.iter()).map(|c| c.definition.name).collect();
            for (s, score) in samplers.iter().zip(scores.iter_mut()) {
                let (mut hand_hit, mut deck_hit) = (0.0, 0.0);
                let mut freq: HashMap<&'static str, u32> = HashMap::default();
                for k in 0..samples {
                    let mut d = g.clone();
                    s.redeal(&mut d, seat, salt ^ (k as u64).wrapping_mul(0x9E37_79B9), u);
                    let mut hand: Vec<&'static str> = d.players[p].hand.iter().map(|c| c.definition.name).collect();
                    let mut hidden: Vec<&'static str> =
                        d.players[p].hand.iter().chain(d.players[p].library.iter()).map(|c| c.definition.name).collect();
                    let mut seen = hand.clone();
                    seen.sort_unstable();
                    seen.dedup();
                    for n in seen {
                        *freq.entry(n).or_insert(0) += 1;
                    }
                    hand_hit += multiset_overlap(&mut hand, &mut true_hand.clone()) as f64 / true_hand.len() as f64;
                    deck_hit +=
                        multiset_overlap(&mut hidden, &mut true_hidden.clone()) as f64 / true_hidden.len().max(1) as f64;
                }
                let ll: f64 = true_hand
                    .iter()
                    .map(|n| -((freq.get(n).copied().unwrap_or(0) as f64 + 0.5) / (samples as f64 + 1.0)).ln())
                    .sum::<f64>()
                    / true_hand.len() as f64;
                let k = score.positions as f64;
                score.hand_hit = (score.hand_hit * k + hand_hit / samples as f64) / (k + 1.0);
                score.deck_hit = (score.deck_hit * k + deck_hit / samples as f64) / (k + 1.0);
                score.hand_logloss = (score.hand_logloss * k + ll) / (k + 1.0);
                score.positions += 1;
            }
        }
    }
}

/// The census: `games` games of `mode` between scored bots
/// (`EvalWeights::default()`), each seat's view scored at the start of every
/// turn, `samples` redeals per sampler per position. Returns a report.
/// How the census deals its games' decks, against a universe built the
/// format's usual way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CensusDecks {
    /// `mode_template`'s: sealed by the heuristic builder (the bank's own),
    /// cube by `cube_deck`, pods from the precons the universe holds.
    Native,
    /// Sealed decks by `heuristic_sealed_build_rated` (the ladder's
    /// `CRAB_SEALED_BUILDER=rated`); the bank stays heuristic.
    Rated,
    /// Sealed decks by `sealed_opponent_build` (the client opponent's recipe,
    /// `CRAB_SEALED_BUILDER=client`).
    Client,
    /// Pods of held-out precons only, which the universe leaves out: a deck
    /// the posterior has never seen, as a player's own Commander deck is.
    HeldOut,
}

impl CensusDecks {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "native" | "heuristic" => CensusDecks::Native,
            "rated" => CensusDecks::Rated,
            "client" => CensusDecks::Client,
            "held-out" => CensusDecks::HeldOut,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            CensusDecks::Native => "native",
            CensusDecks::Rated => "rated",
            CensusDecks::Client => "client",
            CensusDecks::HeldOut => "held-out",
        }
    }
}

/// The census's game `seed` of `mode` with its decks dealt `decks`' way.
fn census_template(mode: Mode, seed: u64, decks: CensusDecks) -> GameState {
    use crate::selfplay::{heuristic_sealed_build_rated, sealed_game_template, sealed_opponent_build, sealed_pool_of};
    match (mode, decks) {
        (Mode::SealedSos | Mode::SealedFra, CensusDecks::Rated | CensusDecks::Client) => {
            let set = if mode == Mode::SealedFra { crate::fra_mode::SealedSet::Fra } else { crate::fra_mode::SealedSet::Sos };
            let packs = crate::selfplay::SEALED_PACKS;
            let build = |pool: &[CardFactory], s: u64| {
                if decks == CensusDecks::Client {
                    sealed_opponent_build(pool, 16, s, Default::default())
                } else {
                    assert!(crate::card_ratings::rates_pool(pool), "the rated builder needs a rated pool");
                    heuristic_sealed_build_rated(pool, s)
                }
            };
            let da = build(&sealed_pool_of(set, seed ^ 1, packs), seed ^ 3);
            let db = build(&sealed_pool_of(set, seed ^ 2, packs), seed ^ 4);
            sealed_game_template(&da, &db)
        }
        (Mode::Pod(n), CensusDecks::HeldOut) => {
            let all = crate::pod::target_decks();
            let mut rng = StdRng::seed_from_u64(seed ^ 0x7AB1_E5EE_D000_0001);
            let mut pick: Vec<usize> = (0..all.len()).filter(|&i| crate::table_selfplay::is_held_out_deck(i)).collect();
            pick.shuffle(&mut rng);
            let seated: Vec<crate::pod::PodDeck> = pick.into_iter().take(n.clamp(2, 6)).map(|i| all[i]).collect();
            crate::pod::build_pod_template(&seated)
        }
        (_, CensusDecks::Native) => crate::table_selfplay::mode_template(mode, seed),
        _ => panic!("census decks {decks:?} do not apply to {}", mode.name()),
    }
}

pub fn census(mode: Mode, games: usize, seed: u64, samples: usize, decks: CensusDecks) -> String {
    let u = if decks == CensusDecks::HeldOut { pod_universe_without_held_out() } else { universe(mode) };
    let samplers = Sampler::ALL;
    let mut scores = vec![Score::default(); samplers.len()];
    let mut cal = Calibration::default();
    let pilots: Vec<crate::recommend::Pilot> =
        vec![crate::recommend::Pilot::Scored(super::bot::EvalWeights::default()); 8];
    for gi in 0..games {
        let gseed = seed.wrapping_add(gi as u64);
        let template = census_template(mode, gseed, decks);
        let mut last = (u32::MAX, usize::MAX);
        let mut observe = |g: &GameState| {
            let key = (g.turn_number, g.active_player_idx);
            if key == last || g.is_game_over() || g.turn_number == 0 {
                return;
            }
            last = key;
            score_position(g, u, &samplers, samples, gseed ^ g.turn_number as u64, &mut scores);
            calibrate_position(g, &mut cal);
        };
        crate::pod::play_pod_game_observed(&template, &pilots, 4000, gseed, None, None, Some(&mut observe));
    }
    let (redeals, fallbacks, pads, off) = stats();
    let mut out = format!(
        "belief census: {} x {games} games, {} decks, {samples} samples a position, universe {} ({} decks)\n",
        mode.name(),
        decks.name(),
        u.label(),
        u.deck_count()
    );
    out += &format!("{:<20} {:>9} {:>9} {:>12} {:>9}\n", "sampler", "hand_hit", "deck_hit", "hand_logloss", "positions");
    for (s, sc) in samplers.iter().zip(&scores) {
        out += &format!(
            "{:<20} {:>9.4} {:>9.4} {:>12.4} {:>9}\n",
            s.name(),
            sc.hand_hit,
            sc.deck_hit,
            sc.hand_logloss,
            sc.positions
        );
    }
    out += &format!("posterior stats: redeals {redeals}, fallbacks {fallbacks}, pads {pads}, off-universe {off}\n");
    let (honest, honest_fallbacks, off_pool) = super::honest::stats();
    out += &format!("honest stats: redeals {honest}, fallbacks {honest_fallbacks}, off-pool {off_pool}\n");
    let (land, castable) = cal.ratios();
    out += &format!(
        "evidence calibration: no-land slots {} (lands {}), odds ratio {land:.3}; held-mana slots {} (castable {}), odds ratio {castable:.3}\n",
        cal.no_land.0, cal.no_land.1, cal.held.0, cal.held.1
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_selfplay::mode_template;

    /// A table with seven cards in every hand, libraries shuffled.
    fn dealt(mode: Mode, seed: u64) -> GameState {
        let mut g = mode_template(mode, seed);
        let mut rng = StdRng::seed_from_u64(seed);
        for p in &mut g.players {
            p.library.shuffle(&mut rng);
            let split = p.library.len() - 7;
            let hand: Vec<_> = p.library.split_off(split);
            p.hand.extend(hand);
        }
        g
    }

    /// Step 2: in a pod the commander names the deck — the posterior puts
    /// (almost) all its mass on precons led by that commander, and a deal
    /// from it holds only cards of such a deck.
    #[test]
    fn a_commander_names_the_deck() {
        let mut g = dealt(Mode::Pod(4), 11);
        // The command zone is public: put each commander there.
        for p in 0..g.players.len() {
            let ids = g.players[p].commanders.clone();
            for id in ids {
                if let Some(i) = g.players[p].library.iter().position(|c| c.id == id) {
                    let c = g.players[p].library.remove(i);
                    g.players[p].command.push(c);
                } else if let Some(i) = g.players[p].hand.iter().position(|c| c.id == id) {
                    let c = g.players[p].hand.remove(i);
                    g.players[p].command.push(c);
                }
            }
        }
        let u = universe(Mode::Pod(4));
        let obs = observe_in(&g, 0, u);
        for p in 1..g.players.len() {
            let o = obs.per[p].as_ref().unwrap();
            if o.commanders.is_empty() {
                continue;
            }
            let post = posterior(u, o, Weighting::Posterior);
            let led = &u.by_commander[&o.commanders];
            let mass: f64 = led.iter().map(|&d| post.prob_of(d)).sum();
            assert!(mass > 0.999, "seat {p}: {mass}");
            // The true hidden names all appear in some deck the posterior
            // can draw: the deal reaches the truth.
            let truth: Vec<u32> = g.players[p]
                .hand
                .iter()
                .chain(g.players[p].library.iter())
                .filter_map(|c| u.index.get(c.definition.name).copied())
                .collect();
            assert!(led.iter().any(|&d| truth.iter().all(|&n| u.decks[d as usize].copies(n) > 0)));
        }
        // And a deal keeps every zone's size and the hidden ids.
        let mut d = g.clone();
        Sampler::Posterior.redeal(&mut d, 0, 3, u);
        for p in 0..g.players.len() {
            assert_eq!(d.players[p].hand.len(), g.players[p].hand.len());
            assert_eq!(d.players[p].library.len(), g.players[p].library.len());
            let ids = |g: &GameState| {
                let mut v: Vec<u32> =
                    g.players[p].hand.iter().chain(g.players[p].library.iter()).map(|c| c.id.0).collect();
                v.sort_unstable();
                v
            };
            assert_eq!(ids(&d), ids(&g));
        }
    }

    /// The deal reads no hidden card: two tables that differ only in what
    /// an opponent's hidden cards are deal identically.
    #[test]
    fn the_posterior_deal_reads_no_hidden_card() {
        let a = dealt(Mode::Cube, 5);
        let mut b = a.clone();
        // Swap two hidden cards' identities, each slot keeping its id: which
        // card-backs sit in the hand is public, what they are is not.
        let mut h = b.players[1].hand.remove(2);
        let mut l = b.players[1].library.remove(9);
        let (hid, lid) = (h.id, l.id);
        h.id = lid;
        l.id = hid;
        b.players[1].hand.insert(2, l);
        b.players[1].library.insert(9, h);
        for c in b.players[1].library.iter_mut() {
            c.known_to = 0;
        }
        let mut a = a;
        for c in a.players[1].library.iter_mut() {
            c.known_to = 0;
        }
        let u = universe(Mode::Cube);
        for w in [Sampler::Popularity, Sampler::Posterior, Sampler::Evidence] {
            let (mut x, mut y) = (a.clone(), b.clone());
            w.redeal(&mut x, 0, 9, u);
            w.redeal(&mut y, 0, 9, u);
            let key = |g: &GameState| {
                let mut h: Vec<_> = g.players[1].hand.iter().map(|c| (c.id.0, c.definition.name)).collect();
                h.sort();
                let l: Vec<_> = g.players[1].library.iter().map(|c| (c.id.0, c.definition.name)).collect();
                (h, l)
            };
            assert_eq!(key(&x), key(&y), "{w:?}");
        }
    }

    /// A card the seat knows stays in the opponent's hand under the
    /// posterior deal (step 1's pins), and counts as seen: no second copy of
    /// a singleton is dealt beside it.
    #[test]
    fn the_posterior_keeps_known_cards() {
        let mut g = dealt(Mode::Pod(4), 13);
        g.players[1].hand[0].known_to |= crate::card::seat_bit(0);
        let known = (g.players[1].hand[0].id, g.players[1].hand[0].definition.name);
        for salt in 0..6 {
            let mut d = g.clone();
            Sampler::Posterior.redeal(&mut d, 0, salt, universe(Mode::Pod(4)));
            assert!(d.players[1].hand.iter().any(|c| (c.id, c.definition.name) == known), "salt {salt}");
            let basic = d.players[1].hand.iter().find(|c| c.id == known.0).unwrap().definition.is_basic();
            let copies = d.players[1]
                .hand
                .iter()
                .chain(d.players[1].library.iter())
                .filter(|c| c.definition.name == known.1)
                .count();
            assert!(basic || copies == 1, "salt {salt}: {copies} copies of {}", known.1);
        }
    }

    /// Conforming keeps the deck's size and its land count when a seen card
    /// is off the list.
    #[test]
    fn conform_displaces_a_card_of_the_same_kind() {
        let u = universe(Mode::Cube);
        let d = &u.decks[0];
        let land_off = (0..u.names.len() as u32).find(|&n| u.land[n as usize] && d.copies(n) == 0).unwrap();
        let spell_on = d.cards.iter().find(|&&(n, _)| !u.land[n as usize]).unwrap().0;
        let o = Obs { counts: { let mut v = vec![(land_off, 1), (spell_on, 1)]; v.sort(); v }, ..Obs::default() };
        let mut rng = StdRng::seed_from_u64(1);
        let h = conform(u, d, &o, &mut rng);
        assert_eq!(h.len(), d.size as usize - 2);
        let lands = |v: &mut dyn Iterator<Item = u32>| v.filter(|&n| u.land[n as usize]).count();
        let deck_lands: usize = d.cards.iter().filter(|&&(n, _)| u.land[n as usize]).map(|&(_, c)| c as usize).sum();
        assert_eq!(lands(&mut h.iter().copied()), deck_lands - 1);
    }

    /// Step 4's hand-level evidence: a Bears attacking into an untapped Hill
    /// Giant is evidence of a trick (`trick_read`'s board). From the
    /// defender's view, the evidence deal hands the attacker an affordable
    /// Giant Growth far more often than the plain posterior does — and no
    /// longer always, since the attack is evidence, not proof.
    #[test]
    fn a_bad_attack_raises_the_odds_of_a_trick() {
        use crate::catalog;
        use crate::game::types::TurnStep;
        let mut deck: Vec<CardFactory> = vec![catalog::grizzly_bears];
        deck.extend(std::iter::repeat_n(catalog::giant_growth as CardFactory, 4));
        deck.extend(std::iter::repeat_n(catalog::forest as CardFactory, 15));
        deck.extend(std::iter::repeat_n(catalog::island as CardFactory, 20));
        let u: &'static Universe =
            Box::leak(Box::new(Universe::build("test", 0.25, std::iter::empty(), [(Vec::new(), deck)])));
        let mut g = crate::game::two_player_game();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.add_card_to_battlefield(0, catalog::forest());
        g.add_card_to_battlefield(1, catalog::hill_giant());
        for _ in 0..3 {
            g.add_card_to_hand(0, catalog::island());
        }
        for _ in 0..30 {
            g.add_card_to_library(0, catalog::island());
        }
        for _ in 0..20 {
            g.add_card_to_library(1, catalog::island());
        }
        g.step = TurnStep::DeclareAttackers;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.declare_attackers(vec![crate::game::Attack { attacker: bear, target: crate::game::AttackTarget::Player(1) }])
            .unwrap();
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        assert_eq!(super::super::bot::trick_suspects(&g, 1), vec![0]);
        let tw = super::super::bot::EvalWeights::default();
        let tricks = |s: Sampler| -> usize {
            (0..200)
                .filter(|&salt| {
                    let mut d = g.clone();
                    s.redeal(&mut d, 1, salt, u);
                    super::super::bot::holds_affordable_trick(&d, 0, &tw)
                })
                .count()
        };
        let (plain, evid) = (tricks(Sampler::Posterior), tricks(Sampler::Evidence));
        assert!(evid > plain * 3 / 2 && evid < 200, "a trick in hand: posterior {plain}/200, evidence {evid}/200");
    }

    /// Step 4: a hand slot seen held through a landless turn is dealt a land
    /// far less often than a slot with no evidence.
    #[test]
    fn evidence_keeps_lands_out_of_a_landless_hand() {
        let mut g = dealt(Mode::Cube, 21);
        for c in g.players[1].hand.iter_mut() {
            c.hand_evidence = HELD_NO_LAND;
        }
        let u = universe(Mode::Cube);
        let lands = |s: Sampler| -> usize {
            (0..40)
                .map(|salt| {
                    let mut d = g.clone();
                    s.redeal(&mut d, 0, salt, u);
                    d.players[1].hand.iter().filter(|c| c.definition.is_land()).count()
                })
                .sum()
        };
        let (plain, evid) = (lands(Sampler::Posterior), lands(Sampler::Evidence));
        assert!(evid * 3 < plain, "lands in hand: posterior {plain}, evidence {evid}");
    }
}
