//! Match history: every game you finish is kept (format, deck, opponents,
//! result, turns, finishing place), and the main menu's **History** panel
//! shows your record per format, the latest games, to watch again
//! (`crate::replay`) while their files are kept, and how each of your decks
//! has done, beside what the odds model (`crabomination::deck_odds`) gave it.
//! A best of three is one match there.
//!
//! Stored as JSON under the client's storage key [`STORAGE_KEY`] (the OS
//! config dir natively, `localStorage` on the web), the newest
//! [`KEEP`] games. A spectated bot-vs-bot game isn't yours and isn't kept.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::deck_versions;
use crate::menu::{AppState, LatestSnapshot};
use crate::net_plugin::CurrentView;
use crate::replay::seen::{Seen, Shelf};
use crate::replay::{Back, Opening};
use crate::systems::game_ui::table_awareness::short_name;
use crate::systems::hover_tip::HoverTip;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self, Look, Pick, button, column, count, note, panel, pick, row, text, with_node};

/// Can keep files, and read others'.
const NATIVE: bool = cfg!(not(target_arch = "wasm32"));

pub const STORAGE_KEY: &str = "match_history";
/// Games kept; older ones drop off.
pub const KEEP: usize = 1000;
/// Matches the panel lists.
const SHOWN: usize = 60;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// What the player calls their deck; empty if it has no name, like one
    /// dealt from a cube.
    #[serde(default)]
    pub deck: String,
    /// Its cards, if it was one of the saved ones (`crate::deck_versions::print_of`).
    #[serde(default)]
    pub list: Option<u64>,
    /// What the odds model gave that deck in this game, in thousandths.
    #[serde(default)]
    pub odds: Option<u16>,
    /// The best of three it is a game of: which one, of those here.
    #[serde(default)]
    pub series: Option<u32>,
    /// Whether the player had the first turn.
    #[serde(default)]
    pub first: Option<bool>,
    /// The colors of each opponent's cards, as far as they were seen: "WU".
    #[serde(default)]
    pub against: Vec<String>,
    /// The cards the player drew that aren't lands.
    #[serde(default)]
    pub drawn: Vec<String>,
}

/// The deck the player brought to the match being played.
#[derive(Resource, Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayedDeck {
    pub name: String,
    /// Its cards, if it is one of the saved ones.
    #[serde(default)]
    pub list: Option<u64>,
    /// Its chance to win a game, in thousandths.
    pub odds: Option<u16>,
}

impl PlayedDeck {
    /// `name` in seat 0 of `state`, which hasn't begun.
    pub(crate) fn dealt(name: String, state: &crabomination::game::GameState) -> PlayedDeck {
        use crabomination::deck_odds::{duel_score, odds, pod_score};
        let scores: Vec<f32> = state
            .players
            .iter()
            .map(|p| {
                let main = p.library.iter().chain(p.hand.iter()).map(|c| &**c.definition);
                let commanders: Vec<_> =
                    p.command.iter().filter(|c| p.commanders.contains(&c.id)).map(|c| &**c.definition).collect();
                if commanders.is_empty() { duel_score(main) } else { pod_score(commanders, main) }
            })
            .collect();
        let full = state.players.iter().all(|p| !p.library.is_empty());
        let yours = state.players.first().into_iter().flat_map(|p| p.library.iter().chain(p.hand.iter()).chain(&p.command));
        let list = deck_versions::of_deal(&name, yours.map(|card| card.definition.name));
        PlayedDeck { name, list, odds: full.then(|| (odds(&scores)[0] * 1000.0).round() as u16) }
    }
}

/// A game, or the games of a best of three, in the order they were played.
#[derive(Debug, Clone, PartialEq)]
pub struct Played<'a>(Vec<&'a MatchRecord>);

impl Played<'_> {
    fn last(&self) -> &MatchRecord {
        self.0.last().expect("a match has a game")
    }

    /// Games the player won, and lost.
    fn games(&self) -> (usize, usize) {
        let of = |won| self.0.iter().filter(|m| m.won == Some(won)).count();
        (of(true), of(false))
    }

    /// Who won, or `None` if nobody did. `Err` for a best of three that was
    /// left before it was over.
    fn won(&self) -> Result<Option<bool>, ()> {
        if self.last().series.is_none() {
            return Ok(self.last().won);
        }
        match self.games() {
            (2.., _) => Ok(Some(true)),
            (_, 2..) => Ok(Some(false)),
            _ => Err(()),
        }
    }

    /// The chance the odds model gave the player's deck, in the whole of it.
    fn odds(&self) -> Option<f32> {
        let games: Option<Vec<f32>> = self.0.iter().map(|m| Some(m.odds? as f32 / 1000.0)).collect();
        let games = games?;
        let p = games.iter().sum::<f32>() / games.len() as f32;
        Some(if self.last().series.is_some() { p * p * (3.0 - 2.0 * p) } else { p })
    }
}

/// How a format or a deck has done.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tally {
    pub won: u32,
    pub lost: u32,
    pub drawn: u32,
    /// The chances of the matches that have them, added up, and how many.
    odds: (f32, u32),
}

impl Tally {
    fn add(&mut self, won: Option<bool>, odds: Option<f32>) {
        match won {
            Some(true) => self.won += 1,
            Some(false) => self.lost += 1,
            None => self.drawn += 1,
        }
        if let Some(p) = odds {
            self.odds = (self.odds.0 + p, self.odds.1 + 1);
        }
    }

    pub fn played(&self) -> u32 {
        self.won + self.lost + self.drawn
    }

    /// "12 – 8", and the draws if there are any.
    pub fn score(&self) -> String {
        let draws = if self.drawn > 0 { format!(" – {}", self.drawn) } else { String::new() };
        format!("{} – {}{draws}", self.won, self.lost)
    }

    /// Of a hundred, how many are won.
    pub fn rate(&self) -> u32 {
        (100 * self.won).checked_div(self.played()).unwrap_or(0)
    }

    /// Of a hundred, how many the odds model would have it win.
    fn expected(&self) -> Option<u32> {
        (self.odds.1 > 0).then(|| (100.0 * self.odds.0 / self.odds.1 as f32).round() as u32)
    }
}

/// The kept games, oldest first.
#[derive(Resource, Debug, Default, Clone, Serialize, Deserialize)]
pub struct MatchHistory(pub Vec<MatchRecord>);

impl MatchHistory {
    pub fn load() -> Self {
        crate::storage::load_json(STORAGE_KEY).unwrap_or_default()
    }

    fn save(&self) {
        if let Ok(s) = serde_json::to_string(self) {
            crate::storage::save(STORAGE_KEY, &s);
        }
    }

    /// Add a game that is over. One that is over again, its end having been
    /// taken back, is still one game.
    pub fn push(&mut self, record: MatchRecord) {
        if let Some(same) = self.0.iter_mut().rev().find(|m| m.replay.is_some() && m.replay == record.replay) {
            *same = record;
            return;
        }
        self.0.push(record);
        let over = self.0.len().saturating_sub(KEEP);
        self.0.drain(..over);
    }

    /// The matches they make up, oldest first.
    pub fn matches(&self) -> Vec<Played<'_>> {
        let mut out: Vec<Played<'_>> = Vec::new();
        for m in &self.0 {
            // One that was left and gone on with later may have others in
            // between. It goes where it ended.
            let begun = m.series.and_then(|id| out.iter().rposition(|played| played.last().series == Some(id)));
            let mut played = begun.map_or(Played(Vec::new()), |at| out.remove(at));
            played.0.push(m);
            out.push(played);
        }
        out
    }

    /// How each `of` them has done, most played first. A match that was left
    /// before it was over counts for nothing.
    fn tally<K: PartialEq>(&self, of: impl Fn(&Played) -> Option<K>) -> Vec<(K, Tally)> {
        let mut out: Vec<(K, Tally)> = Vec::new();
        for played in self.matches() {
            let (Some(key), Ok(won)) = (of(&played), played.won()) else { continue };
            let i = out.iter().position(|(k, _)| *k == key).unwrap_or_else(|| {
                out.push((key, Tally::default()));
                out.len() - 1
            });
            out[i].1.add(won, played.odds());
        }
        out.sort_by_key(|(_, t)| std::cmp::Reverse(t.played()));
        out
    }

    pub fn by_format(&self) -> Vec<(String, Tally)> {
        self.tally(|m| Some(m.last().format.clone()))
    }

    /// By the deck's name and format.
    pub fn by_deck(&self) -> Vec<((String, String), Tally)> {
        self.tally(|m| Some(m.last()).filter(|m| !m.deck.is_empty()).map(|m| (m.deck.clone(), m.format.clone())))
    }

    /// By the cards that a match began with, of those that were a saved deck's.
    pub fn by_list(&self) -> Vec<(u64, Tally)> {
        self.tally(|m| m.0.first()?.list)
    }

    /// Which best of three a game is of, where `played` of its games came
    /// before it.
    fn series_of(&self, played: usize) -> u32 {
        let last = self.0.last().and_then(|m| m.series);
        let newest = self.0.iter().filter_map(|m| m.series).max().unwrap_or(0);
        last.filter(|_| played > 0).unwrap_or(newest + 1)
    }
}

/// The viewer's record of a game that is over for them: finished, or gone on
/// without them (a pod's first player out). `None` while they are in it.
pub fn record_of(cv: &crabomination::net::ClientView, format: &str, ended: u64) -> Option<MatchRecord> {
    use crabomination::kingdoms::Role;
    let me = cv.players.iter().find(|p| p.seat == cv.your_seat)?;
    let won = match cv.game_over {
        Some(winner) => winner.map(|w| cv.same_team(w, cv.your_seat)),
        // The side they are on may win yet.
        None if matches!(me.role, Some(Role::Knight | Role::Bandit)) => return None,
        None if me.eliminated => Some(false),
        None => return None,
    };
    let opponents = cv.players.iter().filter(|p| !cv.same_team(p.seat, cv.your_seat)).map(|p| p.name.clone()).collect();
    // CR 800.4 — a pod ranks every seat (`GameState::placement`), but of two
    // sides one has won.
    let ranked = cv.players.len() > 2 && super::eliminated::has_places(cv);
    let place = me.placement.filter(|_| ranked).map(|at| (at as u8, cv.players.len() as u8));
    let format = format.to_string();
    // A side that has its turns together goes first together.
    let first = Some(cv.same_team(cv.starting_player, cv.your_seat));
    let against = super::numbers::colors_against(cv);
    Some(MatchRecord { ended, format, opponents, won, turns: cv.turn, place, first, against, ..MatchRecord::default() })
}

pub(crate) fn now_secs() -> u64 {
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
    played: Option<Res<PlayedDeck>>,
    series: (Option<Res<crate::series::Series>>, Option<Res<crate::net_plugin::ServerLink>>),
    // Of two at one computer neither is the one it is the history of.
    shared: Option<Res<crate::shared_screen::SharedScreen>>,
    drawn: Option<Res<super::numbers::Drawn>>,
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
    let counts = shared.is_none() && start.is_none_or(|s| s.is_a_game()) && audit.is_none_or(|a| a.0.is_none());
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
    if let Some(played) = played {
        (record.deck, record.list, record.odds) = (played.name.clone(), played.list, played.odds);
    }
    record.series = match &series {
        (Some(against_bot), _) => Some(against_bot.in_history),
        (None, Some(link)) => link.series.map(|s| history.series_of(s.played as usize)),
        (None, None) => None,
    };
    record.drawn = drawn.map(|drawn| drawn.spells()).unwrap_or_default();
    history.push(record);
    history.save();
}

// ── The menu panel ───────────────────────────────────────────────────────────

#[derive(Resource, Default)]
pub struct HistoryOpen(pub bool);

/// What the panel shows.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub enum HistoryPage {
    #[default]
    Matches,
    Decks,
    /// What they add up to (`systems::numbers`).
    Numbers,
    /// The replay files in the Downloads folder.
    Files,
}

/// Shows it.
#[derive(Component)]
pub struct ToPage(HistoryPage);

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
    pages: Query<(&Interaction, &ToPage), Changed<Interaction>>,
    mut page: ResMut<HistoryPage>,
) {
    if let Some((_, to)) = pages.iter().find(|(i, _)| **i == Interaction::Pressed) {
        page.set_if_neq(to.0);
    }
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        open.0 = !open.0;
    }
    if open.0 && (keyboard.just_pressed(KeyCode::Escape) || closes.iter().any(|i| *i == Interaction::Pressed)) {
        open.0 = false;
    }
}

/// "Won", "2nd of 4", or a best of three's "Won 2–1".
fn result(played: &Played) -> String {
    let m = played.last();
    if m.series.is_some() {
        let (won, lost) = played.games();
        return match played.won() {
            Ok(Some(true)) => format!("Won {won}–{lost}"),
            Ok(_) => format!("Lost {won}–{lost}"),
            Err(()) => format!("Left at {won}–{lost}"),
        };
    }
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

/// Write the replay of this game to a file for somebody else.
#[derive(Component)]
pub struct ShareButton {
    game: String,
    title: String,
}

/// Watch the replay in this file.
#[derive(Component)]
pub struct FileButton(std::path::PathBuf);

pub fn share_game(
    buttons: Query<(&Interaction, &ShareButton), Changed<Interaction>>,
    files: Query<(&Interaction, &FileButton), Changed<Interaction>>,
    shelf: Res<Shelf>,
    state: Res<State<AppState>>,
    mut opening: ResMut<Opening>,
) {
    if let Some((_, share)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed)
        && let Some(source) = shelf.find(&share.game)
    {
        opening.share(source, &share.game, &share.title);
    }
    if let Some((_, file)) = files.iter().find(|(i, _)| **i == Interaction::Pressed) {
        opening.watch(crate::replay::Source::File(file.0.clone()), Back::History, state.get());
    }
}

/// "Modern vs Bot 1, 9 turns", for the name of its file.
fn file_title(m: &MatchRecord) -> String {
    format!("{} vs {}, {}", m.format, opponents(m), count(m.turns as usize, "turn"))
}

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
    (page, about): (Res<HistoryPage>, Res<super::numbers::About>),
    history: Res<MatchHistory>,
    shelf: Res<Shelf>,
    opening: Res<Opening>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<HistoryPanelRoot>>,
) {
    let there = !existing.is_empty();
    if there == open.0 && !history.is_changed() && !opening.is_changed() && !page.is_changed() && !about.is_changed() {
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
                for (format, tally) in history.by_format() {
                    r.spawn(column(1.0)).with_children(|c| {
                        c.spawn(text(f, format!("{format}  {}", tally.score()), 15.0, theme::TEXT_PRIMARY));
                        c.spawn(note(f, format!("{} % won", tally.rate())));
                    });
                }
            });
            p.spawn(row(6.0)).with_children(|r| {
                let pages = [
                    ("Matches", HistoryPage::Matches),
                    ("Your Decks", HistoryPage::Decks),
                    ("Your Numbers", HistoryPage::Numbers),
                    ("Replay Files", HistoryPage::Files),
                ];
                for (label, to) in pages.into_iter().filter(|(_, to)| NATIVE || *to != HistoryPage::Files) {
                    pick(r, f, label, None, ToPage(to)).insert(Pick(*page == to));
                }
            });
            if *page == HistoryPage::Numbers {
                super::numbers::decks(p, f, &history, &about);
            }
            // The rest of the window is the panel's own: its title, the
            // records and the buttons.
            let list = Node { max_height: Val::Vh(48.0), overflow: Overflow::scroll_y(), ..column(4.0) };
            p.spawn((list, bevy::ui_widgets::ScrollArea)).with_children(|list| match *page {
                HistoryPage::Matches => {
                    for played in history.matches().iter().rev().take(SHOWN) {
                        match_row(list, f, played, &shelf, &opening);
                    }
                }
                HistoryPage::Decks => decks(list, f, &history.by_deck()),
                HistoryPage::Numbers => super::numbers::page(list, f, &history, &about),
                HistoryPage::Files => files(list, f, opening.busy()),
            });
            if let Some(shared) = &opening.shared {
                p.spawn(text(f, shared.clone(), 13.0, theme::TEXT_INFO));
            }
            if let Some(failed) = opening.failed {
                p.spawn(text(f, failed, 13.0, theme::text_danger()));
            }
            let close = button(p, f, "Close (Esc)", Look::Plain, HistoryCloseButton);
            with_node(close, |mut n| n.align_self = AlignSelf::Center);
        });
        with_node(list, |mut n| n.width = Val::Px(690.0));
    });
}

fn row_node() -> Node {
    Node {
        min_height: Val::Px(28.0),
        padding: UiRect::axes(Val::Px(10.0), Val::Px(3.0)),
        flex_shrink: 0.0,
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..row(10.0)
    }
}

/// A cell as wide as what the others leave it, cut off there.
fn rest() -> Node {
    Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::Px(0.0), overflow: Overflow::clip(), ..column(1.0) }
}

fn wide(width: f32) -> Node {
    Node { width: Val::Px(width), flex_shrink: 0.0, ..default() }
}

/// "Won  Modern · 9 turns  vs Bot 1  [Watch]", and under it the deck.
fn match_row(parent: &mut ChildSpawnerCommands, f: &UiFonts, played: &Played, shelf: &Shelf, opening: &Opening) {
    let m = played.last();
    let colour = match played.won() {
        Ok(Some(true)) => theme::text_good(),
        Ok(Some(false)) => theme::text_danger(),
        _ => theme::text_body(),
    };
    parent.spawn((row_node(), BackgroundColor(theme::FIELD_BG))).with_children(|r| {
        r.spawn((text(f, result(played), 13.0, colour), wide(80.0)));
        let length = match played.0.len() {
            1 => count(m.turns as usize, "turn"),
            games => count(games, "game"),
        };
        r.spawn((text(f, format!("{} · {length}", m.format), 13.0, theme::text_body()), wide(170.0)));
        let mut cell = r.spawn(rest());
        cell.with_children(|c| {
            c.spawn((
                text(f, format!("vs {}", opponents(m)), 13.0, theme::text_secondary()),
                TextLayout::no_wrap(),
            ));
            if !m.deck.is_empty() {
                c.spawn((note(f, format!("with {}", m.deck)), TextLayout::no_wrap()));
            }
        });
        if m.opponents.len() > 1 {
            cell.insert(HoverTip::new(m.opponents.join("\n")));
        }
        for (i, game) in played.0.iter().enumerate() {
            let Some(name) = game.replay.as_ref().filter(|name| shelf.find(name).is_some()) else { continue };
            let small = |mut n: Mut<Node>| n.padding = UiRect::axes(Val::Px(10.0), Val::Px(5.0));
            #[cfg(not(target_arch = "wasm32"))]
            if let ([against], 1, Some(crate::replay::Source::File(record))) = (&m.opponents[..], played.0.len(), shelf.find(name)) {
                let look_over = crate::mistakes::LookOverButton { record, against: against.clone() };
                let mut find = button(r, f, "Mistakes", Look::Plain, look_over);
                find.insert(HoverTip::new("Find the choices that cost you most in it, and try them again"));
                with_node(find, small);
            }
            if NATIVE && played.0.len() == 1 {
                let label = if opening.is_sharing(name) { "Writing…" } else { "Share" };
                let share = ShareButton { game: name.clone(), title: file_title(game) };
                with_node(button(r, f, label, Look::Plain, share), small);
            }
            let label = match (opening.busy(), played.0.len()) {
                (true, 1) => "Opening…".into(),
                (false, 1) => "Watch".into(),
                _ => format!("Game {}", i + 1),
            };
            with_node(button(r, f, label, Look::Primary, WatchButton(name.clone())), small);
        }
    });
}

/// The replays that others sent, and those written for them.
fn files(list: &mut ChildSpawnerCommands, f: &UiFonts, opening: bool) {
    let files = crate::replay::shared::there();
    let folder = crate::replay::shared::folder_in_words();
    let about = if files.is_empty() {
        format!(
            "No replay files in {folder}. One that somebody sends you is listed here once it is there, or drop it on \
             this window. To make one, press Share beside a match."
        )
    } else {
        format!("From {folder}. A replay from anywhere else opens when you drop it on this window.")
    };
    list.spawn((note(f, about), Node { flex_shrink: 0.0, ..default() }));
    for (file, name) in files {
        list.spawn((row_node(), BackgroundColor(theme::FIELD_BG))).with_children(|r| {
            r.spawn(rest()).with_child((text(f, name, 13.0, theme::text_body()), TextLayout::no_wrap()));
            let watch = button(r, f, if opening { "Opening…" } else { "Watch" }, Look::Primary, FileButton(file));
            with_node(watch, |mut n| n.padding = UiRect::axes(Val::Px(10.0), Val::Px(5.0)));
        });
    }
}

/// How each deck has done, beside its odds.
fn decks(list: &mut ChildSpawnerCommands, f: &UiFonts, decks: &[((String, String), Tally)]) {
    if decks.is_empty() {
        list.spawn(ui_kit::body(f, "Play a deck of yours, or one you picked, and it is listed here."));
        return;
    }
    let cells = [90.0, 80.0, 90.0];
    list.spawn(Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(0.0)), flex_shrink: 0.0, ..row(10.0) }).with_children(|r| {
        r.spawn(rest()).with_child(note(f, "Deck"));
        for (label, width) in ["Record", "Won", "Odds"].into_iter().zip(cells) {
            r.spawn((note(f, label), wide(width)));
        }
    });
    for ((name, format), tally) in decks {
        list.spawn((row_node(), BackgroundColor(theme::FIELD_BG))).with_children(|r| {
            r.spawn(rest()).with_children(|c| {
                c.spawn((text(f, name.clone(), 13.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
                c.spawn(note(f, format.clone()));
            });
            let expected = tally.expected().map_or("–".into(), |p| format!("{p} %"));
            for (cell, width) in [tally.score(), format!("{} %", tally.rate()), expected].into_iter().zip(cells) {
                r.spawn((text(f, cell, 13.0, theme::text_body()), wide(width)));
            }
        });
    }
    let about = "Odds: how often the bots would win those matches with that deck, by the computer's estimate.";
    list.spawn((note(f, about), Node { flex_shrink: 0.0, ..default() }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(format: &str, won: Option<bool>) -> MatchRecord {
        let opponents = vec!["Bot 1".into()];
        MatchRecord {
            ended: 0,
            format: format.into(),
            opponents,
            won,
            turns: 9,
            ..MatchRecord::default()
        }
    }

    #[test]
    fn the_record_counts_per_format_and_keeps_the_newest() {
        let mut h = MatchHistory::default();
        h.push(rec("Modern", Some(true)));
        h.push(rec("Modern", Some(false)));
        h.push(rec("Modern", Some(true)));
        h.push(rec("Cube", None));
        let records: Vec<_> = h.by_format().into_iter().map(|(f, t)| (f, t.score(), t.rate())).collect();
        assert_eq!(records, [("Modern".into(), "2 – 1".into(), 66), ("Cube".into(), "0 – 0 – 1".into(), 0)]);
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
        assert_eq!(result(&Played(vec![&r])), "Lost");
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

    #[test]
    fn a_best_of_three_is_one_match() {
        let mut h = MatchHistory::default();
        let game = |h: &mut MatchHistory, before: usize, won| {
            let series = Some(h.series_of(before));
            let deck = "Burn".to_string();
            h.push(MatchRecord { deck, odds: Some(500), series, ..rec("Modern", Some(won)) });
        };
        for (before, won) in [(0, true), (1, false), (2, true)] {
            game(&mut h, before, won);
        }
        // The next one is left when it stands 0–1.
        game(&mut h, 0, false);
        h.push(MatchRecord { deck: "Burn".into(), odds: Some(300), ..rec("Modern", Some(false)) });
        let matches = h.matches();
        let results: Vec<_> = matches.iter().map(result).collect();
        assert_eq!(results, ["Won 2–1", "Left at 0–1", "Lost"]);
        let decks = h.by_deck();
        let [((name, _), tally)] = &decks[..] else { panic!("one deck, not {decks:?}") };
        assert_eq!((name.as_str(), tally.score()), ("Burn", "1 – 1".to_string()), "a match that wasn't finished is nobody's");
        assert_eq!(tally.expected(), Some(40), "an even match, and one of 30 %");
        // Not much of a favorite in a game is more of one in a match.
        let best = MatchRecord { odds: Some(700), series: Some(9), ..rec("Modern", Some(true)) };
        assert!((Played(vec![&best]).odds().unwrap() - 0.784).abs() < 1e-3);
    }

    /// A match that was gone on with after others is still one, where it
    /// ended; and a game that ended twice, its end taken back, is one game.
    #[test]
    fn a_match_left_for_another_is_one_match() {
        let mut h = MatchHistory::default();
        let game = |name: &str, series, won| MatchRecord {
            series,
            replay: Some(name.into()),
            ..rec("Modern", Some(won))
        };
        h.push(game("a", Some(1), true));
        h.push(game("b", None, false));
        h.push(game("c", Some(1), false));
        h.push(game("c", Some(1), true));
        let results: Vec<_> = h.matches().iter().map(result).collect();
        assert_eq!(results, ["Lost", "Won 2–0"]);
    }

    /// Records from before decks were kept have none, and still load.
    #[test]
    fn a_record_without_a_deck_loads() {
        let old = r#"[{"ended":1,"format":"Cube","opponents":["Bot"],"won":true,"turns":7,"place":null}]"#;
        let old: MatchHistory = serde_json::from_str(old).unwrap();
        assert_eq!((old.by_format().len(), old.by_deck().len()), (1, 0));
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
