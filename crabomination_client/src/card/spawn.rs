use std::f32::consts::PI;

use bevy::prelude::*;

use super::components::{
    BackFaceMesh, Card, CardFrontTexture, CardHighlightAssets, CardHoverLift, CardMeshAssets,
    ExilePile, FrontFaceMesh,
    GraveyardPile, PileHovered, PlayerTargetZone,
    CARD_THICKNESS,
};
use super::layout::{back_face_rotation, exile_position, graveyard_position};
use super::mesh::{card_border_mesh, card_mesh};
use super::observers::{on_card_out, on_card_over};

use crate::game::GraveyardBrowserState;
use crate::scryfall;

/// Initialize shared mesh/material assets and spawn the shared exile pile.
/// What each seat has (its graveyard pile and target marker) comes with the
/// table ([`sync_seat_scaffolding`]), and per-card entities are spawned
/// on-demand by `sync_game_visuals` once a `ClientView` arrives.
pub fn init_shared_assets(
    commands: &mut Commands,
    meshes: &mut ResMut<Assets<Mesh>>,
    materials: &mut ResMut<Assets<StandardMaterial>>,
    asset_server: &Res<AssetServer>,
    segments: usize,
) {
    let card_mesh_handle = card_mesh(meshes, segments);
    let border_mesh_handle = card_border_mesh(meshes, segments);
    let ring = |width: f32| {
        super::mesh::create_border_mesh(super::CARD_WIDTH, super::CARD_HEIGHT, super::CORNER_RADIUS, width, segments)
    };
    let hover_border_mesh = meshes.add(ring(super::HOVER_BORDER_WIDTH));
    let dying_border_mesh = meshes.add(ring(super::DYING_BORDER_WIDTH));

    let back_texture: Handle<Image> = asset_server.load(super::CARD_BACK_PATH);
    // Unlit so the card back shows its art at full fidelity, matching the
    // unlit faces (see `card_front_material`). A lit PBR face is dimmed by
    // the angled key light and has its blacks lifted by ambient, which reads
    // as washed-out / faint — exactly what we don't want on text-heavy art.
    let back_material = materials.add(StandardMaterial {
        base_color_texture: Some(back_texture),
        unlit: true,
        ..default()
    });

    let border_material = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.85, 0.0),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Green "castable now" border — visually distinct from the gold
    // hover / targeting border so the two highlights don't read as the
    // same affordance.
    let castable_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.90, 0.35),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Cyan "playable only via an alternative cost" border (Dash / pitch).
    let alt_castable_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.80, 0.95),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Red "will die in combat" border.
    let dying_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.12, 0.12),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // Violet "can activate an ability now" border for battlefield permanents.
    let activatable_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.70, 0.45, 1.0),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(CardHighlightAssets {
        border_mesh: border_mesh_handle,
        hover_border_mesh,
        dying_border_mesh,
        border_material,
        castable_material,
        alt_castable_material,
        dying_material,
        activatable_material,
    });
    commands.insert_resource(CardMeshAssets {
        card_mesh: card_mesh_handle.clone(),
        back_material: back_material.clone(),
    });

    // The shared exile pile (CR 406.2 — one zone, one pile). Hidden until
    // something is exiled; clicking it opens the exile browser, which is
    // otherwise only reachable by knowing the `V` key.
    {
        // Where it lies on a duel's table; `sync_game_visuals` moves it.
        let pos = exile_position(2, &super::layout::Spread::default());
        commands
            .spawn((
                Mesh3d(card_mesh_handle.clone()),
                MeshMaterial3d(back_material.clone()),
                Transform::from_translation(pos)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                Visibility::Hidden,
                ExilePile,
                CardHoverLift {
                    current_lift: 0.0,
                    target_lift: 0.0,
                    base_translation: pos,
                },
            ))
            .observe(on_pile_over)
            .observe(on_pile_out)
            .observe(on_exile_click);
    }
}

/// Give every seat at the table its graveyard pile and its **player target
/// marker**, and take them away with the match. Spawned once at startup for
/// a two-player table, they left a pod's third and fourth players with no
/// graveyard to click and no way to be picked from the keyboard.
///
/// The marker is a bare, invisible entity carrying [`PlayerTargetZone`]. The
/// player's visible representation is the 2-D HUD panel (avatar / life /
/// state), and mouse clicks are submitted from there
/// (`poll_player_chip_clicks`); combat-lurch and targeting arrows point at
/// the hand fan (`player_hand_anchor`). It exists only so keyboard targeting
/// has an entity to stamp `CardHovered` onto:
/// `kb_cursor::apply_keyboard_selection` places the selection here and
/// `handle_game_input`'s `hovered_target_zone` query reads it to submit the
/// Player target. The visual cue for the selected seat lives on its 2-D panel
/// (`update_player_chip_target_outline`).
pub fn sync_seat_scaffolding(
    mut commands: Commands,
    view: Res<crate::net_plugin::CurrentView>,
    assets: Option<Res<CardMeshAssets>>,
    existing: Query<Entity, Or<(With<GraveyardPile>, With<PlayerTargetZone>)>>,
    mut table: Local<Option<(usize, usize)>>,
) {
    let seated = view.0.as_ref().map(|cv| (cv.your_seat, cv.players.len()));
    // Laid out already, and still there (leaving a match clears the table).
    if *table == seated && (seated.is_none() || !existing.is_empty()) {
        return;
    }
    let Some(assets) = assets else { return };
    *table = seated;
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let Some((viewer, n_seats)) = seated else { return };
    for seat in 0..n_seats {
        commands.spawn(PlayerTargetZone(seat));
        // Hidden until non-empty; `sync_game_visuals` moves it as rows grow.
        let pos = graveyard_position(seat, viewer, n_seats, &super::layout::Spread::default());
        commands
            .spawn((
                Mesh3d(assets.card_mesh.clone()),
                MeshMaterial3d(assets.back_material.clone()),
                Transform::from_translation(pos).with_rotation(back_face_rotation(seat, viewer, n_seats)),
                Visibility::Hidden,
                GraveyardPile { owner: seat },
                CardHoverLift { current_lift: 0.0, target_lift: 0.0, base_translation: pos },
            ))
            .observe(on_pile_over)
            .observe(on_pile_out)
            .observe(on_graveyard_click);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_single_card(
    commands: &mut Commands,
    card_mesh: &Handle<Mesh>,
    front_material: Handle<StandardMaterial>,
    back_material: Handle<StandardMaterial>,
    transform: Transform,
    game_card_id: super::components::GameCardId,
    card_name: &str,
    base_pos: Vec3,
) -> Entity {
    commands
        .spawn((
            transform,
            Visibility::default(),
            Card,
            game_card_id,
            CardFrontTexture(scryfall::card_asset_path(card_name)),
            CardHoverLift {
                current_lift: 0.0,
                target_lift: 0.0,
                base_translation: base_pos,
            },
        ))
        .with_children(|parent| {
            // Front face (+Z)
            parent
                .spawn((
                    Mesh3d(card_mesh.clone()),
                    MeshMaterial3d(front_material),
                    Transform::from_xyz(0.0, 0.0, CARD_THICKNESS / 2.0),
                    FrontFaceMesh,
                ))
                .observe(on_card_over)
                .observe(on_card_out);
            // Back face (-Z)
            parent
                .spawn((
                    Mesh3d(card_mesh.clone()),
                    MeshMaterial3d(back_material),
                    Transform::from_xyz(0.0, 0.0, -CARD_THICKNESS / 2.0)
                        .with_rotation(Quat::from_rotation_y(PI)),
                    BackFaceMesh,
                ))
                .observe(on_card_over)
                .observe(on_card_out);
        })
        .id()
}

fn on_pile_over(ev: On<PointerOver>, mut commands: Commands) {
    commands.entity(ev.entity).insert(PileHovered);
}

fn on_pile_out(ev: On<PointerOut>, mut commands: Commands) {
    commands.entity(ev.entity).remove::<PileHovered>();
}

/// Click on the shared exile pile toggles the exile browser.
fn on_exile_click(
    _ev: On<PointerClick>,
    mut browser: ResMut<crate::game::ExileBrowserState>,
) {
    browser.open = !browser.open;
    browser.owner = None;
}

/// Click on any graveyard pile toggles the browser to that pile's owner.
fn on_graveyard_click(
    ev: On<PointerClick>,
    piles: Query<&GraveyardPile>,
    mut browser: ResMut<GraveyardBrowserState>,
) {
    let Ok(pile) = piles.get(ev.entity) else { return };
    if browser.open && browser.owner == pile.owner {
        browser.open = false;
    } else {
        browser.open = true;
        browser.owner = pile.owner;
    }
}

pub fn card_front_material(
    name: &str,
    materials: &mut Assets<StandardMaterial>,
    asset_server: &AssetServer,
) -> Handle<StandardMaterial> {
    card_face_material(&scryfall::card_asset_path(name), materials, asset_server)
}

/// [`card_front_material`] for a face image at `asset_path` — a card's art,
/// or a drawn face (`card::proxy`).
pub fn card_face_material(
    asset_path: &str,
    materials: &mut Assets<StandardMaterial>,
    asset_server: &AssetServer,
) -> Handle<StandardMaterial> {
    let texture: Handle<Image> = asset_server.load(asset_path.to_string());
    // Unlit: render the card art exactly as authored, like the Alt-zoom
    // popup (a screen-space `ImageNode`). A lit PBR material dims the flat,
    // angled face below full white and lets ambient light lift the dark text
    // toward gray — both of which make the text read as faint. The card is
    // pre-rendered art, not a surface we want physically shaded; showing it
    // unlit keeps full contrast on every quality tier.
    materials.add(StandardMaterial {
        base_color_texture: Some(texture),
        unlit: true,
        ..default()
    })
}

/// Build a textured material for an MDFC back-face image. Loads from the
/// `_back`-suffixed asset path so stale front-face downloads with the
/// same name don't collide.
pub fn card_back_face_material(
    name: &str,
    materials: &mut Assets<StandardMaterial>,
    asset_server: &AssetServer,
) -> Handle<StandardMaterial> {
    let asset_path = scryfall::card_back_face_asset_path(name);
    let texture: Handle<Image> = asset_server.load(&asset_path);
    // Unlit for full-fidelity art, same rationale as `card_front_material`.
    materials.add(StandardMaterial {
        base_color_texture: Some(texture),
        unlit: true,
        ..default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every seat of a pod has a graveyard pile and a keyboard target, the
    /// next match's table replaces them, and leaving takes them away.
    #[test]
    fn every_seat_has_a_graveyard_and_a_target_marker() {
        let mut app = App::new();
        app.init_resource::<crate::net_plugin::CurrentView>()
            .insert_resource(CardMeshAssets { card_mesh: Handle::default(), back_material: Handle::default() })
            .add_systems(Update, sync_seat_scaffolding);
        let mut seats = |n: Option<usize>| {
            let state = crabomination::demo::build_commander_state_seeded(7);
            app.world_mut().resource_mut::<crate::net_plugin::CurrentView>().0 = n.map(|n| {
                let mut cv = crabomination::server::view::project(&state, 0);
                cv.players.truncate(n);
                cv
            });
            app.update();
            app.update();
            let world = app.world_mut();
            let mut piles: Vec<usize> = world.query::<&GraveyardPile>().iter(world).map(|p| p.owner).collect();
            let mut zones: Vec<usize> = world.query::<&PlayerTargetZone>().iter(world).map(|z| z.0).collect();
            piles.sort_unstable();
            zones.sort_unstable();
            (piles, zones)
        };
        assert_eq!(seats(Some(4)), (vec![0, 1, 2, 3], vec![0, 1, 2, 3]));
        assert_eq!(seats(Some(2)), (vec![0, 1], vec![0, 1]));
        assert_eq!(seats(None), (vec![], vec![]));
    }
}
