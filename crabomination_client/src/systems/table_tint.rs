//! Seat tints: the table under each player's area is shaded in that
//! player's seat colour (`player_stats::seat_color`, the same colour as
//! their HUD avatar and attack arrows), so whose board is whose reads from
//! the table itself — a quadrant each in a 4-player pod, a half each in 1v1.
//! The regions come from `card::layout::seat_region`, which leaves a seam of
//! plain table between neighbours.
//!
//! In a pod each seat's deck also carries a name plate: a tint tells four
//! boards apart, not whose each one is.

use bevy::prelude::*;

use crate::colors::{ColorMode, Tone};
use crate::net_plugin::CurrentView;

/// Marker on a tint quad.
#[derive(Component)]
pub struct SeatTint;

/// Height of the tint above the ground plane: clear of it (no z-fighting),
/// under every card (battlefield cards rest at y = 0.02).
const TINT_Y: f32 = 0.004;

/// Share of the seat colour in a region's tint: enough to tell four seats
/// apart at a glance, little enough that cards stay the brightest thing on
/// the table.
const TINT_STRENGTH: f32 = 0.16;
/// Share of the seat colour in the zones printed on a seat's mat: its
/// board's outline and its deck and graveyard slots.
const PRINT_STRENGTH: f32 = 0.42;
/// The same with high contrast.
const CONTRAST_PRINT_STRENGTH: f32 = 0.85;
/// Height of the print: just over the tint.
const PRINT_Y: f32 = TINT_Y + 0.004;
/// Height of a playmat with a picture (`crate::looks`): between the two.
pub(crate) const MAT_Y: f32 = TINT_Y + 0.002;
/// The board outline's line width and corner radius, and a pile slot's
/// line width and margin around its card.
const ZONE_LINE: f32 = 0.07;
pub(crate) const ZONE_CORNER: f32 = 0.9;
const SLOT_LINE: f32 = 0.06;
const SLOT_MARGIN: f32 = 0.12;

/// A seat's tint: the table colour moved [`TINT_STRENGTH`] of the way toward
/// its seat colour. Pure helper.
pub fn tint_color(seat: usize) -> Color {
    toward_seat(seat, TINT_STRENGTH)
}

/// The table colour moved `strength` of the way toward `seat`'s colour.
fn toward_seat(seat: usize, strength: f32) -> Color {
    let base = Tone::Felt.color().to_srgba();
    let seat = crate::systems::game_ui::table_awareness::seat_color(seat).to_srgba();
    let mix = |a: f32, b: f32| a + (b - a) * strength;
    Color::srgb(mix(base.red, seat.red), mix(base.green, seat.green), mix(base.blue, seat.blue))
}

/// Keep one tint quad per seat, rebuilt when the seat count or the viewer's
/// seat changes (the regions are viewer-relative), or a duel's crowded
/// creature row moves the graveyard slot (`layout::Spread`); none without a
/// view.
pub fn sync_seat_tints(
    mut commands: Commands,
    view: Res<CurrentView>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cloth: Res<crate::systems::table_cloth::ClothTexture>,
    existing: Query<Entity, With<SeatTint>>,
    mut built_for: Local<Option<(usize, usize, crate::card::Spread, ColorMode)>>,
) {
    let key = view.0.as_ref().map(|cv| {
        let n = cv.players.len();
        (n, cv.your_seat, crate::card::Spread::of(&cv.battlefield, n), ColorMode::now())
    });
    // Leaving a match cleared them, whoever sits down to the next one.
    if *built_for == key && (key.is_none() || !existing.is_empty()) {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    *built_for = key;
    let Some((n, viewer, spread, _)) = key else { return };
    // Felt, under a pool of light fitted to this table's boards
    // (`table_cloth`).
    let area = crate::systems::table_cloth::play_area(viewer, n, &spread);
    for seat in 0..n {
        let r = crate::card::layout::seat_region(seat, viewer, n);
        let c = r.center();
        commands.spawn((
            Mesh3d(meshes.add(crate::systems::table_cloth::table_mesh(r, area))),
            MeshMaterial3d(materials.add(crate::systems::table_cloth::cloth_material(tint_color(seat), &cloth))),
            Transform::from_xyz(c.x, TINT_Y, c.y),
            SeatTint,
            // Printed on the felt: nothing to pick (see the felt in `setup`).
            Pickable::IGNORE,
            // Despawned with the rest of the match on leaving it.
            crate::systems::game_ui::InGameRoot,
        ));

        // The zones printed on the seat's mat, like a playmat's: an outline
        // round its board and a slot under its deck and its graveyard, which
        // shows once the pile beside it is empty.
        let ink = materials.add(StandardMaterial {
            base_color: toward_seat(seat, if ColorMode::now().contrast { CONTRAST_PRINT_STRENGTH } else { PRINT_STRENGTH }),
            perceptual_roughness: 0.92,
            reflectance: 0.25,
            // The outline's mesh faces +Z; laid flat, either side may face up.
            cull_mode: None,
            ..default()
        });
        let (min, max) = crate::card::layout::seat_board_outline(seat, viewer, n, &spread);
        let board = Rect::new(min.x, min.z, max.x, max.z);
        let outline = crate::card::create_border_mesh(board.width(), board.height(), ZONE_CORNER, ZONE_LINE, 8);
        commands.spawn((
            Mesh3d(meshes.add(outline)),
            MeshMaterial3d(ink.clone()),
            Transform::from_xyz(board.center().x, PRINT_Y, board.center().y)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            SeatTint,
            Pickable::IGNORE,
            crate::systems::game_ui::InGameRoot,
        ));
        let slot = meshes.add(crate::card::create_border_mesh(
            crate::card::CARD_WIDTH + SLOT_MARGIN * 2.0,
            crate::card::CARD_HEIGHT + SLOT_MARGIN * 2.0,
            crate::card::CORNER_RADIUS + SLOT_MARGIN,
            SLOT_LINE,
            4,
        ));
        let rotation = crate::card::pile_rotation();
        for at in [
            crate::card::deck_position(seat, viewer, n),
            crate::card::graveyard_position(seat, viewer, n, &spread),
        ] {
            commands.spawn((
                Mesh3d(slot.clone()),
                MeshMaterial3d(ink.clone()),
                Transform::from_xyz(at.x, PRINT_Y, at.z).with_rotation(rotation),
                SeatTint,
                Pickable::IGNORE,
                crate::systems::game_ui::InGameRoot,
            ));
        }
    }
}

/// A seat's name plate: its name and life, on its deck pile.
#[derive(Component)]
pub struct SeatNamePlate(pub usize);

/// The plate's text: the seat's name ("You" for the viewer) and life, or
/// the name under a skull once the seat is out. Pure helper.
/// A seat plate's text: its name and life total, counting as the HUD's does
/// (`life_ticker`).
fn plate_label(cv: &crabomination::net::ClientView, p: &crabomination::net::PlayerView, life: i32) -> String {
    let name = crate::systems::game_ui::table_awareness::seat_label(&cv.players, cv.your_seat, p.seat);
    if p.eliminated { format!("\u{2620} {name}") } else { format!("{name}  \u{2665} {life}") }
}

/// Keep a name plate on every seat's deck pile in a pod (3+ seats; a duel's
/// far board needs no name), centred on the top of the pile and moved with
/// the camera every frame.
pub fn sync_seat_name_plates(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<crate::theme::UiFonts>,
    camera_q: Query<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    ui_scale: Res<UiScale>,
    ticker: Res<crate::systems::game_ui::life_ticker::LifeTicker>,
    mut plates: Query<(Entity, &SeatNamePlate, &mut Node, &mut Text)>,
) {
    let pod = view.0.as_ref().filter(|cv| cv.players.len() > 2);
    let camera = camera_q.single().ok();
    let (Some(cv), Some((camera, cam_xform))) = (pod, camera) else {
        for (e, ..) in &plates {
            commands.entity(e).despawn();
        }
        return;
    };
    let n = cv.players.len();
    // Centre of the top of the seat's deck pile, in UI px.
    let pile_top = |p: &crabomination::net::PlayerView| {
        let base = crate::card::layout::deck_position(p.seat, cv.your_seat, n);
        let top = base + Vec3::Y * crate::card::pile_height(p.library.size);
        crate::theme::project_to_ui(camera, cam_xform, &ui_scale, top)
    };
    let mut placed = vec![false; n];
    for (e, plate, mut node, mut text) in &mut plates {
        let Some(p) = cv.players.iter().find(|p| p.seat == plate.0) else {
            commands.entity(e).despawn();
            continue;
        };
        placed[p.seat.min(n - 1)] = true;
        let label = plate_label(cv, p, ticker.shown(p.seat, p.life));
        if text.0 != label {
            text.0 = label;
        }
        match pile_top(p) {
            // Centred by its `UiTransform`, not by offsetting it half its
            // laid-out size: layout rounds a node's size to whole pixels by
            // where it sits, so a plate placed by its own size moved its
            // size, which moved it back — it shook by a pixel every frame.
            Some(at) => crate::theme::place_overlay(&mut node, Some(at)),
            None => crate::theme::place_overlay(&mut node, None),
        }
    }
    for p in &cv.players {
        if placed.get(p.seat).copied().unwrap_or(true) {
            continue;
        }
        // Parked off screen until the next frame places it.
        commands.spawn((
            SeatNamePlate(p.seat),
            Text::new(plate_label(cv, p, ticker.shown(p.seat, p.life))),
            ui_fonts.tf(13.0),
            // One line, always: laid out while parked off screen, a plate at
            // the window's edge could wrap "You ♥ 40" under itself.
            TextLayout::no_wrap(),
            TextColor(crate::theme::TEXT_PRIMARY),
            BackgroundColor(crate::theme::hud_bg()),
            BorderColor::all(crate::systems::game_ui::table_awareness::seat_color(p.seat)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(-1000.0),
                top: Val::Px(-1000.0),
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                border: UiRect::left(Val::Px(4.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            UiTransform { translation: Val2::percent(-50.0, -50.0), ..UiTransform::IDENTITY },
            Pickable::IGNORE,
            GlobalZIndex(crate::theme::layer::CARD_OVERLAY),
            crate::systems::game_ui::InGameRoot,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every seat's tint is distinct, and each stays close to the table
    /// colour (a shade, not a paint job).
    #[test]
    fn tints_are_distinct_shades_of_the_table() {
        let table = Tone::Felt.color().to_srgba();
        let tints: Vec<Srgba> = (0..6).map(|s| tint_color(s).to_srgba()).collect();
        for (i, a) in tints.iter().enumerate() {
            let off = (a.red - table.red).abs() + (a.green - table.green).abs() + (a.blue - table.blue).abs();
            assert!(off > 0.02 && off < 0.25, "seat {i}'s tint is {off:.3} off the table colour");
            for b in tints.iter().skip(i + 1) {
                let d = (a.red - b.red).abs() + (a.green - b.green).abs() + (a.blue - b.blue).abs();
                assert!(d > 0.02, "two seats' tints are indistinguishable");
            }
        }
    }

    /// A second game with the same seats had a bare table: leaving the first
    /// cleared the mats, and they had been drawn for those seats already.
    #[test]
    fn the_next_match_gets_its_mats() {
        use crate::systems::{eliminated, game_over, game_ui::InGameRoot, table_cloth::ClothTexture};
        let mut view = crabomination::server::view::project(&crabomination::demo::build_demo_state_seeded(7), 0);
        view.players[1].eliminated = true;
        let mut app = App::new();
        app.insert_resource(CurrentView(Some(view.clone())))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(ClothTexture(Handle::default()))
            .add_systems(Update, (sync_seat_tints, eliminated::sync_eliminated_shrouds));
        app.update();
        let mut on_table = app.world_mut().query_filtered::<(), With<InGameRoot>>();
        let drawn = on_table.iter(app.world()).count();
        assert!(drawn > 2 * 4, "two mats, and the cover on the one who is out: {drawn}");

        // Both are drawn only during a match: nothing looks while it is over.
        app.world_mut().resource_mut::<CurrentView>().0 = None;
        app.world_mut().run_system_cached(game_over::cleanup_in_game_entities).unwrap();
        assert_eq!(app.world_mut().query::<&Mesh3d>().iter(app.world()).count(), 0, "something was left lying there");
        app.world_mut().resource_mut::<CurrentView>().0 = Some(view);
        app.update();
        assert_eq!(on_table.iter(app.world()).count(), drawn);
    }
}
