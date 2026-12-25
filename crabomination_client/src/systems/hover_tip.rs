//! One-line tooltips on small HUD chips: rest the pointer on a node carrying
//! [`HoverTip`] and a line of text explains it ("Cards in hand / maximum
//! hand size").
//!
//! The player chips read "✋7/7 ▤60 ✟4 ⌧2 ☣3/10", and nothing said what the
//! glyphs were (F1 legends the six seat colours, not these). The chips are
//! `Pickable::IGNORE` on purpose — a click falls through to the player row,
//! which is a targeting hit-region — so the hover is found by rect, from
//! the cursor and each tip's laid-out node, not through picking.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::PrimaryWindow;

use crate::menu::AppState;
use crate::theme::{self, UiFonts};

/// Hovering this node shows the text beside it.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct HoverTip(pub String);

impl HoverTip {
    pub fn new(text: impl Into<String>) -> Self {
        HoverTip(text.into())
    }
}

/// The tooltip node, while one shows.
#[derive(Component)]
pub struct HoverTipPopup;

/// Seconds the pointer rests on a chip before its tip shows: passing over
/// a row of chips doesn't flash a tip per chip.
const DWELL_SECS: f32 = 0.3;

/// Seconds a shown tip survives with no chip under the pointer. The chip
/// rows are rebuilt on every view change (each bot action), and the new
/// chip isn't laid out for a frame; without this the tip blinked off and
/// re-dwelled while you read it.
const GRACE_SECS: f32 = 0.15;

/// Which tip the pointer rests on (by its text, which outlives a rebuilt
/// chip's entity), and for how long.
#[derive(Default)]
pub struct Dwell {
    on: Option<String>,
    secs: f32,
    gone: f32,
    shown: Option<String>,
}

/// Bevy system: show the hovered [`HoverTip`] under its node, after
/// [`DWELL_SECS`]; take it down when the pointer leaves.
#[allow(clippy::type_complexity)]
pub fn show_hover_tips(
    mut commands: Commands,
    time: Res<Time>,
    ui_fonts: Res<UiFonts>,
    windows: Query<&Window, With<PrimaryWindow>>,
    tips: Query<(Entity, &HoverTip, &UiGlobalTransform, &ComputedNode, &InheritedVisibility)>,
    popups: Query<Entity, With<HoverTipPopup>>,
    state: Option<Res<State<AppState>>>,
    menu: Option<Res<crate::systems::quality::SettingsOpen>>,
    mut dwell: Local<Dwell>,
) {
    let Ok(window) = windows.single() else { return };
    let hovered = window.physical_cursor_position().and_then(|cursor| {
        tips.iter()
            .filter(|(_, _, _, node, visible)| visible.get() && node.size().x > 0.0)
            .find(|(_, _, at, node, _)| {
                Rect::from_center_size(at.translation, node.size()).contains(cursor)
            })
    });
    let dt = time.delta_secs();
    match hovered.map(|(_, tip, ..)| &tip.0) {
        Some(text) if dwell.on.as_ref() == Some(text) => {
            dwell.secs += dt;
            dwell.gone = 0.0;
        }
        Some(text) => {
            dwell.on = Some(text.clone());
            dwell.secs = 0.0;
            dwell.gone = 0.0;
        }
        None => {
            dwell.gone += dt;
            if dwell.gone > GRACE_SECS {
                dwell.on = None;
                dwell.secs = 0.0;
            }
        }
    }
    let want = dwell.on.clone().filter(|_| dwell.secs >= DWELL_SECS);
    if want == dwell.shown && (want.is_none() || !popups.is_empty()) {
        return;
    }
    if want.is_some() && hovered.is_none() {
        // In the grace window with nothing laid out to hang a tip from.
        return;
    }
    for popup in &popups {
        commands.entity(popup).despawn();
    }
    let showing = want.is_some();
    dwell.shown = want;
    let Some((_, tip, at, node, _)) = hovered.filter(|_| showing) else { return };
    // UI px: the node's rect scaled out of physical px, so `left` / `top`
    // match what layout uses. A chip in the right half hangs its tip from
    // its right edge, so the opponent panel's tips stay on screen.
    let scale = node.inverse_scale_factor();
    let rect = Rect::from_center_size(at.translation * scale, node.size() * scale);
    let screen_w = window.physical_width() as f32 * scale;
    let screen_h = window.physical_height() as f32 * scale;
    let mut popup = Node {
        position_type: PositionType::Absolute,
        max_width: Val::Px(320.0),
        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
        border_radius: BorderRadius::all(Val::Px(4.0)),
        ..default()
    };
    // Under it, or over one near the lower edge.
    if rect.max.y > screen_h - 90.0 {
        popup.bottom = Val::Px(screen_h - rect.min.y + 4.0);
    } else {
        popup.top = Val::Px(rect.max.y + 4.0);
    }
    if rect.center().x > screen_w / 2.0 {
        popup.right = Val::Px((screen_w - rect.max.x).max(0.0));
    } else {
        popup.left = Val::Px(rect.min.x.max(0.0));
    }
    // The menu's panels are prompts, over everything a match shows.
    let layer = match state.as_deref().map(State::get) {
        Some(AppState::Menu) => theme::layer::TOP_PROMPT + 1,
        _ if menu.is_some_and(|open| open.0) => theme::layer::ESCAPE_MENU + 1,
        _ => theme::layer::HOVER_PREVIEW,
    };
    commands
        .spawn((
            popup,
            BackgroundColor(Color::srgba(0.04, 0.04, 0.07, 0.94)),
            GlobalZIndex(layer),
            Pickable::IGNORE,
            HoverTipPopup,
        ))
        .with_children(|p| {
            p.spawn((Text::new(tip.0.clone()), ui_fonts.tf(13.0), TextColor(theme::text_body()), Pickable::IGNORE));
        });
}

/// Bevy system: no tip outlives the screen it was on.
pub fn clear_hover_tips(mut commands: Commands, popups: Query<Entity, With<HoverTipPopup>>) {
    for popup in &popups {
        commands.entity(popup).despawn();
    }
}
