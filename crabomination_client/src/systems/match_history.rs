//! Match history: every game you finish is kept (format, opponents, result,
//! turns, finishing place), and the main menu's **History** panel shows
//! your record per format and the latest games.
//!
//! Stored as JSON under the client's storage key [`STORAGE_KEY`] (the OS
//! config dir natively, `localStorage` on the web), the newest
//! [`KEEP`] games. A spectated game isn't yours and isn't kept, nor is a
//! puzzle, a restored state or an audit board.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::net_plugin::CurrentView;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

pub const STORAGE_KEY: &str = "match_history";
/// Games kept; older ones drop off.
pub const KEEP: usize = 200;
/// Games the panel lists.
const SHOWN: usize = 15;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchRecord {
    /// Seconds since the Unix epoch when the game ended (0 where the
    /// platform has no clock).
    pub ended: u64,
    /// `MatchFormat::label` ("Modern", "Commander", …).
    pub format: String,
    pub opponents: Vec<String>,
    /// `Some(true)` won, `Some(false)` lost, `None` a draw.
    pub won: Option<bool>,
    pub turns: u32,
    /// Finishing place and table size in a pod ("2nd of 4"); `None` in a duel.
    pub place: Option<(u8, u8)>,
}

/// The kept games, oldest first.
#[derive(Resource, Debug, Default, Clone, Serialize, Deserialize)]
pub struct MatchHistory(pub Vec<MatchRecord>);

impl MatchHistory {
    pub fn load() -> Self {
        crate::storage::load(STORAGE_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save(&self) {
        if let Ok(s) = serde_json::to_string(self) {
            crate::storage::save(STORAGE_KEY, &s);
        }
    }

    pub fn push(&mut self, record: MatchRecord) {
        self.0.push(record);
        let over = self.0.len().saturating_sub(KEEP);
        self.0.drain(..over);
    }

    /// `(format, wins, losses, draws)` per format, most played first.
    pub fn record_by_format(&self) -> Vec<(String, u32, u32, u32)> {
        let mut out: Vec<(String, u32, u32, u32)> = Vec::new();
        for m in &self.0 {
            let i = match out.iter().position(|(f, ..)| *f == m.format) {
                Some(i) => i,
                None => {
                    out.push((m.format.clone(), 0, 0, 0));
                    out.len() - 1
                }
            };
            match m.won {
                Some(true) => out[i].1 += 1,
                Some(false) => out[i].2 += 1,
                None => out[i].3 += 1,
            }
        }
        out.sort_by_key(|(_, w, l, d)| std::cmp::Reverse(w + l + d));
        out
    }
}

/// The viewer's record of a game that is over for them, from its last view:
/// the game ended, or they are out of a pod that goes on. `None` for a
/// spectator, and while they are still in it.
pub fn record_of(cv: &crabomination::net::ClientView, format: &str, ended: u64) -> Option<MatchRecord> {
    let me = cv.players.iter().find(|p| p.seat == cv.your_seat)?;
    let friend = |p: &crabomination::net::PlayerView| !crate::systems::legal_target_filter::is_opponent(cv, p);
    let won = match cv.game_over {
        // CR 810.8a — a team wins together.
        Some(Some(winner)) => Some(cv.players.iter().any(|p| p.seat == winner && friend(p))),
        Some(None) => None,
        None if me.eliminated => Some(false),
        None => return None,
    };
    let opponents = cv.players.iter().filter(|p| !friend(p)).map(|p| p.name.clone()).collect();
    // CR 800.4 — a pod ranks every seat (`GameState::placement`).
    let place = (cv.players.len() > 2 && won.is_some())
        .then_some(me.placement)
        .flatten()
        .map(|at| (at as u8, cv.players.len() as u8));
    Some(MatchRecord { ended, format: format.to_string(), opponents, won, turns: cv.turn, place })
}

fn now_secs() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
    }
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as u64
    }
}

/// Has the running game been filed?
#[derive(Resource, Default)]
pub struct MatchFiled(bool);

/// What filing a game reads and writes.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Filing<'w> {
    view: Res<'w, CurrentView>,
    kind: Res<'w, crate::systems::game_over::ActiveMatchKind>,
    format: Res<'w, crate::systems::game_over::ActiveMatchFormat>,
    audit: Res<'w, crate::audit::AuditTarget>,
    history: ResMut<'w, MatchHistory>,
    filed: ResMut<'w, MatchFiled>,
}

impl Filing<'_> {
    /// File the game if it is over for the viewer, once, and only one they
    /// played for real.
    fn file(&mut self) {
        use crate::systems::game_over::ActiveMatchKind as Kind;
        if self.filed.0 || !matches!(*self.kind, Kind::HumanVsBot | Kind::Remote) || self.audit.0.is_some() {
            return;
        }
        let Some(record) = self.view.0.as_ref().and_then(|cv| record_of(cv, self.format.0.label(), now_secs()))
        else {
            return;
        };
        self.filed.0 = true;
        self.history.push(record);
        self.history.save();
    }
}

/// Keep the game the moment it ends. A viewer knocked out of a pod that goes
/// on isn't filed yet: staying to watch, they get the finishing place (and a
/// take-back could still put them back in). Leaving files it
/// ([`file_on_leave`]).
pub fn record_finished_match(mut filing: Filing) {
    if !filing.view.is_changed() {
        return;
    }
    let Some(over) = filing.view.0.as_ref().map(|cv| cv.game_over.is_some()) else { return };
    if over {
        filing.file();
    } else if filing.filed.0 {
        filing.filed.0 = false;
    }
}

/// `OnExit(AppState::InGame)`, ahead of the teardown that drops the view:
/// file a pod the viewer was already out of when they left. It went
/// unrecorded, so leaving early kept a loss off the books.
pub fn file_on_leave(mut filing: Filing) {
    filing.file();
    filing.filed.0 = false;
}

// ── The menu panel ───────────────────────────────────────────────────────────

#[derive(Resource, Default)]
pub struct HistoryOpen(pub bool);

#[derive(Component)]
pub struct OpenHistoryButton;

#[derive(Component)]
pub struct HistoryPanelRoot;

#[derive(Component)]
pub struct HistoryCloseButton;

pub fn handle_history_open(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut open: ResMut<HistoryOpen>,
    buttons: Query<&Interaction, (Changed<Interaction>, With<OpenHistoryButton>)>,
    closes: Query<&Interaction, (Changed<Interaction>, With<HistoryCloseButton>)>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        open.0 = !open.0;
    }
    if open.0 && (keyboard.just_pressed(KeyCode::Escape) || closes.iter().any(|i| *i == Interaction::Pressed)) {
        open.0 = false;
    }
}

fn result_text(m: &MatchRecord) -> String {
    let result = match (m.won, m.place) {
        (_, Some((place, of))) => format!("{} of {of}", ordinal(place)),
        (Some(true), None) => "Won".to_string(),
        (Some(false), None) => "Lost".to_string(),
        (None, _) => "Draw".to_string(),
    };
    format!("{result} · {} · turn {} · vs {}", m.format, m.turns, m.opponents.join(", "))
}

fn ordinal(n: u8) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

pub fn sync_history_panel(
    mut commands: Commands,
    open: Res<HistoryOpen>,
    history: Res<MatchHistory>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<HistoryPanelRoot>>,
) {
    if !open.is_changed() && !history.is_changed() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !open.0 {
        return;
    }
    let tf = |s: f32| ui_fonts.tf(s);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_HEAVY),
            HistoryPanelRoot,
            GlobalZIndex(theme::layer::TOP_PROMPT),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(22.0)),
                    row_gap: Val::Px(6.0),
                    min_width: Val::Px(520.0),
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::PANEL_BG),
            ))
            .with_children(|p| {
                p.spawn((Text::new("Match history"), tf(20.0), TextColor(theme::ACCENT_GOLD), Node { align_self: AlignSelf::Center, ..default() }));
                if history.0.is_empty() {
                    p.spawn((Text::new("No finished games yet."), tf(14.0), TextColor(theme::TEXT_SECONDARY)));
                }
                for (format, w, l, d) in history.record_by_format() {
                    let games = w + l + d;
                    let rate = (100 * w).checked_div(games).unwrap_or(0);
                    let draws = if d > 0 { format!(" – {d} drawn") } else { String::new() };
                    p.spawn((
                        Text::new(format!("{format}: {w} won – {l} lost{draws}  ({rate} %)")),
                        tf(14.0),
                        TextColor(theme::TEXT_PRIMARY),
                    ));
                }
                if !history.0.is_empty() {
                    p.spawn((Text::new("Latest"), tf(14.0), TextColor(theme::ACCENT_BLUE), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
                }
                for m in history.0.iter().rev().take(SHOWN) {
                    let colour = match m.won {
                        Some(true) => theme::TEXT_PRIMARY,
                        _ => theme::TEXT_SECONDARY,
                    };
                    p.spawn((Text::new(result_text(m)), tf(12.0), TextColor(colour)));
                }
                p.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                        align_self: AlignSelf::Center,
                        margin: UiRect::top(Val::Px(10.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_PRIMARY_BG),
                    HoverTint::new(theme::BUTTON_PRIMARY_BG),
                    HistoryCloseButton,
                ))
                .with_children(|b| {
                    b.spawn((Text::new("Close (Esc)"), tf(14.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(format: &str, won: Option<bool>) -> MatchRecord {
        MatchRecord { ended: 0, format: format.into(), opponents: vec!["Bot 1".into()], won, turns: 9, place: None }
    }

    #[test]
    fn the_record_counts_per_format_and_keeps_the_newest() {
        let mut h = MatchHistory::default();
        h.push(rec("Modern", Some(true)));
        h.push(rec("Modern", Some(false)));
        h.push(rec("Modern", Some(true)));
        h.push(rec("Cube", None));
        assert_eq!(
            h.record_by_format(),
            vec![("Modern".to_string(), 2, 1, 0), ("Cube".to_string(), 0, 0, 1)]
        );
        for _ in 0..KEEP {
            h.push(rec("Cube", Some(true)));
        }
        assert_eq!(h.0.len(), KEEP);
        assert!(h.0.iter().all(|m| m.format == "Cube"), "the oldest dropped off");
        let back: MatchHistory = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back.0.len(), KEEP);
    }

    #[test]
    fn a_finished_game_records_its_result() {
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        assert_eq!(record_of(&cv, "Modern", 1), None, "not over yet");
        cv.game_over = Some(Some(1));
        let r = record_of(&cv, "Modern", 1).unwrap();
        assert_eq!((r.won, r.place, r.opponents.len()), (Some(false), None, 1));
        assert_eq!(result_text(&r).split(" · ").next(), Some("Lost"));
        cv.game_over = Some(None);
        assert_eq!(record_of(&cv, "Modern", 1).unwrap().won, None, "a draw");
        cv.your_seat = crabomination::net::SPECTATOR_SEAT;
        assert_eq!(record_of(&cv, "Modern", 1), None, "not the spectator's game");
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(12), "12th");
        assert_eq!(ordinal(23), "23rd");
    }

    /// CR 810.8a — a teammate's win is the viewer's too; it was filed as a
    /// loss, with the teammate among the opponents.
    #[test]
    fn a_teammates_win_is_a_win() {
        let state = crabomination::demo::build_commander_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        for p in &mut cv.players {
            p.team = p.seat / 2;
        }
        cv.game_over = Some(Some(1));
        let r = record_of(&cv, "2HG", 1).unwrap();
        assert_eq!((r.won, r.opponents.len()), (Some(true), 2));
    }

    /// Only games the viewer played are filed, each once; a pod they were
    /// knocked out of is filed when they leave it.
    #[test]
    fn only_the_viewers_own_games_are_filed_once() {
        use crate::systems::game_over::{ActiveMatchFormat, ActiveMatchKind as Kind};
        let state = crabomination::demo::build_commander_state_seeded(7);
        let live = crabomination::server::view::project(&state, 0);
        let mut over = live.clone();
        over.game_over = Some(Some(1));
        let mut out = live.clone();
        out.players[0].eliminated = true;

        let filed = |kind: Kind, audit: Option<&str>, last: &crabomination::net::ClientView| {
            let mut app = App::new();
            app.insert_resource(CurrentView(Some(live.clone())))
                .insert_resource(kind)
                .insert_resource(ActiveMatchFormat(crate::menu::MatchFormat::Commander))
                .insert_resource(crate::audit::AuditTarget(audit.map(str::to_string)))
                .init_resource::<MatchHistory>()
                .init_resource::<MatchFiled>()
                .add_systems(Update, record_finished_match);
            app.update();
            for _ in 0..2 {
                app.world_mut().resource_mut::<CurrentView>().0 = Some(last.clone());
                app.update();
            }
            let playing = app.world().resource::<MatchHistory>().0.len();
            app.world_mut().run_system_cached(file_on_leave).unwrap();
            (playing, app.world().resource::<MatchHistory>().0.len())
        };
        assert_eq!(filed(Kind::HumanVsBot, None, &over), (1, 1));
        assert_eq!(filed(Kind::Remote, None, &over), (1, 1));
        assert_eq!(filed(Kind::HumanVsBot, None, &out), (0, 1), "out of a pod that goes on: filed on leaving");
        assert_eq!(filed(Kind::HumanVsBot, None, &live), (0, 0), "left in the middle");
        assert_eq!(filed(Kind::HumanVsBot, Some("Bolt"), &over), (0, 0), "an audit board");
        for kind in [Kind::SpectateBotVsBot, Kind::Puzzle(0), Kind::Restored] {
            assert_eq!(filed(kind, None, &over), (0, 0), "{kind:?}");
        }
    }
}
