use std::f32::consts::{FRAC_PI_2, PI};

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::mesh::{Indices, PrimitiveTopology};

use super::components::{CARD_HEIGHT, CARD_WIDTH};
use crate::colors::ColorMode;

pub const CORNER_RADIUS: f32 = 0.15;
pub const BORDER_WIDTH: f32 = 0.15;

/// Creates a rounded rectangle mesh lying in the XY plane, facing +Z.
pub fn create_rounded_rect_mesh(width: f32, height: f32, radius: f32, segments: usize) -> Mesh {
    let hw = width / 2.0;
    let hh = height / 2.0;
    let perimeter = rounded_rect_perimeter(width, height, radius, segments);

    let vert_count = perimeter.len() + 1; // +1 for center
    let mut positions = Vec::with_capacity(vert_count);
    let mut normals = Vec::with_capacity(vert_count);
    let mut uvs = Vec::with_capacity(vert_count);

    // Center vertex
    positions.push([0.0, 0.0, 0.0]);
    normals.push([0.0, 0.0, 1.0]);
    uvs.push([0.5, 0.5]);

    // Perimeter vertices
    for p in &perimeter {
        positions.push([p.x, p.y, 0.0]);
        normals.push([0.0, 0.0, 1.0]);
        // UV: map card space to 0..1
        let u = (p.x + hw) / width;
        let v = 1.0 - (p.y + hh) / height;
        uvs.push([u, v]);
    }

    // Fan triangles from center (index 0) to perimeter
    let perim_count = perimeter.len();
    let mut indices = Vec::with_capacity(perim_count * 3);
    for i in 0..perim_count {
        let current = (i + 1) as u32;
        let next = ((i + 1) % perim_count + 1) as u32;
        indices.push(0u32);
        indices.push(current);
        indices.push(next);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// Creates a border ring mesh: the area between two rounded rectangles.
pub fn create_border_mesh(
    width: f32,
    height: f32,
    radius: f32,
    border: f32,
    segments: usize,
) -> Mesh {
    let outer = rounded_rect_perimeter(
        width + border * 2.0,
        height + border * 2.0,
        radius + border,
        segments,
    );
    let inner = rounded_rect_perimeter(width, height, radius, segments);
    let n = outer.len();

    let mut positions = Vec::with_capacity(n * 2);
    let mut normals = Vec::with_capacity(n * 2);
    let mut uvs = Vec::with_capacity(n * 2);

    for p in &outer {
        positions.push([p.x, p.y, 0.0]);
        normals.push([0.0, 0.0, 1.0]);
        uvs.push([0.0, 0.0]);
    }
    for p in &inner {
        positions.push([p.x, p.y, 0.0]);
        normals.push([0.0, 0.0, 1.0]);
        uvs.push([0.0, 0.0]);
    }

    let mut indices = Vec::with_capacity(n * 6);
    for i in 0..n {
        let next = (i + 1) % n;
        let o0 = i as u32;
        let o1 = next as u32;
        let i0 = (n + i) as u32;
        let i1 = (n + next) as u32;
        indices.extend_from_slice(&[o0, i0, o1, o1, i0, i1]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

fn rounded_rect_perimeter(width: f32, height: f32, radius: f32, segments: usize) -> Vec<Vec2> {
    let hw = width / 2.0;
    let hh = height / 2.0;
    let r = radius.min(hw.min(hh));

    let corners = [
        (Vec2::new(hw - r, hh - r), 0.0),
        (Vec2::new(-hw + r, hh - r), FRAC_PI_2),
        (Vec2::new(-hw + r, -hh + r), PI),
        (Vec2::new(hw - r, -hh + r), 3.0 * FRAC_PI_2),
    ];

    let mut perimeter = Vec::new();
    for (center, start_angle) in &corners {
        for i in 0..=segments {
            let t = i as f32 / segments as f32;
            let angle = start_angle + t * FRAC_PI_2;
            perimeter.push(Vec2::new(
                center.x + r * angle.cos(),
                center.y + r * angle.sin(),
            ));
        }
    }
    perimeter
}

/// Convenience: card-sized rounded rect mesh.
pub fn card_mesh(meshes: &mut Assets<Mesh>, segments: usize) -> Handle<Mesh> {
    meshes.add(create_rounded_rect_mesh(CARD_WIDTH, CARD_HEIGHT, CORNER_RADIUS, segments))
}

/// The frames drawn round a card. A frame starts at the card's edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Frame {
    /// Castable, activatable, picked.
    State,
    /// Castable another way.
    Alt,
    /// Under the pointer, or a legal target.
    Hover,
    /// Will die in this combat.
    Dying,
}

/// How much wider frames are with high contrast.
const CONTRAST_WIDTH: f32 = 1.5;

/// A frame's mesh as the color settings are. With color blind friendly
/// colors the two that qualify what a frame says — "but another way", "but
/// it will die" — are dashed, so neither rests on its color.
pub fn frame_mesh(frame: Frame, mode: ColorMode, segments: usize) -> Mesh {
    let width = match frame {
        Frame::State | Frame::Alt => BORDER_WIDTH,
        Frame::Hover => HOVER_BORDER_WIDTH,
        Frame::Dying => DYING_BORDER_WIDTH,
    } * if mode.contrast { CONTRAST_WIDTH } else { 1.0 };
    if mode.friendly && matches!(frame, Frame::Alt | Frame::Dying) {
        create_dashed_border_mesh(CARD_WIDTH, CARD_HEIGHT, CORNER_RADIUS, width, segments)
    } else {
        create_border_mesh(CARD_WIDTH, CARD_HEIGHT, CORNER_RADIUS, width, segments)
    }
}

/// Pieces a dashed ring's short and long sides are cut in, every other one
/// left out. Odd, so that each side begins and ends drawn, and the corners
/// are whole.
const DASH_PIECES: [usize; 2] = [5, 7];

/// [`create_border_mesh`] with gaps along its sides.
fn create_dashed_border_mesh(width: f32, height: f32, radius: f32, border: f32, segments: usize) -> Mesh {
    let outer = rounded_rect_perimeter(width + border * 2.0, height + border * 2.0, radius + border, segments);
    let inner = rounded_rect_perimeter(width, height, radius, segments);
    let n = outer.len();
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut indices = Vec::new();
    for i in 0..n {
        let next = (i + 1) % n;
        // Four arcs of `segments + 1` points each: from the last of one to
        // the first of the next is a side, the short ones first and third.
        let is_side = i % (segments + 1) == segments;
        let pieces = if is_side { DASH_PIECES[i / (segments + 1) % 2] } else { 1 };
        for piece in (0..pieces).step_by(2) {
            let first = positions.len() as u32;
            for t in [piece, piece + 1].map(|p| p as f32 / pieces as f32) {
                for ring in [&outer, &inner] {
                    let p = ring[i].lerp(ring[next], t);
                    positions.push([p.x, p.y, 0.0]);
                }
            }
            indices.extend([0, 1, 2, 2, 1, 3].map(|k| first + k));
        }
    }
    let count = positions.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count])
        .with_inserted_indices(Indices::U32(indices))
}

/// How far the hover ring and the dying ring reach past the card's edge.
/// Every highlight ring starts at the edge, and they stack in this order
/// from the bottom — hover, dying, then the state rings (castable,
/// activatable, …) at [`BORDER_WIDTH`] — so each ring below shows as a band
/// outside the one above it: a hovered castable card reads green *and* gold.
/// With one width for all, the top ring covered the rest exactly.
pub const HOVER_BORDER_WIDTH: f32 = BORDER_WIDTH * 1.7;
pub const DYING_BORDER_WIDTH: f32 = BORDER_WIDTH * 1.35;

#[cfg(test)]
mod tests {
    use super::*;

    fn area(mesh: &Mesh) -> f32 {
        let at = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()).unwrap();
        let ix: Vec<usize> = mesh.indices().unwrap().iter().collect();
        ix.chunks(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(at[i]));
                // Every triangle faces the way the others do.
                let cross = (b - a).cross(c - a);
                assert!(cross.z <= 1e-6, "a triangle faces the other way");
                cross.length() / 2.0
            })
            .sum()
    }

    /// With color blind friendly colors, "will die" and "castable another
    /// way" have gaps, and the frames they could be taken for have none;
    /// high contrast widens them all.
    #[test]
    fn frames_differ_in_shape_where_color_is_not_enough() {
        let mode = |friendly, contrast| ColorMode { friendly, contrast };
        let of = |frame, m| area(&frame_mesh(frame, m, 6));
        for frame in [Frame::State, Frame::Alt, Frame::Hover, Frame::Dying] {
            let (plain, friendly) = (of(frame, mode(false, false)), of(frame, mode(true, false)));
            let gaps = matches!(frame, Frame::Alt | Frame::Dying);
            assert_eq!(friendly < plain * 0.8, gaps, "{frame:?}: {friendly} of {plain}");
            assert!(friendly > plain * 0.5);
            assert!(of(frame, mode(false, true)) > plain * 1.4);
        }
    }
}
