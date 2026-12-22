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

/// Initialize shared mesh/material assets and the exile pile. A match's own
/// piles come with it ([`sync_seat_piles`]), and its cards from
/// `sync_game_visuals` once a `ClientView` arrives.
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

    // Lives at the asset-dir root rather than under `cards/` because
    // `cards/` is gitignored (downloaded card art).
    let back_texture: Handle<Image> = asset_server.load("cardback.png");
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

/// Give every seat at the table its graveyard pile (hidden until it holds a
/// card) and its [`PlayerTargetZone`], and take away those of seats this match
/// doesn't have. They were made once, for a duel seen from seat 0, so a pod's
/// third and fourth player had no graveyard on the table and no click or key
/// on them took, and whoever sat in another seat saw their own graveyard
/// upside down. They go when the match does (`cleanup_in_game_entities`).
pub fn sync_seat_piles(
    mut commands: Commands,
    view: Res<crate::net_plugin::CurrentView>,
    assets: Option<Res<CardMeshAssets>>,
    piles: Query<(Entity, &GraveyardPile)>,
    zones: Query<(Entity, &PlayerTargetZone)>,
) {
    let (Some(cv), Some(assets)) = (&view.0, assets) else { return };
    let n_seats = cv.players.len();
    let mut missing: Vec<usize> = (0..n_seats).collect();
    for (e, pile) in &piles {
        if pile.owner >= n_seats {
            commands.entity(e).despawn();
        }
        missing.retain(|&s| s != pile.owner);
    }
    for seat in missing {
        // Where it lies with no row grown; `sync_game_visuals` moves it.
        let pos = graveyard_position(seat, cv.your_seat, n_seats, &super::layout::Spread::default());
        let rot = back_face_rotation(seat, cv.your_seat, n_seats);
        commands
            .spawn((
                Mesh3d(assets.card_mesh.clone()),
                MeshMaterial3d(assets.back_material.clone()),
                Transform::from_translation(pos).with_rotation(rot),
                Visibility::Hidden,
                GraveyardPile { owner: seat },
                CardHoverLift { current_lift: 0.0, target_lift: 0.0, base_translation: pos },
            ))
            .observe(on_pile_over)
            .observe(on_pile_out)
            .observe(on_graveyard_click);
    }
    let mut missing: Vec<usize> = (0..n_seats).collect();
    for (e, zone) in &zones {
        if zone.0 >= n_seats {
            commands.entity(e).despawn();
        }
        missing.retain(|&s| s != zone.0);
    }
    for seat in missing {
        commands.spawn(PlayerTargetZone(seat));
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
    use crate::net_plugin::CurrentView;
    use crabomination::server::view::project;

    /// A pod's third and fourth player had no graveyard on the table and
    /// couldn't be picked, and the guest in a duel saw theirs upside down.
    #[test]
    fn every_seat_has_a_graveyard_turned_its_own_way() {
        let mut app = App::new();
        app.init_resource::<CurrentView>()
            .insert_resource(CardMeshAssets { card_mesh: default(), back_material: default() })
            .add_systems(Update, sync_seat_piles);
        let pod = crabomination::demo::build_commander_state_seeded(7);
        let duel = crabomination::demo::build_demo_state_seeded(7);
        for (cv, seats) in [(project(&pod, 0), 4), (project(&duel, 0), 2), (project(&pod, 2), 4)] {
            app.world_mut().resource_mut::<CurrentView>().0 = Some(cv);
            app.update();
            let world = app.world_mut();
            let mut piles: Vec<usize> = world.query::<&GraveyardPile>().iter(world).map(|p| p.owner).collect();
            let mut zones: Vec<usize> = world.query::<&PlayerTargetZone>().iter(world).map(|z| z.0).collect();
            piles.sort_unstable();
            zones.sort_unstable();
            assert_eq!((&piles, &zones), (&(0..seats).collect(), &(0..seats).collect()));
        }

        let mut app = App::new();
        app.insert_resource(CurrentView(Some(project(&duel, 1))))
            .insert_resource(CardMeshAssets { card_mesh: default(), back_material: default() })
            .add_systems(Update, sync_seat_piles);
        app.update();
        let world = app.world_mut();
        for (pile, at) in world.query::<(&GraveyardPile, &Transform)>().iter(world) {
            assert_eq!(at.rotation, back_face_rotation(pile.owner, 1, 2), "seat {}", pile.owner);
        }
    }
}
