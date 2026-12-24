//! Mouse-wheel scrolling for `Overflow::scroll_y()` nodes.
//!
//! Tag a scrollable panel with Bevy's `ui_widgets::ScrollArea` (part of
//! `DefaultPlugins` since 0.20). A wheel or trackpad event over the panel,
//! or over anything inside it, bubbles up through picking to the nearest
//! `ScrollArea` and moves its `ScrollPosition`, clamped to the content. So
//! the panel must be pickable: not `Pickable::IGNORE` itself, though its
//! rows may be.
//!
//! Until 0.20 the client carried its own handler: `bevy_ui` 0.19 read no
//! `MouseWheel` at all, and a node with `Overflow::scroll_y()` and nobody
//! writing its `ScrollPosition` *clips* its overflow and is silently
//! unreachable — four panels were in exactly that state (the game log, the
//! graveyard and exile browsers, and the library-search grid).
//!
//! ⚠ A scrollable that is a **flex item in a column container** also needs
//! `min_height: Val::Px(0.0)`. Flexbox's default `min-height: auto`
//! resolves to the content's height and outranks `max_height`, so the node
//! grows to fit its children, never overflows, and never scrolls.

use bevy::input::mouse::MouseScrollPixelsPerLine;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, ScrollPosition, UiSystems};

/// Wheel speed: one `MouseScrollUnit::Line` detent ≈ this many logical
/// pixels, chosen so a detent advances roughly one card row. Bevy's step is
/// one global setting; the client's own handler let the denser lists (deck
/// picker, saved decks, deck import) step 22-28 px instead.
pub const SCROLL_LINE_PX: f32 = 60.0;

pub struct ScrollPlugin;

impl Plugin for ScrollPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, |mut step: ResMut<MouseScrollPixelsPerLine>| **step = SCROLL_LINE_PX)
            .add_systems(PostUpdate, (keep_end, keep_place).after(UiSystems::Layout));
    }
}

/// Lines come in at the bottom of this scroll area, and it stays there with
/// them, unless someone has scrolled back to read.
#[derive(Component, Default)]
#[require(bevy::ui_widgets::ScrollArea)]
pub struct KeepEnd {
    /// How far down it went.
    end: f32,
}

/// Lines come in at the top of this scroll area, and someone reading further
/// down goes on reading the same ones.
#[derive(Component, Default)]
#[require(bevy::ui_widgets::ScrollArea)]
pub struct KeepPlace {
    /// How many came in: for whoever adds them to count.
    pub added: u64,
    then: (u64, f32),
}

fn keep_end(mut areas: Query<(&mut KeepEnd, &mut ScrollPosition, &ComputedNode)>) {
    for (mut keep, mut scroll, node) in &mut areas {
        let end = ((node.content_size.y - node.size.y) * node.inverse_scale_factor).max(0.0);
        if end != keep.end {
            if scroll.y >= keep.end - 1.0 {
                scroll.y = end;
            }
            keep.end = end;
        }
    }
}

fn keep_place(mut areas: Query<(&mut KeepPlace, &mut ScrollPosition, &ComputedNode)>) {
    for (mut keep, mut scroll, node) in &mut areas {
        let now = (keep.added, node.content_size.y * node.inverse_scale_factor);
        if now != keep.then {
            if now.0 != keep.then.0 && scroll.y > 0.0 {
                scroll.y = (scroll.y + now.1 - keep.then.1).max(0.0);
            }
            keep.then = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::NormalizedRenderTarget;
    use bevy::input::mouse::MouseScrollUnit;
    use bevy::input::touch::TouchPhase;
    use bevy::picking::backend::HitData;
    use bevy::picking::events::{Pointer, PointerScroll};
    use bevy::picking::pointer::{Location, PointerId};
    use bevy::ui_widgets::{ScrollArea, ScrollAreaPlugin};

    /// A wheel detent over a row scrolls the panel the row is in by
    /// [`SCROLL_LINE_PX`]. The client's first handler hit-tested the node's
    /// `GlobalTransform`, which a `bevy_ui` node doesn't have, so it matched
    /// nothing: the log, the zone browsers and the library search never
    /// scrolled.
    #[test]
    fn a_wheel_detent_over_a_row_scrolls_its_panel() {
        let mut app = App::new();
        app.add_plugins(ScrollAreaPlugin)
            .init_resource::<MouseScrollPixelsPerLine>()
            .add_plugins(ScrollPlugin);
        // Picking's traversal reads `Option<&Window>`, which fails on a world
        // that has never registered `Window` — and then nothing bubbles.
        app.world_mut().register_component::<Window>();
        app.update();
        let panel = app
            .world_mut()
            .spawn((
                Node { overflow: Overflow::scroll_y(), ..default() },
                ScrollArea,
                ComputedNode {
                    size: Vec2::new(200.0, 100.0),
                    content_size: Vec2::new(200.0, 1000.0),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
            ))
            .id();
        let row = app.world_mut().spawn((Node::default(), ChildOf(panel))).id();
        let location = Location {
            target: NormalizedRenderTarget::None { width: 800, height: 600 },
            position: Vec2::ZERO,
        };
        app.world_mut().trigger(PointerScroll {
            entity: row,
            pointer: Pointer::new(PointerId::Mouse, location),
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: -1.0,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            phase: TouchPhase::Moved,
        });
        app.world_mut().flush();
        assert_eq!(app.world().get::<ScrollPosition>(panel).unwrap().y, SCROLL_LINE_PX);
    }

    /// A chat stays at its end, a log at the lines being read.
    #[test]
    fn new_lines_leave_the_reader_where_they_were() {
        fn grown(content: f32) -> ComputedNode {
            ComputedNode {
                size: Vec2::new(200.0, 100.0),
                content_size: Vec2::new(200.0, content),
                inverse_scale_factor: 1.0,
                ..default()
            }
        }
        let mut app = App::new();
        app.add_systems(Update, (keep_end, keep_place));
        let chat = app.world_mut().spawn((KeepEnd::default(), grown(300.0))).id();
        let log = app.world_mut().spawn((KeepPlace::default(), grown(300.0))).id();
        let at = |app: &App, e| app.world().get::<ScrollPosition>(e).unwrap().y;
        app.update();
        assert_eq!((at(&app, chat), at(&app, log)), (200.0, 0.0), "each starts at its newest line");

        let line = |app: &mut App, content| {
            app.world_mut().entity_mut(chat).insert(grown(content));
            app.world_mut().entity_mut(log).insert(grown(content));
            app.world_mut().get_mut::<KeepPlace>(log).unwrap().added += 1;
            app.update();
        };
        line(&mut app, 320.0);
        assert_eq!((at(&app, chat), at(&app, log)), (220.0, 0.0), "and shows the next one");

        for e in [chat, log] {
            app.world_mut().get_mut::<ScrollPosition>(e).unwrap().y = 80.0;
        }
        line(&mut app, 340.0);
        assert_eq!((at(&app, chat), at(&app, log)), (80.0, 100.0), "scrolled back, the same lines stay in view");
    }
}
