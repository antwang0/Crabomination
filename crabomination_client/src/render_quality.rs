use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::smaa::SmaaPreset;
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, WgpuFeatures};
use bevy::render::renderer::{RenderAdapter, RenderDevice};

/// Message fired when the user selects a new quality preset from the menu.
#[derive(Message, Clone, Copy)]
pub struct ChangeQuality(pub RenderQuality);

/// Render quality preset, selectable from the in-game menu.
///
/// Controls shadow map resolution, anti-aliasing, and mesh detail.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RenderQuality {
    Low,
    /// The default: antialiasing, bloom and sharpening on at modest cost.
    /// Low turns all of them off, so a first launch there showed none of
    /// the post-processing the client is tuned around.
    #[default]
    Medium,
    High,
    Ultra,
}

impl RenderQuality {
    pub const ALL: [RenderQuality; 4] = [
        RenderQuality::Low,
        RenderQuality::Medium,
        RenderQuality::High,
        RenderQuality::Ultra,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Med",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    /// Shadow map resolution (pixels per side, per cascade). Higher =
    /// sharper shadows.
    ///
    /// The key light has two cascades fitted to the table
    /// (`systems::shadows`), so each texel lands on it: at 4096 a texel is
    /// under a hundredth of a unit, smaller than a screen pixel at the home
    /// pose, and Ultra stops there — 8192 cost 256 MiB a cascade (1 GiB over
    /// the four the default config drew) for nothing a screen can show. Low
    /// is 1024: 512 across a fitted table drew visibly stepped edges.
    pub fn shadow_map_size(self) -> usize {
        match self {
            Self::Low => 1024,
            Self::Medium => 2048,
            Self::High | Self::Ultra => 4096,
        }
    }

    /// SMAA anti-aliasing preset. `None` disables SMAA entirely.
    ///
    /// Only Medium runs it, over its 2x MSAA. High and Ultra have 4x MSAA,
    /// which already smooths every geometry edge, and SMAA's edge detection
    /// also finds the edges *inside* textures — the card's print: measured
    /// on a card's text box at High (1920x1080), the post pass took 10 % of
    /// the text's edge energy (Laplacian 286.6 → 258.7) for no visible gain
    /// on card or chip edges, the tapped card's slanted ones included.
    pub fn smaa_preset(self) -> Option<SmaaPreset> {
        match self {
            Self::Low | Self::High | Self::Ultra => None,
            Self::Medium => Some(SmaaPreset::Low),
        }
    }

    /// HDR + bloom post-processing for the main camera. `None` disables it
    /// entirely (Low quality — keeps the cheapest path free of the extra HDR
    /// render target and bloom mip chain, mirroring the SMAA gating).
    ///
    /// We deliberately do **not** use `Bloom::NATURAL`: it is energy-conserving
    /// with a zero threshold, so it blooms every pixel — including the
    /// normally-lit card art — and the whole table reads as a soft haze. Here
    /// we want only genuinely bright, over-bright (HDR > 1.0) highlights to
    /// glow: specular pops, and later the emissive overlays / counters. So we
    /// run an *additive* bloom behind a ~1.0 prefilter threshold, which leaves
    /// lit card midtones crisp and only adds glow on top of the brightest
    /// pixels. Any camera carrying a `Bloom` component must also carry the
    /// `Hdr` marker — see `setup_scene` / `apply_render_quality_change`.
    pub fn bloom(self) -> Option<Bloom> {
        match self {
            Self::Low => None,
            _ => Some(Bloom {
                intensity: 0.2,
                composite_mode: BloomCompositeMode::Additive,
                prefilter: BloomPrefilter { threshold: 1.0, threshold_softness: 0.5 },
                ..Bloom::NATURAL
            }),
        }
    }

    /// Contrast-adaptive sharpening for the main camera. `None` on Low.
    ///
    /// Card faces lie flat and minified at the table's oblique angle, so even
    /// with a mip chain + 16× anisotropy they read softer than the
    /// screen-space Alt-zoom popup (which samples mip 0 at ~1:1 and skips
    /// tonemapping entirely). A light CAS pass recovers edge contrast on the
    /// rendered 3-D output and visibly tightens card text. Gated off on Low
    /// because that tier has no MSAA/SMAA — sharpening aliased edges there
    /// would amplify shimmer rather than help.
    ///
    /// Always `None` in the browser: Bevy 0.19's CAS shader binds a 4-byte
    /// uniform, WebGL2 lacks `BUFFER_BINDINGS_NOT_16_BYTE_ALIGNED`, and the
    /// invalid pipeline is a render validation error that quits the app on
    /// its first frame.
    pub fn sharpening(self) -> Option<ContrastAdaptiveSharpening> {
        match self {
            _ if cfg!(target_arch = "wasm32") => None,
            Self::Low => None,
            _ => Some(ContrastAdaptiveSharpening {
                enabled: true,
                // Below the 0.6 default: enough to crisp up card text without
                // the ringing/halos a stronger pass leaves on high-contrast art.
                sharpening_strength: 0.5,
                denoise: false,
            }),
        }
    }

    /// Number of arc segments per corner on card meshes. Higher = smoother corners.
    pub fn corner_segments(self) -> usize {
        match self {
            Self::Low => 3,
            Self::Medium => 5,
            Self::High => 8,
            Self::Ultra => 12,
        }
    }

    /// MSAA sample count. Higher = smoother geometry edges at increased GPU cost.
    /// Low disables MSAA (SMAA post-process still applies on Medium+).
    ///
    /// `two` is whether the driver can do 2x ([`MsaaSupport`]). Every driver
    /// can do 4x and 1x and no more is promised, so Medium takes 4x on one
    /// that can't: asking for 2x there is a render error, and the client quit
    /// at its first frame, on the default quality.
    fn msaa(self, two: bool) -> Msaa {
        match self {
            Self::Low => Msaa::Off,
            Self::Medium if two => Msaa::Sample2,
            Self::Medium => Msaa::Sample4,
            Self::High => Msaa::Sample4,
            Self::Ultra => Msaa::Sample4,
        }
    }
}

/// What the graphics driver can multisample.
#[derive(SystemParam)]
pub struct MsaaSupport<'w> {
    adapter: Option<Res<'w, RenderAdapter>>,
    device: Option<Res<'w, RenderDevice>>,
}

impl MsaaSupport<'_> {
    /// The MSAA of `quality` on this driver.
    pub fn msaa(&self, quality: RenderQuality) -> Msaa {
        quality.msaa(self.two())
    }

    /// 2x, for the camera's HDR target and the plain one Low draws to. A
    /// device only offers what its adapter has beyond 1x and 4x when it was
    /// made with that feature.
    fn two(&self) -> bool {
        let (Some(adapter), Some(device)) = (&self.adapter, &self.device) else { return false };
        device.features().contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
            && [TextureFormat::Rgba16Float, TextureFormat::Rgba8UnormSrgb, TextureFormat::Depth32Float]
                .into_iter()
                .all(|f| adapter.get_texture_format_features(f).flags.sample_count_supported(2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A driver promises 1x and 4x only. The software renderer has no 2x, and
    /// the default quality asked it for one.
    #[test]
    fn without_2x_every_quality_asks_for_1x_or_4x() {
        for quality in RenderQuality::ALL {
            assert!(matches!(quality.msaa(false), Msaa::Off | Msaa::Sample4), "{quality:?}");
        }
        assert_eq!(RenderQuality::Medium.msaa(true), Msaa::Sample2);
    }
}
