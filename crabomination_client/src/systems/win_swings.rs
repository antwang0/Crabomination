//! Post-game review: the moments your win chance fell furthest.
//!
//! Every view of a duel carries the value net's read of the viewer's win
//! chance (`ClientView::win_estimate`). This keeps the series, each reading
//! with the game-log line that came just before it, and the game-over
//! screen lists the [`SHOWN`] biggest drops — "Turn 7: 62 % → 35 % after
//! Bot 1 cast Wrath of God" — the turns worth replaying in your head, and
//! draws the whole series as a line ([`spawn_win_graph`]).
//! Nothing is kept where there is no estimate (a pod, no net loaded).

use bevy::prelude::*;

use crate::game::GameLog;
use crate::net_plugin::CurrentView;
use crate::systems::hover_tip::HoverTip;
use crate::theme::{self, UiFonts};

/// Drops shown on the game-over screen.
pub const SHOWN: usize = 3;
/// A drop smaller than this (win-chance points) is noise, not a moment.
pub const MIN_DROP: f32 = 0.08;

/// One reading: the turn, the estimate, and the log line just before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub turn: u32,
    pub estimate: f32,
    pub after: String,
}

/// This game's readings, in order. Cleared when a new game starts.
#[derive(Resource, Default, Debug)]
pub struct WinSwings(pub Vec<Reading>);

impl WinSwings {
    /// The biggest falls between consecutive readings, worst first: `(turn,
    /// from, to, what came before it)`.
    pub fn biggest_drops(&self, n: usize) -> Vec<(u32, f32, f32, String)> {
        let mut drops: Vec<(u32, f32, f32, String)> = self
            .0
            .windows(2)
            .filter(|w| w[0].estimate - w[1].estimate >= MIN_DROP)
            .map(|w| (w[1].turn, w[0].estimate, w[1].estimate, w[1].after.clone()))
            .collect();
        drops.sort_by(|a, b| (b.1 - b.2).total_cmp(&(a.1 - a.2)));
        drops.truncate(n);
        drops
    }

    /// How each turn ended, from the first with a reading to the last. A turn
    /// without one stands where the turn before left it: a reading is only
    /// kept when the estimate moved.
    pub fn by_turn(&self) -> Vec<(u32, f32)> {
        let mut turns: Vec<(u32, f32)> = Vec::new();
        for r in &self.0 {
            while let Some(&(turn, held)) = turns.last().filter(|(turn, _)| turn + 1 < r.turn) {
                turns.push((turn + 1, held));
            }
            match turns.last_mut() {
                Some(last) if last.0 >= r.turn => last.1 = r.estimate,
                _ => turns.push((r.turn, r.estimate)),
            }
        }
        turns
    }

    /// The game-over lines: "Turn 7: 62 % → 35 % after Bot 1 cast Wrath".
    pub fn review_lines(&self) -> Vec<String> {
        self.biggest_drops(SHOWN)
            .into_iter()
            .map(|(turn, from, to, after)| {
                let after = if after.is_empty() { String::new() } else { format!(" after {after}") };
                format!("Turn {turn}: {} % → {} %{after}", pct(from), pct(to))
            })
            .collect()
    }
}

fn pct(p: f32) -> u32 {
    (p * 100.0).round() as u32
}

/// The plot's size.
const PLOT: Vec2 = Vec2::new(360.0, 84.0);
const LINE: f32 = 2.0;
const DOT: f32 = 8.0;

/// Where the line passes in the plot, left to right, from its top left
/// corner: 100 % is the top, 0 % the bottom.
fn plot_points(turns: &[(u32, f32)]) -> Vec<Vec2> {
    let step = PLOT.x / (turns.len().max(2) - 1) as f32;
    turns.iter().enumerate().map(|(i, (_, p))| Vec2::new(i as f32 * step, (1.0 - p.clamp(0.0, 1.0)) * PLOT.y)).collect()
}

/// The game-over screen's line of the viewer's win chance at the end of each
/// turn, the turning points it lists dotted. Nothing for a game with fewer
/// than two turns of it.
pub fn spawn_win_graph(p: &mut ChildSpawnerCommands, ui_fonts: &UiFonts, swings: &WinSwings) {
    let turns = swings.by_turn();
    let (Some(first), Some(last)) = (turns.first(), turns.last()) else { return };
    if turns.len() < 2 {
        return;
    }
    let points = plot_points(&turns);
    let drops: Vec<u32> = swings.biggest_drops(SHOWN).into_iter().map(|(turn, ..)| turn).collect();
    let label = |text: String| (Text::new(text), ui_fonts.tf(11.0), TextColor(theme::text_secondary()), Pickable::IGNORE);
    // Boxes are placed by their centre.
    let at = |centre: Vec2, size: Vec2| Node {
        position_type: PositionType::Absolute,
        left: Val::Px(centre.x - size.x / 2.0),
        top: Val::Px(centre.y - size.y / 2.0),
        width: Val::Px(size.x),
        height: Val::Px(size.y),
        ..default()
    };
    let dot = |centre: Vec2, color: Color| {
        let node = Node { border: UiRect::all(Val::Px(2.0)), border_radius: BorderRadius::MAX, ..at(centre, Vec2::splat(DOT + 4.0)) };
        (node, BackgroundColor(color), BorderColor::all(theme::panel_bg()), Pickable::IGNORE)
    };
    p.spawn((
        Text::new("Your win chance by turn"),
        ui_fonts.tf(14.0),
        TextColor(theme::ACCENT_BLUE),
        Node { margin: UiRect::top(Val::Px(6.0)), ..default() },
    ));
    p.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(8.0), ..default() }).with_children(|row| {
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::FlexEnd,
            height: Val::Px(PLOT.y + 14.0),
            margin: UiRect::top(Val::Px(-7.0)),
            ..default()
        })
        .with_children(|axis| {
            for tick in ["100 %", "50 %", "0 %"] {
                axis.spawn(label(tick.to_string()));
            }
        });
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }).with_children(|col| {
            col.spawn(Node { width: Val::Px(PLOT.x), height: Val::Px(PLOT.y), ..default() }).with_children(|plot| {
                for y in [0.0, 0.5, 1.0] {
                    let node = at(Vec2::new(PLOT.x / 2.0, y * PLOT.y), Vec2::new(PLOT.x, 1.0));
                    plot.spawn((node, BackgroundColor(theme::FIELD_BG), Pickable::IGNORE));
                }
                for ends in points.windows(2) {
                    let run = ends[1] - ends[0];
                    plot.spawn((
                        at((ends[0] + ends[1]) / 2.0, Vec2::new(run.length() + LINE / 2.0, LINE)),
                        UiTransform::from_rotation(Rot2::radians(run.y.atan2(run.x))),
                        BackgroundColor(theme::ACCENT_BLUE),
                        Pickable::IGNORE,
                    ));
                }
                for (point, (turn, _)) in points.iter().zip(&turns) {
                    if drops.contains(turn) {
                        plot.spawn(dot(*point, theme::text_danger()));
                    }
                }
                // Hover anywhere over a turn for its number.
                let wide = PLOT.x / (turns.len() - 1) as f32;
                for (point, (turn, p)) in points.iter().zip(&turns) {
                    plot.spawn((
                        at(Vec2::new(point.x, PLOT.y / 2.0), Vec2::new(wide, PLOT.y)),
                        HoverTip::new(format!("Turn {turn}: {} %", pct(*p))),
                        Pickable::IGNORE,
                    ));
                }
            });
            col.spawn(Node { width: Val::Px(PLOT.x), justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|x| {
                for (turn, _) in [first, last] {
                    x.spawn(label(format!("Turn {turn}")));
                }
            });
        });
        // The last reading, named at the line's end.
        let end = Node { margin: UiRect::top(Val::Px(points[points.len() - 1].y - 8.0)), ..default() };
        row.spawn((Text::new(format!("{} %", pct(last.1))), ui_fonts.tf(12.0), TextColor(theme::TEXT_PRIMARY), end));
    });
}

/// Record each new estimate with the log line before it. A take-back that
/// goes back a turn takes the readings since with it (a new game starts from
/// an empty series, `fresh_match`).
pub fn record_win_swings(view: Res<CurrentView>, log: Res<GameLog>, mut swings: ResMut<WinSwings>) {
    if !view.is_changed() {
        return;
    }
    let Some(cv) = &view.0 else { return };
    if swings.0.last().is_some_and(|r| cv.turn < r.turn) {
        swings.0.retain(|r| r.turn <= cv.turn);
    }
    let Some(estimate) = cv.win_estimate else { return };
    if swings.0.last().is_some_and(|r| (r.estimate - estimate).abs() < 0.005) {
        return;
    }
    let after = log.entries.iter().rev().find(|e| e.event && !e.divider).map(|e| e.text.clone()).unwrap_or_default();
    swings.0.push(Reading { turn: cv.turn, estimate, after });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(turn: u32, estimate: f32, after: &str) -> Reading {
        Reading { turn, estimate, after: after.into() }
    }

    #[test]
    fn the_review_names_the_worst_falls() {
        let s = WinSwings(vec![
            r(1, 0.50, ""),
            r(3, 0.62, "You cast Llanowar Elves"),
            r(5, 0.35, "Bot 1 cast Wrath of God"),
            r(6, 0.31, "Bot 1 played Swamp"),
            r(7, 0.15, "Bot 1 attacks with Serra Angel"),
        ]);
        assert_eq!(
            s.review_lines(),
            vec![
                "Turn 5: 62 % → 35 % after Bot 1 cast Wrath of God".to_string(),
                "Turn 7: 31 % → 15 % after Bot 1 attacks with Serra Angel".to_string(),
            ],
            "the 4-point dip is noise"
        );
    }

    /// One point a turn, where the turn ended; a quiet turn holds the last.
    #[test]
    fn the_graph_has_a_point_for_every_turn() {
        let s = WinSwings(vec![r(2, 0.50, ""), r(2, 0.60, ""), r(3, 0.70, ""), r(6, 0.20, ""), r(6, 0.25, "")]);
        let turns = s.by_turn();
        assert_eq!(turns, vec![(2, 0.60), (3, 0.70), (4, 0.70), (5, 0.70), (6, 0.25)]);
        assert!(WinSwings::default().by_turn().is_empty());
        let points = plot_points(&turns);
        assert_eq!((points[0].x, points[4].x), (0.0, PLOT.x));
        assert!(points[1].y < points[0].y && points[4].y > points[0].y, "a better chance is higher up: {points:?}");
        assert_eq!(plot_points(&[(1, 1.0), (2, 0.0)]), vec![Vec2::ZERO, PLOT]);
    }

    /// Taking a turn back takes its readings back, and no more.
    #[test]
    fn a_take_back_keeps_the_turns_before_it() {
        let mut cv = crabomination::server::view::project(&crabomination::demo::build_demo_state_seeded(7), 0);
        (cv.turn, cv.win_estimate) = (3, Some(0.4));
        let mut app = App::new();
        app.insert_resource(WinSwings(vec![r(2, 0.50, ""), r(3, 0.60, ""), r(4, 0.10, "")]))
            .init_resource::<GameLog>()
            .insert_resource(CurrentView(Some(cv)))
            .add_systems(Update, record_win_swings);
        app.update();
        assert_eq!(app.world().resource::<WinSwings>().by_turn(), vec![(2, 0.50), (3, 0.40)]);
    }
}
