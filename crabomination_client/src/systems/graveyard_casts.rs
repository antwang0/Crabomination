//! Casting from your own graveyard without hunting for it.
//!
//! A flashback (or Mayhem / Harmonize / Disturb / Escape / Retrace) card
//! used to be reachable only by knowing to click the small face-down
//! graveyard pile, then finding the card in the browser that opened. Nothing
//! on the table said a graveyard card was castable at all. Two cues now, both
//! driven by the server's dry-run (`ClientView::castable_graveyard`, the
//! same `would_accept` check behind the hand's green border):
//!
//! - **Cast strip** — a row of the castable cards beside your graveyard
//!   pile, one click to cast. Its tiles carry [`GraveyardCardItem`], so
//!   `graveyard_recast_click` handles them exactly like the browser's tiles
//!   (a targeted flashback arms the targeting cursor).
//! - **Pile glow** — the hand's green castable ring on your graveyard pile.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use crabomination::card::CardId;
use crabomination::net::ClientView;

use crate::MainCamera;
use crate::card::{CARD_THICKNESS, CardHighlightAssets, GraveyardPile};
use crate::colors::Tone;
use crate::game::{GraveyardBrowserState, TargetingState};
use crate::net_plugin::CurrentView;
use crate::systems::game_ui::InGameRoot;
use crate::systems::ui::{GraveyardCardItem, graveyard_recast_of};
use crate::theme::{self, UiFonts};
use crate::ui_button::Button;

const TILE_W: f32 = 84.0;
const TILE_H: f32 = TILE_W * 88.0 / 63.0;
const GAP: f32 = 6.0;
const PAD: f32 = 6.0;
const HEADER_H: f32 = 18.0;
/// Space between the strip and the pile it belongs to.
const MARGIN: f32 = 8.0;

/// Root of the cast strip, holding the cards it was built for.
#[derive(Component)]
pub struct GraveyardCastStrip {
    cards: Vec<CardId>,
}

/// The green castable ring on the viewer's graveyard pile.
#[derive(Component)]
pub struct GraveyardCastableHighlight {
    back: Entity,
    front: Entity,
}

/// The viewer's graveyard cards the strip offers right now, top of the
/// graveyard first: castable per the server, while the viewer can act on a
/// click (holds priority, no decision or targeting pick open) and the
/// graveyard browser — which offers the same tiles — is closed.
pub(crate) fn strip_cards(cv: &ClientView, targeting: &TargetingState, browser_open: bool) -> Vec<CardId> {
    let seat = cv.your_seat;
    let acting = cv.game_over.is_none()
        && cv.priority == seat
        && cv.pending_decision.is_none()
        && !targeting.active
        && !browser_open;
    let Some(me) = cv.players.get(seat).filter(|_| acting) else { return Vec::new() };
    me.graveyard
        .iter()
        .rev()
        .filter(|c| crate::systems::ui::graveyard_usable_now(cv, c.id) && graveyard_recast_of(c).is_some())
        .map(|c| c.id)
        .collect()
}

fn strip_size(n: usize) -> Vec2 {
    let n = n as f32;
    Vec2::new(n * TILE_W + (n - 1.0).max(0.0) * GAP + 2.0 * PAD, HEADER_H + TILE_H + 2.0 * PAD + 4.0)
}

/// Where the strip's top-left goes for a pile drawn at `pile` (UI px) in a
/// `win`-sized window: beside the pile on its outer side (toward the nearer
/// screen edge) when it fits there, so it covers no board; else above it.
/// Always kept on screen.
pub(crate) fn strip_position(pile: Rect, size: Vec2, win: Vec2) -> Vec2 {
    let y_beside = pile.center().y - size.y * 0.5;
    let at = if pile.center().x < win.x * 0.5 && pile.min.x - MARGIN - size.x >= MARGIN {
        Vec2::new(pile.min.x - MARGIN - size.x, y_beside)
    } else if pile.center().x >= win.x * 0.5 && pile.max.x + MARGIN + size.x <= win.x - MARGIN {
        Vec2::new(pile.max.x + MARGIN, y_beside)
    } else {
        Vec2::new(pile.center().x - size.x * 0.5, pile.min.y - MARGIN - size.y)
    };
    let max = (win - size - Vec2::splat(MARGIN)).max(Vec2::splat(MARGIN));
    at.clamp(Vec2::splat(MARGIN), max)
}

/// Build / place / drop the cast strip. Rebuilt only when the card list
/// changes; re-placed every frame (the camera and the pile both move).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_graveyard_cast_strip(
    mut commands: Commands,
    view: Res<CurrentView>,
    targeting: Res<TargetingState>,
    browser: Res<GraveyardBrowserState>,
    asset_server: Res<AssetServer>,
    ui_fonts: Res<UiFonts>,
    ui_scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    piles: Query<(&GraveyardPile, &GlobalTransform, &Visibility)>,
    mut strips: Query<(Entity, &GraveyardCastStrip, &mut Node)>,
) {
    let cards = match view.0.as_ref() {
        Some(cv) => strip_cards(cv, &targeting, browser.open),
        None => Vec::new(),
    };
    let mut current: Option<Entity> = None;
    for (e, strip, _) in &strips {
        if strip.cards == cards && current.is_none() {
            current = Some(e);
        } else {
            commands.entity(e).despawn();
        }
    }
    let Some(cv) = view.0.as_ref().filter(|_| !cards.is_empty()) else { return };

    // Placement: beside the viewer's own pile, as it is drawn now.
    let size = strip_size(cards.len());
    let at = (|| {
        let (camera, eye) = camera_q.single().ok()?;
        let win = windows.single().ok()?;
        let win = Vec2::new(win.width(), win.height()) / ui_scale.0;
        let (_, gtf, _) = piles
            .iter()
            .find(|(p, _, vis)| p.owner == cv.your_seat && **vis != Visibility::Hidden)?;
        let rect = crate::systems::ui::card_screen_rect(camera, eye, &ui_scale, gtf)?;
        Some(strip_position(rect, size, win))
    })();

    if let Some(e) = current {
        if let Ok((_, _, mut node)) = strips.get_mut(e) {
            theme::place_overlay(&mut node, at);
        }
        return;
    }

    let (left, top, display) = match at {
        Some(at) => (at.x, at.y, Display::Flex),
        None => (-1000.0, -1000.0, Display::None),
    };
    let Some(me) = cv.players.get(cv.your_seat) else { return };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left),
                top: Val::Px(top),
                display,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                padding: UiRect::all(Val::Px(PAD)),
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_HEAVY),
            InGameRoot,
            GraveyardCastStrip { cards: cards.clone() },
        ))
        .with_children(|strip| {
            strip.spawn((
                Node { height: Val::Px(HEADER_H), ..default() },
                Text::new("Cast from graveyard"),
                ui_fonts.tf(13.0),
                TextColor(Tone::Castable.color()),
                Pickable::IGNORE,
            ));
            strip
                .spawn((
                    Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(GAP), ..default() },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    for id in &cards {
                        let Some(c) = me.graveyard.iter().find(|c| c.id == *id) else { continue };
                        let Some((badge, recast)) = graveyard_recast_of(c) else { continue };
                        let texture: Handle<Image> =
                            asset_server.load(crate::scryfall::card_asset_path(&c.name));
                        row.spawn((
                            Button,
                            Node {
                                width: Val::Px(TILE_W),
                                height: Val::Px(TILE_H),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor::all(Tone::Castable.color()),
                            GraveyardCardItem {
                                name: c.name.clone(),
                                recast: Some((c.id, recast)),
                                needs_target: c.needs_target,
                            },
                            crate::systems::ui_card_hover::UiCardHover::card(&c.name, Some(c.id)),
                        ))
                        .with_children(|tile| {
                            tile.spawn((
                                ImageNode { image: texture, ..default() },
                                Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                                Pickable::IGNORE,
                            ));
                            tile.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    bottom: Val::Px(0.0),
                                    left: Val::Px(0.0),
                                    right: Val::Px(0.0),
                                    justify_content: JustifyContent::Center,
                                    ..default()
                                },
                                BackgroundColor(theme::overlay_bg()),
                                Pickable::IGNORE,
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(badge),
                                    ui_fonts.tf(10.0),
                                    TextColor(theme::TEXT_PRIMARY),
                                    Pickable::IGNORE,
                                ));
                            });
                        });
                    }
                });
        });
}

/// Ring the viewer's graveyard pile in the hand's castable green while
/// anything in it can be cast right now. Off while targeting, like the
/// hand's and the command zone's rings.
#[allow(clippy::type_complexity)]
pub fn update_graveyard_castable_glow(
    mut commands: Commands,
    view: Res<CurrentView>,
    targeting: Res<TargetingState>,
    highlight_assets: Option<Res<CardHighlightAssets>>,
    piles: Query<(Entity, &GraveyardPile, Option<&GraveyardCastableHighlight>)>,
) {
    let Some(assets) = highlight_assets else { return };
    let glow_seat = view
        .0
        .as_ref()
        .filter(|cv| !targeting.active && (!cv.castable_graveyard.is_empty() || !cv.activatable_graveyard.is_empty()))
        .map(|cv| cv.your_seat);
    for (entity, pile, marker) in &piles {
        match (glow_seat == Some(pile.owner), marker) {
            (true, None) => {
                let offset = CARD_THICKNESS / 2.0 + 0.0018;
                let mut ring = |z: f32| {
                    commands
                        .spawn((
                            Mesh3d(assets.border_mesh.clone()),
                            MeshMaterial3d(assets.castable_material.clone()),
                            Transform::from_xyz(0.0, 0.0, z),
                            Pickable::IGNORE,
                        ))
                        .id()
                };
                let (back, front) = (ring(-offset), ring(offset));
                commands
                    .entity(entity)
                    .insert(GraveyardCastableHighlight { back, front })
                    .add_children(&[back, front]);
            }
            (false, Some(h)) => {
                commands.entity(h.back).despawn();
                commands.entity(h.front).despawn();
                commands.entity(entity).remove::<GraveyardCastableHighlight>();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;

    /// The strip offers exactly the server's castable graveyard cards, and
    /// only while a click on one would be taken: on priority, not mid-pick,
    /// not under the open browser.
    #[test]
    fn the_strip_offers_castable_graveyard_cards_while_the_viewer_can_act() {
        let mut g = crabomination::game::two_player_game();
        let fb = g.add_card_to_graveyard(0, catalog::think_twice());
        g.add_card_to_graveyard(0, catalog::grizzly_bears());
        let mut cv = crabomination::server::view::project(&g, 0);
        cv.priority = 0;
        cv.castable_graveyard = vec![fb];
        let idle = TargetingState::default();
        assert_eq!(strip_cards(&cv, &idle, false), vec![fb]);
        assert!(strip_cards(&cv, &idle, true).is_empty(), "the browser offers them");
        let aiming = TargetingState { active: true, ..Default::default() };
        assert!(strip_cards(&cv, &aiming, false).is_empty(), "mid-targeting");
        cv.priority = 1;
        assert!(strip_cards(&cv, &idle, false).is_empty(), "off priority");
    }

    /// Beside the pile toward the nearer edge when it fits; above it when
    /// it doesn't; never off screen.
    #[test]
    fn the_strip_sits_beside_its_pile_and_stays_on_screen() {
        let win = Vec2::new(1600.0, 900.0);
        let size = strip_size(2);
        let left_pile = Rect::from_center_size(Vec2::new(400.0, 700.0), Vec2::new(60.0, 80.0));
        let at = strip_position(left_pile, size, win);
        assert!(at.x + size.x <= left_pile.min.x, "left of a left-side pile: {at}");
        let right_pile = Rect::from_center_size(Vec2::new(1200.0, 700.0), Vec2::new(60.0, 80.0));
        let at = strip_position(right_pile, size, win);
        assert!(at.x >= right_pile.max.x, "right of a right-side pile: {at}");
        let edge_pile = Rect::from_center_size(Vec2::new(60.0, 880.0), Vec2::new(60.0, 80.0));
        let at = strip_position(edge_pile, size, win);
        assert!(at.y + size.y <= edge_pile.min.y, "above a pile with no room beside it: {at}");
        assert!(at.x >= 0.0 && at.y >= 0.0 && at.x + size.x <= win.x && at.y + size.y <= win.y);
    }
}
