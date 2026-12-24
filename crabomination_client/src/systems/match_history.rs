//! Match history: every game you finish is kept (format, opponents, result,
//! turns, finishing place), and the main menu's **History** panel shows
//! your record per format and the latest games, to watch again
//! (`crate::replay`) while their files are kept.
//!
//! Stored as JSON under the client's storage key [`STORAGE_KEY`] (the OS
//! config dir natively, `localStorage` on the web), the newest
//! [`KEEP`] games. A spectated bot-vs-bot game isn't yours and isn't kept.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::menu::{AppState, LatestSnapshot};
use crate::net_plugin::CurrentView;
use crate::replay::seen::{Seen, Shelf};
use crate::replay::{Back, Opening};
use crate::systems::game_ui::table_awareness::short_name;
use crate::systems::hover_tip::HoverTip;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self, Look, button, column, count, note, panel, row, text, with_node};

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
    /// What its replay is kept as (`replay::seen::Shelf::find`).
    #[serde(default)]
    pub replay: Option<String>,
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

/// The viewer's record of a game that is over for them: finished, or gone on
/// without them (a pod's first player out). `None` while they are in it.
pub fn record_of(cv: &crabomination::net::ClientView, format: &str, ended: u64) -> Option<MatchRecord> {
    let me = cv.players.iter().find(|p| p.seat == cv.your_seat)?;
    let won = match cv.game_over {
        Some(winner) => winner.map(|w| cv.same_team(w, cv.your_seat)),
        None if me.eliminated => Some(false),
        None => return None,
    };
    let opponents = cv.players.iter().filter(|p| !cv.same_team(p.seat, cv.your_seat)).map(|p| p.name.clone()).collect();
    // CR 800.4 — a pod ranks every seat (`GameState::placement`).
    let place = me.placement.filter(|_| cv.players.len() > 2).map(|at| (at as u8, cv.players.len() as u8));
    Some(MatchRecord { ended, format: format.to_string(), opponents, won, turns: cv.turn, place, replay: None })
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

/// Keep the game the moment it is over for the viewer — once, and only a
/// game they played. It waited for the whole table to finish, so a pod left
/// after going out was never kept.
pub fn record_finished_match(
    view: Res<CurrentView>,
    format: Res<crate::systems::game_over::ActiveMatchFormat>,
    start: Option<Res<crate::menu::MatchStart>>,
    audit: Option<Res<crate::audit::AuditTarget>>,
    snapshot: Option<Res<LatestSnapshot>>,
    mut seen: ResMut<Seen>,
    mut shelf: ResMut<Shelf>,
    mut history: ResMut<MatchHistory>,
    mut recorded: Local<bool>,
) {
    if !view.is_changed() {
        return;
    }
    // A replay's game is in it already.
    let Some(cv) = view.0.as_ref().filter(|cv| !cv.read_only) else { return };
    // Watched, not played, has no seat to have a record.
    let Some(mut record) = record_of(cv, format.0.label(), now_secs()) else {
        *recorded = false;
        return;
    };
    let counts = start.is_none_or(|s| s.is_a_game()) && audit.is_none_or(|a| a.0.is_none());
    if std::mem::replace(&mut *recorded, true) || !counts {
        // A pod's game that went on without them is over now too.
        if cv.game_over.is_some() {
            seen.keep_up(&mut shelf);
        }
        return;
    }
    record.replay = match crate::replay::seen::record(snapshot.as_deref()) {
        Some(path) => Some(crate::replay::seen::name_of(&path)),
        None => seen.keep(&mut shelf),
    };
    history.push(record);
    history.save();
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

fn result(m: &MatchRecord) -> String {
    match (m.won, m.place) {
        (_, Some((place, of))) => format!("{} of {of}", ordinal(place)),
        (Some(true), None) => "Won".to_string(),
        (Some(false), None) => "Lost".to_string(),
        (None, _) => "Draw".to_string(),
    }
}

/// One opponent has room in a row for the deck in their name; three don't.
fn opponents(m: &MatchRecord) -> String {
    match m.opponents.as_slice() {
        [one] => one.clone(),
        several => several.iter().map(|name| short_name(name)).collect::<Vec<_>>().join(", "),
    }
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

/// Watch this game again: what its replay is kept as.
#[derive(Component)]
pub struct WatchButton(String);

pub fn watch_game(
    buttons: Query<(&Interaction, &WatchButton), Changed<Interaction>>,
    shelf: Res<Shelf>,
    state: Res<State<AppState>>,
    mut opening: ResMut<Opening>,
) {
    if let Some((_, game)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed)
        && let Some(source) = shelf.find(&game.0)
    {
        opening.watch(source, Back::History, state.get());
    }
}

pub fn sync_history_panel(
    mut commands: Commands,
    open: Res<HistoryOpen>,
    history: Res<MatchHistory>,
    shelf: Res<Shelf>,
    opening: Res<Opening>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<HistoryPanelRoot>>,
) {
    let there = !existing.is_empty();
    if there == open.0 && !history.is_changed() && !opening.is_changed() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !open.0 {
        return;
    }
    let f = &*ui_fonts;
    let root = commands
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
            DespawnOnExit(AppState::Menu),
            GlobalZIndex(theme::layer::TOP_PROMPT),
        ))
        .id();
    commands.entity(root).with_children(|root| {
        let list = panel(root, f, "Match History", |p| {
            if history.0.is_empty() {
                p.spawn(ui_kit::body(f, "No finished games yet."));
            }
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), ..row(20.0) }).with_children(|r| {
                for (format, won, lost, drawn) in history.record_by_format() {
                    let rate = (100 * won).checked_div(won + lost + drawn).unwrap_or(0);
                    let draws = if drawn > 0 { format!(" – {drawn}") } else { String::new() };
                    r.spawn(column(1.0)).with_children(|c| {
                        c.spawn(text(f, format!("{format}  {won} – {lost}{draws}"), 15.0, theme::TEXT_PRIMARY));
                        c.spawn(note(f, format!("{rate} % won")));
                    });
                }
            });
            p.spawn(column(4.0)).with_children(|games| {
                for m in history.0.iter().rev().take(SHOWN) {
                    game_row(games, f, m, m.replay.as_ref().filter(|name| shelf.find(name).is_some()), opening.busy());
                }
            });
            if let Some(failed) = opening.failed {
                p.spawn(text(f, failed, 13.0, theme::text_danger()));
            }
            let close = button(p, f, "Close (Esc)", Look::Plain, HistoryCloseButton);
            with_node(close, |mut n| n.align_self = AlignSelf::Center);
        });
        with_node(list, |mut n| n.width = Val::Px(620.0));
    });
}

/// "Won  Modern · 9 turns  vs Bot 1  [Watch]"
fn game_row(parent: &mut ChildSpawnerCommands, f: &UiFonts, m: &MatchRecord, replay: Option<&String>, opening: bool) {
    let colour = match m.won {
        Some(true) => theme::text_good(),
        Some(false) => theme::text_danger(),
        None => theme::text_body(),
    };
    let node = Node {
        min_height: Val::Px(28.0),
        padding: UiRect::left(Val::Px(10.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..row(10.0)
    };
    parent.spawn((node, BackgroundColor(theme::FIELD_BG))).with_children(|r| {
        let wide = |width: f32| Node { width: Val::Px(width), flex_shrink: 0.0, ..default() };
        r.spawn((text(f, result(m), 13.0, colour), wide(76.0)));
        let length = count(m.turns as usize, "turn");
        r.spawn((text(f, format!("{} · {length}", m.format), 13.0, theme::text_body()), wide(180.0)));
        let cell = Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            overflow: Overflow::clip(),
            ..default()
        };
        let names = (text(f, format!("vs {}", opponents(m)), 13.0, theme::text_secondary()), TextLayout::no_wrap());
        let mut cell = r.spawn(cell);
        cell.with_child(names);
        if m.opponents.len() > 1 {
            cell.insert(HoverTip::new(m.opponents.join("\n")));
        }
        if let Some(name) = replay {
            let label = if opening { "Opening…" } else { "Watch" };
            let watch = button(r, f, label, Look::Primary, WatchButton(name.clone()));
            with_node(watch, |mut n| n.padding = UiRect::axes(Val::Px(14.0), Val::Px(5.0)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(format: &str, won: Option<bool>) -> MatchRecord {
        let opponents = vec!["Bot 1".into()];
        MatchRecord { ended: 0, format: format.into(), opponents, won, turns: 9, place: None, replay: None }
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
        assert_eq!(result(&r), "Lost");
        // A draw has no winner, and a player who is out is done.
        cv.game_over = Some(None);
        assert_eq!(record_of(&cv, "Modern", 1).unwrap().won, None);
        cv.game_over = None;
        cv.players[0].eliminated = true;
        assert_eq!(record_of(&cv, "Modern", 1).unwrap().won, Some(false));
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

    /// Three bots named with their decks ran out of the panel, behind Watch.
    #[test]
    fn a_pod_is_named_without_its_decks() {
        let decks = ["Bot 1: Massimo, the Magician (WUR)", "Bot 2: Captain Lannery Storm (R)", "Ana"];
        let mut game = rec("Commander", None);
        game.opponents = decks.map(String::from).into();
        assert_eq!(opponents(&game), "Bot 1, Bot 2, Ana");
        game.opponents.truncate(1);
        assert_eq!(opponents(&game), decks[0]);
    }

    /// A lobby's match that was only watched was kept, and as a loss.
    #[test]
    fn a_watched_game_is_not_yours() {
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut cv = crabomination::server::view::project_spectator(&state);
        cv.game_over = Some(Some(1));
        let mut app = App::new();
        app.insert_resource(CurrentView(Some(cv)))
            .init_resource::<crate::systems::game_over::ActiveMatchFormat>()
            .init_resource::<MatchHistory>()
            .init_resource::<Seen>()
            .init_resource::<Shelf>()
            .add_systems(Update, record_finished_match);
        app.update();
        assert!(app.world().resource::<MatchHistory>().0.is_empty());
    }
}
