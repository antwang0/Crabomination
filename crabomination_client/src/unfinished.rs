//! Go on with a game against bots that was left: closed, or gone back to the
//! menu from, before it was over.
//!
//! There is one such game at a time, the last one played. While it is played
//! [`keep_game`] writes down which record it is in (`server::game_record`,
//! which has every action as it happens), how the best of three stands that it
//! is a game of, and what the menu was set to. When it is over that is
//! forgotten, or stands for the next game of the match. The menu offers what
//! it finds ([`banner_for`]), and replays the record in the background
//! ([`Resuming`]); the match goes on from its last action
//! (`NetMode::Continue`).
//!
//! What can't be gone on with, such as a game from another version, is
//! forgotten too, and the menu says so.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use bevy::prelude::*;
use crabomination::cube::CardFactory;
use crabomination::draft::DraftNotes;
use crabomination::server::game_record::{PickedUp, pick_up};
use crabomination::variant::Variant;
use serde::{Deserialize, Serialize};

use crate::dealing::{DeckChoice, DeckKind, Lead};
use crate::deck_builder::ToBuild;
use crate::menu::{
    AppState, BotStrength, DraftedDecks, ImportedDeck, LatestSnapshot, MatchFormat, MatchStart, MenuFields,
    MenuStatus, NetMode, PendingNetMode,
};
use crate::net_plugin::CurrentView;
use crate::series::{SavedMatch, Series};
use crate::systems::match_history::PlayedDeck;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, body, button};

const STORAGE_KEY: &str = "unfinished_game";
/// Bumped when what is written down changes so that an older one can't be read.
const VERSION: u32 = 1;

/// How often a game can fail to come back before it is given up: one that
/// takes the program down with it says nothing.
const TRIES: u8 = 2;

const FROM_ANOTHER_VERSION: &str =
    "The game you left can't be continued: it is from another version of the game, or its file is damaged.";

/// A game against bots, as it is written down.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Unfinished {
    version: u32,
    /// Its record, as History would call it (`replay::seen::name_of`). `None`
    /// between two games of a best of three.
    record: Option<String>,
    /// The turn it was on.
    turn: u32,
    /// How many players it has, bots and all.
    players: usize,
    /// How often it has been tried to go on with it, since it last did.
    tried: u8,
    setup: Setup,
    deck: PlayedDeck,
    series: Option<SavedMatch>,
}

/// What a game was started as: what a rematch deals again.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Setup {
    /// [`MatchFormat::key`].
    format: String,
    bots: BotStrength,
    best_of_three: bool,
    pod_size: usize,
    variant: Variant,
    lead: Lead,
    cube: Option<String>,
    /// The deck picker's choice for each seat, where the format has one.
    decks: Vec<Choice>,
    imported: Option<List>,
    drafted: Option<Drafted>,
}

/// A [`DeckChoice`]. A stock deck goes by its name: another version may have
/// more of them.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Choice {
    Random,
    Stock(String),
    Saved(String),
}

/// A deck as a decklist.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct List {
    name: String,
    text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Drafted {
    yours: List,
    theirs: List,
    notes: [DraftNotes; 2],
}

/// `cards` and the rest, as `decklist::parse_decklist` reads them.
fn write_list(name: &str, main: &[CardFactory], side: &[CardFactory], commanders: &[CardFactory]) -> List {
    let mut text = String::new();
    if !commanders.is_empty() {
        text.push_str("Commander\n");
        text.extend(commanders.iter().map(|card| format!("1 {}\n", card().name)));
        text.push('\n');
    }
    text.push_str(&crabomination::series::Deck::new(main, side).list());
    List { name: name.into(), text }
}

impl List {
    /// The deck again, if this version of the game has all of its cards.
    fn read(&self) -> Option<ImportedDeck> {
        let list = crabomination::decklist::parse_decklist(&self.text);
        list.unknown.is_empty().then(|| ImportedDeck {
            name: self.name.clone(),
            main: list.main,
            commanders: list.commanders,
            side: list.sideboard,
        })
    }
}

impl Setup {
    fn of(fields: &MenuFields, start: &MatchStart) -> Setup {
        let kind = DeckKind::of(start.format);
        let picks = match kind {
            Some(DeckKind::Pod) => &fields.pod_decks.0[..],
            Some(DeckKind::Sixty(_)) => &fields.duel_decks.0[..],
            None => &[],
        };
        let choice = |pick: &DeckChoice| match pick {
            DeckChoice::Random => Choice::Random,
            DeckChoice::Stock(_) => Choice::Stock(kind.map_or("", |kind| pick.label(kind)).into()),
            DeckChoice::Saved(name) => Choice::Saved(name.to_string()),
        };
        Setup {
            format: start.format.key(),
            bots: fields.bots,
            best_of_three: fields.best_of_three,
            pod_size: fields.pod_size,
            variant: fields.variant,
            lead: fields.lead,
            cube: fields.cube.as_deref().map(Into::into),
            decks: picks.iter().map(choice).collect(),
            imported: start.imported.as_ref().map(|d| write_list(&d.name, &d.main, &d.side, &d.commanders)),
            drafted: start.drafted.as_ref().map(|d| Drafted {
                yours: write_list("", &d.player_deck, &d.player_side, &[]),
                theirs: write_list(&d.opponent_label, &d.opponent_deck, &[], &[]),
                notes: d.notes.clone(),
            }),
        }
    }

    /// The start it was. `None` if this version has no such format or not all
    /// of the cards.
    fn start(&self) -> Option<MatchStart> {
        let format = MatchFormat::from_cli(&self.format)?;
        let imported = match &self.imported {
            Some(list) => Some(list.read()?),
            None => None,
        };
        let drafted = match &self.drafted {
            Some(d) => {
                let (yours, theirs) = (d.yours.read()?, d.theirs.read()?);
                Some(DraftedDecks {
                    player_deck: yours.main,
                    player_side: yours.side,
                    opponent_deck: theirs.main,
                    opponent_label: theirs.name,
                    notes: d.notes.clone(),
                })
            }
            None => None,
        };
        Some(MatchStart { mode: NetMode::LocalBot, format, imported, drafted })
    }

    /// Set the menu as it was for this game.
    fn put(&self, format: MatchFormat, fields: &mut MenuFields) {
        fields.format = format;
        if let MatchFormat::Constructed(pool) = format {
            fields.pool = pool;
        }
        (fields.bots, fields.best_of_three, fields.pod_size) = (self.bots, self.best_of_three, self.pod_size);
        (fields.variant, fields.lead) = (self.variant, self.lead);
        fields.cube = self.cube.as_deref().map(Into::into);
        let Some(kind) = DeckKind::of(format) else { return };
        let seats = match kind {
            DeckKind::Pod => &mut fields.pod_decks.0,
            DeckKind::Sixty(_) => &mut fields.duel_decks.0,
        };
        for (seat, choice) in seats.iter_mut().zip(&self.decks) {
            *seat = match choice {
                Choice::Random => DeckChoice::Random,
                // One that is gone is any.
                Choice::Stock(name) => {
                    let at = kind.stock().iter().position(|deck| deck.name == name);
                    at.map_or(DeckChoice::Random, DeckChoice::Stock)
                }
                Choice::Saved(name) => DeckChoice::Saved(name.as_str().into()),
            };
        }
    }
}

impl Unfinished {
    /// "Your Modern game against a bot isn't over (turn 5). Game 2 · You lead
    /// 1–0."
    fn about(&self) -> String {
        let format = MatchFormat::from_cli(&self.setup.format).map_or("", MatchFormat::label);
        let bots = match self.players {
            0..=2 => "a bot".into(),
            n => format!("{} bots", n - 1),
        };
        let what = match self.record {
            Some(_) => format!("Your {format} game against {bots} isn't over (turn {}).", self.turn),
            None => format!("Your {format} match against {bots} isn't over."),
        };
        self.series.as_ref().map_or(what.clone(), |series| format!("{what} {}.", series.coming()))
    }

    fn record_path(&self) -> Option<PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(dir), Some(name)) = (crate::storage::games(), &self.record) {
            // One kept elsewhere has its whole path for a name.
            return Some(dir.join(name));
        }
        None
    }
}

/// The game that can be gone on with.
#[derive(Resource, Default)]
pub(crate) struct Keeping {
    left: Option<Unfinished>,
    playing: Option<Playing>,
}

/// The game being played, if it is one to go on with.
struct Playing {
    game: Unfinished,
    /// The view moved on since it was last written down.
    stale: bool,
    /// Whether it was over then, on which turn, and in which record.
    written: Option<(bool, u32, Option<String>)>,
    /// The record it was picked up from, which the one it goes on in has all
    /// of.
    replaced: Option<PathBuf>,
}

impl Keeping {
    /// What was left the last time, or why it can't be gone on with.
    fn load() -> Result<Keeping, &'static str> {
        let Some(text) = crate::storage::load(STORAGE_KEY) else { return Ok(Keeping::default()) };
        let game = serde_json::from_str::<Unfinished>(&text).map_err(|e| e.to_string());
        match game.and_then(|game| if game.version == VERSION { Ok(game) } else { Err(game.version.to_string()) }) {
            Ok(game) => Ok(Keeping { left: Some(game), playing: None }),
            Err(why) => {
                eprintln!("unfinished game: can't read it: {why}");
                crate::storage::remove(STORAGE_KEY);
                Err(FROM_ANOTHER_VERSION)
            }
        }
    }

    /// Write down what is left now.
    fn write(&self) {
        let text = self.left.as_ref().and_then(|game| serde_json::to_string(game).ok());
        crate::storage::save_later(STORAGE_KEY, text);
    }

    /// The last try didn't fail: it came back, or wasn't waited for.
    fn did_not_fail(&mut self) {
        if let Some(game) = self.left.as_mut().filter(|game| game.tried > 0) {
            game.tried -= 1;
            self.write();
        }
    }

    /// Another match begins, which isn't the next game of this one.
    pub(crate) fn stop(&mut self) {
        self.playing = None;
    }
}

/// The game about to begin in `world`, with `players` at the table, is one to
/// go on with later.
pub(crate) fn begin(world: &mut World, players: usize) {
    let (Some(start), Some(fields)) = (world.get_resource::<MatchStart>(), world.get_resource::<MenuFields>()) else {
        return;
    };
    let game = Unfinished {
        version: VERSION,
        record: None,
        turn: 0,
        players,
        tried: 0,
        setup: Setup::of(fields, start),
        deck: world.get_resource::<PlayedDeck>().cloned().unwrap_or_default(),
        series: None,
    };
    if let Some(mut keeping) = world.get_resource_mut::<Keeping>() {
        keeping.playing = Some(Playing { game, stale: true, written: None, replaced: None });
    }
}

/// Keep up with the game being played: after `match_history` and the series,
/// which note what a game's end makes of the match.
pub(crate) fn keep_game(
    view: Res<CurrentView>,
    snapshot: Option<Res<LatestSnapshot>>,
    series: Option<Res<Series>>,
    mut keeping: ResMut<Keeping>,
) {
    let keeping = &mut *keeping;
    let Some(playing) = &mut keeping.playing else { return };
    playing.stale |= view.is_changed();
    let Some(cv) = view.0.as_ref().filter(|cv| playing.stale && !cv.read_only) else { return };
    let out = cv.players.iter().any(|p| p.seat == cv.your_seat && p.eliminated);
    let over = cv.game_over.is_some() || out;
    let record = match crate::replay::seen::record(snapshot.as_deref()) {
        _ if over => None,
        Some(path) => Some(crate::replay::seen::name_of(&path)),
        // It is a moment behind the first view.
        None => return,
    };
    playing.stale = false;
    let now = (over, cv.turn, record.clone());
    if playing.written.as_ref() == Some(&now) {
        return;
    }
    playing.written = Some(now);
    let goes_on = series.as_ref().is_some_and(|series| series.goes_on());
    keeping.left = (!over || goes_on).then(|| {
        let game = &mut playing.game;
        (game.record, game.turn, game.tried) = (record, cv.turn, 0);
        game.series = series.map(|series| series.save());
        game.clone()
    });
    let replaced = playing.replaced.take();
    keeping.write();
    if let Some(path) = replaced {
        crate::storage::delete_later(path);
    }
}

// ── In the menu ──────────────────────────────────────────────────────────────

#[derive(Component)]
pub(crate) struct UnfinishedBanner;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum UnfinishedButton {
    Continue,
    Dismiss,
}

/// What the menu says of the game that was left, if one was.
pub(crate) fn banner_for(p: &mut ChildSpawnerCommands, f: &UiFonts, keeping: &Keeping, frame: Node) {
    let Some(game) = &keeping.left else { return };
    p.spawn((frame, BackgroundColor(theme::BUTTON_INFO_BG), UnfinishedBanner)).with_children(|b| {
        b.spawn((body(f, game.about()), Node { flex_grow: 1.0, flex_shrink: 1.0, ..default() }));
        button(b, f, "Continue", Look::Primary, UnfinishedButton::Continue);
        button(b, f, "Dismiss", Look::Quiet, UnfinishedButton::Dismiss);
    });
}

/// A game that was left, ready to go on.
struct Back {
    start: MatchStart,
    series: Option<Series>,
    /// `None` between two games.
    picked: Option<PickedUp>,
}

/// Read `game`, whose record is at `path`, back. `Err` is what to tell the
/// player.
fn read_back(game: &Unfinished, path: Option<PathBuf>) -> Result<Back, &'static str> {
    let start = game.setup.start().ok_or(FROM_ANOTHER_VERSION)?;
    let series = match &game.series {
        Some(saved) => Some(Series::restore(saved, start.format).ok_or(FROM_ANOTHER_VERSION)?),
        None => None,
    };
    if game.record.is_none() {
        return if series.is_some() { Ok(Back { start, series, picked: None }) } else { Err(FROM_ANOTHER_VERSION) };
    }
    let path = path.filter(|path| path.exists()).ok_or("The game you left can't be continued: its file is gone.")?;
    match pick_up(&path) {
        Ok(Some(picked)) => Ok(Back { start, series, picked: Some(picked) }),
        Ok(None) => Err("The game you left is over."),
        Err(why) => {
            eprintln!("unfinished game: {why}");
            Err(FROM_ANOTHER_VERSION)
        }
    }
}

/// The game being read back: a long one takes a second or two.
#[derive(Resource, Default)]
pub(crate) struct Resuming {
    job: Option<Mutex<Receiver<Result<Back, &'static str>>>>,
    /// For `NetMode::Continue` to go on with.
    ready: Option<PickedUp>,
}

impl Resuming {
    pub(crate) fn take(&mut self) -> Option<PickedUp> {
        self.ready.take()
    }
}

fn press(
    pressed: Query<(&Interaction, &UnfinishedButton), Changed<Interaction>>,
    banners: Query<Entity, With<UnfinishedBanner>>,
    mut commands: Commands,
    mut keeping: ResMut<Keeping>,
    mut resuming: ResMut<Resuming>,
    mut status: ResMut<MenuStatus>,
) {
    let Some((_, what)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    if resuming.job.is_some() {
        return;
    }
    let mut forget = |keeping: &mut Keeping, why: &str| {
        keeping.left = None;
        keeping.write();
        status.0 = why.into();
        for banner in &banners {
            commands.entity(banner).despawn();
        }
    };
    let Some(game) = keeping.left.as_mut() else { return };
    if *what == UnfinishedButton::Dismiss {
        return forget(&mut keeping, "");
    }
    if game.tried >= TRIES {
        return forget(&mut keeping, FROM_ANOTHER_VERSION);
    }
    game.tried += 1;
    let (game, path) = (game.clone(), game.record_path());
    keeping.write();
    let (tx, rx) = channel();
    resuming.job = Some(Mutex::new(rx));
    status.0 = "Getting your game back…".into();
    crate::menu::spawn_match_thread(move || {
        let _ = tx.send(read_back(&game, path));
    });
}

/// Into the game once it is ready, or say why there is none.
fn go_on_when_ready(world: &mut World) {
    let read = match world.resource::<Resuming>().job.as_ref().map(|job| job.lock().map(|rx| rx.try_recv())) {
        None | Some(Ok(Err(TryRecvError::Empty))) => return,
        Some(Ok(Ok(read))) => read,
        // It panicked.
        Some(Ok(Err(TryRecvError::Disconnected)) | Err(_)) => Err(FROM_ANOTHER_VERSION),
    };
    world.resource_mut::<Resuming>().job = None;
    // On the way into another one.
    if world.resource::<PendingNetMode>().0.is_some() {
        return;
    }
    let back = match read {
        Ok(back) => back,
        Err(why) => {
            let mut keeping = world.resource_mut::<Keeping>();
            keeping.left = None;
            keeping.write();
            world.resource_mut::<MenuStatus>().0 = why.into();
            let banners: Vec<_> = world.query_filtered::<Entity, With<UnfinishedBanner>>().iter(world).collect();
            for banner in banners {
                world.despawn(banner);
            }
            return;
        }
    };
    let Back { start, series, picked } = back;
    let mut keeping = world.resource_mut::<Keeping>();
    let Some(game) = keeping.left.clone() else { return };
    // The old record has more in it than the new one if they part.
    let replaced = picked.as_ref().filter(|p| p.drifted.is_none()).and_then(|_| game.record_path());
    keeping.playing = Some(Playing { game: game.clone(), stale: true, written: None, replaced });
    keeping.did_not_fail();
    let format = start.format;
    game.setup.put(format, &mut world.resource_mut::<MenuFields>());
    world.insert_resource(start);
    world.insert_resource(game.deck);
    let has_side = series.as_ref().is_some_and(|series| !series.yours().side.is_empty());
    if let Some(series) = series {
        world.insert_resource(series);
    }
    world.resource_mut::<MenuStatus>().0.clear();
    let (mode, to) = match picked {
        Some(picked) => {
            world.resource_mut::<Resuming>().ready = Some(picked);
            (Some(NetMode::Continue), AppState::InGame)
        }
        // As the Game Over screen's Sideboard does, with Next Game on it.
        None if has_side => {
            world.insert_resource(ToBuild::Sideboard);
            (None, AppState::DeckBuilder)
        }
        None => (Some(NetMode::NextGame), AppState::InGame),
    };
    world.resource_mut::<PendingNetMode>().0 = mode.map(|mode| (mode, format));
    world.resource_mut::<NextState<AppState>>().set(to);
}

/// Leaving the menu for something else: nobody is waiting for it any more.
fn stop_waiting(mut resuming: ResMut<Resuming>, mut keeping: ResMut<Keeping>) {
    if resuming.job.take().is_some() {
        keeping.did_not_fail();
    }
}

pub(crate) struct UnfinishedPlugin;

impl Plugin for UnfinishedPlugin {
    fn build(&self, app: &mut App) {
        let (keeping, trouble) = match Keeping::load() {
            Ok(keeping) => (keeping, ""),
            Err(why) => (Keeping::default(), why),
        };
        app.insert_resource(keeping)
            .init_resource::<Resuming>()
            .add_systems(Startup, move |mut status: ResMut<MenuStatus>| {
                if !trouble.is_empty() {
                    status.0 = trouble.into();
                }
            })
            .add_systems(Update, (press, go_on_when_ready).chain().run_if(in_state(AppState::Menu)))
            .add_systems(OnExit(AppState::Menu), stop_waiting)
            .add_systems(
                Update,
                keep_game
                    .after(crate::systems::match_history::record_finished_match)
                    .after(crate::series::follow_game)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_plugin::{NetOutbox, init_poll_resources, poll_net};
    use crate::systems::match_history::{MatchHistory, record_finished_match};
    use bevy::ecs::system::RunSystemOnce;
    use crabomination::decision::DecisionAnswer;
    use crabomination::format::CardPool;
    use crabomination::game::GameAction;
    use crabomination::net::{ClientView, DecisionWire};
    use std::time::{Duration, Instant};

    /// The program just started, with what there is on disk.
    fn launch() -> World {
        if let Some(dir) = crate::storage::games() {
            crabomination::server::game_record::record_games_in(dir, 100);
        }
        crate::storage::settle();
        let mut world = World::new();
        init_poll_resources(&mut world);
        world.init_resource::<MenuFields>();
        world.init_resource::<MenuStatus>();
        world.init_resource::<PendingNetMode>();
        world.init_resource::<NextState<AppState>>();
        world.init_resource::<Resuming>();
        world.init_resource::<crate::replay::seen::Shelf>();
        world.insert_resource(MatchHistory::load());
        world.insert_resource(Keeping::load().unwrap_or_default());
        world
    }

    fn start(world: &mut World, mode: NetMode, format: MatchFormat) {
        world.remove_resource::<NetOutbox>();
        world.resource_mut::<CurrentView>().0 = None;
        world.resource_mut::<PendingNetMode>().0 = Some((mode, format));
        crate::menu::start_net_session_from_menu(world);
    }

    /// Go where the menu was told to: into a match.
    fn enter(world: &mut World) {
        let (mode, format) = world.resource_mut::<PendingNetMode>().0.take().expect("a match to start");
        start(world, mode, format);
    }

    /// Run frames until the view is as `done` wants it, passing along.
    fn play(world: &mut World, done: impl Fn(&ClientView) -> bool) -> ClientView {
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut answered = None;
        loop {
            world.run_system_cached(poll_net).unwrap();
            world.run_system_cached(record_finished_match).unwrap();
            world.run_system_cached(crate::series::follow_game).unwrap();
            world.run_system_cached(keep_game).unwrap();
            let cv = world.resource::<CurrentView>().0.clone();
            if let Some(cv) = &cv {
                let kept = world.resource::<Keeping>().playing.as_ref().is_some_and(|p| !p.stale);
                if kept && done(cv) {
                    return cv.clone();
                }
                let at = serde_json::to_string(cv).unwrap();
                if cv.game_over.is_none() && answered.as_ref() != Some(&at) {
                    let outbox = world.resource::<NetOutbox>();
                    if let Some(asked) = cv.pending_decision.as_ref().and_then(|asked| asked.decision.as_ref()) {
                        let answer = match asked {
                            DecisionWire::Discard { hand, count, .. } => {
                                let cards = hand.iter().take(*count as usize).map(|(id, _)| *id);
                                DecisionAnswer::Discard(cards.collect())
                            }
                            _ => DecisionAnswer::Keep,
                        };
                        outbox.submit(GameAction::SubmitDecision(answer));
                        answered = Some(at);
                    } else if cv.priority == 0 {
                        outbox.submit(GameAction::PassPriority);
                        answered = Some(at);
                    }
                }
            }
            assert!(Instant::now() < deadline, "in time: {:?}", cv.map(|cv| (cv.turn, cv.step, cv.priority)));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Concede, which has it in History.
    fn concede(world: &mut World) {
        world.resource::<NetOutbox>().submit(GameAction::Concede);
        play(world, |cv| cv.game_over.is_some());
    }

    /// Press a button of the banner, and wait for what comes of it.
    fn choose(world: &mut World, what: UnfinishedButton) {
        world.spawn((Interaction::Pressed, what));
        world.run_system_once(press).unwrap();
        let deadline = Instant::now() + Duration::from_secs(120);
        while world.resource::<Resuming>().job.is_some() {
            assert!(Instant::now() < deadline, "in time");
            go_on_when_ready(world);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn records() -> Vec<PathBuf> {
        crate::storage::settle();
        let dir = std::fs::read_dir(crate::storage::games().unwrap()).unwrap();
        dir.map(|file| file.unwrap().path()).collect()
    }

    fn hand(cv: &ClientView) -> String {
        serde_json::to_string(&cv.players[0].hand).unwrap()
    }

    /// Left twice in its middle and once between two games, a best of three
    /// goes on with the same decks, bots and score, and is one match in
    /// History, each game with one replay.
    #[test]
    fn a_match_that_is_left_goes_on() {
        let format = MatchFormat::Constructed(CardPool::Modern);
        let field = DeckKind::Sixty(CardPool::Modern).field();
        let mut decks = crate::dealing::Decks::default();
        decks.0[0] = DeckChoice::Stock(field[1]);
        decks.0[1] = DeckChoice::Stock(field[2]);
        let bots = BotStrength::Easy;
        let mut world = launch();
        assert!(world.resource::<Keeping>().left.is_none(), "nothing was left");
        world.insert_resource(MenuFields { best_of_three: true, bots, duel_decks: decks.clone(), ..default() });
        start(&mut world, NetMode::LocalBot, format);
        let left = play(&mut world, |cv| cv.turn >= 2);
        let deck = world.resource::<PlayedDeck>().clone();
        drop(world);

        let mut world = launch();
        world.insert_resource(MenuFields { best_of_three: false, bots: BotStrength::Hard, ..default() });
        let about = world.resource::<Keeping>().left.as_ref().expect("a game was left").about();
        assert_eq!(about, "Your Modern game against a bot isn't over (turn 2). Game 1 · Best of three.");
        let before = records();
        assert_eq!(before.len(), 1);
        choose(&mut world, UnfinishedButton::Continue);
        enter(&mut world);
        let back = play(&mut world, |cv| cv.turn >= 2);
        assert_eq!((back.turn, hand(&back)), (left.turn, hand(&left)), "where it was left");
        let after = records();
        assert!(after.len() == 1 && after != before, "one record of it: {after:?}");
        let fields = world.resource::<MenuFields>();
        assert!(fields.best_of_three && fields.bots == bots && fields.duel_decks == decks);
        assert_eq!((world.resource::<PlayedDeck>(), deck.name.is_empty()), (&deck, false));
        assert!(world.resource::<MatchStart>().is_a_game());
        play(&mut world, |cv| cv.turn >= 3);
        concede(&mut world);
        assert_eq!(world.resource::<MatchHistory>().0.len(), 1);
        drop(world);

        // Between the games.
        let mut world = launch();
        let about = world.resource::<Keeping>().left.as_ref().expect("a match was left").about();
        assert_eq!(about, "Your Modern match against a bot isn't over. Game 2 · You trail 0–1.");
        choose(&mut world, UnfinishedButton::Continue);
        assert!(matches!(world.resource::<ToBuild>(), ToBuild::Sideboard));
        assert_eq!(world.resource::<Keeping>().left.as_ref().map(|game| game.tried), Some(0), "as often as they like");
        assert!(matches!(world.resource::<NextState<AppState>>(), NextState::Pending(AppState::DeckBuilder)));
        start(&mut world, NetMode::NextGame, format);
        play(&mut world, |cv| cv.turn >= 1);
        drop(world);

        let mut world = launch();
        let about = world.resource::<Keeping>().left.as_ref().expect("the second game was left").about();
        assert!(about.ends_with("Game 2 · You trail 0–1."), "{about}");
        choose(&mut world, UnfinishedButton::Continue);
        enter(&mut world);
        concede(&mut world);
        assert!(world.resource::<Keeping>().left.is_none(), "the match is over");
        let history = world.resource::<MatchHistory>();
        assert_eq!((history.0.len(), history.matches().len()), (2, 1), "{history:?}");
        let replays: Vec<_> = history.0.iter().map(|game| game.replay.clone().unwrap()).collect();
        let dir = crate::storage::games().unwrap();
        assert!(replays[0] != replays[1] && replays.iter().all(|name| dir.join(name).exists()));
        drop(world);
        assert!(launch().resource::<Keeping>().left.is_none());
    }

    /// Write down that the game in `record` was left.
    fn leave(record: Option<&str>, tried: u8, version: u32) {
        let mut world = World::new();
        world.init_resource::<MenuFields>();
        let format = MatchFormat::default();
        world.insert_resource(MatchStart { mode: NetMode::LocalBot, format, imported: None, drafted: None });
        world.init_resource::<Keeping>();
        begin(&mut world, 2);
        let mut game = world.resource_mut::<Keeping>().playing.take().unwrap().game;
        (game.record, game.tried, game.version) = (record.map(Into::into), tried, version);
        assert!(crate::storage::save(STORAGE_KEY, &serde_json::to_string(&game).unwrap()));
    }

    /// What can't be gone on with is forgotten, and the menu says why: a game
    /// that was conceded, one whose file is gone or isn't a record, and one
    /// that never came back the times before.
    #[test]
    fn what_cannot_go_on_is_forgotten_and_says_so() {
        let mut world = launch();
        world.insert_resource(MenuFields { bots: BotStrength::Easy, best_of_three: false, ..default() });
        start(&mut world, NetMode::LocalBot, MatchFormat::default());
        concede(&mut world);
        assert!(world.resource::<Keeping>().left.is_none());
        drop(world);
        let conceded = records()[0].file_name().unwrap().to_string_lossy().into_owned();
        std::fs::write(crate::storage::games().unwrap().join("game-0-0-0.jsonl"), "{\"start\": 1}\n").unwrap();
        for (record, tried, why) in [
            (conceded.as_str(), 0, "The game you left is over."),
            ("game-1-1-1.jsonl", 0, "its file is gone"),
            ("game-0-0-0.jsonl", 0, "another version"),
            (conceded.as_str(), TRIES, "another version"),
        ] {
            leave(Some(record), tried, VERSION);
            let mut world = launch();
            assert!(world.resource::<Keeping>().left.is_some());
            choose(&mut world, UnfinishedButton::Continue);
            let said = &world.resource::<MenuStatus>().0;
            assert!(said.contains(why), "{said}");
            assert!(world.resource::<PendingNetMode>().0.is_none(), "no new game");
            drop(world);
            assert!(launch().resource::<Keeping>().left.is_none(), "forgotten");
        }
        leave(Some(&conceded), 0, VERSION + 1);
        assert_eq!(Keeping::load().err(), Some(FROM_ANOTHER_VERSION));
        assert!(Keeping::load().is_ok_and(|keeping| keeping.left.is_none()), "said once");
        leave(Some(&conceded), 0, VERSION);
        let mut world = launch();
        choose(&mut world, UnfinishedButton::Dismiss);
        assert!(world.resource::<MenuStatus>().0.is_empty());
        drop(world);
        assert!(launch().resource::<Keeping>().left.is_none());
    }

    /// The decks a player brought or drafted are there for a rematch.
    #[test]
    fn a_deck_is_written_down_and_read_again() {
        let bears: CardFactory = crabomination::catalog::grizzly_bears;
        let shock: CardFactory = crabomination::catalog::shock;
        let list = write_list("Mine", &[bears; 4], &[shock], &[bears]);
        let deck = list.read().expect("it has all of the cards");
        assert_eq!((deck.name.as_str(), deck.main.len(), deck.side.len(), deck.commanders.len()), ("Mine", 4, 1, 1));
        assert_eq!((deck.main[0]().name, deck.side[0]().name), ("Grizzly Bears", "Shock"));
        assert!(List { name: String::new(), text: "1 Madeup Card".into() }.read().is_none());
    }
}
