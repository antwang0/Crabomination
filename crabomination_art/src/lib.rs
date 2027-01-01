//! Card art: the images a catalog needs, their names on disk, and — native
//! only — downloading them from Scryfall into an asset directory's `cards/`.
//!
//! The client runs [`serve_requested_images`], which downloads only the
//! images a match shows or deals (`crabomination_client`'s `scryfall` module
//! keeps the Bevy half: the placeholder reader and the hot reload);
//! `fill_art` runs [`ensure_card_images_with_progress`] to fetch the whole
//! catalog, for the asset dir a browser bundle is served from (the browser
//! cannot download or cache art itself) or a native install that wants every
//! image up front.
//!
//! # Design
//!
//! Each card we want to render is described by a [`CardImage`]. Scryfall's
//! `cards/named?exact=NAME` says where the pictures of a card's faces are.
//! Multi-faced cards (transform / MDFC) need special handling because
//! Scryfall keys those by the **front** face name. Naively querying with the
//! back-face name returns 404 for most MDFCs (the back name isn't a
//! registered card name). The robust path is:
//!
//! 1. Identify each card image as either a `Front(name)` or
//!    `MdfcBack { front, back }`.
//! 2. For `MdfcBack`, query by the **front** name, take its second face,
//!    save under the **back** name's filename so the runtime can load
//!    it via [`card_back_face_filename`].
//! 3. On `exact` failure, fall back to `fuzzy` once before giving up
//!    -- this catches cards whose Scryfall display name has
//!    apostrophe / quote / set-symbol punctuation we'd otherwise
//!    miss-encode.
//! 4. If that printing is Universes Beyond (a Lightning Bolt with a Marvel
//!    hero on it) and the card has others, take one of those
//!    ([`own_printing`]).
//!
//! Callers walk their catalog into a [`SpecSet`] (where the front-and-back
//! relationship is naturally available) and hand its specs to
//! [`ensure_card_images`] or [`serve_requested_images`]. Fictional / catalog-invented cards (no Scryfall
//! printing) are listed in `synthesized_cards`, and
//! skipped silently.

// On wasm the whole download half is compiled out (no ureq/threads/fs); the
// types it shares with the native path would otherwise warn as dead.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::fmt::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
use crabomination_base::card::CardDefinition;

#[cfg(not(target_arch = "wasm32"))]
pub mod choose;
#[cfg(target_arch = "wasm32")]
#[path = "choose_browser.rs"]
pub mod choose;
pub mod languages;
pub mod links;
pub mod rulings;
#[cfg(not(target_arch = "wasm32"))]
mod embedded_assets;
#[cfg(not(target_arch = "wasm32"))]
mod full_art;
mod synthesized_cards;

#[cfg(not(target_arch = "wasm32"))]
pub use embedded_assets::materialize_core_assets;

/// One image to fetch. Built from the catalog walk; consumed by
/// [`ensure_card_images`].
#[derive(Debug, Clone)]
pub enum CardImage {
    /// Single-faced card. Looked up on Scryfall by `name`.
    Front(&'static str),
    /// Modal-double-faced / transform back face. Looked up by the
    /// **front** face's name, saved under the back
    /// face's filename ([`card_back_face_filename`]) so the asset loader
    /// can retrieve it.
    MdfcBack {
        front: &'static str,
        back: &'static str,
    },
    /// Token (Clue / Treasure / Food / Blood / Bird / Citizen /
    /// Faerie / Giant). Fetched via Scryfall's search endpoint
    /// (`q=is:token+t:<name>`) since `cards/named?exact=Clue` 404s --
    /// "Clue" isn't a card name, it's a token type. Saved under
    /// `cards/<name>.jpg` so the runtime asset loader serves it
    /// when `Effect::CreateToken` adds a new token to the
    /// battlefield.
    Token { name: &'static str },
}

impl CardImage {
    /// Display name for log messages.
    fn label(&self) -> String {
        match self {
            CardImage::Front(n) => (*n).to_string(),
            CardImage::MdfcBack { front, back } => format!("{back} (back of {front})"),
            CardImage::Token { name } => format!("{name} token"),
        }
    }

    /// File name (relative to `assets/cards/`) where the downloaded
    /// image gets stored.
    fn filename(&self) -> String {
        match self {
            CardImage::Front(n) | CardImage::Token { name: n } => card_filename(n),
            CardImage::MdfcBack { back, .. } => card_back_face_filename(back),
        }
    }

    /// Whether there are printings of it from Universes Beyond and others.
    /// Any token may have some.
    #[cfg(not(target_arch = "wasm32"))]
    fn has_crossover(&self) -> bool {
        static NAMES: std::sync::LazyLock<std::collections::HashSet<&str>> =
            std::sync::LazyLock::new(|| include_str!("crossover_printings.txt").lines().collect());
        match self {
            CardImage::Front(name) | CardImage::MdfcBack { front: name, .. } => NAMES.contains(scryfall_lookup_name(name)),
            CardImage::Token { .. } => true,
        }
    }

    /// Whether the prefetcher should skip this image silently because
    /// it's not a real Scryfall printing. Tokens are *real* on
    /// Scryfall (just queried via `is:token`), so they aren't
    /// fictional -- the cardback placeholder is reserved for
    /// genuinely-invented cards.
    fn is_fictional(&self) -> bool {
        match self {
            CardImage::Front(n) => is_fictional(n),
            CardImage::MdfcBack { front, back } => is_fictional(front) || is_fictional(back),
            CardImage::Token { .. } => false,
        }
    }
}

/// Whether `name` is one of the catalog's own cards, which have no Scryfall
/// printing: the exact set is determined offline by diffing the catalog's card
/// names against Scryfall's `catalog/card-names` (see the `synthesized_cards`
/// module). Stamp a placeholder rather than firing thousands of doomed lookups
/// on first prefetch.
fn is_fictional(name: &str) -> bool {
    crate::synthesized_cards::is_synthesized_card(name)
}

/// Manifest (under `assets/cards/`) listing the stored filenames of cards
/// Scryfall has no fetchable art for, so the prefetcher skips them on
/// subsequent runs. Delete it to force a re-check (e.g. after a card is
/// added to Scryfall).
const UNAVAILABLE_MANIFEST: &str = ".unavailable.txt";

/// Load the negative-cache manifest into a set of filenames. Missing /
/// unreadable file → empty set (every card gets re-checked).
#[cfg(not(target_arch = "wasm32"))]
fn load_unavailable(cards_dir: &Path) -> std::collections::HashSet<String> {
    fs::read_to_string(cards_dir.join(UNAVAILABLE_MANIFEST))
        .map(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Marks when this asset dir's art began to leave out Universes Beyond.
#[cfg(not(target_arch = "wasm32"))]
const OWN_ART_MARKER: &str = ".without_universes_beyond";

/// Marks when it began to show full art ([`full_art`]).
#[cfg(not(target_arch = "wasm32"))]
const FULL_ART_MARKER: &str = ".full_art";

/// The pictures an asset dir has.
#[cfg(not(target_arch = "wasm32"))]
struct Stored<'a> {
    cards_dir: &'a Path,
    /// Those before then may be a card's Universes Beyond printing although it
    /// has others.
    own_since: Option<std::time::SystemTime>,
    /// Those before then don't show a card's full art printing.
    full_since: Option<std::time::SystemTime>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a> Stored<'a> {
    /// Of `cards_dir`, which is marked the first time.
    fn open(cards_dir: &'a Path) -> Self {
        let since = |marker: &str, about: &str| {
            let marker = cards_dir.join(marker);
            if !marker.exists() {
                let _ = fs::write(&marker, about);
            }
            marker.metadata().and_then(|m| m.modified()).ok()
        };
        Self {
            cards_dir,
            own_since: since(OWN_ART_MARKER, "Older pictures are fetched again if the card has Universes Beyond printings.\n"),
            full_since: since(FULL_ART_MARKER, "Older pictures are fetched again if the card has a full art printing.\n"),
        }
    }

    /// Whether there is one of `spec` that will do. One that won't stays
    /// until there is another.
    fn has(&self, spec: &CardImage) -> bool {
        let Ok(file) = self.cards_dir.join(spec.filename()).metadata() else { return false };
        let before = |then: Option<std::time::SystemTime>| then.is_some_and(|then| file.modified().is_ok_and(|at| at < then));
        !(before(self.own_since) && spec.has_crossover() || before(self.full_since) && full_art::url(spec).is_some())
    }
}

/// Append `filename` to the negative-cache manifest. Best-effort: a write
/// failure just means the card is re-checked next launch.
#[cfg(not(target_arch = "wasm32"))]
fn mark_unavailable(cards_dir: &Path, filename: &str) {
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(cards_dir.join(UNAVAILABLE_MANIFEST))
    {
        let _ = writeln!(f, "{filename}");
    }
}

/// Token names: created mid-game by `Effect::CreateToken` factories,
/// never present in deck definitions, so a catalog walk doesn't see them.
/// They use a separate Scryfall query path (`is:token !"<name>"`) since the
/// bare type name doesn't resolve on `cards/named`.
pub const TOKEN_NAMES: &[&str] = &[
    // Cube / demo tokens.
    "Bird", "Citizen", "Faerie", "Giant",
    "Clue", "Treasure", "Food", "Blood",
    // Cube-extras created by Soldier / Beast / Construct / Elephant /
    // Cat token cards (Raise the Alarm, Beast Within, Karn Scion of
    // Urza, Mascot Exhibition).
    "Soldier", "Beast", "Construct", "Elephant", "Cat",
    // Strixhaven / SoS-specific tokens. Without these the client
    // prefetch never downloads art for Fractal Anomaly's payload, the
    // Inkling tokens that Eager Glyphmage and friends produce, the
    // Pest tokens (Pest Mascot, Pest Summoning), or the R/W Spirit
    // tokens (Antiquities on the Loose, Group Project), so they
    // render with a missing-asset placeholder in the 3-D view.
    "Fractal", "Inkling", "Pest", "Spirit",
    // Prismari Elemental (Artistic Process mode 2, Visionary's Dance,
    // Muse's Encouragement, the rest of the elemental_token() callers).
    // Was missing from the prefetch list, so the freshly-minted token
    // entered with a placeholder front face on the battlefield.
    "Elemental",
];

/// The images a set of card definitions needs, deduplicated: every front,
/// every MDFC back with its front→back link (so the prefetcher can query
/// Scryfall by the front name — querying by back name alone
/// 404s for most MDFCs), and every SOS preparation card's inset spell.
///
/// Callers visit the demo (Modern) decks and every card the registry knows
/// about — cube, SoS, the *full* STX catalog, plus the xtra / Theros sets.
/// The registry is a superset of every deck *and* the audit catalog (and the
/// Lessons sideboard), so audit-mode cards and Learn-fetched Lessons
/// (Academic Dispute, Anger, …) get art too. `fill_art` downloads all of
/// it; the client uses the walk only as a lookup table, downloading just the
/// images a match asks for ([`serve_requested_images`]).
///
/// The walk is the caller's, not a function here: naming the catalog in this
/// library would link all of it into the library's test binary (253 MB
/// against 22 MB).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct SpecSet {
    fronts: std::collections::HashSet<&'static str>,
    mdfc_pairs: std::collections::HashSet<(&'static str, &'static str)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl SpecSet {
    pub fn visit(&mut self, def: &CardDefinition) {
        self.fronts.insert(def.name);
        if let Some(back) = def.back_face.as_ref() {
            self.mdfc_pairs.insert((def.name, back.name));
        }
        // SOS preparation cards: the cast copy appears on the stack under
        // the inset spell's own name, so prefetch it as a plain front —
        // Scryfall's `cards/named` resolves face names (returning the
        // full preparation card's art, which is the right image).
        if let Some(prep) = def.prepare_spell.as_ref() {
            self.fronts.insert(prep.name);
        }
    }

    /// The specs, with [`TOKEN_NAMES`] appended.
    pub fn into_specs(self) -> Vec<CardImage> {
        let mut specs: Vec<CardImage> = self.fronts.into_iter().map(CardImage::Front).collect();
        specs.extend(self.mdfc_pairs.into_iter().map(|(front, back)| CardImage::MdfcBack { front, back }));
        specs.extend(TOKEN_NAMES.iter().map(|name| CardImage::Token { name }));
        specs
    }
}

/// Shared state between a prefetch running on another thread and whoever
/// watches it: counters for a progress readout, a "finished" latch, and the
/// asset-relative paths of images written since last drained (the client
/// hands those to `AssetServer::reload` so placeholders swap to real art as
/// downloads land).
#[derive(Clone, Default)]
pub struct Progress {
    pub done: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub total: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub finished: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub completed: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// The counters are [`convert_png_art`]'s, not the downloads'.
    pub converting: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Blocking variant without progress reporting (tests).
#[cfg_attr(not(test), allow(dead_code))]
#[cfg(not(target_arch = "wasm32"))]
pub fn ensure_card_images(specs: &[CardImage], assets_dir: &Path) {
    ensure_card_images_with_progress(specs, assets_dir, &Progress::default());
}

/// The images the running app wants, in fetch order: on screen first, then a
/// match's decks. Fed by [`note_image_requested`] / [`note_image_wanted`] and
/// drained by [`serve_requested_images`].
#[derive(Default)]
struct Requests {
    /// Asked to render now (the client's `card_asset_path` /
    /// `card_back_face_asset_path`).
    urgent: std::collections::VecDeque<String>,
    /// In a match's decks, so likely on screen soon.
    background: std::collections::VecDeque<String>,
    /// The filenames still in `background`, so an urgent request can move
    /// one forward without scanning the queue.
    in_background: std::collections::HashSet<String>,
    /// Every filename ever queued. Each is fetched (or skipped) at most once
    /// a session, however often the app asks for it.
    seen: std::collections::HashSet<String>,
}

impl Requests {
    /// Queue `file`. Returns whether there is new work.
    fn push(&mut self, file: String, urgent: bool) -> bool {
        if self.seen.insert(file.clone()) {
            if urgent {
                self.urgent.push_back(file);
            } else {
                self.in_background.insert(file.clone());
                self.background.push_back(file);
            }
            return true;
        }
        if urgent && self.in_background.remove(&file) {
            self.background.retain(|f| *f != file);
            self.urgent.push_back(file);
            return true;
        }
        false
    }

    /// Queue `file` again if it was asked for before.
    fn again(&mut self, file: &str) {
        if self.seen.contains(file) && !self.urgent.iter().chain(&self.background).any(|f| f == file) {
            self.urgent.push_back(file.to_string());
        }
    }

    fn pop(&mut self) -> Option<String> {
        if let Some(file) = self.urgent.pop_front() {
            return Some(file);
        }
        let file = self.background.pop_front()?;
        self.in_background.remove(&file);
        Some(file)
    }
}

static REQUESTS: std::sync::LazyLock<(std::sync::Mutex<Requests>, std::sync::Condvar)> =
    std::sync::LazyLock::new(Default::default);

fn request_image(filename: String, urgent: bool) {
    let (queue, ready) = &*REQUESTS;
    if let Ok(mut queue) = queue.lock()
        && queue.push(filename, urgent)
    {
        ready.notify_one();
    }
}

/// Note that `filename` is wanted on screen now: it is fetched ahead of
/// anything queued by [`note_image_wanted`].
pub fn note_image_requested(filename: String) {
    request_image(filename, true);
}

/// Note that `filename` is likely to be needed soon (a card in a match's
/// decks). It is fetched when nothing on screen is waiting.
pub fn note_image_wanted(filename: String) {
    request_image(filename, false);
}

/// [`note_image_wanted`] for every image `def` can show: what
/// [`SpecSet::visit`] lists for it.
pub fn note_definition_wanted(def: &crabomination_base::card::CardDefinition) {
    note_image_wanted(card_filename(def.name));
    if let Some(back) = def.back_face.as_ref() {
        note_image_wanted(card_back_face_filename(back.name));
    }
    if let Some(prep) = def.prepare_spell.as_ref() {
        note_image_wanted(card_filename(prep.name));
    }
}

/// Have cards look like their full art printing, or in their usual frame. The
/// pictures follow while [`serve_requested_images`] runs, or as it starts.
#[cfg(not(target_arch = "wasm32"))]
pub fn show_full_art(on: bool) {
    if full_art::show(on) {
        look_otherwise();
    }
}

/// Have cards be in this language, one of [`languages::LANGUAGES`], as far as they are
/// printed in it. As with [`show_full_art`].
#[cfg(not(target_arch = "wasm32"))]
pub fn show_language(code: &str) {
    if languages::speak(code) {
        look_otherwise();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn look_otherwise() {
    let (queue, ready) = &*REQUESTS;
    if let Ok(mut queue) = queue.lock() {
        queue.urgent.push_front(OTHER_FRAMES.into());
        ready.notify_one();
    }
}

/// In the queue in a filename's place: [`full_art::look`] has changed.
#[cfg(not(target_arch = "wasm32"))]
const OTHER_FRAMES: &str = "";

/// Block until a requested filename is queued, and take it.
#[cfg(not(target_arch = "wasm32"))]
fn next_request() -> String {
    let (queue, ready) = &*REQUESTS;
    let mut queue = queue.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        if let Some(file) = queue.pop() {
            return file;
        }
        queue = ready.wait(queue).unwrap_or_else(std::sync::PoisonError::into_inner);
    }
}

/// Download only the images the app asks for, for as long as it runs: the
/// client's art service. `specs` is the catalog walk ([`SpecSet`]), used to
/// look up how to fetch a requested filename (an MDFC back is queried by its
/// front's name, a token by search). A full fill of the catalog is
/// [`ensure_card_images_with_progress`] (`fill_art`).
///
/// Once [`BULK_THRESHOLD`] queued images are missing (a fresh cache's first
/// match), the session loads Scryfall's bulk card file and resolves image
/// URLs from it: the per-card lookup's 2 a second cannot keep up with a
/// match's decks, and pushing it got the first on-demand run HTTP 429s with
/// 30-60 s back-offs after ~20 images (2026-11-29). Images on screen keep
/// downloading by lookup while the file loads.
///
/// `progress.total` counts the downloads started this session and
/// `progress.done` the ones settled, so a readout shows only while
/// `done < total`. `finished` stays unset: the service never ends.
#[cfg(not(target_arch = "wasm32"))]
pub fn serve_requested_images(specs: Vec<CardImage>, assets_dir: &Path, progress: &Progress) {
    use std::sync::atomic::Ordering;
    let cards_dir = assets_dir.join("cards");
    if let Err(e) = fs::create_dir_all(&cards_dir) {
        eprintln!("card art downloads disabled: cannot create {}: {e}", cards_dir.display());
        return;
    }
    convert_png_art(&cards_dir, progress);
    let mut by_file = std::collections::HashMap::with_capacity(specs.len());
    for spec in specs {
        by_file.entry(spec.filename()).or_insert(spec);
    }
    let unavailable = load_unavailable(&cards_dir);
    let stored = Stored::open(&cards_dir);
    // Whether a download is needed for `file`: in the catalog walk (nothing
    // to look it up by otherwise), real, not known missing, not on disk.
    let needed = |file: &String| {
        by_file
            .get(file)
            .filter(|spec| !spec.is_fictional() && !unavailable.contains(file) && !stored.has(spec))
    };
    let settling = std::sync::Mutex::new(());
    let settle = || {
        let _one = settling.lock();
        let chosen = choose::chosen_files(&cards_dir);
        let (there, gone) = full_art::settle(&cards_dir, by_file.values(), |spec| chosen.contains(&spec.filename()));
        if let Ok(mut completed) = progress.completed.lock() {
            completed.extend(there.iter().map(|file| format!("cards/{file}")));
        }
        // What is on screen keeps its old picture until the new one is there.
        let (queue, ready) = &*REQUESTS;
        if let Ok(mut queue) = queue.lock() {
            gone.iter().for_each(|file| queue.again(file));
            ready.notify_all();
        }
    };
    settle();
    let bulk: std::sync::OnceLock<Option<BulkIndex>> = std::sync::OnceLock::new();
    let bulk_started = std::sync::atomic::AtomicBool::new(false);
    let manifest = std::sync::Mutex::new(());
    thread::scope(|scope| {
        for _ in 0..DOWNLOAD_WORKERS {
            scope.spawn(|| loop {
                let file = next_request();
                if file == OTHER_FRAMES {
                    settle();
                    continue;
                }
                let Some(spec) = needed(&file) else { continue };
                if !bulk_started.load(Ordering::Relaxed)
                    && queued_requests().iter().filter_map(&needed).filter(|spec| looked_up(spec)).count() >= BULK_THRESHOLD
                    && !bulk_started.swap(true, Ordering::Relaxed)
                {
                    // Loaded beside the workers, which carry on by lookup.
                    scope.spawn(|| {
                        println!("Resolving card images from Scryfall's bulk card file...");
                        let index = BulkIndex::download()
                            .inspect_err(|e| eprintln!("  bulk card file unavailable ({e}); looking cards up one at a time"))
                            .ok();
                        let _ = bulk.set(index);
                    });
                }
                progress.total.fetch_add(1, Ordering::Relaxed);
                loop {
                    let look = full_art::look();
                    let others = || queued_requests().iter().filter_map(&needed).collect();
                    fetch_one(spec, bulk.get().and_then(Option::as_ref), &others, &cards_dir, progress, &manifest);
                    // The switch was turned meanwhile: it is the wrong one.
                    if full_art::look() == look {
                        break;
                    }
                }
                progress.done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
}

/// A snapshot of the filenames still queued.
#[cfg(not(target_arch = "wasm32"))]
fn queued_requests() -> Vec<String> {
    let queue = REQUESTS.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    queue.urgent.iter().chain(&queue.background).cloned().collect()
}

/// Download `spec` into `cards_dir`, with `others` to follow, and announce it through
/// `progress.completed`. Returns whether it was saved; a definitive miss is
/// negative-cached in [`UNAVAILABLE_MANIFEST`] (`manifest` serializes its
/// writers).
#[cfg(not(target_arch = "wasm32"))]
fn fetch_one<'a>(
    spec: &CardImage,
    bulk: Option<&BulkIndex>,
    others: &dyn Fn() -> Vec<&'a CardImage>,
    cards_dir: &Path,
    progress: &Progress,
    manifest: &std::sync::Mutex<()>,
) -> bool {
    let path = cards_dir.join(spec.filename());
    let image = match choose::fetch_chosen(cards_dir, spec) {
        Some(bytes) => Ok((bytes, None)),
        None => download_card_image(spec, bulk, others),
    };
    match image {
        Ok((bytes, face)) => match write_whole(&path, &bytes) {
            Ok(()) => {
                if let (Some(face), CardImage::Token { name }) = (&face, spec) {
                    // Not `write_whole`: its `.part` staging name for
                    // `X.jpg.face` is the image's own `X.jpg.part`.
                    let _ = fs::write(token_face_path(cards_dir, name), face.to_text());
                }
                println!("Saved {} to {}", spec.label(), path.display());
                if let Ok(mut completed) = progress.completed.lock() {
                    completed.push(format!("cards/{}", spec.filename()));
                }
                true
            }
            // Full disk, permissions, invalid filename — log and keep going;
            // the placeholder reader covers the missing art.
            Err(e) => {
                eprintln!("  failed to write {}: {e}", path.display());
                false
            }
        },
        // Definitively no art on Scryfall (404 or 422). Negative-cache it so
        // future launches skip it; the client's `CardPlaceholderReader` serves
        // a name placeholder for the missing path. Suppressed from the log —
        // these are expected for the synthesised audit cards.
        Err(LookupError::NotFound) | Err(LookupError::Unavailable) => {
            let _held = manifest.lock();
            mark_unavailable(cards_dir, &spec.filename());
            false
        }
        // Transient (network / persistent rate-limit). Not cached, so it's
        // retried next launch; surface it since it may be actionable.
        Err(LookupError::Other(msg)) => {
            eprintln!("  Failed to download {}: {msg}", spec.label());
            false
        }
    }
}

/// `ensure_card_images` with live progress reporting: fetch every missing
/// image in `specs`, then return (`fill_art`). The client downloads only what
/// it shows instead ([`serve_requested_images`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn ensure_card_images_with_progress(
    specs: &[CardImage],
    assets_dir: &Path,
    progress: &Progress,
) {
    use std::sync::atomic::Ordering;
    let cards_dir = assets_dir.join("cards");
    // This runs on a detached thread: a panic here would silently kill the
    // prefetch and leave the menu progress bar incomplete forever. Treat an
    // unwritable assets dir as "prefetch disabled" instead.
    if let Err(e) = fs::create_dir_all(&cards_dir) {
        eprintln!(
            "card prefetch disabled: cannot create {}: {e}",
            cards_dir.display()
        );
        progress
            .finished
            .store(true, std::sync::atomic::Ordering::Relaxed);
        return;
    }

    convert_png_art(&cards_dir, progress);
    // More of what is there.
    let look = full_art::look_of(&cards_dir);
    full_art::show(look.full);
    languages::speak(look.language);

    // Negative cache: card names Scryfall has already told us it can't serve
    // (404 / 422). Loaded from `cards/.unavailable.txt` so a doomed card
    // isn't re-requested on every launch — that repeated, pointless traffic
    // is what trips Scryfall's rate limiter (the 429 cascades). Keyed by the
    // stored filename, which is unique per fetch.
    let unavailable_set = load_unavailable(&cards_dir);

    // Tallies for a one-line summary instead of per-card spam. The audit
    // catalog contains ~3500 synthesised STX cards that aren't on Scryfall;
    // logging each placeholder/404 individually floods the console.
    let mut fictional = 0u32;
    let mut unavailable = 0u32;

    // Work queue: the genuinely fetchable, genuinely missing set, and the
    // progress denominator.
    let mut pending: Vec<&CardImage> = Vec::new();
    let stored = Stored::open(&cards_dir);
    for spec in specs {
        if stored.has(spec) {
            continue;
        }
        if spec.is_fictional() {
            // No file written: catalog-invented cards have no Scryfall art,
            // and the client's `CardPlaceholderReader` synthesizes a name-placeholder
            // on demand at load time (no 10 MB-of-copies on disk).
            fictional += 1;
            continue;
        }
        if unavailable_set.contains(&spec.filename()) {
            // Known-missing from a previous run — skip the doomed request.
            unavailable += 1;
            continue;
        }
        pending.push(spec);
    }
    progress.total.store(pending.len(), Ordering::Relaxed);

    // A large fill resolves image URLs from the bulk file; without it every
    // card takes the per-card lookup, which is slow but within the limits.
    let lookups = pending.iter().filter(|spec| looked_up(spec)).count();
    let bulk = (lookups >= BULK_THRESHOLD)
        .then(|| {
            println!("Resolving {lookups} card images from Scryfall's bulk card file...");
            BulkIndex::download()
                .inspect_err(|e| eprintln!("  bulk card file unavailable ({e}); looking cards up one at a time"))
                .ok()
        })
        .flatten();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let manifest = std::sync::Mutex::new(());
    let fetched = std::sync::atomic::AtomicU32::new(0);
    let failed = std::sync::atomic::AtomicU32::new(0);
    thread::scope(|scope| {
        for _ in 0..DOWNLOAD_WORKERS {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(spec) = pending.get(at) else { break };
                    let others = || pending[at..].iter().take(100).copied().collect();
                    let saved = fetch_one(spec, bulk.as_ref(), &others, &cards_dir, progress, &manifest);
                    if saved { &fetched } else { &failed }.fetch_add(1, Ordering::Relaxed);
                    progress.done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    let downloaded = fetched.into_inner();
    unavailable += failed.into_inner();
    progress.finished.store(true, Ordering::Relaxed);

    if downloaded + fictional + unavailable > 0 {
        println!(
            "Card image prefetch: {downloaded} downloaded, \
             {fictional} fictional, {unavailable} unavailable \
             (both served runtime placeholders)."
        );
    }
}

/// Write `bytes` to `path` through a sibling temporary file, so an exit
/// mid-write leaves no truncated image for the next launch to take as cached.
#[cfg(not(target_arch = "wasm32"))]
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)?;
    fs::rename(&part, path)
}

/// Width of Scryfall's `large` image, which the art cache is kept at.
#[cfg(not(target_arch = "wasm32"))]
const ART_WIDTH: u32 = 672;

/// `bytes` as a JPEG: passed through when they already are one, re-encoded
/// otherwise (a token printing with only a PNG, art cached before the
/// switch) — scaled down to [`ART_WIDTH`] and at quality 85, which is about
/// what Scryfall serves: 15 % of the PNG's size over a 40-card sample, where
/// a full-size quality 90 was 26 % and read no better. Transparency — a
/// PNG's rounded corners — is laid over black, as in Scryfall's own JPEGs;
/// the card mesh is rounded anyway.
#[cfg(not(target_arch = "wasm32"))]
fn as_jpeg(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(bytes);
    }
    let rgba = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
    let mut rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over_black = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
        image::Rgb([over_black(r), over_black(g), over_black(b)])
    });
    let (w, h) = rgb.dimensions();
    if w > ART_WIDTH {
        let scaled_h = (h * ART_WIDTH + w / 2) / w;
        rgb = image::imageops::resize(&rgb, ART_WIDTH, scaled_h, image::imageops::FilterType::CatmullRom);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&rgb)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Convert art cached as PNG — every download before 2026-09-30, ~1.3 MB a
/// card, 28 GB for the catalog — to the JPEG [`card_filename`] now names,
/// on half the machine's threads, and point the negative cache at the new
/// names. Each converted file is announced through `progress.completed`, so a
/// placeholder already on screen swaps to it. A PNG that will not decode is
/// dropped, and the prefetch downloads the card again; one whose JPEG cannot
/// be written (a full disk) is kept for the next launch. Returns the count
/// converted.
#[cfg(not(target_arch = "wasm32"))]
pub fn convert_png_art(cards_dir: &Path, progress: &Progress) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let Ok(entries) = fs::read_dir(cards_dir) else { return 0 };
    let legacy: Vec<std::path::PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    if legacy.is_empty() {
        return 0;
    }
    let manifest = cards_dir.join(UNAVAILABLE_MANIFEST);
    if let Ok(listed) = fs::read_to_string(&manifest) {
        let renamed: String = listed
            .lines()
            .map(|l| l.strip_suffix(".png").map_or_else(|| format!("{l}\n"), |stem| format!("{stem}.jpg\n")))
            .collect();
        let _ = fs::write(&manifest, renamed);
    }

    progress.converting.store(true, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    progress.total.store(legacy.len(), Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let converted = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(png) = legacy.get(next.fetch_add(1, Ordering::Relaxed)) {
                    progress.done.fetch_add(1, Ordering::Relaxed);
                    let jpg = png.with_extension("jpg");
                    if !jpg.exists() {
                        match fs::read(png).map_err(|e| e.to_string()).and_then(as_jpeg) {
                            Ok(bytes) => {
                                if let Err(e) = write_whole(&jpg, &bytes) {
                                    // Keep the PNG; the next launch tries again.
                                    eprintln!("  failed to write {}: {e}", jpg.display());
                                    continue;
                                }
                            }
                            Err(e) => {
                                eprintln!("  dropping unreadable cached art {}: {e}", png.display());
                                let _ = fs::remove_file(png);
                                continue;
                            }
                        }
                    }
                    let _ = fs::remove_file(png);
                    converted.fetch_add(1, Ordering::Relaxed);
                    if let (Ok(mut completed), Some(name)) = (progress.completed.lock(), jpg.file_name()) {
                        completed.push(format!("cards/{}", name.to_string_lossy()));
                    }
                }
            });
        }
    });
    progress.converting.store(false, Ordering::Relaxed);
    progress.done.store(0, Ordering::Relaxed);
    progress.total.store(0, Ordering::Relaxed);
    let converted = converted.into_inner();
    println!("Card art cache: converted {converted} of {} PNGs to JPEG.", legacy.len());
    converted
}

/// Convert a card name to a filename: lowercase, spaces to underscores, .jpg extension.
/// Path separators (`/`, `\`) are also collapsed to underscores so split-card
/// names like "Wear // Tear" don't get interpreted as nested directories by
/// `fs::write` (which panics with NotFound when the implied parent dirs
/// don't exist).
///
/// Art is Scryfall's `large` JPEG (672 × 936, ~120 KB), not its PNG
/// (745 × 1040, ~1.2 MB): the largest a card is ever drawn is the 230 px
/// hover preview, and the PNGs of a full catalog were 28 GB on disk. Art
/// cached as PNG before 2026-09-30 is converted by [`convert_png_art`].
pub fn card_filename(name: &str) -> String {
    format!("{}.jpg", sanitize_name(name))
}

/// Filename for an MDFC back-face image. The `_back` suffix avoids
/// colliding with a stale front-face download for the same name when
/// the prefetch is upgraded to pass `face=back` to Scryfall.
pub fn card_back_face_filename(name: &str) -> String {
    format!("{}_back.jpg", sanitize_name(name))
}

fn sanitize_name(name: &str) -> String {
    // Beyond path separators, strip every Windows-invalid filename character
    // (Circle of Protection: Red, Henzie "Toolbox" Torre, Who/What/When/...)
    // — an invalid name makes fs::write fail on Windows. All replaced chars
    // become '_', which the client's `card_name_from_asset_path` treats as a word
    // separator, so the lossy reverse mapping stays consistent.
    name.to_lowercase()
        .replace([' ', '/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
}

/// The name to query Scryfall with, stripped of a trailing deck-variant
/// disambiguator the catalog appends to keep names unique (e.g. "Putrefy
/// (Modern)" → "Putrefy"). The full catalog name is still used for the local
/// filename, so the saved image lines up with the runtime asset path.
///
/// Only known format-name suffixes are stripped — the synthesized-audit
/// `(bNNN)` suffix is deliberately left alone, since those cards aren't on
/// Scryfall and stripping could make one accidentally resolve to a real
/// card's art.
fn scryfall_lookup_name(name: &str) -> &str {
    const FORMAT_SUFFIXES: &[&str] = &[
        " (Modern)",
        " (Legacy)",
        " (Vintage)",
        " (Standard)",
        " (Pioneer)",
        " (Pauper)",
        " (Commander)",
        " (Historic)",
    ];
    for suffix in FORMAT_SUFFIXES {
        if let Some(base) = name.strip_suffix(suffix) {
            return base;
        }
    }
    name
}

/// Missing images at or above which the prefetch resolves image URLs from
/// Scryfall's bulk card file instead of one `/cards/named` lookup each.
/// Scryfall: "If you need to … resolve a large number of card images, you
/// must use the bulk data files" — and at `/cards/named`'s 2 a second, a
/// full catalog was a 3½-hour fill. Below this, 25 MB costs more than the
/// lookups do. It was 50, which a new player's first match (46 images) stayed
/// under, and the lookups got HTTP 429s and a 30 s pause after 26 to 46 of
/// them (2026-12-24).
#[cfg(not(target_arch = "wasm32"))]
const BULK_THRESHOLD: usize = 20;

/// Name → image URLs, from Scryfall's Oracle Cards bulk file: one object per
/// Oracle ID, ~39 k lines of JSONL, 25 MB gzipped on the unlimited
/// `data.scryfall.io`, streamed rather than held. It resolved all but 27 of
/// the catalog's 22,161 real names (2026-10-07); those — names Scryfall
/// prints with diacritics the catalog drops, invented cards missing from
/// `synthesized_cards` — take the per-card lookup and its fuzzy match.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct BulkIndex {
    cards: Vec<Images>,
    /// Lowercased full names ("Wear // Tear").
    by_name: std::collections::HashMap<String, usize>,
    /// Lowercased face names, consulted after `by_name`.
    by_face: std::collections::HashMap<String, usize>,
}

/// Where a printing's images are: its one image, or one a face.
#[derive(Debug, Clone, PartialEq)]
struct Images {
    whole: Option<String>,
    faces: Vec<Option<String>>,
    /// They show another world though the card has been in Magic's own: there
    /// are others to look for ([`own_printing`]).
    crossover: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Images {
    /// The one `spec` names.
    fn url(&self, spec: &CardImage) -> Option<&str> {
        let face = |i: usize| self.faces.get(i).and_then(|f| f.as_deref());
        match spec {
            CardImage::MdfcBack { .. } => face(1),
            // A card's one image, else its front face's — also when it is
            // named by another face, as `cards/named` does.
            CardImage::Front(_) | CardImage::Token { .. } => self.whole.as_deref().or_else(|| face(0)),
        }
    }
}

/// A printing of a card or token, as Scryfall describes it: what is read of
/// it.
#[derive(serde::Deserialize)]
struct Printing {
    name: String,
    layout: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    set_name: String,
    #[serde(default)]
    collector_number: String,
    #[serde(default)]
    released_at: String,
    image_uris: Option<ImageUris>,
    #[serde(default)]
    card_faces: Vec<PrintedFace>,
    #[serde(default)]
    promo_types: Vec<String>,
    security_stamp: Option<String>,
    // What it looks like.
    /// The name it has on it instead of the card's.
    flavor_name: Option<String>,
    #[serde(default)]
    promo: bool,
    #[serde(default)]
    digital: bool,
    #[serde(default)]
    full_art: bool,
    #[serde(default)]
    textless: bool,
    #[serde(default)]
    border_color: String,
    #[serde(default)]
    frame_effects: Vec<String>,
    #[serde(default)]
    image_status: String,
    // Of a token.
    #[serde(default)]
    colors: Vec<String>,
    #[serde(default)]
    power: String,
    #[serde(default)]
    toughness: String,
}

#[derive(serde::Deserialize)]
struct PrintedFace {
    name: String,
    image_uris: Option<ImageUris>,
}

#[derive(serde::Deserialize)]
struct ImageUris {
    large: Option<String>,
    normal: Option<String>,
    png: Option<String>,
}

impl Printing {
    fn is_beyond(&self) -> bool {
        self.promo_types.iter().any(|t| t == "universesbeyond") || self.security_stamp.as_deref() == Some("triangle")
    }

    /// Whether it looks different from most, by why it was made.
    fn is_special(&self) -> bool {
        const SHOWY: [&str; 4] = ["showcase", "extendedart", "inverted", "etched"];
        self.promo
            || self.full_art
            || self.textless
            || self.flavor_name.is_some()
            || !matches!(self.border_color.as_str(), "black" | "white")
            || self.frame_effects.iter().any(|e| SHOWY.contains(&e.as_str()))
    }

    /// Its picture, as large as a row of them needs.
    fn small(&self) -> Option<String> {
        let uris = self.image_uris.as_ref().or_else(|| self.card_faces.first()?.image_uris.as_ref())?;
        uris.normal.clone().or_else(|| uris.large.clone())
    }

    fn images(self) -> Images {
        let crossover = self.is_beyond()
            && !crabomination_base::universes_beyond::is_universes_beyond(self.name.split(" // ").next().unwrap_or_default());
        let url = |uris: Option<ImageUris>| uris.and_then(|u| u.large.or(u.normal).or(u.png));
        Images {
            whole: url(self.image_uris),
            faces: self.card_faces.into_iter().map(|f| url(f.image_uris)).collect(),
            crossover,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl BulkIndex {
    /// Fetch and index the current Oracle Cards file.
    fn download() -> Result<Self, String> {
        use std::io::BufRead;
        #[derive(serde::Deserialize)]
        struct Entry {
            jsonl_download_uri: String,
        }
        let meta = scryfall_get_bytes("https://api.scryfall.com/bulk-data/oracle-cards").map_err(|e| e.to_string())?;
        let entry: Entry = serde_json::from_slice(&meta).map_err(|e| e.to_string())?;
        let body = AGENT
            .get(&entry.jsonl_download_uri)
            .header("User-Agent", SCRYFALL_USER_AGENT)
            .call()
            .map_err(|e| e.to_string())?
            .into_body()
            .into_reader();
        let mut index = Self::default();
        for line in std::io::BufReader::new(flate2::read::GzDecoder::new(body)).lines() {
            index.add_line(&line.map_err(|e| e.to_string())?)?;
        }
        Ok(index)
    }

    /// Index one line of the JSONL (blank lines and array brackets skipped,
    /// so the plain-JSON form of the file reads too).
    fn add_line(&mut self, line: &str) -> Result<(), String> {
        let line = line.trim().trim_end_matches(',');
        if line.is_empty() || line == "[" || line == "]" {
            return Ok(());
        }
        let card: Printing = serde_json::from_str(line).map_err(|e| e.to_string())?;
        // Art-series cards and tokens reuse real cards' names (an art card
        // "Brightglass Gearhulk // Brightglass Gearhulk", a "Soldier" token);
        // indexed, one would stand in for the card. Tokens are fetched by
        // search instead (`find_token`).
        if matches!(card.layout.as_str(), "art_series" | "token" | "double_faced_token" | "emblem") {
            return Ok(());
        }
        let i = self.cards.len();
        self.by_name.entry(card.name.to_lowercase()).or_insert(i);
        for face in &card.card_faces {
            self.by_face.entry(face.name.to_lowercase()).or_insert(i);
        }
        self.cards.push(card.images());
        Ok(())
    }

    /// The images of the card `spec` is of. `None` sends it to the per-card
    /// lookup.
    fn images(&self, spec: &CardImage) -> Option<&Images> {
        let (CardImage::Front(name) | CardImage::MdfcBack { front: name, .. }) = spec else { return None };
        let key = scryfall_lookup_name(name).to_lowercase();
        self.by_name.get(&key).or_else(|| self.by_face.get(&key)).map(|&i| &self.cards[i])
    }
}

/// Whether the bulk file helps to find it: a card whose address isn't known.
#[cfg(not(target_arch = "wasm32"))]
fn looked_up(spec: &CardImage) -> bool {
    !matches!(spec, CardImage::Token { .. }) && full_art::url(spec).is_none()
}

/// The image's bytes, and for a token the [`TokenArtFace`] of the printing
/// they show (saved beside it, [`token_face_path`]).
#[cfg(not(target_arch = "wasm32"))]
fn download_card_image<'a>(
    spec: &CardImage,
    bulk: Option<&BulkIndex>,
    others: &dyn Fn() -> Vec<&'a CardImage>,
) -> Result<(Vec<u8>, Option<TokenArtFace>), LookupError> {
    if let Some((url, face)) = languages::find(spec, others)? {
        match scryfall_get_bytes(&url) {
            Ok(bytes) => return Ok((as_jpeg(bytes).map_err(LookupError::Other)?, face)),
            Err(LookupError::NotFound | LookupError::Unavailable) => {}
            Err(e) => return Err(e),
        }
    }
    if let Some(url) = full_art::url(spec) {
        match scryfall_get_bytes(&url) {
            Ok(bytes) => return Ok((as_jpeg(bytes).map_err(LookupError::Other)?, None)),
            // The list is of another day: as if it weren't in it.
            Err(LookupError::NotFound | LookupError::Unavailable) => {}
            Err(e) => return Err(e),
        }
    }
    let (url, face) = look_up(spec, bulk)?;
    Ok((as_jpeg(scryfall_get_bytes(&url)?).map_err(LookupError::Other)?, face))
}

/// Where the image is, without fetching it.
#[cfg(not(target_arch = "wasm32"))]
fn find_picture(spec: &CardImage, bulk: Option<&BulkIndex>) -> Result<(String, Option<TokenArtFace>), LookupError> {
    match full_art::url(spec) {
        Some(url) => Ok((url, None)),
        None => look_up(spec, bulk),
    }
}

/// [`find_picture`] for one that has no full art printing, or whose isn't
/// there.
#[cfg(not(target_arch = "wasm32"))]
fn look_up(spec: &CardImage, bulk: Option<&BulkIndex>) -> Result<(String, Option<TokenArtFace>), LookupError> {
    let name = match spec {
        CardImage::Token { name } => return find_token(name, None).map(|(url, face)| (url, Some(face))),
        CardImage::Front(name) | CardImage::MdfcBack { front: name, .. } => scryfall_lookup_name(name),
    };
    let mut images = match bulk.and_then(|b| b.images(spec)).filter(|images| images.url(spec).is_some()) {
        Some(images) => images.clone(),
        None => match try_lookup("exact", name) {
            // Only an exact 404 is worth a fuzzy retry.
            Err(LookupError::NotFound) => try_lookup("fuzzy", name),
            other => other,
        }?,
    };
    if images.crossover {
        // It is still the card if there is no other after all.
        images = match printings(&format!("!\"{name}\""), 1) {
            Ok(all) => own_printing(all.data, name).map(Printing::images).filter(|own| own.url(spec).is_some()).unwrap_or(images),
            Err(LookupError::NotFound | LookupError::Unavailable) => images,
            Err(e) => return Err(e),
        };
    }
    images.url(spec).map(|url| (url.to_string(), None)).ok_or(LookupError::Unavailable)
}

/// A page of what a search finds: 175 at most.
#[cfg(not(target_arch = "wasm32"))]
#[derive(serde::Deserialize)]
struct FoundPrintings {
    data: Vec<Printing>,
    #[serde(default)]
    has_more: bool,
}

/// The printings that Scryfall finds for `query`, the newest first, by the
/// page.
#[cfg(not(target_arch = "wasm32"))]
fn printings(query: &str, page: usize) -> Result<FoundPrintings, LookupError> {
    let query = urlenccode(query);
    let url = format!("https://api.scryfall.com/cards/search?unique=prints&order=released&page={page}&q={query}");
    serde_json::from_slice(&scryfall_get_bytes(&url)?).map_err(|e| LookupError::Other(e.to_string()))
}

/// Which of the printings of `name`, the newest first, to show: the newest
/// that isn't Universes Beyond, of those on paper that look as most cards do
/// if there are any.
#[cfg(not(target_arch = "wasm32"))]
fn own_printing(printings: Vec<Printing>, name: &str) -> Option<Printing> {
    let is = |other: &str| other.eq_ignore_ascii_case(name);
    printings
        .into_iter()
        // The search also finds cards that have it as part of theirs.
        .filter(|p| is(&p.name) || p.card_faces.iter().any(|f| is(&f.name)))
        .filter(|p| !p.is_beyond() && !matches!(p.image_status.as_str(), "missing" | "placeholder"))
        // One of the card itself before one that has it as its other half.
        .min_by_key(|p| {
            let other_half = !is(&p.name) && p.card_faces.first().is_none_or(|f| !is(&f.name));
            (other_half, p.digital, p.is_special(), p.image_status != "highres_scan")
        })
}

/// Tokens (Clue / Treasure / Bird / etc.) aren't card names on
/// Scryfall -- they're identified by `is:token` plus the token's name.
/// How one is found:
///
/// 1. `cards/search?q=is:token !"<name>"` returns the token printings
///    *named exactly* `<name>`; we pick the first result that isn't Universes
///    Beyond, if there is one. It searched by type (`t:<name>`) until
///    2026-09-29, and the first token with the type in its line is often a
///    *named* one: "Soldier" fetched Ajani's Pridemate (a 2/2 Cat Soldier),
///    which then stood in for every 1/1 Soldier token. See
///    [`purge_type_matched_token_art`].
/// 2. Its image is `image_uris.large` (or `normal`, then `png`, as fallbacks).
#[cfg(not(target_arch = "wasm32"))]
fn find_token(token_name: &str, language: Option<&str>) -> Result<(String, TokenArtFace), LookupError> {
    let language = language.map(|code| format!("lang:{code} ")).unwrap_or_default();
    let token = token_printing(printings(&format!("{language}is:token !\"{token_name}\""), 1)?.data, token_name).ok_or(LookupError::Unavailable)?;
    let face = TokenArtFace {
        colors: token.colors.concat(),
        power: token.power.clone(),
        toughness: token.toughness.clone(),
    };
    Ok((token.images().whole.ok_or(LookupError::Unavailable)?, face))
}

/// Which printing of the token `name` to show: the first single-faced one
/// named exactly this. `!"name"` also matches a double-faced token with a face
/// of that name ("Goblin // Soldier", "Dinosaur // Treasure"), and those sort
/// first and carry their art per face. None — treat as unavailable
/// (placeholder), not a transient error, so it's negative-cached.
#[cfg(not(target_arch = "wasm32"))]
fn token_printing(printings: Vec<Printing>, name: &str) -> Option<Printing> {
    let named = printings.into_iter().filter(|p| p.name == name && p.image_uris.is_some());
    // The first of the least.
    named.min_by_key(Printing::is_beyond)
}

/// What the downloaded art of a token shows: the printing's colours
/// (WUBRG letters, empty = colourless) and printed power / toughness
/// (empty for a noncreature token). Token art is fetched by name, and the
/// first printing named "Soldier" can be a red 1/1 where the game's Soldier
/// is a white 1/1; the client reads this to draw a face instead of showing
/// the wrong token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenArtFace {
    pub colors: String,
    pub power: String,
    pub toughness: String,
}

impl TokenArtFace {
    fn to_text(&self) -> String {
        format!("colors={}\npower={}\ntoughness={}\n", self.colors, self.power, self.toughness)
    }

    fn parse(text: &str) -> Option<Self> {
        let field = |key: &str| {
            text.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('='))).map(str::to_string)
        };
        Some(TokenArtFace { colors: field("colors")?, power: field("power")?, toughness: field("toughness")? })
    }

    /// Whether this art fits a token of `colors` (WUBRG letters, any order)
    /// and base `pt` (`None` = not a creature).
    pub fn fits(&self, colors: &str, pt: Option<(i32, i32)>) -> bool {
        let mut a: Vec<char> = self.colors.chars().collect();
        let mut b: Vec<char> = colors.chars().collect();
        a.sort_unstable();
        b.sort_unstable();
        let pt_fits = match pt {
            // A `*` on the printing (a token whose P/T a number sets) fits
            // whatever the game computed.
            Some((p, t)) => {
                let ok = |printed: &str, n: i32| printed.contains('*') || printed == n.to_string();
                ok(&self.power, p) && ok(&self.toughness, t)
            }
            None => self.power.is_empty() && self.toughness.is_empty(),
        };
        a == b && pt_fits
    }
}

/// Where a token's [`TokenArtFace`] is saved: beside its image, `.face`.
#[cfg(not(target_arch = "wasm32"))]
pub fn token_face_path(cards_dir: &Path, name: &str) -> std::path::PathBuf {
    cards_dir.join(format!("{}.face", card_filename(name)))
}

/// The [`TokenArtFace`] saved beside `name`'s token art, if any.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_token_face(cards_dir: &Path, name: &str) -> Option<TokenArtFace> {
    TokenArtFace::parse(&fs::read_to_string(token_face_path(cards_dir, name)).ok()?)
}

/// Delete token art saved before [`TokenArtFace`] was recorded, once, so the
/// prefetch fetches it again with its face. A marker records that it ran.
#[cfg(not(target_arch = "wasm32"))]
pub fn purge_token_art_without_face(asset_dir: &Path, token_names: &[&str]) {
    let cards = asset_dir.join("cards");
    let marker = cards.join(".token_art_with_face");
    if marker.exists() || !cards.is_dir() {
        return;
    }
    for name in token_names {
        if !token_face_path(&cards, name).is_file() {
            let _ = fs::remove_file(cards.join(card_filename(name)));
        }
    }
    let _ = fs::write(&marker, b"token art carries its printing's colours and P/T (<name>.jpg.face)\n");
}

/// Delete token art fetched by the old type-matched search (see
/// [`find_token`]) once, so the prefetch fetches it again by exact
/// name. A marker file records that it ran. Art the user placed by hand
/// under the same names goes too — it is re-fetched, not lost for good.
#[cfg(not(target_arch = "wasm32"))]
pub fn purge_type_matched_token_art(asset_dir: &Path, token_names: &[&str]) {
    let cards = asset_dir.join("cards");
    let marker = cards.join(".token_art_by_exact_name");
    if marker.exists() || !cards.is_dir() {
        return;
    }
    // Each name as it is stored now and as it was before the JPEG switch.
    let files: std::collections::HashSet<String> = token_names
        .iter()
        .flat_map(|n| {
            let file = card_filename(n);
            let legacy = Path::new(&file).with_extension("png").to_string_lossy().into_owned();
            [file, legacy]
        })
        .collect();
    for file in &files {
        let _ = fs::remove_file(cards.join(file));
    }
    // A token the type search found nothing for may exist by name.
    let manifest = cards.join(UNAVAILABLE_MANIFEST);
    if let Ok(listed) = fs::read_to_string(&manifest) {
        let kept: String = listed.lines().filter(|l| !files.contains(l.trim())).map(|l| format!("{l}\n")).collect();
        let _ = fs::write(&manifest, kept);
    }
    let _ = fs::write(&marker, b"token art is fetched by exact name (is:token !\"name\")\n");
}

#[derive(Debug)]
enum LookupError {
    /// HTTP 404 — the card name isn't on Scryfall. The caller may retry with
    /// a fuzzy match before giving up.
    NotFound,
    /// HTTP 4xx other than 404 (chiefly 422 — e.g. asking for the back face
    /// of a single-faced or invented card). The request can't be served;
    /// don't fuzzy-retry. Like `NotFound`, this is a *definitive* "no art",
    /// so the prefetcher negative-caches it.
    Unavailable,
    /// Transient failure (network error, or a 429 / 5xx that persisted past
    /// the retry budget). Not negative-cached — retried on the next launch.
    Other(String),
}

impl std::fmt::Display for LookupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LookupError::NotFound => write!(f, "not found on Scryfall"),
            LookupError::Unavailable => write!(f, "no fetchable image on Scryfall"),
            LookupError::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for LookupError {}

/// The card with this name, by an `exact` or a `fuzzy` match.
#[cfg(not(target_arch = "wasm32"))]
fn try_lookup(matcher: &'static str, name: &str) -> Result<Images, LookupError> {
    let body = scryfall_get_bytes(&format!("https://api.scryfall.com/cards/named?{matcher}={}", urlenccode(name)))?;
    let card: Printing = serde_json::from_slice(&body).map_err(|e| LookupError::Other(e.to_string()))?;
    Ok(card.images())
}

/// Identify the client to Scryfall. Their API guidelines ask every caller to
/// send a descriptive `User-Agent` (anonymous traffic is rate-limited more
/// aggressively, which is the usual source of the 429 cascades).
const SCRYFALL_USER_AGENT: &str = concat!(
    "Crabomination/",
    env!("CARGO_PKG_VERSION"),
    " (card-image prefetch)"
);

/// How many times to retry a single request that comes back rate-limited
/// (HTTP 429) or with a transient 5xx before giving up on that card. The
/// negative cache stops doomed cards being re-requested at all on later
/// launches, which is what actually relieves the rate limit.
const MAX_RATE_LIMIT_RETRIES: u32 = 8;

/// GET `url` from Scryfall and return the response body bytes, sending the
/// required identifying headers and retrying with exponential backoff on a
/// 429 (rate limit) or 5xx (transient server error). A 404 maps to
/// `NotFound` so the caller can fall back to a fuzzy lookup; other errors are
/// terminal. Without the retry a single 429 used to fail every remaining card
/// in the batch — Scryfall rate-limits the *whole* run once it trips.
#[cfg(not(target_arch = "wasm32"))]
fn scryfall_get_bytes(url: &str) -> Result<Vec<u8>, LookupError> {
    let mut attempt = 0u32;
    let api = url.starts_with("https://api.scryfall.com/");
    loop {
        if api {
            pace_api_request();
        }
        match AGENT.get(url)
            .header("User-Agent", SCRYFALL_USER_AGENT)
            .header("Accept", "*/*")
            .call()
        {
            Ok(response) => {
                return response
                    .into_body()
                    .read_to_vec()
                    .map_err(|e| LookupError::Other(e.to_string()));
            }
            Err(ureq::Error::StatusCode(404)) => return Err(LookupError::NotFound),
            // 429 / 5xx — transient. Back off and retry within the budget;
            // give up as `Other` (not negative-cached) once exhausted.
            Err(ureq::Error::StatusCode(code)) if code == 429 || (500..=599).contains(&code) => {
                if attempt >= MAX_RATE_LIMIT_RETRIES {
                    return Err(LookupError::Other(format!(
                        "http status: {code} (persisted past {MAX_RATE_LIMIT_RETRIES} retries)"
                    )));
                }
                attempt += 1;
                // 30 s, 60 s, 120 s, ... capped at 32 min. A 429 locks the
                // caller out for 30 s, and Scryfall bans clients that keep
                // requesting through it — the old 8 s first retry did. That
                // is every worker, so they all wait at `pace_api_request`.
                let wait = Duration::from_millis(30_000u64 << (attempt - 1).min(6));
                eprintln!(
                    "  HTTP {code} (rate limited); retry {attempt}/{MAX_RATE_LIMIT_RETRIES} after {}ms",
                    wait.as_millis()
                );
                if code == 429 && api {
                    hold_api_requests(wait);
                } else {
                    thread::sleep(wait);
                }
            }
            // Any other 4xx (notably 422 — no back face, malformed request):
            // the request can't be served, so it's definitively unavailable.
            Err(ureq::Error::StatusCode(code)) if (400..=499).contains(&code) => {
                return Err(LookupError::Unavailable);
            }
            Err(e) => return Err(LookupError::Other(e.to_string())),
        }
    }
}

/// One agent for every request, so its pool keeps the connections to
/// `api.scryfall.com` and the `cards.scryfall.io` image host it redirects to
/// open. `ureq::get` runs each request on a use-once agent — a fresh TCP + TLS
/// handshake to both hosts per image.
#[cfg(not(target_arch = "wasm32"))]
static AGENT: std::sync::LazyLock<ureq::Agent> = std::sync::LazyLock::new(|| agent(Duration::from_secs(30)));

/// An agent that gives up on a connection silent for `stalled`. ureq has no
/// limits of its own, and one dead connection would hold its worker for good.
/// Per read and not for a whole body: the bulk file may take minutes.
#[cfg(not(target_arch = "wasm32"))]
fn agent(stalled: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_resolve(Some(Duration::from_secs(10)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_per_read(Some(stalled))
        .timeout_per_write(Some(stalled))
        .build()
        .into()
}

/// Downloads [`ensure_card_images_with_progress`] keeps in flight. The image
/// host (`cards.scryfall.io`) has no rate limit, and every request to the API
/// itself still waits its turn at [`pace_api_request`], so the workers speed
/// up the image fetches without adding API traffic.
#[cfg(not(target_arch = "wasm32"))]
const DOWNLOAD_WORKERS: usize = 8;

/// Scryfall's hard limit on `/cards/named` and `/cards/search` — the two
/// endpoints a per-card fetch uses — is 2 requests a second (other API
/// methods allow 10). The prefetch used to send them back to back and lean on
/// the 429 backoff, which is how a whole run got rate-limited. Kept for every
/// `api.scryfall.com` request; the image and bulk-data hosts are unlimited.
#[cfg(not(target_arch = "wasm32"))]
const API_REQUEST_GAP: Duration = Duration::from_millis(500);

/// No API request before then.
#[cfg(not(target_arch = "wasm32"))]
static NEXT_API_REQUEST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Sleep until the next API request from this process may go out:
/// [`API_REQUEST_GAP`] after the last one, or after [`hold_api_requests`].
#[cfg(not(target_arch = "wasm32"))]
fn pace_api_request() {
    let Ok(mut next) = NEXT_API_REQUEST.lock() else { return };
    if let Some(at) = *next {
        thread::sleep(at.saturating_duration_since(std::time::Instant::now()));
    }
    *next = Some(std::time::Instant::now() + API_REQUEST_GAP);
}

/// Hold every API request for `wait`: Scryfall has answered one with a 429.
#[cfg(not(target_arch = "wasm32"))]
fn hold_api_requests(wait: Duration) {
    if let Ok(mut next) = NEXT_API_REQUEST.lock() {
        *next = (*next).max(Some(std::time::Instant::now() + wait));
    }
}

/// Percent-encode a card name for use in a Scryfall URL query parameter.
/// Spaces become `+`; all non-ASCII and reserved ASCII characters are encoded.
fn urlenccode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        match byte {
            b' ' => out.push('+'),
            // Unreserved characters (RFC 3986) pass through unchanged.
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            // Everything else (including non-ASCII UTF-8 bytes) is encoded.
            b => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// Each image is queued once a session; on-screen requests go first, and
    /// one for an image already queued from a deck moves it forward.
    #[test]
    fn on_screen_requests_jump_deck_requests_once() {
        let mut q = super::Requests::default();
        assert!(q.push("deck_a.jpg".into(), false));
        assert!(q.push("deck_b.jpg".into(), false));
        assert!(q.push("seen.jpg".into(), true));
        assert!(!q.push("seen.jpg".into(), true), "asked twice, queued once");
        assert!(q.push("deck_b.jpg".into(), true), "moved forward");
        assert!(!q.push("deck_b.jpg".into(), false));
        let order: Vec<String> = std::iter::from_fn(|| q.pop()).collect();
        assert_eq!(order, ["seen.jpg", "deck_b.jpg", "deck_a.jpg"]);
        assert!(!q.push("deck_a.jpg".into(), true), "taken, never re-queued");
    }

    use super::*;

    #[test]
    fn front_image_filename_is_the_sanitized_name() {
        let spec = CardImage::Front("Lightning Bolt");
        assert_eq!(spec.filename(), "lightning_bolt.jpg");
    }

    #[test]
    fn synthesized_stx_cards_are_detected() {
        use crate::synthesized_cards::is_synthesized_card;
        // A spread of synthesised names: batch-suffixed, roman-numeral, a
        // clean-named one.
        for synth in [
            "Silverquill Stridemage (b125)",
            "Inkling Sentinel II",
            "Lorehold Vanguard (Batch 123)",
            "Witherbloom Soothsayer",
            "Bombastic Strixhaven Mage",
        ] {
            assert!(is_synthesized_card(synth), "{synth} not detected");
        }
        // Case-insensitive.
        assert!(is_synthesized_card("witherbloom soothsayer"));
    }

    #[test]
    fn real_cards_are_not_flagged_synthesized() {
        use crate::synthesized_cards::is_synthesized_card;
        for real in [
            "Academic Dispute",
            "Anger",
            "Baleful Mastery",
            "Beaming Defiance",
            "Lightning Bolt",
            "Adrix and Nev, Twincasters",
            "Approach of the Second Sun",
            "Silverquill Command",
        ] {
            assert!(!is_synthesized_card(real), "{real} wrongly flagged");
        }
        // Nor is any card with an Oracle text, by either face's name:
        // Scryfall's list has the two only as one, `Plargg // Augusta`.
        let oracle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabomination_client/assets/oracle.tsv");
        let oracle = fs::read_to_string(oracle).unwrap();
        let names = oracle.lines().filter_map(|line| line.split('\t').next());
        let flagged: Vec<_> = names.flat_map(|name| name.split(" // ")).filter(|name| is_synthesized_card(name)).collect();
        assert_eq!(flagged, [""; 0]);
    }

    #[test]
    fn mdfc_back_filename_uses_back_name_with_suffix() {
        let spec = CardImage::MdfcBack {
            front: "Cragcrown Pathway",
            back: "Timbercrown Pathway",
        };
        assert_eq!(spec.filename(), "timbercrown_pathway_back.jpg");
    }

    #[test]
    fn split_card_name_collapses_path_separators() {
        // Split cards ("Wear // Tear", "Reduce // Rubble") embed `/` in
        // their printed names. Without sanitising, `fs::write` interprets
        // `cards/wear_//_tear.jpg` as a nested path and panics with
        // NotFound when the implied parent dirs don't exist.
        assert_eq!(card_filename("Wear // Tear"), "wear____tear.jpg");
        assert_eq!(card_filename("Reduce // Rubble"), "reduce____rubble.jpg");
        assert_eq!(card_back_face_filename("Foo / Bar"), "foo___bar_back.jpg",);
    }

    #[test]
    fn fictional_cards_are_skipped_on_either_face() {
        let front = CardImage::Front("Inkling Sentinel II");
        assert!(front.is_fictional());
        let back = CardImage::MdfcBack {
            front: "Lightning Bolt",
            back: "Inkling Sentinel II",
        };
        assert!(back.is_fictional());
        assert!(!CardImage::Front("Sundering Eruption").is_fictional());
    }

    /// A server that takes a request and never answers doesn't hold a worker.
    #[test]
    fn a_stalled_connection_is_given_up_on() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let (done, answered) = std::sync::mpsc::channel();
        thread::spawn(move || done.send(agent(Duration::from_millis(100)).get(&url).call().is_err()));
        assert_eq!(answered.recv_timeout(Duration::from_secs(20)), Ok(true));
    }

    #[test]
    fn tokens_are_not_fictional_and_use_token_filename() {
        // Tokens are real Scryfall printings (queried via
        // `is:token+t:<name>`); only invented cards trigger the
        // cardback placeholder.
        for name in [
            "Bird", "Citizen", "Clue", "Faerie", "Food", "Giant", "Blood", "Treasure",
        ] {
            let spec = CardImage::Token { name };
            assert!(!spec.is_fictional(), "{name} token must not be fictional");
            assert_eq!(spec.filename(), format!("{}.jpg", name.to_lowercase()));
        }
    }

    #[test]
    fn token_label_is_disambiguated_in_logs() {
        let spec = CardImage::Token { name: "Clue" };
        assert_eq!(spec.label(), "Clue token");
    }

    /// A token's saved face round-trips, and fits only a token of its
    /// colours and P/T — the white 1/1 Soldier art is not a red 1/1's.
    #[test]
    fn token_art_face_fits_only_its_own_token() {
        let soldier = TokenArtFace { colors: "W".into(), power: "1".into(), toughness: "1".into() };
        assert_eq!(TokenArtFace::parse(&soldier.to_text()), Some(soldier.clone()));
        assert!(soldier.fits("W", Some((1, 1))));
        assert!(!soldier.fits("R", Some((1, 1))), "wrong colour");
        assert!(!soldier.fits("W", Some((2, 2))), "wrong P/T");
        let treasure = TokenArtFace { colors: String::new(), power: String::new(), toughness: String::new() };
        assert!(treasure.fits("", None));
        let star = TokenArtFace { colors: "GW".into(), power: "*".into(), toughness: "*".into() };
        assert!(star.fits("WG", Some((4, 4))), "a */* printing fits any count, colours in any order");
    }

    #[test]
    fn ensure_card_images_writes_no_file_for_fictional_cards() {
        use std::fs;
        // Use a temp asset dir so we don't pollute the repo.
        let tmp = std::env::temp_dir().join(format!("crab-scryfall-test-{}", std::process::id(),));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("cards")).expect("temp setup");

        let specs = vec![CardImage::Front("Inkling Sentinel II")];
        ensure_card_images(&specs, &tmp);

        // The prefetch no longer stamps placeholder files: the runtime
        // `CardPlaceholderReader` synthesizes them on demand instead.
        let path = tmp.join("cards").join("inkling_sentinel_ii.jpg");
        assert!(
            !path.exists(),
            "fictional card must NOT get a placeholder file on disk: {}",
            path.display(),
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn scryfall_lookup_strips_deck_variant_suffix() {
        // A real card carrying a catalog disambiguator resolves to its true
        // Scryfall name...
        assert_eq!(scryfall_lookup_name("Putrefy (Modern)"), "Putrefy");
        assert_eq!(
            scryfall_lookup_name("Lightning Bolt (Legacy)"),
            "Lightning Bolt"
        );
        // ...while plain names and the synthesized-audit `(bNNN)` suffix are
        // left untouched (those aren't real Scryfall cards).
        assert_eq!(scryfall_lookup_name("Lightning Bolt"), "Lightning Bolt");
        assert_eq!(
            scryfall_lookup_name("Witherbloom Verdance (b202)"),
            "Witherbloom Verdance (b202)"
        );
    }

    #[test]
    fn unavailable_manifest_round_trips() {
        use std::fs;
        let tmp =
            std::env::temp_dir().join(format!("crab-scryfall-unavail-{}", std::process::id(),));
        let cards = tmp.join("cards");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&cards).expect("temp setup");

        // Empty / missing manifest → empty set.
        assert!(load_unavailable(&cards).is_empty());

        mark_unavailable(&cards, "strixhaven_spawner.jpg");
        mark_unavailable(&cards, "lightning_bolt_back.jpg");
        // Re-loading sees both entries, regardless of order.
        let set = load_unavailable(&cards);
        assert!(set.contains("strixhaven_spawner.jpg"));
        assert!(set.contains("lightning_bolt_back.jpg"));
        assert_eq!(set.len(), 2);

        let _ = fs::remove_dir_all(&tmp);
    }

    /// Art cached as PNG before the JPEG switch becomes JPEG in place, its
    /// transparent corners black, and the negative cache follows the rename.
    #[test]
    fn cached_png_art_is_converted_to_jpeg() {
        use std::fs;
        let tmp = std::env::temp_dir().join(format!("crab-scryfall-convert-{}", std::process::id()));
        let cards = tmp.join("cards");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&cards).expect("temp setup");
        // Scryfall's PNG size, with a transparent corner.
        let mut png = image::RgbaImage::from_pixel(745, 1040, image::Rgba([200, 30, 30, 255]));
        for (x, y) in (0..40).flat_map(|x| (0..40).map(move |y| (x, y))) {
            png.put_pixel(x, y, image::Rgba([255, 255, 255, 0]));
        }
        png.save(cards.join("lightning_bolt.png")).unwrap();
        fs::write(cards.join("broken.png"), b"not a png").unwrap();
        fs::write(cards.join(UNAVAILABLE_MANIFEST), "strixhaven_spawner.png\nfoo_back.png\n").unwrap();

        let progress = Progress::default();
        assert_eq!(convert_png_art(&cards, &progress), 1);

        let jpg = image::open(cards.join("lightning_bolt.jpg")).expect("converted").to_rgb8();
        assert_eq!(jpg.dimensions(), (ART_WIDTH, 938), "scaled to Scryfall's `large` width");
        assert!(jpg.get_pixel(0, 0).0.iter().all(|&c| c < 40), "corner laid over black: {:?}", jpg.get_pixel(0, 0));
        assert!(jpg.get_pixel(300, 400).0[0] > 150, "art kept");
        assert!(!cards.join("lightning_bolt.png").exists() && !cards.join("broken.png").exists());
        assert!(!cards.join("broken.jpg").exists(), "an unreadable PNG is dropped and re-downloaded");
        assert_eq!(
            fs::read_to_string(cards.join(UNAVAILABLE_MANIFEST)).unwrap(),
            "strixhaven_spawner.jpg\nfoo_back.jpg\n"
        );
        assert_eq!(*progress.completed.lock().unwrap(), ["cards/lightning_bolt.jpg"]);
        assert_eq!(convert_png_art(&cards, &progress), 0, "nothing left to convert");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn jpeg_bytes_are_stored_as_they_come() {
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(4, 4))
            .write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(as_jpeg(jpeg.clone()).unwrap(), jpeg);
    }

    /// The bulk file answers what `cards/named` would have:
    /// a card's one image or its front face's, an MDFC's back face by its
    /// front's name, and never an art-series card or a token sharing a name.
    #[test]
    fn bulk_index_resolves_like_a_named_lookup() {
        let mut index = BulkIndex::default();
        for line in [
            "[",
            r#"{"name":"Brightglass Gearhulk // Brightglass Gearhulk","layout":"art_series","card_faces":[{"name":"Brightglass Gearhulk","image_uris":{"large":"art-card"}},{"name":"Brightglass Gearhulk","image_uris":{"large":"art-card"}}]},"#,
            r#"{"name":"Brightglass Gearhulk","layout":"normal","image_uris":{"large":"gearhulk"}},"#,
            r#"{"name":"Soldier","layout":"token","image_uris":{"large":"soldier-token"}},"#,
            r#"{"name":"Cragcrown Pathway // Timbercrown Pathway","layout":"modal_dfc","card_faces":[{"name":"Cragcrown Pathway","image_uris":{"large":"crag"}},{"name":"Timbercrown Pathway","image_uris":{"large":"timber"}}]},"#,
            r#"{"name":"Gollum, Silent Slinker // Meager Meal","layout":"adventure","image_uris":{"large":"gollum"},"card_faces":[{"name":"Gollum, Silent Slinker"},{"name":"Meager Meal"}]},"#,
            r#"{"name":"Putrefy","layout":"normal","image_uris":{"large":"putrefy"},"unread_field":[1,2]}"#,
            "]",
        ] {
            index.add_line(line).unwrap();
        }
        let url = |spec: CardImage| index.images(&spec).and_then(|images| images.url(&spec)).map(str::to_owned);
        assert_eq!(url(CardImage::Front("Brightglass Gearhulk")).as_deref(), Some("gearhulk"), "not the art card");
        assert_eq!(url(CardImage::Front("Cragcrown Pathway")).as_deref(), Some("crag"));
        assert_eq!(url(CardImage::Front("Timbercrown Pathway")).as_deref(), Some("crag"), "named by a face: the front");
        assert_eq!(
            url(CardImage::MdfcBack { front: "Cragcrown Pathway", back: "Timbercrown Pathway" }).as_deref(),
            Some("timber")
        );
        assert_eq!(url(CardImage::Front("Meager Meal")).as_deref(), Some("gollum"), "one image for the whole card");
        assert_eq!(url(CardImage::MdfcBack { front: "Putrefy", back: "Nothing" }), None, "no back face: the lookup decides");
        assert_eq!(url(CardImage::Front("PUTREFY (Modern)")).as_deref(), Some("putrefy"), "case and deck suffix");
        assert_eq!(url(CardImage::Front("Soldier")), None, "tokens are not indexed");
        assert_eq!(url(CardImage::Token { name: "Soldier" }), None, "tokens are searched for");
        assert_eq!(url(CardImage::Front("Jokulhaups")), None);
    }

    /// Some of what Scryfall says of a printing, and the rest.
    fn printing(image: &str, rest: &str) -> String {
        format!(
            r#"{{"name":"Shock","layout":"normal","image_status":"highres_scan","border_color":"black","image_uris":{{"large":"{image}"}},"promo":false,"digital":false{rest}}}"#
        )
    }

    /// A card that has been in Magic's own world is shown there: as the newest
    /// ordinary one on paper, or else as it is.
    #[test]
    fn a_reprint_from_another_world_is_not_shown() {
        let beyond = r#","promo_types":["universesbeyond"],"security_stamp":"triangle""#;
        let read = |line: &str| serde_json::from_str::<Printing>(line).unwrap();
        // Scryfall's own choice says whether to look for another.
        let mut index = BulkIndex::default();
        index.add_line(&printing("avatar", beyond)).unwrap();
        index.add_line(&printing("ring", beyond).replace("Shock", "The One Ring")).unwrap();
        index.add_line(&printing("bolt", "").replace("Shock", "Lightning Bolt")).unwrap();
        let crossover = |name| index.images(&CardImage::Front(name)).unwrap().crossover;
        assert_eq!(["Shock", "The One Ring", "Lightning Bolt"].map(crossover), [true, false, false]);

        let shown = |printings: &[String]| {
            let printings = printings.iter().map(|p| read(p)).collect();
            own_printing(printings, "Shock").and_then(|p| p.images().whole)
        };
        let newest_first = [
            printing("avatar", beyond),
            printing("aftershock", "").replace("Shock", "Aftershock"),
            printing("arena", "").replace(r#""digital":false"#, r#""digital":true"#),
            printing("showcase", r#","frame_effects":["showcase"]"#),
            printing("gold", "").replace(r#""border_color":"black""#, r#""border_color":"gold""#),
            printing("promo", "").replace(r#""promo":false"#, r#""promo":true"#),
            printing("blurry", "").replace("highres_scan", "lowres"),
            printing("foundations", r#","frame_effects":["legendary"]"#),
            printing("stronghold", ""),
        ];
        let best = [Some("foundations"), Some("blurry"), Some("showcase"), Some("arena"), None];
        let left = [&newest_first[..], &newest_first[..7], &newest_first[..6], &newest_first[..3], &newest_first[..2]];
        for (left, best) in left.iter().zip(best) {
            assert_eq!(shown(left).as_deref(), best);
        }
        // Not a newer card with a Shock for its other half, but one of that
        // before nothing.
        let faces = r#","card_faces":[{"name":"Emeritus of Shock"},{"name":"Shock"}]"#;
        let emeritus = printing("emeritus", faces).replacen("Shock", "Emeritus of Shock // Shock", 1);
        assert_eq!(shown(&[emeritus.clone(), newest_first[6].clone()]).as_deref(), Some("blurry"));
        assert_eq!(shown(&[emeritus]).as_deref(), Some("emeritus"));

        let token = |name: &str, image: &str, rest: &str| {
            read(&printing(image, rest).replace("Shock", name).replace("normal", "token"))
        };
        let picked = |printings| token_printing(printings, "Food").map(|p| p.images());
        let hobbits = || token("Food", "hobbits", beyond);
        let both = vec![token("Food // Soldier", "both", ""), hobbits(), token("Food", "eldraine", "")];
        assert_eq!(picked(both).unwrap().whole.as_deref(), Some("eldraine"));
        assert_eq!(picked(vec![hobbits()]).unwrap().whole.as_deref(), Some("hobbits"), "better than none");
    }

    /// The pictures from before are fetched again where they may be another
    /// world's or aren't the full art ones, and kept until there is a new one.
    #[test]
    fn art_from_before_is_replaced_where_there_is_better() {
        let _switches = full_art::SWITCHES.lock();
        let cards = std::env::temp_dir().join(format!("crab-art-before-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cards);
        fs::create_dir_all(&cards).unwrap();
        // One in another world as well, one that has full art, one with
        // neither.
        let all = ["Access Tunnel", "The One Ring", "Balduvian Bears"].map(CardImage::Front);
        let [tunnel, ring, _] = &all;
        let bird = CardImage::Token { name: "Bird" };
        let save = |file: &str, age: u64| {
            let file = fs::File::create(cards.join(file)).unwrap();
            file.set_modified(std::time::SystemTime::now() - Duration::from_secs(age)).unwrap();
        };
        for spec in all.iter().chain([&bird]) {
            save(&spec.filename(), 60);
        }
        let has = |spec: &CardImage| Stored::open(&cards).has(spec);
        // Without Universes Beyond since longer ago.
        save(OWN_ART_MARKER, 90);
        assert_eq!(all.each_ref().map(has), [true, false, true]);
        assert!(has(&bird));
        fs::remove_file(cards.join(OWN_ART_MARKER)).unwrap();
        assert_eq!(all.each_ref().map(has), [false, false, true]);
        assert!(!has(&bird));
        save(&tunnel.filename(), 0);
        save(&ring.filename(), 0);
        assert_eq!(all.each_ref().map(has), [true; 3], "also the next time");
        assert!(!has(&CardImage::Front("Forest")), "there is none");
        let _ = fs::remove_dir_all(&cards);
    }

    #[test]
    fn label_disambiguates_back_face_in_logs() {
        let spec = CardImage::MdfcBack {
            front: "Cragcrown Pathway",
            back: "Timbercrown Pathway",
        };
        assert_eq!(
            spec.label(),
            "Timbercrown Pathway (back of Cragcrown Pathway)"
        );
    }
}
