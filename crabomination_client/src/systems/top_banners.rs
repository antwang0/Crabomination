//! The banners in the middle of the window's upper edge: "Combat", a hint, a
//! vote, the clock, a revealed card, "You're out".
//!
//! Each had a height of its own, chosen so that the two or three it was met
//! with cleared each other. The turn line and the players' rows reach to the
//! middle of a small window, so there they lay over those and over one another.
//! Now each says only where it would like to be ([`TopBanner`]), and
//! [`place_top_banners`] moves it down past whatever is there already.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use super::game_ui::{OpponentStatusPanel, TurnPanel};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::Button;

/// On the root of a banner: a row across the window, or a column, with what
/// is seen in the middle of it. Unseen until it has been measured and placed.
#[derive(Component, Clone, Copy, Debug)]
#[component(on_add = unseen)]
pub struct TopBanner {
    pub rank: Rank,
    /// Its distance from the top where nothing is in the way, UI px.
    pub rest: f32,
}

/// `Node` brings a `Visibility` of its own, which goes before one required here.
fn unseen(mut world: bevy::ecs::world::DeferredWorld, on: bevy::ecs::lifecycle::HookContext) {
    if let Some(mut seen) = world.get_mut::<Visibility>(on.entity) {
        *seen = Visibility::Hidden;
    }
}

/// Who gives way: a later one goes under an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// The connection is down.
    Connection,
    /// Time is running out.
    Clock,
    /// Someone waits for your answer.
    Question,
    /// You are out of the game.
    Out,
    /// About to lose to a commander.
    Danger,
    /// What the game waits for you to do.
    Prompt,
    Hint,
    /// "Your Turn", "Combat".
    Step,
    /// A card shown to everyone.
    Reveal,
}

/// A window (in UI pixels) without room for a [`Question`] in the middle,
/// between the steps of the turn and the other players' rows: it gets what there
/// is.
pub const NARROW: f32 = 1300.0;
const BESIDE: UiRect = UiRect { left: Val::Px(155.0), right: Val::Px(440.0), top: Val::ZERO, bottom: Val::ZERO };

/// Something to know or to decide, with the buttons for it.
pub struct Question<L, B> {
    pub text: String,
    /// Marks the text, for whoever counts down in it.
    pub line: L,
    pub buttons: Vec<(&'static str, Color, B)>,
}

/// A banner marked `root` with a line for each of `questions`; none, if there
/// are none.
pub fn spawn_questions<L: Component, B: Component>(
    commands: &mut Commands,
    fonts: &UiFonts,
    root: impl Component,
    narrow: bool,
    questions: Vec<Question<L, B>>,
) {
    if questions.is_empty() {
        return;
    }
    let column = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Px(4.0),
        padding: if narrow { BESIDE } else { UiRect::ZERO },
        ..default()
    };
    let banner = TopBanner { rank: Rank::Question, rest: 98.0 };
    let root = (root, banner, super::game_ui::InGameRoot, Pickable::IGNORE);
    commands.spawn((column, root, GlobalZIndex(theme::layer::BANNER_URGENT))).with_children(|column| {
        for q in questions {
            let bar = Node {
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            };
            // A question has to be read over cards.
            column.spawn((bar, BackgroundColor(theme::panel_bg()))).with_children(|bar| {
                let node = Node { max_width: Val::Px(if narrow { 270.0 } else { 480.0 }), ..default() };
                let look = (fonts.tf(15.0), TextColor(theme::TEXT_INFO), Pickable::IGNORE);
                bar.spawn((Text::new(q.text), q.line, node, look));
                for (label, bg, press) in q.buttons {
                    let node = Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        flex_shrink: 0.0,
                        ..default()
                    };
                    let look = (BackgroundColor(bg), HoverTint::new(bg));
                    bar.spawn((Button, press, node, look)).with_child((
                        Text::new(label),
                        fonts.tf(14.0),
                        TextColor(theme::TEXT_PRIMARY),
                        TextLayout::no_wrap(),
                        Pickable::IGNORE,
                    ));
                }
            });
        }
    });
}

/// Left free between a banner and what it is under, UI px.
const GAP: f32 = 8.0;

/// The tops of `banners`, in the order they get their pick: `(what is seen of
/// it with its top at 0, where it would like to be)`. `fixed` stays where it is.
fn stack(banners: &[(Rect, f32)], fixed: &[Rect]) -> Vec<f32> {
    let mut taken = fixed.to_vec();
    banners
        .iter()
        .map(|(seen, rest)| {
            let mut top = *rest;
            let at = |top: f32| Rect { min: seen.min + Vec2::Y * top, max: seen.max + Vec2::Y * top };
            while let Some(under) = taken.iter().find(|t| {
                let r = at(top);
                t.min.x < r.max.x && r.min.x < t.max.x && t.min.y < r.max.y + GAP && r.min.y < t.max.y + GAP
            }) {
                top = under.max.y + GAP - seen.min.y;
            }
            taken.push(at(top));
            top.round()
        })
        .collect()
}

/// `node`'s place in the window, UI px.
fn rect(node: &ComputedNode, at: &UiGlobalTransform) -> Rect {
    Rect::from_center_size(at.translation * node.inverse_scale_factor(), node.size() * node.inverse_scale_factor())
}

/// Bevy system (`PostUpdate`, once the UI is laid out).
#[allow(clippy::type_complexity)]
pub fn place_top_banners(
    corners: Query<(&ComputedNode, &UiGlobalTransform), Or<(With<TurnPanel>, With<OpponentStatusPanel>)>>,
    mut banners: Query<(Entity, &TopBanner, &Children, &ComputedNode, &UiGlobalTransform, &mut Node, &mut Visibility)>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut redraw: MessageWriter<bevy::window::RequestRedraw>,
) {
    if banners.is_empty() {
        return;
    }
    let mut up: Vec<(Rank, Entity, Rect, f32)> = banners
        .iter()
        .filter_map(|(e, banner, children, node, at, ..)| {
            let seen = children
                .iter()
                .filter_map(|c| nodes.get(c).ok())
                .map(|(node, at)| rect(node, at))
                .filter(|r| !r.is_empty())
                .reduce(|a, b| a.union(b))?;
            let top = Vec2::Y * rect(node, at).min.y;
            Some((banner.rank, e, Rect { min: seen.min - top, max: seen.max - top }, banner.rest))
        })
        .collect();
    up.sort_by_key(|(rank, e, ..)| (*rank, *e));
    let fixed: Vec<Rect> = corners.iter().map(|(node, at)| rect(node, at)).filter(|r| !r.is_empty()).collect();
    let tops = stack(&up.iter().map(|(_, _, seen, rest)| (*seen, *rest)).collect::<Vec<_>>(), &fixed);
    for ((_, e, ..), top) in up.iter().zip(tops) {
        let Ok((.., mut node, mut seen)) = banners.get_mut(*e) else { continue };
        if node.top != Val::Px(top) {
            node.top = Val::Px(top);
            redraw.write(bevy::window::RequestRedraw);
        } else if *seen == Visibility::Hidden {
            // Shown the frame after it is moved, so it is never seen elsewhere.
            *seen = Visibility::Inherited;
            redraw.write(bevy::window::RequestRedraw);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banners_go_under_what_is_in_their_way() {
        // A window of 1280x720 with four players: the turn line, and three rows.
        let turn = Rect::new(10.0, 10.0, 490.0, 70.0);
        let rows = Rect::new(500.0, 10.0, 1270.0, 183.0);
        let wide = |w: f32, h: f32| Rect::new(640.0 - w / 2.0, 0.0, 640.0 + w / 2.0, h);
        assert_eq!(stack(&[(wide(200.0, 60.0), 144.0)], &[turn]), [144.0], "nothing in the way");
        let tops = stack(&[(wide(560.0, 44.0), 90.0), (wide(200.0, 60.0), 144.0), (wide(360.0, 300.0), 130.0)], &[turn, rows]);
        assert_eq!(tops, [191.0, 243.0, 311.0], "one under the other, under the rows");
        // Beside each other is fine.
        let left = Rect::new(20.0, 0.0, 120.0, 40.0);
        assert_eq!(stack(&[(left, 100.0), (wide(100.0, 40.0), 200.0)], &[turn, rows]), [100.0, 200.0]);
    }
}
