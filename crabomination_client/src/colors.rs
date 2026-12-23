//! The colors that mean something, and the two settings that change them.
//!
//! A color that is the only thing telling two states apart — the frame of a
//! card you can play, a raised power, whose attack an arrow shows — is a
//! [`Tone`], looked up when it is drawn. [`ColorMode`] says which column of
//! the table it comes from:
//!
//! - **Color blind friendly** ([`ColorMode::friendly`]): one set that stays
//!   apart under all three kinds of color blindness, so nobody has to know
//!   which one is theirs. Blue is "yes" (playable, raised, blocked), orange
//!   "careful" (dying, lowered, getting through), yellow "this one" (hover,
//!   target), pale cyan "the other way" (alternative costs, their blocks).
//!   The standard set's playable green and target gold are 3 apart for
//!   someone who can't see red, where 8 is the least a chart may use; the
//!   tests here measure every group. Some frames are dashed besides
//!   (`card::mesh`).
//! - **High contrast** ([`ColorMode::contrast`]): brighter small print,
//!   solid panels, an edge on every button, wider card frames, a darker
//!   table, and cards that step back (`systems::focus`) less far.
//!
//! The mode is a global, not a resource: colors are asked for in helpers
//! with no access to the world. [`apply_color_mode`] is the one writer. What
//! is on screen when it changes is repainted in place: each color found in
//! the old mode's table becomes the new mode's.

use std::sync::atomic::{AtomicU8, Ordering};

use bevy::prelude::*;

use crate::theme::HoverTint;

/// The player's color settings (`GameplayConfig::color_blind`,
/// `high_contrast`).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct ColorMode {
    pub friendly: bool,
    pub contrast: bool,
}

static MODE: AtomicU8 = AtomicU8::new(0);

impl ColorMode {
    pub fn now() -> Self {
        let bits = MODE.load(Ordering::Relaxed);
        Self { friendly: bits & 1 != 0, contrast: bits & 2 != 0 }
    }

    /// Make this the mode colors are looked up in.
    pub fn set(self) {
        MODE.store(u8::from(self.friendly) | u8::from(self.contrast) << 1, Ordering::Relaxed);
    }

    pub fn of(gameplay: &crate::config::GameplayConfig) -> Self {
        Self { friendly: gameplay.color_blind, contrast: gameplay.high_contrast }
    }
}

const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::srgb(r, g, b)
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::srgba(r, g, b, a)
}

/// A yes: playable, raised, blocked, good news.
const GO: Color = rgb(0.40, 0.55, 1.0);
/// A warning: dying, lowered, getting through.
const WARN: Color = rgb(0.95, 0.40, 0.05);
/// The one in hand, under the pointer or aimed at.
const PICK: Color = rgb(1.0, 0.90, 0.20);
/// The other way, or the other side's.
const ALT: Color = rgb(0.72, 1.0, 1.0);
/// [`GO`] and [`WARN`] as words on a dark panel.
const GO_INK: Color = rgb(0.50, 0.70, 1.0);
const WARN_INK: Color = rgb(1.0, 0.52, 0.18);

/// The table: each tone's standard color, and what it is with color blind
/// friendly colors, or with high contrast, where that differs.
macro_rules! tones {
    ($($(#[$doc:meta])* $name:ident: $standard:expr $(, friendly $friendly:expr)? $(, contrast $contrast:expr)?;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Tone { $($(#[$doc])* $name),* }

        impl Tone {
            pub const ALL: &'static [Tone] = &[$(Tone::$name),*];

            /// The tone's color in `mode`.
            pub fn under(self, mode: ColorMode) -> Color {
                match self {
                    $(Tone::$name => {
                        $(if mode.contrast { return $contrast; })?
                        $(if mode.friendly { return $friendly; })?
                        let _ = mode;
                        $standard
                    })*
                }
            }
        }
    };
}

tones! {
    // ── Text and surfaces (`theme`) ──
    Body: rgba(0.85, 0.85, 0.85, 1.0), contrast rgb(0.96, 0.96, 0.96);
    Secondary: rgba(0.70, 0.70, 0.70, 1.0), contrast rgb(0.90, 0.90, 0.90);
    Muted: rgba(0.55, 0.55, 0.55, 0.80), contrast rgb(0.80, 0.80, 0.80);
    Placeholder: rgba(0.65, 0.65, 0.65, 1.0), contrast rgb(0.84, 0.84, 0.84);
    Good: rgb(0.55, 0.95, 0.55), friendly GO_INK;
    Danger: rgb(1.0, 0.55, 0.55), friendly WARN_INK;
    AccentGood: rgb(0.30, 0.70, 0.35), friendly GO;
    /// Behind an "on" toggle among neutral buttons.
    SelectedGood: rgba(0.18, 0.30, 0.20, 1.0), friendly rgb(0.16, 0.36, 0.66);
    /// Behind a picked tile or row.
    Selected: rgba(0.60, 0.25, 0.25, 0.95), friendly rgba(0.55, 0.40, 0.05, 0.95);
    Scrim: rgba(0.0, 0.0, 0.0, 0.70), contrast rgba(0.0, 0.0, 0.0, 0.88);
    Hud: rgba(0.0, 0.0, 0.0, 0.78), contrast rgba(0.0, 0.0, 0.0, 0.96);
    Panel: rgba(0.06, 0.06, 0.12, 0.97), contrast rgb(0.02, 0.02, 0.05);
    /// The faint edge round panels and fields.
    Hairline: rgba(1.0, 1.0, 1.0, 0.08), contrast rgba(1.0, 1.0, 1.0, 0.50);

    // ── Player chips (`player_stats::ChipFamily`) ──
    ChipInfo: rgb(0.19, 0.20, 0.24), friendly rgb(0.17, 0.17, 0.20);
    ChipResource: rgb(0.12, 0.27, 0.17), friendly rgb(0.05, 0.20, 0.46);
    ChipThreat: rgb(0.42, 0.13, 0.12), friendly rgb(0.50, 0.20, 0.04);
    ChipLock: rgb(0.28, 0.29, 0.36), friendly rgb(0.33, 0.33, 0.38);
    ChipWard: rgb(0.09, 0.25, 0.38), friendly rgb(0.10, 0.40, 0.62);
    ChipStatus: rgb(0.40, 0.29, 0.07), friendly rgb(0.54, 0.40, 0.05);

    // ── A player's panel, by what is going on (`player_stats`) ──
    PanelActive: rgb(0.85, 0.68, 0.32), friendly rgb(0.80, 0.74, 0.45);
    PanelPriority: rgb(0.35, 0.85, 1.0);
    PanelThreat: rgb(1.0, 0.30, 0.30), friendly WARN;

    // ── Frames round cards ──
    /// Under the pointer, or a legal target.
    Hover: rgb(1.0, 0.85, 0.0), friendly PICK;
    /// Castable for its cost.
    Castable: rgb(0.20, 0.90, 0.35), friendly GO;
    /// Castable another way: dash, pitch, kicker.
    AltCastable: rgb(0.15, 0.80, 0.95), friendly ALT;
    /// Will die in this combat.
    Dying: rgb(0.95, 0.12, 0.12), friendly WARN;
    /// Has an ability to activate now.
    Activatable: rgb(0.70, 0.45, 1.0), friendly rgb(1.0, 0.55, 0.75);

    // ── Combat chips (`combat_badge`) and block arrows (`gizmos`) ──
    Attacking: rgb(1.0, 0.5, 0.2), friendly rgb(1.0, 0.62, 0.25);
    Unblocked: rgb(1.0, 0.32, 0.3), friendly WARN;
    BlockPlan: rgb(0.3, 0.92, 0.45), friendly GO;
    Blocking: rgb(0.3, 0.85, 1.0), friendly ALT;
    BlockPick: rgb(1.0, 0.85, 0.2), friendly PICK;
    BlockPlanArrow: rgb(0.0, 0.9, 0.3), friendly GO;
    BlockArrow: rgb(0.15, 0.85, 1.0), friendly ALT;

    // ── Numbers against what is printed ──
    /// Above, on a P/T badge's white.
    Raised: rgb(0.10, 0.55, 0.12), friendly rgb(0.05, 0.25, 0.90);
    /// Below, on white.
    Lowered: rgb(0.72, 0.10, 0.10), friendly rgb(0.80, 0.22, 0.0);
    CounterUp: rgb(0.45, 0.95, 0.50), friendly GO_INK;
    CounterDown: rgb(0.98, 0.48, 0.48), friendly WARN_INK;

    // ── Life ──
    LifeGain: rgb(0.36, 0.95, 0.46), friendly GO_INK;
    LifeLoss: rgb(1.0, 0.32, 0.26), friendly rgb(1.0, 0.48, 0.12);
    LifeHigh: rgb(0.35, 0.70, 0.42), friendly GO;
    LifeMid: rgb(0.85, 0.62, 0.22), friendly rgb(0.95, 0.80, 0.35);
    LifeLow: rgb(0.85, 0.25, 0.25), friendly WARN;

    // ── The seats, in order (`player_stats::seat_color`) ──
    Seat0: rgb(0.30, 0.55, 0.90), friendly rgb(0.35, 0.50, 1.0);
    Seat1: rgb(0.85, 0.32, 0.28), friendly rgb(1.0, 0.45, 0.10);
    Seat2: rgb(0.35, 0.70, 0.40), friendly rgb(0.85, 0.92, 0.60);
    Seat3: rgb(0.80, 0.58, 0.22), friendly rgb(0.62, 0.38, 0.60);
    Seat4: rgb(0.62, 0.42, 0.82), friendly rgb(0.35, 0.74, 0.95);
    Seat5: rgb(0.28, 0.70, 0.72), friendly rgb(0.78, 0.60, 0.64);

    /// The table's felt.
    Felt: rgb(0.20, 0.20, 0.23), contrast rgb(0.08, 0.08, 0.09);
}

impl Tone {
    /// The tone's color as the settings are now.
    pub fn color(self) -> Color {
        self.under(ColorMode::now())
    }

    pub const SEATS: [Tone; 6] = [Tone::Seat0, Tone::Seat1, Tone::Seat2, Tone::Seat3, Tone::Seat4, Tone::Seat5];
}

/// The edge high contrast puts on every button.
const BUTTON_EDGE: Color = rgba(1.0, 1.0, 1.0, 0.60);

pub struct ColorsPlugin;

impl Plugin for ColorsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreUpdate, apply_color_mode).add_systems(PostUpdate, edge_buttons);
    }
}

/// `color` as mode `to` has it, if mode `from` has it as a tone that differs.
fn repainted(color: Color, from: ColorMode, to: ColorMode) -> Option<Color> {
    let near = |a: Color, b: Color| {
        let (a, b) = (a.to_srgba(), b.to_srgba());
        a.to_f32_array().iter().zip(b.to_f32_array()).all(|(a, b)| (a - b).abs() < 1e-3)
    };
    let tone = Tone::ALL.iter().find(|t| near(t.under(from), color))?;
    let new = tone.under(to);
    (!near(new, color)).then_some(new)
}

/// Take up a change of the color settings: look colors up in the new mode
/// from here on, and repaint what is already there.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn apply_color_mode(
    gameplay: Res<crate::config::GameplayConfig>,
    quality: Res<crate::render_quality::RenderQuality>,
    mut nodes: Query<
        (Option<&mut TextColor>, Option<&mut BackgroundColor>, Option<&mut BorderColor>, Option<&mut HoverTint>),
        Or<(With<TextColor>, With<BackgroundColor>, With<BorderColor>, With<HoverTint>)>,
    >,
    log: Option<ResMut<crate::game::GameLog>>,
    (frames, coins): (Option<Res<crate::card::CardHighlightAssets>>, Option<Res<crate::systems::counter_coins::CounterCoinAssets>>),
    felt: Query<&MeshMaterial3d<StandardMaterial>, With<crate::GroundPlane>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
) {
    if !gameplay.is_changed() {
        return;
    }
    let (from, to) = (ColorMode::now(), ColorMode::of(&gameplay));
    if from == to {
        return;
    }
    to.set();
    let repaint = |c: &mut Color| {
        if let Some(new) = repainted(*c, from, to) {
            *c = new;
        }
    };
    for (text, bg, border, tint) in &mut nodes {
        if let Some(mut c) = text {
            repaint(&mut c.0);
        }
        if let Some(mut c) = bg {
            repaint(&mut c.0);
        }
        if let Some(mut c) = border {
            let BorderColor { top, right, bottom, left } = &mut *c;
            [top, right, bottom, left].into_iter().for_each(repaint);
        }
        if let Some(mut tint) = tint
            && let Some(new) = repainted(tint.idle, from, to)
        {
            *tint = HoverTint::new(new);
        }
    }
    if let Some(mut log) = log {
        log.entries.iter_mut().for_each(|e| repaint(&mut e.color));
    }
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else { return };
    if let Some(frames) = frames {
        frames.reshape(&mut meshes, quality.corner_segments());
        frames.recolor(&mut materials);
    }
    if let Some(coins) = coins {
        coins.recolor(&mut materials);
    }
    for felt in &felt {
        if let Some(mut m) = materials.get_mut(&felt.0) {
            m.base_color = Tone::Felt.color();
        }
    }
}

/// High contrast: an edge on every button that hasn't an outline of its own
/// (the keyboard's place in a dialog has, `modal_keys`).
fn edge_buttons(
    mut commands: Commands,
    bare: Query<Entity, (With<crate::ui_button::Button>, Without<Outline>)>,
    edged: Query<(Entity, &Outline)>,
    mut on: Local<bool>,
) {
    if ColorMode::now().contrast {
        *on = true;
        for e in &bare {
            commands.entity(e).try_insert(Outline::new(Val::Px(1.0), Val::ZERO, BUTTON_EDGE));
        }
    } else if std::mem::take(&mut *on) {
        for (e, outline) in &edged {
            if outline.color == BUTTON_EDGE {
                commands.entity(e).try_remove::<Outline>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STANDARD: ColorMode = ColorMode { friendly: false, contrast: false };
    const FRIENDLY: ColorMode = ColorMode { friendly: true, contrast: false };
    const MODES: [ColorMode; 4] = [
        STANDARD,
        FRIENDLY,
        ColorMode { friendly: false, contrast: true },
        ColorMode { friendly: true, contrast: true },
    ];

    type Matrix = [[f32; 3]; 3];

    fn times(m: &Matrix, v: [f32; 3]) -> [f32; 3] {
        m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
    }

    /// How a linear color looks with normal vision and to someone who can't
    /// see red, green or blue (Machado, Oliveira & Fernandes 2009, severity 1).
    const EYES: [(&str, Matrix); 4] = [
        ("normal", [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        ("protan", [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]]),
        ("deutan", [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]]),
        ("tritan", [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]]),
    ];

    fn linear(c: Color) -> [f32; 3] {
        let c = c.to_linear();
        [c.red, c.green, c.blue]
    }

    /// The distance between two colors through `eyes`: OKLab, times 100.
    fn apart(a: Color, b: Color, eyes: &Matrix) -> f32 {
        let lab = |c: Color| {
            let v = times(eyes, linear(c)).map(|v| v.clamp(0.0, 1.0));
            let o = Oklaba::from(LinearRgba::rgb(v[0], v[1], v[2]));
            Vec3::new(o.lightness, o.a, o.b)
        };
        lab(a).distance(lab(b)) * 100.0
    }

    /// The least distance between any two of `tones` for anyone.
    fn closest(tones: &[Tone], mode: ColorMode) -> (f32, String) {
        let mut worst = (f32::MAX, String::new());
        for (i, a) in tones.iter().enumerate() {
            for b in &tones[i + 1..] {
                for (name, eyes) in &EYES {
                    let d = apart(a.under(mode), b.under(mode), eyes);
                    if d < worst.0 {
                        worst = (d, format!("{a:?} and {b:?} are {d:.1} apart ({name})"));
                    }
                }
            }
        }
        worst
    }

    /// WCAG contrast of `ink` on `paper`, both opaque.
    fn contrast(ink: Color, paper: Color) -> f32 {
        let y = |c| times(&[[0.2126, 0.7152, 0.0722]; 3], linear(c))[0] + 0.05;
        let (a, b) = (y(ink), y(paper));
        a.max(b) / a.min(b)
    }

    /// Tones that can be on screen together and mean different things stay
    /// apart in the friendly set, whoever looks: at least 8, the least
    /// distance the charts we make may use, and more where the color is a
    /// thin line or a small number.
    #[test]
    fn friendly_colors_stay_apart_for_everyone() {
        use Tone::*;
        let groups: [(&str, f32, &[Tone]); 9] = [
            ("card frames", 12.0, &[Hover, Castable, AltCastable, Dying, Activatable]),
            ("attackers while blocking", 20.0, &[Unblocked, BlockPlan]),
            ("blockers", 14.0, &[BlockPlan, Blocking, BlockPick]),
            ("block arrows", 20.0, &[BlockPlanArrow, BlockArrow]),
            ("words", 14.0, &[Good, Danger, Body]),
            ("P/T", 25.0, &[Raised, Lowered]),
            ("life", 15.0, &[LifeHigh, LifeMid, LifeLow]),
            ("panels", 11.0, &[PanelActive, PanelPriority, PanelThreat]),
            ("chips", 8.0, &[ChipInfo, ChipResource, ChipThreat, ChipLock, ChipWard, ChipStatus]),
        ];
        for (what, least, tones) in groups {
            let (d, which) = closest(tones, FRIENDLY);
            assert!(d >= least, "{what}: {which}, want {least}");
        }
        // Four is the most a table seats.
        let (d, which) = closest(&Tone::SEATS[..4], FRIENDLY);
        assert!(d >= 15.0, "seats: {which}");
        let (d, which) = closest(&Tone::SEATS, FRIENDLY);
        assert!(d >= 11.0, "seats: {which}");
    }

    /// Why there is a second set at all.
    #[test]
    fn the_standard_frames_are_not_apart_for_everyone() {
        assert!(closest(&[Tone::Hover, Tone::Castable], STANDARD).0 < 5.0);
        assert!(closest(&[Tone::Raised, Tone::Lowered], STANDARD).0 < 5.0);
    }

    /// Words can be read on panels in every mode, and with high contrast at
    /// the stricter 7:1 (WCAG AAA), the smallest print included.
    #[test]
    fn words_stand_out_from_panels() {
        use Tone::*;
        for mode in MODES {
            let least = if mode.contrast { 7.0 } else { 4.5 };
            for tone in [Body, Secondary, Placeholder, Good, Danger] {
                let got = contrast(tone.under(mode), Panel.under(mode));
                assert!(got >= least, "{tone:?} on a panel is {got:.1}:1 in {mode:?}");
            }
            for chip in [ChipInfo, ChipResource, ChipThreat, ChipLock, ChipWard, ChipStatus, SelectedGood, Selected] {
                let got = contrast(Color::WHITE, chip.under(mode));
                assert!(got >= 4.5, "white on {chip:?} is {got:.1}:1 in {mode:?}");
            }
        }
        let contrasty = MODES[2];
        assert!(contrast(Muted.under(contrasty), Panel.under(contrasty)) >= 7.0);
    }

    /// A repaint can tell which tone a color was. The friendly set has fewer
    /// colors than the standard one, so on the way back from it a tone may
    /// take the color of another it shared one with, until it is next drawn.
    #[test]
    fn a_color_on_screen_names_its_tone() {
        let same = |a: Color, b: Color| a.to_srgba() == b.to_srgba();
        for from in MODES {
            for to in MODES {
                for tone in Tone::ALL {
                    let old = tone.under(from);
                    let new = repainted(old, from, to).unwrap_or(old);
                    let shared = |t: &&Tone| if from.friendly { same(t.under(from), old) } else { *t == tone };
                    assert!(
                        Tone::ALL.iter().filter(shared).any(|t| same(t.under(to), new)),
                        "{tone:?} from {from:?} to {to:?} became {new:?}"
                    );
                }
            }
        }
    }

    /// Turning a setting repaints what is on screen, and turning it back
    /// restores it; other colors are left alone.
    #[test]
    fn a_change_of_setting_repaints_the_screen() {
        let mut app = App::new();
        app.init_resource::<crate::config::GameplayConfig>()
            .init_resource::<crate::render_quality::RenderQuality>()
            .add_plugins(ColorsPlugin);
        STANDARD.set();
        let word = app.world_mut().spawn(TextColor(Tone::Good.color())).id();
        let own = app.world_mut().spawn(TextColor(Color::srgb(0.1, 0.2, 0.3))).id();
        let button = app
            .world_mut()
            .spawn((crate::ui_button::Button, BackgroundColor(Tone::Hud.color()), HoverTint::new(Tone::SelectedGood.color())))
            .id();
        let set = |app: &mut App, mode: ColorMode| {
            let mut g = app.world_mut().resource_mut::<crate::config::GameplayConfig>();
            (g.color_blind, g.high_contrast) = (mode.friendly, mode.contrast);
            app.update();
            app.update();
        };
        let color = |app: &App, e: Entity| app.world().get::<TextColor>(e).unwrap().0;
        for mode in [MODES[3], STANDARD] {
            set(&mut app, mode);
            assert_eq!(color(&app, word), Tone::Good.under(mode));
            assert_eq!(color(&app, own), Color::srgb(0.1, 0.2, 0.3));
            assert_eq!(app.world().get::<BackgroundColor>(button).unwrap().0, Tone::Hud.under(mode));
            assert_eq!(app.world().get::<HoverTint>(button).unwrap().idle, Tone::SelectedGood.under(mode));
            assert_eq!(app.world().get::<Outline>(button).is_some(), mode.contrast);
        }
    }
}
