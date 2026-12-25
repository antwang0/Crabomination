//! Ability-lock chip over battlefield permanents.
//!
//! Interdict and Hand to Hand both switch a permanent's activated abilities
//! off without changing anything visible about it — the only tell was a
//! rejected click. Mechanism mirrors `regen_badge`: a screen-space node
//! reprojected from the card's world position, reconciled against the engine
//! view every frame.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use crabomination::card::CardId;

use crate::MainCamera;
use crate::card::{BattlefieldCard, CARD_HEIGHT, CARD_WIDTH, GameCardId};
use crate::net_plugin::CurrentView;
use crate::systems::game_ui::InGameRoot;
use crate::theme::{self, UiFonts};

/// Same band as the other permanent chips — popups and modals still win.
const BADGE_Z: i32 = crate::theme::layer::CARD_OVERLAY;
/// Bottom-right corner; `overlay_fit` moves it off the P/T badge there.
const BADGE_OFFSET_X: f32 = -6.0;
const BADGE_OFFSET_Y: f32 = 12.0;

/// Screen-space chip marking a permanent whose activated abilities are locked.
#[derive(Component)]
pub struct LockBadge(pub CardId);

/// Reconcile ability-lock chips with the engine view. Runs every frame in
/// `AppState::InGame`.
#[allow(clippy::type_complexity)]
pub fn sync_lock_badges(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    cards: Query<(Entity, &GameCardId, &GlobalTransform), With<BattlefieldCard>>,
    cover_cards: crate::card::cover::CoverQuery,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    ui_scale: Res<UiScale>,
    mut badges: Query<(Entity, &LockBadge, &mut Node)>,
) {
    let Some(cv) = &view.0 else {
        for (e, ..) in &mut badges {
            commands.entity(e).despawn();
        }
        return;
    };
    let Ok((camera, cam_xform)) = camera_q.single() else { return };
    // Hidden while another card lies over it (`card::cover`).
    let cover = crate::card::cover::CardCover::new(cam_xform, &cover_cards);

    let desired: HashSet<CardId> =
        cv.battlefield.iter().filter(|c| c.abilities_locked).map(|c| c.id).collect();
    let corner_local = Vec3::new(CARD_WIDTH / 2.0, -CARD_HEIGHT / 2.0, 0.0);
    let mut card_corner: HashMap<CardId, Vec3> = HashMap::new();
    for (e, gid, gtf) in &cards {
        if desired.contains(&gid.0) && !cover.hides_local(e, gtf, corner_local * 0.85) {
            card_corner.insert(gid.0, gtf.transform_point(corner_local));
        }
    }

    let anchor = |world: Vec3| -> Option<(f32, f32)> {
        crate::theme::project_to_ui(camera, cam_xform, &ui_scale, world)
            .map(|v| (v.x + BADGE_OFFSET_X, v.y - BADGE_OFFSET_Y))
    };

    let mut seen: HashSet<CardId> = HashSet::new();
    for (e, badge, mut node) in &mut badges {
        if !desired.contains(&badge.0) {
            commands.entity(e).despawn();
            continue;
        }
        seen.insert(badge.0);
        match card_corner.get(&badge.0).copied().and_then(anchor) {
            Some((x, y)) => crate::theme::place_overlay(&mut node, Some(Vec2::new(x, y))),
            None => crate::theme::place_overlay(&mut node, None),
        }
    }

    for id in desired.iter().filter(|id| !seen.contains(id)) {
        let (left, top) = card_corner
            .get(id)
            .copied()
            .and_then(anchor)
            .unwrap_or((-1000.0, -1000.0));
        commands.spawn((
            LockBadge(*id),
            crate::systems::focus::CardOverlay(*id),
            Text::new("⊘"),
            ui_fonts.tf(13.0),
            TextColor(theme::text_danger()),
            BackgroundColor(Color::srgba(0.05, 0.05, 0.10, 0.92)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left),
                top: Val::Px(top),
                padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            crate::systems::overlay_fit::Fit { rank: crate::systems::overlay_fit::Rank::State, align: Vec2::ZERO },
            Pickable::IGNORE,
            GlobalZIndex(BADGE_Z),
            InGameRoot,
        ));
    }
}
