//! The client's half of card art: the asset paths the app loads, a
//! placeholder for any card image that is not on disk, and the hot reload
//! that swaps real art in as the prefetch lands it. The prefetch itself —
//! which images, their filenames, fetching them from Scryfall — is
//! `crabomination_art`, shared with the server.

use std::path::Path;
use std::sync::Arc;

use ab_glyph::FontVec;
use bevy::asset::io::{
    AssetReader, AssetReaderError, ErasedAssetReader, PathStream, Reader, VecReader,
};
use crabomination_art::{card_back_face_filename, card_filename, note_image_requested};

/// The prefetch's progress ([`crabomination_art::Progress`]) as a resource:
/// the menu reads its counters and [`reload_completed_images`] drains the
/// images it has written.
#[derive(bevy::prelude::Resource, bevy::prelude::Deref, Clone, Default)]
pub struct ImagePrefetch(pub crabomination_art::Progress);

/// Drain freshly downloaded image paths and hot-reload them so any
/// already-spawned placeholder texture swaps to the real art.
pub fn reload_completed_images(
    prefetch: bevy::prelude::Res<ImagePrefetch>,
    asset_server: bevy::prelude::Res<bevy::asset::AssetServer>,
    mut drained_after_finish: bevy::prelude::Local<bool>,
) {
    // Stop taking the mutex every frame forever once the prefetch thread is
    // done: after `finished` is observed, do one final drain and go inert.
    if *drained_after_finish {
        return;
    }
    if prefetch.finished.load(std::sync::atomic::Ordering::Relaxed) {
        *drained_after_finish = true;
    }
    let Ok(mut completed) = prefetch.completed.lock() else {
        return;
    };
    for path in completed.drain(..) {
        for face in crate::card::table_face::made_from(&path) {
            asset_server.reload(face);
        }
        asset_server.reload(path);
    }
}

/// Bevy system: the cards are in the language that is set, once the player has stopped
/// going through them.
pub fn follow_the_language(
    store: bevy::prelude::Res<crate::config::ConfigStore>,
    time: bevy::prelude::Res<bevy::prelude::Time<bevy::prelude::Real>>,
    #[cfg(target_arch = "wasm32")] asset_server: bevy::prelude::Res<bevy::asset::AssetServer>,
    #[cfg(target_arch = "wasm32")] images: bevy::prelude::Res<bevy::asset::Assets<bevy::image::Image>>,
    mut said: bevy::prelude::Local<Option<(String, f32)>>,
) {
    let language = &store.0.gameplay.card_language;
    let now = time.elapsed_secs();
    match &mut *said {
        // `main` has it from the start.
        None => *said = Some((language.clone(), f32::INFINITY)),
        Some((last, since)) if last != language => (*last, *since) = (language.clone(), now),
        Some((_, since)) if now - *since > 0.8 => {
            *since = f32::INFINITY;
            #[cfg(not(target_arch = "wasm32"))]
            crabomination_art::show_language(language);
            #[cfg(target_arch = "wasm32")]
            {
                printed::speak(language);
                for id in images.ids() {
                    if let Some(path) = asset_server.get_path(id).filter(|path| path.path().starts_with("cards")) {
                        asset_server.reload(path);
                    }
                }
            }
        }
        Some(_) => {}
    }
}

/// Round the corners of every card picture on the screen as the card's are: a
/// picture is square, and white outside of them.
pub fn round_card_corners(
    mut pictures: bevy::prelude::Query<
        (&bevy::prelude::ImageNode, &mut bevy::prelude::Node),
        bevy::prelude::Added<bevy::prelude::ImageNode>,
    >,
) {
    use bevy::prelude::{BorderRadius, Val};
    for (picture, mut node) in &mut pictures {
        let is_card = picture.rect.is_none() && picture.image.path().is_some_and(|p| p.path().starts_with("cards"));
        if is_card && node.border_radius == BorderRadius::default() {
            node.border_radius = BorderRadius::all(Val::Percent(CORNER));
        }
    }
}

/// A corner radius in hundredths of the card's width, a little more than the
/// card's own: the white runs a pixel into its edge.
const CORNER: f32 = 5.6;

/// Generated placeholder dimensions: the 63 × 88 card proportion
/// (`card::proxy`).
#[cfg(test)]
const PLACEHOLDER_W: u32 = crate::card::proxy::PROXY_W;
#[cfg(test)]
const PLACEHOLDER_H: u32 = crate::card::proxy::PROXY_H;

/// Load the UI font for placeholder text. Returns `None` if the font file
/// isn't where we expect — the placeholder then renders as a blank white
/// card. Public so the asset-source registration in `main` can load it
/// once and share it with [`CardPlaceholderReader`].
pub fn load_placeholder_font(assets_dir: &Path) -> Option<FontVec> {
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = std::fs::read(assets_dir.join(crate::theme::FONT_PATH)).ok()?;
    // The browser has no filesystem to read it from (the `fs::read` failed
    // and every placeholder was a blank frame), and the asset server's copy
    // is fetched asynchronously, after the reader is built. 150 KB embedded.
    #[cfg(target_arch = "wasm32")]
    let bytes = {
        let _ = assets_dir;
        include_bytes!("../assets/fonts/Inter-Medium.subset.ttf").to_vec()
    };
    FontVec::try_from_vec(bytes).ok()
}

/// Encode a drawn face (`card::proxy`) in `format`. Used by
/// [`CardPlaceholderReader`] to serve a generated card image for a path that
/// has no file on disk; the asset loader decodes by the path's extension, so
/// the bytes must match it.
fn proxy_bytes(face: &crate::card::proxy::ProxyFace, font: Option<&FontVec>, format: image::ImageFormat) -> Vec<u8> {
    let img = image::DynamicImage::ImageRgba8(crate::card::proxy::render_proxy(face, font));
    // JPEG has no alpha channel; the faces are opaque anyway.
    let img = if format == image::ImageFormat::Jpeg { image::DynamicImage::ImageRgb8(img.to_rgb8()) } else { img };
    let mut buf = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut buf), format).expect("encode placeholder to memory");
    buf
}

/// A card's face on the table (`card::table_face`), with the art out of its
/// `picture` (a file's bytes) if there is one.
fn table_face_bytes(face: &crate::card::table_face::TableFace, picture: Option<&[u8]>, font: Option<&FontVec>) -> Vec<u8> {
    let picture = picture.and_then(|bytes| image::load_from_memory(bytes).ok()).map(|p| p.to_rgba8());
    let img = crate::card::table_face::render(face, picture.as_ref(), font);
    quick_png(&img)
}

/// `img` as a file that is read back at once, and never kept.
fn quick_png(img: &image::RgbaImage) -> Vec<u8> {
    let mut buf = Vec::new();
    let fast = image::codecs::png::PngEncoder::new_with_quality(
        &mut buf,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Up,
    );
    img.write_with_encoder(fast).expect("encode a picture to memory");
    buf
}

/// The `usual` card back with the art out of a card's `picture`
/// (`card::back`); as it is while there is none.
fn own_back_bytes(usual: Vec<u8>, window: crate::card::table_face::ArtWindow, picture: &[u8]) -> Vec<u8> {
    let read = |bytes: &[u8]| Some(image::load_from_memory(bytes).ok()?.to_rgba8());
    match (read(&usual), read(picture)) {
        (Some(back), Some(picture)) => quick_png(&crate::card::back::render(back, window, &picture)),
        _ => usual,
    }
}

/// The name-only placeholder for an art-less card: a drawn face that knows
/// just the name (the reader has only the path to go on).
fn placeholder_bytes(name: &str, font: Option<&FontVec>) -> Vec<u8> {
    proxy_bytes(&crate::card::proxy::ProxyFace::named(name), font, image::ImageFormat::Jpeg)
}

/// The face a `cards/proxy_….png` path encodes (`card::proxy`), if it is one.
fn proxy_face_from_asset_path(path: &Path) -> Option<crate::card::proxy::ProxyFace> {
    if path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) != Some("cards") {
        return None;
    }
    crate::card::proxy::parse_proxy_stem(path.file_stem()?.to_str()?)
}

/// The face a `cards/table_….png` path says (`card::table_face`), if it is one.
fn table_face_from_asset_path(path: &Path) -> Option<crate::card::table_face::TableFace> {
    if path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) != Some("cards") {
        return None;
    }
    crate::card::table_face::TableFace::parse(path.file_stem()?.to_str()?)
}

/// What a `cards/cardback_….png` path says (`card::back`), if it is one.
fn own_back_from_asset_path(path: &Path) -> Option<(crate::card::table_face::ArtWindow, String)> {
    if path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) != Some("cards") {
        return None;
    }
    crate::card::back::parse(path.file_stem()?.to_str()?)
}

/// Recover a readable card name from a `cards/<sanitized>.jpg` asset path,
/// for placeholder text. Reversing `sanitize_name` is lossy (we can't
/// restore exact capitalization or punctuation), so we just title-case the
/// de-underscored stem — fine for a placeholder. Returns `None` for any
/// path that isn't a card image, so the reader only ever synthesizes card
/// art (never fonts / models / the cardback).
fn card_name_from_asset_path(path: &Path) -> Option<String> {
    if path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        != Some("cards")
    {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let base = stem.strip_suffix("_back").unwrap_or(stem);
    let name = base
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    (!name.is_empty()).then_some(name)
}

/// Wraps the platform's default file [`AssetReader`] and, for any missing
/// `cards/<name>.jpg`, synthesizes a white name-placeholder on the fly
/// instead of failing — so no placeholder files live on disk. A drawn proxy
/// face (`cards/proxy_….png`) is served the same way, as a PNG.
///
/// The prefetch now runs on a background thread, so a missing card image
/// is either genuinely art-less (a synthesized card or a 404) or simply
/// not downloaded *yet* — both get the name placeholder, and
/// `reload_completed_images` hot-swaps in the real art as downloads land.
/// Any non-card missing path falls through to the inner reader's
/// `NotFound`.
pub struct CardPlaceholderReader {
    inner: Box<dyn ErasedAssetReader>,
    font: Arc<Option<FontVec>>,
}

impl CardPlaceholderReader {
    pub fn new(inner: Box<dyn ErasedAssetReader>, font: Arc<Option<FontVec>>) -> Self {
        Self { inner, font }
    }
}

/// Where the page says the cards' pictures are (`crabomination_art::links`),
/// if it does: `web/index.html` fetches the list before the game starts.
#[cfg(target_arch = "wasm32")]
fn links() -> &'static crabomination_art::links::Links {
    use std::sync::LazyLock;
    static LINKS: LazyLock<crabomination_art::links::Links> = LazyLock::new(|| {
        let text = js_sys::Reflect::get(&js_sys::global(), &"pictures".into()).ok().and_then(|text| text.as_string());
        crabomination_art::links::Links::parse(&text.unwrap_or_default())
    });
    &LINKS
}

/// Cards in another language (`crabomination_art::languages`), in a browser: it asks
/// Scryfall about those that are wanted, some at once, and shows the pictures from there.
#[cfg(target_arch = "wasm32")]
pub mod printed {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Mutex;

    use async_lock::Mutex as Turn;
    use bevy::asset::io::{AssetReader, AssetReaderError, wasm::HttpWasmAssetReader};
    use crabomination_art::languages::{self, ENGLISH, Sides};
    use crabomination_art::links::PICTURES;

    /// Which pictures are wanted, and what Scryfall has said of them.
    struct Known {
        language: &'static str,
        /// The card each file is of: its name is what Scryfall knows it by.
        names: Option<HashMap<String, String>>,
        waiting: Vec<String>,
        said: Option<HashMap<String, Option<Sides>>>,
    }

    static KNOWN: Mutex<Known> = Mutex::new(Known { language: ENGLISH, names: None, waiting: Vec::new(), said: None });

    /// Held by whoever asks for all that are waiting.
    static ASKS: Turn<()> = Turn::new(());

    fn known<T>(of: impl FnOnce(&mut Known) -> T) -> T {
        of(&mut KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    pub fn speak(code: &str) {
        let language = languages::language(code).0;
        known(|known| (known.language, known.said) = (language, None));
    }

    pub fn note(file: &str, name: &str) {
        known(|known| {
            let names = known.names.get_or_insert_default();
            if !names.contains_key(file) {
                names.insert(file.into(), name.into());
            }
        });
    }

    /// Where on [`PICTURES`] the picture of `file` is in the language that is set, if it is
    /// printed in it.
    pub(super) async fn picture(file: &str) -> Option<String> {
        let name = known(|known| {
            let name = known.names.as_ref()?.get(file).filter(|_| known.language != ENGLISH)?.clone();
            if !known.waiting.contains(&name) {
                known.waiting.push(name.clone());
            }
            Some(name)
        })?;
        let turn = ASKS.lock().await;
        if known(|known| !known.said.as_ref().is_some_and(|said| said.contains_key(&name))) {
            // More are wanted in the same breath. And Scryfall wants no more than two
            // questions a second.
            sleep(300).await;
            ask(&name).await;
        }
        drop(turn);
        let sides = known(|known| known.said.as_ref()?.get(&name)?.clone())?;
        let url = if file.ends_with("_back.jpg") { sides.back } else { sides.front }?;
        Some(url.strip_prefix(PICTURES)?.trim_start_matches('/').to_string())
    }

    async fn ask(name: &str) {
        let (language, names) = known(|known| {
            let said = known.said.get_or_insert_default();
            let mut names = std::mem::take(&mut known.waiting);
            names.retain(|other| other != name && !said.contains_key(other));
            names.insert(0, name.into());
            let fit = languages::that_fit(&names.iter().map(String::as_str).collect::<Vec<_>>());
            known.waiting = names.split_off(fit);
            (known.language, names)
        });
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut found: Vec<Option<Sides>> = vec![None; names.len()];
        for full_art in [true, false] {
            let Some(question) = languages::question(language, full_art, &names) else { continue };
            let Some((host, path)) = question.split_once("/cards/") else { continue };
            // Nothing is found of cards that aren't printed in it, or the line is down.
            let json = get(&format!("{host}/cards"), path).await.unwrap_or_default();
            for (have, more) in found.iter_mut().zip(languages::answer(&json, &names).unwrap_or_default()) {
                if have.is_none() {
                    *have = more;
                }
            }
            sleep(500).await;
        }
        known(|known| {
            if known.language == language {
                let names = names.iter().map(|name| name.to_string());
                known.said.get_or_insert_default().extend(names.zip(found));
            }
        });
    }

    /// What is at `path` on `host`.
    pub(super) async fn get(host: &str, path: &str) -> Option<Vec<u8>> {
        let read = async {
            let mut bytes = Vec::new();
            let there = HttpWasmAssetReader::new(host.to_string());
            let mut file = AssetReader::read(&there, Path::new(path)).await?;
            bevy::asset::AsyncReadExt::read_to_end(&mut file, &mut bytes).await?;
            Ok::<_, AssetReaderError>(bytes)
        };
        read.await.ok()
    }

    async fn sleep(ms: i32) {
        let promise = js_sys::Promise::new(&mut |done, _| {
            if let Some(window) = web_sys::window() {
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
            }
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }
}

impl CardPlaceholderReader {
    /// The file at `path`, or nothing where there is none.
    async fn bytes_of(&self, path: &Path) -> Vec<u8> {
        let mut bytes = Vec::new();
        if let Ok(mut file) = self.open(path).await
            && bevy::asset::AsyncReadExt::read_to_end(&mut file, &mut bytes).await.is_err()
        {
            bytes.clear();
        }
        bytes
    }

    /// The file at `path`. A card's picture that the page doesn't have itself
    /// but says where to find ([`links`]) comes from there.
    async fn open<'a>(&'a self, path: &'a Path) -> Result<Box<dyn Reader + 'a>, AssetReaderError> {
        #[cfg(target_arch = "wasm32")]
        if path.starts_with("cards")
            && let Some(file) = path.file_name().and_then(|file| file.to_str())
        {
            use crabomination_art::links::PICTURES;
            if let Some(there) = printed::picture(file).await
                && let Some(bytes) = printed::get(PICTURES, &there).await
            {
                return Ok(Box::new(VecReader::new(bytes)));
            }
            if let Some(there) = links().path(file) {
                // Whatever is wrong there, the card is still drawn with its name.
                let bytes = printed::get(PICTURES, &there).await;
                return Ok(Box::new(VecReader::new(bytes.ok_or_else(|| AssetReaderError::NotFound(path.to_path_buf()))?)));
            }
        }
        self.inner.read(path).await
    }
}

impl AssetReader for CardPlaceholderReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        if let Some(face) = table_face_from_asset_path(path) {
            let bytes =
                if face.art.is_empty() { Vec::new() } else { self.bytes_of(&path.with_file_name(&face.art)).await };
            let picture = (!bytes.is_empty()).then_some(&bytes[..]);
            let face = table_face_bytes(&face, picture, self.font.as_ref().as_ref());
            return Ok(Box::new(VecReader::new(face)) as Box<dyn Reader + 'a>);
        }
        if let Some((window, art)) = own_back_from_asset_path(path) {
            let usual = self.bytes_of(Path::new(crate::card::CARD_BACK_PATH)).await;
            let picture = self.bytes_of(&path.with_file_name(art)).await;
            let back = own_back_bytes(usual, window, &picture);
            return Ok(Box::new(VecReader::new(back)) as Box<dyn Reader + 'a>);
        }
        match self.open(path).await {
            Ok(reader) => Ok(reader),
            Err(AssetReaderError::NotFound(_)) => {
                let font = self.font.as_ref().as_ref();
                // A drawn token face first (its path encodes the face), then
                // any other missing card image by its name.
                let bytes = match proxy_face_from_asset_path(path) {
                    Some(face) => Some(proxy_bytes(&face, font, image::ImageFormat::Png)),
                    None => card_name_from_asset_path(path).map(|name| placeholder_bytes(&name, font)),
                };
                match bytes {
                    Some(bytes) => Ok(Box::new(VecReader::new(bytes)) as Box<dyn Reader + 'a>),
                    None => Err(AssetReaderError::NotFound(path.to_path_buf())),
                }
            }
            Err(e) => Err(e),
        }
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.inner.read_meta(path).await
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        self.inner.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.inner.is_directory(path).await
    }
}

/// The asset directory card art is downloaded into (`<dir>/cards/…`), for
/// asking whether a card's real art is on disk.
#[derive(bevy::prelude::Resource, Clone)]
pub struct CardArtDir(pub std::path::PathBuf);

impl CardArtDir {
    /// Whether real art for `name` has been downloaded, or in a browser is
    /// known to be somewhere.
    pub fn has_art(&self, name: &str) -> bool {
        let file = if is_back_face(name) { card_back_face_filename(name) } else { card_filename(name) };
        #[cfg(target_arch = "wasm32")]
        return links().has(&file);
        #[cfg(not(target_arch = "wasm32"))]
        self.0.join("cards").join(file).is_file()
    }

    /// Whether `name`'s downloaded token art shows a token of these colours
    /// and base P/T. Token art is fetched by name, so the "Soldier" on disk
    /// can be a red 1/1 where this one is white; art saved with no face
    /// record (before it was kept) is taken as fitting.
    pub fn has_fitting_token_art(&self, name: &str, colors: &[crabomination::mana::Color], pt: Option<(i32, i32)>) -> bool {
        use crabomination::mana::Color as C;
        if !self.has_art(name) {
            return false;
        }
        let letters: String = colors
            .iter()
            .map(|c| match c {
                C::White => 'W',
                C::Blue => 'U',
                C::Black => 'B',
                C::Red => 'R',
                C::Green => 'G',
            })
            .collect();
        #[cfg(target_arch = "wasm32")]
        let face = links().token(&card_filename(name));
        #[cfg(not(target_arch = "wasm32"))]
        let face = crabomination_art::read_token_face(&self.0.join("cards"), name);
        face.is_none_or(|face| face.fits(&letters, pt))
    }
}

/// Asset path relative to the assets/ root, for use with Bevy's AssetServer.
/// The name of a double-faced card's back face gets that face's own image,
/// which is kept under another file name: a transformed permanent or an MDFC
/// played as its back asked for the front's.
pub fn card_asset_path(name: &str) -> String {
    if is_back_face(name) { card_back_face_asset_path(name) } else { card_front_asset_path(name) }
}

/// Whether `name` is printed on the back of a double-faced card. Kept per
/// name: the catalog builds the card anew each time it is asked.
fn is_back_face(name: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static KNOWN: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);
    let Ok(mut known) = KNOWN.lock() else { return false };
    if let Some(back) = known.get(name) {
        return *back;
    }
    let back = crabomination::catalog::lookup_by_name(name)
        .is_some_and(|def| def.back_face.is_some_and(|back| back.name == name));
    known.insert(name.to_string(), back);
    back
}

/// [`card_asset_path`] for a name known to be a card's front, which needs no
/// look in the catalog (the first one indexes every card, too long a wait
/// for the menu's opening frame).
pub fn card_front_asset_path(name: &str) -> String {
    if name == crabomination::horde::NAME {
        // Nobody printed it.
        let does = ["Its creatures have haste and must attack", "Damage to it takes cards off its library"];
        let face = crate::card::proxy::ProxyFace { type_line: "Everybody's Opponent".into(), keywords: does.map(Into::into).into(), ..crate::card::proxy::ProxyFace::named(name) };
        return crate::card::proxy::proxy_asset_path(&face);
    }
    let file = card_filename(name);
    #[cfg(target_arch = "wasm32")]
    printed::note(&file, name);
    note_image_requested(file.clone());
    format!("cards/{file}")
}

/// Asset path for an MDFC back-face image.
pub fn card_back_face_asset_path(name: &str) -> String {
    let file = card_back_face_filename(name);
    #[cfg(target_arch = "wasm32")]
    printed::note(&file, name);
    note_image_requested(file.clone());
    format!("cards/{file}")
}

/// Queue the art for every card dealt into a match this client runs, so a
/// card's image is usually on disk before it is drawn. Downloads behind
/// anything already on screen; a remote match's cards download as they are
/// shown instead, since the client never sees the decks.
pub fn want_match_art(state: &crabomination::game::GameState) {
    let players = state.players.iter().flat_map(|p| {
        p.library.iter().chain(&p.hand).chain(&p.graveyard).chain(p.command.iter()).chain(p.sideboard.iter())
    });
    for card in players.chain(&state.battlefield).chain(&state.exile) {
        crabomination_art::note_definition_wanted(&card.definition);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The paths the app loads are `cards/` plus the art crate's filenames,
    /// which is where the prefetch writes them.
    #[test]
    fn card_asset_paths_name_the_prefetched_files() {
        assert_eq!(card_asset_path("Lightning Bolt"), "cards/lightning_bolt.jpg");
        assert_eq!(card_asset_path("Reduce // Rubble"), "cards/reduce____rubble.jpg");
        assert_eq!(card_back_face_asset_path("Timbercrown Pathway"), "cards/timbercrown_pathway_back.jpg");
        // A back face asked for by name (a permanent showing it) is the back's
        // image: asked for as "timbercrown_pathway.jpg", it never had any art.
        assert_eq!(card_asset_path("Timbercrown Pathway"), "cards/timbercrown_pathway_back.jpg");
        assert_eq!(card_asset_path("Cragcrown Pathway"), "cards/cragcrown_pathway.jpg");
        assert_eq!(card_asset_path("Insectile Aberration"), "cards/insectile_aberration_back.jpg");
        assert_eq!(card_asset_path("Delver of Secrets"), "cards/delver_of_secrets.jpg");
    }

    #[test]
    fn placeholder_bytes_are_a_card_proportioned_jpeg() {
        // The reader serves these bytes for a missing card image, whose path
        // ends `.jpg`. No font here → blank white card, still decodable.
        let bytes = placeholder_bytes("Awesome Presentation", None);
        assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Jpeg);
        let img = image::load_from_memory(&bytes).expect("placeholder must decode");
        assert_eq!((img.width(), img.height()), (PLACEHOLDER_W, PLACEHOLDER_H));
    }

    #[test]
    fn card_name_recovered_from_asset_path() {
        use std::path::Path;
        assert_eq!(
            card_name_from_asset_path(Path::new("cards/awesome_presentation.jpg")).as_deref(),
            Some("Awesome Presentation"),
        );
        // Back-face suffix is stripped; non-card paths are ignored.
        assert_eq!(
            card_name_from_asset_path(Path::new("cards/searstep_pathway_back.jpg")).as_deref(),
            Some("Searstep Pathway"),
        );
        assert_eq!(card_name_from_asset_path(Path::new("fonts/ui.ttf")), None);
        assert_eq!(card_name_from_asset_path(Path::new("cardback.png")), None);
    }

    #[test]
    fn reader_synthesizes_placeholder_for_missing_card_but_not_other_paths() {
        use bevy::asset::AsyncReadExt;
        use bevy::asset::io::{
            AssetReader, AssetReaderError, ErasedAssetReader, PathStream, Reader,
        };
        use bevy::tasks::block_on;
        use std::path::Path;

        // Inner reader that reports every path as missing.
        struct AlwaysMissing;
        impl AssetReader for AlwaysMissing {
            async fn read<'a>(
                &'a self,
                path: &'a Path,
            ) -> Result<impl Reader + 'a, AssetReaderError> {
                Err::<bevy::asset::io::VecReader, _>(AssetReaderError::NotFound(path.to_path_buf()))
            }
            async fn read_meta<'a>(
                &'a self,
                path: &'a Path,
            ) -> Result<impl Reader + 'a, AssetReaderError> {
                Err::<bevy::asset::io::VecReader, _>(AssetReaderError::NotFound(path.to_path_buf()))
            }
            async fn read_directory<'a>(
                &'a self,
                path: &'a Path,
            ) -> Result<Box<PathStream>, AssetReaderError> {
                Err(AssetReaderError::NotFound(path.to_path_buf()))
            }
            async fn is_directory<'a>(&'a self, _path: &'a Path) -> Result<bool, AssetReaderError> {
                Ok(false)
            }
        }

        let reader = CardPlaceholderReader::new(
            Box::new(AlwaysMissing) as Box<dyn ErasedAssetReader>,
            std::sync::Arc::new(None),
        );

        // Missing card image → a synthesized placeholder is served, in the
        // format the path's extension tells the loader to expect.
        let mut r = block_on(AssetReader::read(&reader, Path::new("cards/test_card.jpg")))
            .expect("missing card image must be served a placeholder");
        let mut bytes = Vec::new();
        block_on(AsyncReadExt::read_to_end(&mut r, &mut bytes)).unwrap();
        assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Jpeg);
        let img = image::load_from_memory(&bytes).expect("served bytes must decode");
        assert_eq!((img.width(), img.height()), (PLACEHOLDER_W, PLACEHOLDER_H));
        // A drawn proxy face keeps its `.png` path and is served as a PNG.
        let proxy = crate::card::proxy::proxy_asset_path(&crate::card::proxy::ProxyFace::named("Goblin"));
        let mut r = block_on(AssetReader::read(&reader, Path::new(&proxy))).expect("proxy served");
        let mut bytes = Vec::new();
        block_on(AsyncReadExt::read_to_end(&mut r, &mut bytes)).unwrap();
        assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Png);

        // So is a card's face on the table, with its art still to come.
        let face = crate::card::table_face::TableFace {
            name: "Goblin".into(),
            colors: Vec::new(),
            window: crate::card::table_face::ArtWindow::Usual,
            strip: true,
            art: "goblin.jpg".into(),
        };
        let path = face.path().unwrap();
        let mut r = block_on(AssetReader::read(&reader, Path::new(&path))).expect("table face served");
        let mut bytes = Vec::new();
        block_on(AsyncReadExt::read_to_end(&mut r, &mut bytes)).unwrap();
        assert!(image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).is_ok());

        // A missing non-card path is NOT synthesized — it still 404s.
        assert!(block_on(AssetReader::read(&reader, Path::new("fonts/ui.ttf"))).is_err());
    }
}

