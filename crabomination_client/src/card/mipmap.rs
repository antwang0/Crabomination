//! On-load mipmap generation for card-face textures.
//!
//! Cards lie flat on the table and are viewed at a steep, foreshortened
//! angle, so their textures are heavily minified — especially opponent
//! boards and cards at the back of the table. Bevy's image loader produces
//! a single mip level, which makes the configured 16× anisotropic filter
//! (see `ImagePlugin` in `main.rs`) a no-op: with no mip chain to sample
//! from, minified card text shimmers and aliases into mush.
//!
//! There is no built-in CPU mipmap generator in this Bevy version, so we
//! build one ourselves: whenever a `cards/…` (or the shared `cardback`)
//! `Image` finishes loading, it is held back from the GPU while its full mip
//! chain is built off the main thread, then handed over with the chain, GPU
//! only ([`generate_card_mipmaps`]). wgpu uploads the packed mips straight
//! from `Image::data` (`create_texture_with_data`), so this is all that's
//! needed for the sampler's mip + anisotropy settings to start doing their
//! job.

use bevy::asset::AssetEvent;
use bevy::image::Image;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};

/// True for the RGBA8 formats the image loader emits — the only formats our
/// byte-level box filter knows how to downsample.
fn is_rgba8(format: TextureFormat) -> bool {
    matches!(format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm)
}

/// Decode an 8-bit sRGB-encoded channel to linear light in `0.0..=1.0`.
fn srgb_to_linear(byte: u8) -> f32 {
    let s = byte as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Encode a linear-light value back to an 8-bit sRGB channel (rounded).
///
/// Exact, without a `powf` per call: sRGB byte `k` covers the linear values
/// from where `k - 0.5` would round up to where `k + 0.5` would, so the byte
/// is the number of those 255 thresholds at or below `linear` — a binary
/// search over a table built once. (The chain below encodes every output
/// channel of every mip, ~800 k per card image.)
fn linear_to_srgb(linear: f32) -> u8 {
    static THRESHOLDS: std::sync::OnceLock<[f32; 255]> = std::sync::OnceLock::new();
    let thresholds = THRESHOLDS.get_or_init(|| {
        std::array::from_fn(|i| {
            let s = (i as f32 + 0.5) / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        })
    });
    thresholds.partition_point(|&t| t <= linear) as u8
}

/// Whether `path` names a card-face texture we want mipmapped (the per-card
/// `cards/…` images plus the shared card back).
fn is_card_texture(path: &str) -> bool {
    path.starts_with("cards/") || path == "cardback.png"
}

/// The full mip chain of an RGBA8 image — every level after the base, each a
/// 2×2 downsample of the one above, packed after `base` — and the level
/// count. The caller has checked the shape ([`mippable`]).
///
/// For sRGB-encoded images (the card faces) the RGB channels are decoded to
/// **linear light**, averaged there, then re-encoded — a gamma-correct box
/// filter. Averaging the raw sRGB bytes instead (the naive path) biases mid
/// mips toward a muddy mid-gray and visibly softens dark card text against
/// light frames; doing it in linear light keeps edge contrast, which is what
/// the table card actually samples at its oblique angle. Alpha is already
/// linear, so it (and genuinely-linear `Rgba8Unorm` images) box-averages
/// directly.
fn mip_chain(base: Vec<u8>, width: u32, height: u32, srgb: bool) -> (Vec<u8>, u32) {
    // 256-entry sRGB→linear decode table. Cheaper than calling `powf` four
    // times per channel per output texel.
    let decode: [f32; 256] = std::array::from_fn(|i| srgb_to_linear(i as u8));

    /// Average a single channel across a 2×2 block, in linear light when
    /// `srgb` (RGB channels) and directly otherwise (alpha / linear formats).
    #[inline]
    fn avg(samples: [u8; 4], srgb: bool, decode: &[f32; 256]) -> u8 {
        if srgb {
            let lin = samples.iter().map(|&b| decode[b as usize]).sum::<f32>() / 4.0;
            linear_to_srgb(lin)
        } else {
            let sum: u32 = samples.iter().map(|&b| b as u32).sum();
            ((sum + 2) / 4) as u8
        }
    }

    // Each level is read back out of `packed` (the base is moved in, not
    // copied), so the chain costs the new levels' bytes and nothing else.
    let mut packed = base;
    packed.reserve(packed.len() / 3 + 64);
    let mut prev_at = 0usize;
    let (mut pw, mut ph) = (width, height);
    let mut levels = 1u32;
    let mut next = Vec::new();
    while pw > 1 || ph > 1 {
        let nw = (pw / 2).max(1);
        let nh = (ph / 2).max(1);
        next.clear();
        next.resize((nw as usize) * (nh as usize) * 4, 0u8);
        let prev = &packed[prev_at..prev_at + (pw as usize) * (ph as usize) * 4];
        for y in 0..nh {
            for x in 0..nw {
                // 2×2 source block, clamped at odd edges so a non-power-of-two
                // dimension's final column/row still averages real pixels.
                let sx0 = (x * 2).min(pw - 1);
                let sx1 = (x * 2 + 1).min(pw - 1);
                let sy0 = (y * 2).min(ph - 1);
                let sy1 = (y * 2 + 1).min(ph - 1);
                let texel = |sx: u32, sy: u32, c: u32| -> u8 { prev[((sy * pw + sx) * 4 + c) as usize] };
                for c in 0..4 {
                    let block = [texel(sx0, sy0, c), texel(sx1, sy0, c), texel(sx0, sy1, c), texel(sx1, sy1, c)];
                    // Channel 3 is alpha — always linear, never gamma-decoded.
                    let chan_srgb = srgb && c < 3;
                    next[((y * nw + x) * 4 + c) as usize] = avg(block, chan_srgb, &decode);
                }
            }
        }
        prev_at = packed.len();
        packed.extend_from_slice(&next);
        pw = nw;
        ph = nh;
        levels += 1;
    }
    (packed, levels)
}

/// The inputs [`mip_chain`] needs from `image`, if it is an RGBA8 image
/// with CPU-side data and no mips yet: `(width, height, srgb)`.
fn mippable(image: &Image) -> Option<(u32, u32, bool)> {
    let format = image.texture_descriptor.format;
    if image.texture_descriptor.mip_level_count > 1 || !is_rgba8(format) {
        return None;
    }
    let size = image.texture_descriptor.size;
    let (width, height) = (size.width, size.height);
    let bytes = image.data.as_ref()?.len();
    if (width <= 1 && height <= 1) || bytes != (width as usize) * (height as usize) * 4 {
        return None;
    }
    Some((width, height, format == TextureFormat::Rgba8UnormSrgb))
}

/// Generate a full mip chain for an RGBA8 [`Image`] in place. No-op (and
/// `false`) if the image already carries mips, isn't RGBA8, or has no
/// CPU-side data. For images built at runtime (the felt); loaded card art
/// goes through [`generate_card_mipmaps`], off the main thread.
pub fn generate_mipmaps(image: &mut Image) -> bool {
    let Some((width, height, srgb)) = mippable(image) else { return false };
    let Some(base) = image.data.take() else { return false };
    let (packed, levels) = mip_chain(base, width, height, srgb);
    give_chain(image, packed, levels);
    true
}

/// Not a texture that can be written to: for one of the same size, Bevy
/// writes a changed image into the texture it had, and only its first level.
/// The smaller ones stayed the old picture's (a card's chosen art over its
/// usual art).
fn give_chain(image: &mut Image, packed: Vec<u8>, levels: u32) {
    image.texture_descriptor.mip_level_count = levels;
    image.texture_descriptor.usage.remove(TextureUsages::COPY_DST);
    image.data = Some(packed);
}

/// A mip chain being built on the async compute pool, for the image `id`.
pub struct MipJob {
    id: AssetId<Image>,
    task: bevy::tasks::Task<(Vec<u8>, u32)>,
}

/// Give each freshly-loaded card-face image a mip chain before it reaches the
/// GPU, then let go of its CPU copy.
///
/// The chain is built on the async compute pool, not in the frame: a card
/// image is 745×1040 and its chain ~800 k gamma-correct averages, which in
/// the `play` and `dev` builds — where the client crate is unoptimized —
/// was a visible stall per image when a board or a deck loaded at once.
///
/// It must not reach the GPU without its mips, or it is uploaded twice (and
/// shimmers, unfiltered, for the frames in between). So the frame an image
/// arrives this system — in `Last`, after the frame's asset events and
/// before the render world extracts — withholds it from the render world
/// (`asset_usage = MAIN_WORLD`), and hands it back with its chain as
/// `RENDER_WORLD` alone: uploaded once, with mips, after which Bevy drops the
/// main world's copy of the pixels (~4 MB a card, about 600 MB over a pod's
/// table). The texture's size and format stay in the main world for the UI.
/// Until then a new card's face waits for its texture, as it waits for the
/// file to load. A card image reloaded by the art prefetch (a placeholder
/// swapped for real art) arrives as a fresh one and goes through the same.
pub fn generate_card_mipmaps(
    mut events: MessageReader<AssetEvent<Image>>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut jobs: Local<Vec<MipJob>>,
    mut redraw: MessageWriter<bevy::window::RequestRedraw>,
) {
    use bevy::asset::RenderAssetUsages;
    let mut landed = Vec::new();
    for event in events.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id } | AssetEvent::LoadedWithDependencies { id }) =
            event
        else {
            continue;
        };
        // Immutable look first: `get_mut` fires another `Modified`.
        let Some(image) = images.get(*id) else { continue };
        // Fresh from the loader: pixels, one level, bound for the GPU. An
        // image this system is holding (`MAIN_WORLD`) or has finished
        // (mipped, pixels handed off) doesn't match.
        if !image.asset_usage.contains(RenderAssetUsages::RENDER_WORLD) {
            continue;
        }
        let Some((width, height, srgb)) = mippable(image) else { continue };
        let is_card =
            asset_server.get_path(*id).is_some_and(|p| is_card_texture(&p.path().to_string_lossy()));
        if !is_card {
            continue;
        }
        let Some(base) = image.data.clone() else { continue };
        if let Some(mut held) = images.get_mut(*id) {
            held.asset_usage = RenderAssetUsages::MAIN_WORLD;
        }
        let task = bevy::tasks::AsyncComputeTaskPool::get()
            .spawn(async move { mip_chain(base, width, height, srgb) });
        // A fresh image under an id with a chain still building is a reload:
        // the old chain is for pixels that are gone (dropping its task
        // cancels it).
        jobs.retain(|j| j.id != *id);
        jobs.push(MipJob { id: *id, task });
    }
    // Nobody shows it any more (a pack that has been passed on): dropping its
    // task cancels it, and the pictures that are shown get their turn.
    jobs.retain(|j| images.contains(j.id));
    jobs.retain_mut(|job| {
        let Some((packed, levels)) =
            bevy::tasks::block_on(bevy::tasks::futures_lite::future::poll_once(&mut job.task))
        else {
            return true;
        };
        // Released only onto the image it was built from.
        if images.get(job.id).is_some_and(|img| {
            img.texture_descriptor.mip_level_count == 1
                && img.data.as_ref().is_some_and(|d| packed.len() > d.len() && packed.starts_with(d))
        }) && let Some(mut image) = images.get_mut(job.id)
        {
            give_chain(&mut image, packed, levels);
            image.asset_usage = RenderAssetUsages::RENDER_WORLD;
            landed.push(job.id);
        }
        false
    });
    if let (Some(mut materials), false) = (materials, landed.is_empty()) {
        renew_materials(&mut materials, &landed);
    }
    if !jobs.is_empty() {
        redraw.write(bevy::window::RequestRedraw);
    }
}

/// Mark the materials that show one of `images` as changed. A material holds
/// on to the texture its image had when it was prepared: a card on the table
/// kept its placeholder after its art had landed, for as long as it lay there.
fn renew_materials(materials: &mut Assets<StandardMaterial>, images: &[AssetId<Image>]) {
    let shows = |m: &StandardMaterial| m.base_color_texture.as_ref().is_some_and(|t| images.contains(&t.id()));
    let stale: Vec<_> = materials.iter().filter(|(_, m)| shows(m)).map(|(id, _)| id).collect();
    for id in stale {
        if let Some(material) = materials.get_mut(id) {
            material.into_inner();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::Extent3d;

    fn solid_rgba8(w: u32, h: u32) -> Image {
        let mut img = Image::new_fill(
            Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            bevy::render::render_resource::TextureDimension::D2,
            &[200, 100, 50, 255],
            TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        );
        img.texture_descriptor.mip_level_count = 1;
        img
    }

    #[test]
    fn builds_full_chain_and_is_idempotent() {
        let mut img = solid_rgba8(64, 64);
        assert!(generate_mipmaps(&mut img));
        // floor(log2(64)) + 1 = 7 levels.
        assert_eq!(img.texture_descriptor.mip_level_count, 7);
        // Packed data = sum of every level's byte footprint.
        let mut expected = 0usize;
        let (mut w, mut h) = (64u32, 64u32);
        loop {
            expected += (w * h * 4) as usize;
            if w == 1 && h == 1 {
                break;
            }
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        assert_eq!(img.data.as_ref().unwrap().len(), expected);
        // A solid fill must average to (within sRGB round-trip rounding) the
        // same colour at every level.
        for (got, want) in img.data.as_ref().unwrap()[..4].iter().zip([200, 100, 50, 255]) {
            assert!((*got as i32 - want).abs() <= 1, "got {got}, want ~{want}");
        }
        // Another picture of its size gets its own texture, not the first
        // level of this one's.
        assert!(!img.texture_descriptor.usage.contains(TextureUsages::COPY_DST));
        // Second pass is a no-op.
        assert!(!generate_mipmaps(&mut img));
    }

    #[test]
    fn a_landed_picture_renews_the_materials_that_show_it() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        app.init_asset::<Image>().init_asset::<StandardMaterial>();
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let [bolt, bear] = [images.add(solid_rgba8(4, 4)), images.add(solid_rgba8(4, 4))];
        let showing = |image: &Handle<Image>| StandardMaterial { base_color_texture: Some(image.clone()), ..default() };
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let [on_table, _other, _felt] =
            [showing(&bolt), showing(&bear), StandardMaterial::default()].map(|m| materials.add(m));
        app.update();
        app.world_mut().resource_mut::<Messages<AssetEvent<StandardMaterial>>>().clear();
        renew_materials(&mut app.world_mut().resource_mut::<Assets<StandardMaterial>>(), &[bolt.id()]);
        app.update();
        let events = app.world().resource::<Messages<AssetEvent<StandardMaterial>>>();
        let renewed: Vec<_> = events.iter_current_update_messages().collect();
        assert_eq!(renewed, [&AssetEvent::Modified { id: on_table.id() }]);
    }

    #[test]
    fn srgb_average_is_gamma_correct() {
        // A 2×1 black/white sRGB image: gamma-correct downsampling must land
        // near the linear midpoint (~188), NOT the naive sRGB midpoint (~128).
        let mut img = Image::new(
            Extent3d { width: 2, height: 1, depth_or_array_layers: 1 },
            bevy::render::render_resource::TextureDimension::D2,
            vec![0, 0, 0, 255, 255, 255, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        );
        img.texture_descriptor.mip_level_count = 1;
        assert!(generate_mipmaps(&mut img));
        // Mip 1 is a single texel, packed right after the 2-texel base.
        let mip1 = &img.data.as_ref().unwrap()[8..12];
        assert!(mip1[0] >= 180 && mip1[0] <= 196, "expected ~188, got {}", mip1[0]);
        assert_eq!(mip1[3], 255); // alpha averaged linearly: (255+255)/2
    }

    /// The table-driven encoder rounds exactly as the formula it replaced.
    #[test]
    fn linear_to_srgb_matches_the_formula() {
        let formula = |linear: f32| -> u8 {
            let l = linear.clamp(0.0, 1.0);
            let s = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            (s * 255.0 + 0.5) as u8
        };
        let mut off = 0;
        for i in 0..=100_000 {
            let l = i as f32 / 100_000.0;
            let (a, b) = (linear_to_srgb(l), formula(l));
            assert!((a as i32 - b as i32).abs() <= 1, "{l}: {a} vs {b}");
            off += (a != b) as u32;
        }
        // Off by one only right at a rounding boundary, where the two
        // computations' float error decides.
        assert!(off < 50, "{off} of 100k values differ");
        for b in 0..=255u8 {
            assert_eq!(linear_to_srgb(srgb_to_linear(b)), b, "round trip of {b}");
        }
    }

    #[test]
    fn non_power_of_two_terminates() {
        let mut img = solid_rgba8(745, 1040);
        assert!(generate_mipmaps(&mut img));
        assert_eq!(img.texture_descriptor.mip_level_count, 11); // floor(log2(1040)) + 1
    }
}
