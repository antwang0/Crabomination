//! Keeps what is written over a card on that card, and each piece off the
//! others: power and toughness, the combat chip, a token pile's count, the
//! status chips and the keyword strip.
//!
//! Each of them knows where on its card it would like to be
//! (`Node::left`/`top`, and by [`Fit::align`] which part of it goes there) and
//! nothing of the rest, so on a small card a "Stun 1" lay over the next
//! card's "11/11". Once they have all been placed, [`fit_overlays`] goes
//! through a card's own in order of rank ([`Rank`]): it moves each inside the
//! card, then off the ones before it by the shortest way that stays inside,
//! and leaves out a lesser one for which the card has no room. Cards beside
//! each other don't overlap, so neither do their numbers; a card lying over
//! part of another is in the way of that one's.
//!
//! The move goes into `UiTransform`, written only when it changes: `Node` is
//! what the overlays' own systems compare and write each frame, and a second
//! writer there would have the whole tree laid out again every frame.

use std::collections::HashMap;

use bevy::prelude::*;
use crabomination::card::CardId;

use crate::MainCamera;
use crate::card::cover::CoverQuery;
use crate::card::{BattlefieldCard, CARD_HEIGHT, CARD_WIDTH, GameCardId};
use crate::systems::counter_coins::{CounterLabel, CounterTag};
use crate::systems::focus::CardOverlay;

/// What goes first where a card is short of room.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rank {
    /// Power and toughness, loyalty, defense.
    Stats,
    /// ⚔ and 🛡.
    Combat,
    /// A token pile's ×N.
    Count,
    /// ⊘ and ⛨.
    State,
    /// Keywords and statuses.
    Keywords,
}

/// An overlay [`fit_overlays`] places.
#[derive(Component, Clone, Copy, Debug)]
#[require(UiTransform)]
pub struct Fit {
    pub rank: Rank,
    /// Where `Node::left`/`top` falls in the overlay, from its top left
    /// corner in shares of its size: (0.5, 0.5) for its middle.
    pub align: Vec2,
}

impl Fit {
    /// An overlay whose middle goes on its point.
    pub fn centred(rank: Rank) -> Self {
        Fit { rank, align: Vec2::splat(0.5) }
    }
}

/// How far past its card's edge an overlay may reach, across and up or down,
/// UI px. Down, a badge reads better a little over the edge. Across is where
/// the next card is, a turned one with its own badge at that very edge. A
/// combat chip sits on the top edge.
fn overhang(rank: Rank) -> Vec2 {
    match rank {
        Rank::Combat => Vec2::splat(10.0),
        _ => Vec2::new(-1.0, 3.0),
    }
}

/// Space between two overlays, UI px.
const GAP: f32 = 2.0;

/// `rect` moved inside `bounds`; one that is larger keeps to the left or top.
fn inside(rect: Rect, bounds: Rect) -> Rect {
    let shift = |lo: f32, hi: f32, min: f32, max: f32| (max - hi).min(0.0).max(min - lo);
    let by = Vec2::new(
        shift(rect.min.x, rect.max.x, bounds.min.x, bounds.max.x),
        shift(rect.min.y, rect.max.y, bounds.min.y, bounds.max.y),
    );
    Rect { min: rect.min + by, max: rect.max + by }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    // A shared edge, or a rounding error of one, is none.
    let both = a.intersect(b);
    both.width() > 0.1 && both.height() > 0.1
}

fn contains(bounds: Rect, r: Rect) -> bool {
    r.min.x >= bounds.min.x - 0.1 && r.max.x <= bounds.max.x + 0.1 && r.min.y >= bounds.min.y - 0.1 && r.max.y <= bounds.max.y + 0.1
}

/// A card's outline on the screen, corner after corner.
type Quad = [Vec2; 4];

fn bounds(q: &Quad) -> Rect {
    Rect { min: q[0].min(q[1]).min(q[2]).min(q[3]), max: q[0].max(q[1]).max(q[2]).max(q[3]) }
}

/// How far an overlay may run onto the card over its own: a shared edge isn't
/// a cover, and a sliver of one is hardly seen.
const ONTO_NEXT: f32 = 3.0;

/// Whether `r` lies on the card seen as `q`: no line along an edge of either
/// parts them.
fn on_quad(q: &Quad, r: Rect) -> bool {
    let corners = [r.min, Vec2::new(r.max.x, r.min.y), r.max, Vec2::new(r.min.x, r.max.y)];
    let span = |axis: Vec2, points: &Quad| {
        points.iter().map(|p| p.dot(axis)).fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)))
    };
    let edges = (0..4).map(|i| (q[(i + 1) % 4] - q[i]).normalize_or_zero().perp());
    [Vec2::X, Vec2::Y].into_iter().chain(edges).all(|axis| {
        let ((a0, a1), (b0, b1)) = (span(axis, q), span(axis, &corners));
        a1.min(b1) - a0.max(b0) > ONTO_NEXT
    })
}

/// Where `wanted` goes on `card` clear of `taken` and of the cards `over` it:
/// the nearest place it fits, or `None` where there is none.
fn place(wanted: Rect, card: Rect, taken: &[Rect], over: &[Quad]) -> Option<Rect> {
    let start = inside(wanted, card);
    let clear = |r: Rect| {
        contains(card, r) && !taken.iter().any(|t| overlaps(*t, r)) && !over.iter().any(|q| on_quad(q, r))
    };
    if clear(start) {
        return Some(start);
    }
    // The nearest clear place has it against an edge of something taken, or
    // where it started, on each axis.
    let size = start.size();
    let blocks: Vec<Rect> = taken.iter().copied().chain(over.iter().map(bounds)).collect();
    let along = |lo: fn(&Rect) -> f32, hi: fn(&Rect) -> f32, own: f32, size: f32| -> Vec<f32> {
        blocks.iter().flat_map(|t| [lo(t) - size - GAP, hi(t) + GAP]).chain([own]).collect()
    };
    let xs = along(|r| r.min.x, |r| r.max.x, start.min.x, size.x);
    let ys = along(|r| r.min.y, |r| r.max.y, start.min.y, size.y);
    xs.iter()
        .flat_map(|&x| ys.iter().map(move |&y| Vec2::new(x, y)))
        .map(|min| Rect { min, max: min + size })
        .filter(|&r| clear(r))
        .min_by(|a, b| a.min.distance_squared(start.min).total_cmp(&b.min.distance_squared(start.min)))
}

/// Move every card's overlays clear of each other. Runs each frame after the
/// systems that place them.
#[allow(clippy::type_complexity)]
pub fn fit_overlays(
    cards: Query<(Entity, &GameCardId), With<BattlefieldCard>>,
    drawn: CoverQuery,
    camera_q: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    ui_scale: Res<UiScale>,
    mut overlays: Query<(Entity, &CardOverlay, &Fit, &Node, &ComputedNode, &mut UiTransform), Without<CounterTag>>,
    coins: Query<(&CardOverlay, &Node, &Children), With<CounterLabel>>,
    tags: Query<(&ComputedNode, &UiGlobalTransform), With<CounterTag>>,
    mut order: Local<Vec<(CardId, Rank, Entity)>>,
) {
    let Ok((camera, eye)) = camera_q.single() else { return };
    order.clear();
    order.extend(
        overlays.iter().filter(|(_, _, _, node, ..)| node.display != Display::None).map(|(e, c, fit, ..)| (c.0, fit.rank, e)),
    );
    if order.is_empty() {
        return;
    }
    order.sort_unstable();

    // The counters lie on their coins, which don't move: the rest keep clear.
    let mut taken: HashMap<CardId, Vec<Rect>> = HashMap::new();
    for (card, node, children) in &coins {
        let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (node.left, node.top, node.width, node.height) else { continue };
        if node.display == Display::None {
            continue;
        }
        let on_card = taken.entry(card.0).or_default();
        on_card.push(Rect::from_center_size(Vec2::new(x, y), Vec2::new(w, h)));
        for (size, at) in children.iter().filter_map(|c| tags.get(c).ok()) {
            let to_ui = size.inverse_scale_factor();
            on_card.push(Rect::from_center_size(at.translation * to_ui, size.size() * to_ui));
        }
    }

    // Every card as it is seen, and for one that has any what lies over it.
    let faces: Vec<(Entity, &GlobalTransform, Quad, Rect)> = drawn
        .iter()
        .filter(|(_, _, visible)| visible.get())
        .filter_map(|(e, at, _)| {
            let (w, h) = (CARD_WIDTH / 2.0, CARD_HEIGHT / 2.0);
            let corners = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| {
                crate::theme::project_to_ui(camera, eye, &ui_scale, at.transform_point(Vec3::new(x, y, 0.0)))
            });
            let [Some(a), Some(b), Some(c), Some(d)] = corners else { return None };
            Some((e, at, [a, b, c, d], bounds(&[a, b, c, d])))
        })
        .collect();
    // How far off a card's face is along the line of sight through `point`.
    let depth = |at: &GlobalTransform, point: Vec2| {
        let ray = camera.viewport_to_world(eye, point * ui_scale.0).ok()?;
        ray.intersect_plane(at.translation(), InfinitePlane3d::new(at.back()))
    };
    let mut seen: HashMap<CardId, (Rect, Vec<Quad>)> = HashMap::new();
    for (own, id) in &cards {
        if order.binary_search_by_key(&id.0, |o| o.0).is_err() {
            continue;
        }
        let Some(&(_, at, _, shown)) = faces.iter().find(|f| f.0 == own) else { continue };
        let over = faces.iter().filter(|&&(e, other, _, r)| {
            let both = shown.intersect(r);
            e != own
                && both.width() > ONTO_NEXT
                && both.height() > ONTO_NEXT
                && matches!((depth(at, both.center()), depth(other, both.center())), (Some(a), Some(b)) if b < a)
        });
        seen.insert(id.0, (shown, over.map(|f| f.2).collect()));
    }

    for &(card, rank, entity) in order.iter() {
        let Ok((_, _, fit, node, computed, mut transform)) = overlays.get_mut(entity) else { continue };
        let (Val::Px(x), Val::Px(y)) = (node.left, node.top) else { continue };
        let size = computed.size() * computed.inverse_scale_factor();
        let min = Vec2::new(x, y) - fit.align * size;
        let wanted = Rect { min, max: min + size };
        let on_card = taken.entry(card).or_default();
        let at = match seen.get(&card) {
            Some((shown, over)) => {
                let past = overhang(rank);
                let card = Rect { min: shown.min - past, max: shown.max + past };
                // One with no room goes where nobody sees it, but the stats
                // and the combat chip stay as long as their own corner shows.
                let corner = Rect::from_center_size(wanted.center(), Vec2::splat(2.0 * ONTO_NEXT + 1.0));
                let stays = rank <= Rank::Combat && !over.iter().any(|q| on_quad(q, corner));
                place(wanted, card, on_card, over).or_else(|| stays.then_some(inside(wanted, card)))
            }
            None => Some(wanted),
        };
        let to = match at {
            Some(r) => {
                on_card.push(r);
                r.min - Vec2::new(x, y)
            }
            None => Vec2::splat(-10_000.0),
        };
        // To a tenth of a pixel, so that rounding doesn't count as a move.
        let to = (to * 10.0).round() / 10.0;
        let to = Val2::px(to.x, to.y);
        if transform.translation != to {
            transform.translation = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x, y, x + w, y + h)
    }

    /// On a small card with everything at once, whatever is shown is on the
    /// card and clear of the rest, and the stats are where they asked to be.
    #[test]
    fn a_small_card_keeps_its_numbers_apart() {
        for (w, h) in [(65.0, 88.0), (100.0, 135.0), (88.0, 65.0)] {
            let card = rect(500.0, 300.0, w, h);
            let coin = rect(504.0, 316.0, 16.0, 16.0);
            let wanted = [
                // P/T over the corner, a chip on the top edge, a count, a
                // status chip under the P/T, a strip that starts off the card.
                rect(500.0 + w - 40.0, 300.0 + h - 18.0, 48.0, 22.0),
                rect(500.0 + w - 24.0, 288.0, 28.0, 28.0),
                rect(500.0 + w - 26.0, 320.0, 30.0, 20.0),
                rect(500.0 + w - 20.0, 300.0 + h - 16.0, 18.0, 16.0),
                rect(470.0, 300.0 + h - 16.0, 52.0, 14.0),
            ];
            let mut taken = vec![coin];
            for (i, &r) in wanted.iter().enumerate() {
                let Some(at) = place(r, card, &taken, &[]) else { continue };
                assert!(contains(card, at), "{i} on {w}x{h}: {at:?}");
                assert!(taken.iter().all(|t| !overlaps(*t, at)), "{i} on {w}x{h}: {at:?}");
                taken.push(at);
                if i == 0 {
                    assert_eq!(at.max, card.max);
                }
            }
            assert!(taken.len() >= 5, "{w}x{h}: only {} fit", taken.len() - 1);
        }
    }

    /// It goes the shortest way, and nowhere when there is no room.
    #[test]
    fn an_overlay_takes_the_nearest_free_place() {
        let card = rect(0.0, 0.0, 100.0, 100.0);
        assert_eq!(place(rect(10.0, 10.0, 20.0, 20.0), card, &[], &[]), Some(rect(10.0, 10.0, 20.0, 20.0)));
        let below = place(rect(10.0, 12.0, 20.0, 20.0), card, &[rect(5.0, 0.0, 30.0, 20.0)], &[]).unwrap();
        assert_eq!(below, rect(10.0, 20.0 + GAP, 20.0, 20.0));
        assert_eq!(place(rect(0.0, 0.0, 60.0, 60.0), card, &[rect(30.0, 30.0, 40.0, 40.0)], &[]), None);
    }

    /// A card over part of this one is in the way as it lies, slanted or not;
    /// one that only touches it isn't.
    #[test]
    fn an_overlay_stays_off_the_card_on_top() {
        let card = rect(0.0, 0.0, 100.0, 140.0);
        let quad = |x: f32, y: f32, slant: f32| -> Quad {
            [Vec2::new(x + slant, y), Vec2::new(x + 100.0 + slant, y), Vec2::new(x + 100.0, y + 140.0), Vec2::new(x, y + 140.0)]
        };
        let corner = rect(52.0, 118.0, 48.0, 22.0);
        // The row in front covers the lower half: up to what shows.
        let up = place(corner, card, &[], &[quad(0.0, 60.0, 0.0)]).unwrap();
        assert!(up.max.y <= 60.0 && up.min.x == 52.0, "{up:?}");
        // A neighbour leaning away from the corner leaves it be, though the
        // box around it reaches over.
        assert_eq!(place(corner, card, &[], &[quad(101.0, 0.0, -20.0)]), Some(corner));
        // Nothing shows, nothing is written.
        assert_eq!(place(corner, card, &[], &[quad(0.0, 0.0, 0.0)]), None);
    }
}
